"use strict";

const APPS = ["chroma", "vektor", "audacity", "ovp"];
const ROUTES = {
  apps: {title:"Apps", sub:"Open an editor or set up a shared tool."},
  discover: { title: "Discover", sub: "Preview local results or run a connected server tool for an open request." },
  connections: { title: "Connections", sub: "Check servers and choose which tools each editor can use." },
  activity: { title: "Activity", sub: "Track jobs and cancel queued work." },
  local: {title:"Local AI for help", sub:"Highlight the most relevant passage in each editor’s own manual."},
  settings: { title: "Settings", sub: "Offline mode, diagnostics and storage." }
};
const OP_FIELDS = {
  "icon.search.v1": ["query"],
  "icon.find.v1": ["query"], "font.find.v1": ["query"], "palette.generate.v1": ["seed"],
  "palette.local.v1": ["seed"],
  "font.search.v1": ["query"],
  "audio.tone.v1": ["frequency", "duration"],
  "image.swatch.v1": ["seed"]
};
const KINDS = {"icon.search.v1":"svg.v1","palette.local.v1":"paletteRoles.v1","palette.generate.v1":"paletteRoles.v1","audio.tone.v1":"audio.wav.v1","image.swatch.v1":"image.png.v1","font.search.v1":"fontMatches.v1","font.find.v1":"fontMatches.v1","icon.find.v1":"iconMatches.v1"};
const REMOTE = new Set(["palette.generate.v1","icon.find.v1","font.find.v1"]);
const APPLABEL = {chroma:"NeuralChroma", vektor:"NeuralVektor", audacity:"Audacity Studio", ovp:"OVP Studio",manager:"Neural Hub"};
const KINDDESC = {"audio.wav.v1":"audio","image.png.v1":"image","video.mp4.v1":"video","svg.v1":"vector icon"};
const remote = { reqId: "", actions: [], loading: false, error: "", inputs: {}, seq: 0 };
const SAMPLE_QUERIES = ["star", "heart", "camera", "sun", "search", "music", "home"];

const ui = {
  route: "apps",
  search: "",
  category: "all",
  app: "all",
  status: "all",
  editor: "chroma",
  requestId: "",
  operation: "icon.search.v1",
  args: { query: "star", seed: "#16697A", frequency: 440, duration: 1 },
  result: null,
  settingsOut: ""
};
let snap = { offline: false, catalog: [], connections: [], jobs: [], requests: [] };
let polling = false;
let deferredNavigation = null;
let unseenRequests = new Set();

function el(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text !== undefined && text !== null) n.textContent = text;
  return n;
}

function invoke(method, params) {
  const core = window.__TAURI__ && window.__TAURI__.core;
  if (!core || typeof core.invoke !== "function") {
    return Promise.reject(new Error("Tauri shell unavailable. Open this UI inside the Tauri app."));
  }
  return core.invoke("hub", { method, params: params || {} });
}

function showError(msg) {
  const box = document.getElementById("formError");
  if (!msg) { box.hidden = true; box.textContent = ""; return; }
  box.hidden = false;
  box.textContent = msg;
}

function announce(msg) {
  document.getElementById("live").textContent = msg;
}

function shellAvailable() {
  const core = window.__TAURI__ && window.__TAURI__.core;
  return !!(core && typeof core.invoke === "function");
}

function withPreservedFocus(fn) {
  const a = document.activeElement;
  const id = a && a.id ? a.id : null;
  const val = a && ("value" in a) ? a.value : null;
  const sel = a && typeof a.selectionStart === "number"
    ? { s: a.selectionStart, e: a.selectionEnd } : null;
  fn();
  if (id) {
    const n = document.getElementById(id);
    if (n && document.activeElement !== n && (n.tagName === "INPUT" || n.tagName === "SELECT" || n.tagName === "TEXTAREA")) {
      if (val !== null && "value" in n && n.value !== val && (n.type !== "checkbox")) {
        // Keep the user's in-progress edit; do not overwrite.
        if (n.id === "searchInput" || n.id === "argQuery" || n.id === "argSeed" || n.id === "argFreq" || n.id === "argDur") {
          n.value = val;
        }
      }
      if (document.activeElement && document.activeElement !== document.body) return;
      n.focus({ preventScroll: true });
      if (sel && typeof n.setSelectionRange === "function" && n.type !== "number") {
        try { n.setSelectionRange(sel.s, sel.e); } catch (e) { /* keep focus only */ }
      }
    }
  }
}

async function refresh() {
  if (!shellAvailable()) {
    const note = document.getElementById("shellNote");
    note.hidden = false;
    note.textContent = "Tauri shell not detected. Launch inside the app to load live state.";
    renderAll();
    return;
  }
  try {
    const next = await invoke("state.snapshot", {});
    const open = (next.requests || []).filter(r => r.state === "open");
    const known = new Set(snap.requests.filter(r => r.state === "open").map(r => r.id));
    unseenRequests = new Set(open.filter(r => !known.has(r.id) || unseenRequests.has(r.id)).map(r => r.id));
    if (APPS.includes(next.manageHelp)) deferredNavigation = { route:"local" };
    if (APPS.includes(next.manageAccess)) deferredNavigation = { route:"connections", editor:next.manageAccess };
    snap = {
      servers: Array.isArray(next.servers) ? next.servers : [],
      profiles: Array.isArray(next.profiles) ? next.profiles : [],
      googleDisabled: !!next.googleDisabled,
      serverVaultLocked: !!next.serverVaultLocked,
      serverLost: next.serverLost,
      offline: !!next.offline,
      catalog: Array.isArray(next.catalog) ? next.catalog : [],
      connections: Array.isArray(next.connections) ? next.connections : [],
      jobs: Array.isArray(next.jobs) ? next.jobs : [],
      requests: Array.isArray(next.requests) ? next.requests : []
    };
    // Snapshot navigation is one-shot. Keep it until a modal closes. Only
    // resume composer requests that still exist in the latest snapshot.
    if (!document.querySelector("dialog[open]")) {
      const pending = open.find(r => unseenRequests.has(r.id));
      if (deferredNavigation) {
        if (deferredNavigation.editor) ui.editor = deferredNavigation.editor;
        setRoute(deferredNavigation.route);
        deferredNavigation = null;
      } else if (pending && !ui.requestId) {
        unseenRequests.delete(pending.id);
        ui.editor = pending.app;
        ui.app = pending.app;
        ui.requestId = pending.id;
        ui.result = null;
        setRoute("discover");
      }
    }
    if (ui.requestId) unseenRequests.delete(ui.requestId);
    showError("");
    updateNotices.snapshot(snap.offline);
  } catch (err) {
    updateNotices.disconnected();
    showError(err && err.message ? err.message : String(err));
  }
  withPreservedFocus(renderAll);
}

function startPolling() {
  if (polling) return;
  polling = true;
  window.setInterval(() => {
    if (document.hidden) return;
    const a = document.activeElement;
    const typing = a && (a.tagName === "INPUT" || a.tagName === "TEXTAREA") &&
      (a.id === "argQuery" || a.id === "argSeed" || a.id === "argFreq" || a.id === "argDur" || a.id === "searchInput");
    if (typing) return; // never clobber an in-progress edit
    refresh();
  }, 5000);
}

function setRoute(route) {
  if (!ROUTES[route]) return;
  ui.route = route;
  document.getElementById("routeTitle").textContent = ROUTES[route].title;
  document.getElementById("routeSub").textContent = ROUTES[route].sub;
  const btns = document.querySelectorAll(".nav-btn");
  btns.forEach((b) => {
    if (b.dataset.route === route) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  });
  Object.keys(ROUTES).forEach((r) => {
    document.getElementById("view-" + r).hidden = r !== route;
  });
  withPreservedFocus(renderAll);
}

function renderAll() {
  const pill = document.getElementById("offlinePill");
  pill.textContent = snap.offline ? "Offline" : "Online";
  pill.classList.toggle("off", !!snap.offline);
  const t = document.getElementById("offlineToggle");
  t.textContent = snap.offline ? "Go online" : "Work offline";
  t.setAttribute("aria-pressed", snap.offline ? "true" : "false");
  updateNotices.render();
  if (ui.route === "apps") renderApps();
  renderComposer();
  renderCatalog();
  renderConnections();
  serverDirectory.render();
  renderActivity();
  if (ui.route === "local" && shellAvailable()) localModel.refresh();
}

const appDescriptions = {chroma:"Photos and images",vektor:"Vector illustration",audacity:"Audio and music",ovp:"Video editing"};
let previousApps, checkingApps = false;
async function renderApps() {
  if (checkingApps || !shellAvailable()) return;
  checkingApps = true;
  const note = document.getElementById("appsNote");
  try {
    const {apps,testing} = await invoke("apps.status");
    const snapshot = JSON.stringify([apps,testing]);
    if (snapshot === previousApps) return;
    const description = testing ? "Test build. Hub connections and settings are separate." : "";
    note.textContent = description;
    const cards = APPS.map(id => {
      const build = apps.find(x => x.id === id);
      const box = el("article","app-card"), text = el("div"), icon = el("img"), foot = el("footer");
      icon.src = "icons/" + id + ".png";
      icon.alt = "";
      text.append(el("h2",null,APPLABEL[id]), el("p","muted",appDescriptions[id]));
      if (build && build.present) {
        const open = el("button","btn primary","Open");
        open.setAttribute("aria-label","Open " + APPLABEL[id]);
        open.addEventListener("click",async () => {
          open.disabled = true;
          note.textContent = "Opening " + APPLABEL[id] + "…";
          try {
            await invoke("apps.launch",{editor:id});
            note.textContent = description;
            announce("Launched " + APPLABEL[id]);
          } catch {
            note.textContent = APPLABEL[id]+" could not be verified or opened. Run its suite installer again.";
          } finally { open.disabled = false; }
        });
        foot.append(el("small",null,"Version " + build.version.replace(/\+build\.(\d+)$/, " (build $1)")),open);
      } else {
        foot.append(el("small",null,build ? "Missing files. Run the installer again." : "Install the suite edition to open here."));
      }
      box.append(icon,text,foot);
      return box;
    });
    document.getElementById("appList").replaceChildren(...cards);
    previousApps = snapshot;
  } catch {
    previousApps = null;
    document.getElementById("appList").replaceChildren();
    note.textContent = "Couldn’t read the installed apps. Run the suite installer to repair Neural Hub.";
  } finally { checkingApps = false; }
}

function editorRequests() {
  return snap.requests.filter((r) => r.app === ui.editor && r.state === "open");
}

function renderComposer() {
  const reqSel = document.getElementById("requestSel");
  const prev = ui.requestId;
  while (reqSel.firstChild) reqSel.removeChild(reqSel.firstChild);
  const none = document.createElement("option");
  none.value = "";
  none.textContent = "Preview here";
  reqSel.appendChild(none);
  editorRequests().forEach((r) => {
    const o = document.createElement("option");
    o.value = r.id;
    o.textContent = (r.planId ? "Plan " + r.planId.slice(0,6) + " · " : "") +
      (r.toolName || "Send to " + APPLABEL[r.app]) + " · " + r.id.slice(0,6);
    reqSel.appendChild(o);
  });
  ui.requestId = editorRequests().some((r) => r.id === prev) ? prev : "";
  reqSel.value = ui.requestId;

  document.getElementById("editorSel").value = ui.editor;
  const request = editorRequests().find(r=>r.id===ui.requestId);
  const selector = document.getElementById("opSel");
  for(const option of selector.options) {
    const op = option.value;
    option.disabled = Boolean(request && (request.agent || !request.kinds.includes(KINDS[op]) || !snap.connections.some(c => c.operation === op && c.apps.includes(request.app)))) || (REMOTE.has(op) && (snap.offline || snap.googleDisabled));
    option.hidden = Boolean(request && !request.kinds.includes(KINDS[op]));
  }
  if (!Array.from(selector.options).some(o=>o.value===ui.operation&&!o.disabled)) {
    ui.operation = Array.from(selector.options).find(o=>!o.disabled)?.value || "";
  }
  selector.value = ui.operation;
  selector.hidden = Boolean(request?.agent);
  document.getElementById("runBtn").hidden = Boolean(request?.agent);
  document.getElementById("runBtn").textContent = request ? "Create for " + APPLABEL[ui.editor] : "Preview";
  document.querySelector('label[for="argQuery"]').textContent = ui.operation==="font.find.v1"?"Language (for example en_Latn)":"Search";

  const fields = OP_FIELDS[ui.operation] || [];
  document.getElementById("argQueryWrap").style.display = fields.includes("query") ? "" : "none";
  document.getElementById("argSeedWrap").style.display = fields.includes("seed") ? "" : "none";
  document.getElementById("argFreqWrap").style.display = fields.includes("frequency") ? "" : "none";
  document.getElementById("argDurWrap").style.display = fields.includes("duration") ? "" : "none";

  const mode = document.getElementById("modeText");
  mode.textContent = ui.requestId
    ? APPLABEL[ui.editor] + " will receive the result for review."
    : "Preview in Neural Hub only.";

  const chips = document.getElementById("queryChips");
  while (chips.firstChild) chips.removeChild(chips.firstChild);
  if (ui.operation === "icon.search.v1") {
    SAMPLE_QUERIES.forEach((q) => {
      const b = el("button", "chip", q);
      b.type = "button";
      b.addEventListener("click", () => {
        ui.args.query = q;
        document.getElementById("argQuery").value = q;
      });
      chips.appendChild(b);
    });
  }
  renderResult();
  renderRemote();
}

function activeOpenRequest() {
  return snap.requests.find((r) => r.id === ui.requestId && r.app === ui.editor && r.state === "open");
}

function estimateLabel(quote) {
  if (quote?.state !== "quoted" || quote.priceKind !== "estimate" || !quote.approvalId) return "";
  if (typeof quote.estimateText === "string" && quote.estimateText.length) return quote.estimateText;
  return Number.isSafeInteger(quote.credits) && quote.credits >= 0 ? quote.credits + " credits" : "";
}

function renderRemote() {
  const panel = document.getElementById("remotePanel");
  const note = document.getElementById("remoteNote");
  const list = document.getElementById("remoteList");
  if (!panel || !note || !list) return;
  const req = activeOpenRequest();
  if (!req) {
    list.replaceChildren();
    remote.reqId = ""; remote.key = ""; remote.actions = []; remote.inputs = {}; remote.error = ""; remote.loading = false; remote.seq++;
    panel.hidden = true;
    return;
  }
  panel.hidden = false;
  const group = req.planId ? editorRequests().filter(r => r.planId === req.planId).reverse() : [];
  const key = JSON.stringify([req.id, snap.offline, group.map(r => r.id),
    snap.servers.map(s=>[s.id,s.verified,s.expired,s.error,s.editorTools]),
    snap.connections.filter(c=>c.operation?.startsWith("mcp.")).map(c=>[c.id,c.epoch])]);
  if (key !== remote.key) {
    list.replaceChildren();
    remote.key = key;
    remote.rendered = false;
    remote.reqId = req.id; remote.actions = []; remote.error = ""; remote.inputs = {};
    remote.loading = true;
    note.textContent = "Checking connected servers for tools matching this request…";
    const seq = ++remote.seq;
    invoke("servers.actions", { id: req.id }).then((out) => {
      if (seq !== remote.seq || remote.reqId !== req.id) return;
      remote.loading = false;
      remote.actions = (out && Array.isArray(out.actions)) ? out.actions : [];
      withPreservedFocus(renderRemote);
    }).catch((err) => {
      if (seq !== remote.seq || remote.reqId !== req.id) return;
      remote.loading = false;
      remote.error = err && err.message ? err.message : String(err);
      withPreservedFocus(renderRemote);
    });
    return;
  }
  if (remote.loading) { note.textContent = "Checking connected servers…"; return; }
  if (remote.error) { note.textContent = "Couldn't list server tools: " + remote.error; return; }
  if (!remote.actions.length) {
    note.textContent = "No connected server tools match this request. Add a server in Connections.";
    return;
  }
  note.textContent = remote.actions.length + " matched tool" + (remote.actions.length === 1 ? "" : "s") +
    " for " + APPLABEL[req.app] + ". Each run is one-shot with your confirmation.";
  if (remote.rendered) return;
  remote.rendered = true;
  if (group.length) renderPlan(list, group);
  remote.actions.forEach((a, i) => {
    const host = (snap.servers || []).find((s) => s.id === a.account);
    const label = host && host.label ? host.label : String(a.account);
    const card = el("details", "row-card");
    card.appendChild(el("summary", null, label + " · " + String(a.name) + " · " + KINDDESC[a.kind]));
    card.appendChild(el("p", "microcopy", "Account: " + label + " · Type: " + String(a.kind) +
      (KINDDESC[a.kind] ? " (" + KINDDESC[a.kind] + ")" : "")));
    card.appendChild(el("p", "microcopy", (a.step || "generate") + " · " + (a.verified ? "Verified in this editor" : "Experimental")));
    if ((!a.step || a.step === "generate") && !a.declared) card.appendChild(el("p","microcopy","Format inferred from the name. A job number or unsupported file may require retrieval from the provider."));
    if (a.kind === "svg.v1") card.appendChild(el("p","microcopy","Simple shapes and paths up to 32 KB and 33 elements. Use a viewBox and six-digit hex colors. No IDs, comments, version attributes, styles, links or transforms."));
    const values = remote.inputs[i] || (remote.inputs[i] = Object.create(null));
    if (a.agentEntries) {
      Object.assign(values, a.agentEntries);
      card.open = true;
      card.appendChild(el("p","microcopy","An editor agent prepared these values. Check them before running once."));
    }
    if (a.structured) {
      const input = el("textarea");
      input.setAttribute("aria-label","Tool inputs as JSON");
      input.rows = 8;
      input.spellcheck = false;
      input.readOnly = !!a.agentEntries;
      input.value = a.proposalText ?? values.json ?? "{}";
      input.addEventListener("input", () => { values.json = input.value; });
      const schema = el("details");
      schema.append(el("summary",null,"Input schema"),el("pre",null,a.schemaText));
      card.append(input, schema);
    }
    (a.fields || []).forEach((f) => {
      const wrap = el("div", "field");
      const lab = el("label", null, String(f.name) + (f.required ? " (required)" : " (optional)"));
      let input;
      if (Array.isArray(f.choices) && f.choices.length) {
        input = document.createElement("select");
        input.append(new Option("Choose…", ""));
        f.choices.forEach((c) => input.append(new Option(String(c), String(c))));
        input.value = values[f.name] !== undefined ? String(values[f.name]) : "";
        values[f.name] = input.value;
        input.addEventListener("change", () => { values[f.name] = input.value; });
      } else if (f.type === "boolean") {
        input = document.createElement("select");
        input.append(new Option("Choose…", ""));
        input.append(new Option("true", "true"), new Option("false", "false"));
        input.value = values[f.name] !== undefined ? String(values[f.name]) : "";
        values[f.name] = input.value;
        input.addEventListener("change", () => { values[f.name] = input.value; });
      } else {
        input = document.createElement("input");
        input.type = (f.type === "integer" || f.type === "number") ? "number" : "text";
        input.autocomplete = "off";
        input.spellcheck = false;
        if (values[f.name] !== undefined) input.value = values[f.name];
        input.addEventListener("input", () => { values[f.name] = input.value; });
      }
      if (a.agentEntries) {
        input.disabled = true;
        if (values[f.name] !== undefined) input.value = String(values[f.name]);
      }
      input.setAttribute("aria-label", String(f.name));
      lab.appendChild(input);
      wrap.appendChild(lab);
      card.appendChild(wrap);
    });
    const amount = a.estimateOnly && a.agentEntries && estimateLabel(a.reviewEstimate);
    if (amount) {
      card.appendChild(el("strong", null, "Estimated cost · " + amount));
      card.appendChild(el("p", null, "Hub rechecks the estimate and stops if it changes. The provider sets the final charge, even if the download fails."));
    }
    const run = el("button", "btn primary", amount ? "Generate once" : a.estimateOnly ? "Review price…" : a.videoQuote ? (a.agentEntries ? "Review price…" : "Create canvas and get quote…") : "Run once…");
    run.type = "button";
    run.addEventListener("click", () => runRemote(a, i, run));
    card.appendChild(run);
    list.appendChild(card);
  });
}

function buildRemoteArgs(action, values) {
  if (action.structured) {
    const obj = JSON.parse(action.proposalText ?? values.json ?? "{}");
    if (!obj || Array.isArray(obj) || typeof obj !== "object") throw Error("Enter a JSON object.");
    return obj;
  }
  const args = Object.create(null);
  for (const f of action.fields || []) {
    const v = values[f.name];
    if (v === undefined || v === null || v === "") {
      if (f.required) throw new Error("Enter a value for " + f.name + ".");
      continue;
    }
    if (f.type === "boolean") args[f.name] = (v === true || v === "true");
    else if (f.type === "integer") {
      const n = Number(v);
      if (!Number.isSafeInteger(n)) throw new Error(f.name + " must be a whole number.");
      args[f.name] = n;
    } else if (f.type === "number") {
      const n = Number(v);
      if (!Number.isFinite(n)) throw new Error(f.name + " must be a number.");
      args[f.name] = n;
    } else args[f.name] = String(v);
  }
  if (!Object.keys(args).length) throw Error("Enter at least one value.");
  return args;
}

function confirmRemote(dialog) {
  return new Promise((resolve) => {
    const form = dialog.querySelector("form");
    const finish = (event) => {
      event.preventDefault();
      form.onsubmit = dialog.oncancel = null;
      dialog.close();
      resolve(event.type === "submit" ? event.submitter?.value : "cancel");
    };
    form.onsubmit = dialog.oncancel = finish;
    dialog.showModal();
  });
}

function renderPlan(list, group) {
  const card = el("div","row-card");
  card.append(el("strong",null,"Plan · " + group.length + " awaiting review"));
  group.forEach(row => {
    const pick = el("button","btn secondary",row.toolName + " · " + row.id.slice(0,6));
    pick.onclick = () => { ui.requestId = row.id; renderComposer(); };
    card.append(pick);
  });
  if (group.length > 1) {
    const review = el("button","btn primary","Review plan…");
    review.onclick = async () => {
      review.disabled = true;
      try { await reviewPlan(group); }
      catch (err) { showError(err.message || String(err)); }
      finally { review.disabled = false; }
    };
    card.append(review);
  }
  const cancel = el("button","btn secondary","Dismiss remaining requests");
  cancel.onclick = async () => {
    cancel.disabled = true;
    try { for (const r of group) await invoke("composer.dismiss",{id:r.id}); }
    catch (err) { showError(err.message || String(err)); }
    finally { await refresh(); cancel.disabled = false; }
  };
  card.append(cancel,el("small","muted","Dismissing requests leaves submitted jobs alone."));
  list.append(card);
}

async function reviewPlan(group) {
  const dialog = document.getElementById("serverConsent");
  const title = document.getElementById("serverConsentTitle");
  const text = document.getElementById("serverConsentText");
  const button = dialog.querySelector('button[value="once"]');
  const current = () => !snap.offline && activeOpenRequest()?.planId === group[0].planId &&
    group.every(row => editorRequests().some(r => r.id === row.id && r.planId === row.planId));
  const shots = [];
  for (const row of group) {
    const {actions} = await invoke("servers.actions",{id:row.id});
    const a = actions[0];
    if (actions.length !== 1 || !a.agentEntries) throw Error("A tool or permission changed. Refresh the plan in the editor.");
    const label = snap.servers.find(s => s.id === a.account)?.label;
    if (!label) throw Error("The account is no longer connected.");
    const args = buildRemoteArgs(a,a.agentEntries);
    shots.push({action:a, details:label + " · " + a.name + " · " + JSON.stringify(args),
      body:{id:row.id, token:a.token, account:a.account, args}});
  }
  if (dialog.open || !current()) return;
  const supported = shots.every(s => s.action.videoQuote && !s.action.program && s.body.account === shots[0].body.account);
  if (!supported) {
    title.textContent = "Review " + group.length + " requests for " + APPLABEL[group[0].app];
    text.textContent = shots.map(s=>s.details).join("\n\n") +
      "\n\nReview each item individually. Combined prices require Dreamina videos on one account.";
    button.textContent = "Close";
    await confirmRemote(dialog);
    return;
  }
  let total = 0;
  for (const shot of shots) {
    let quote;
    do {
      if (!current()) return;
      quote = await invoke("servers.quote",{...shot.body,consent:"quote"});
      if (quote.state === "pricing") await new Promise(resolve => setTimeout(resolve,1000));
    } while (quote.state === "pricing");
    if (quote.error === "OUTCOME_UNKNOWN") throw Error("Check Dreamina history before trying again. A render may already exist.");
    if (quote.state !== "quoted" || quote.priceKind !== "estimate" || !quote.approvalId || !Number.isSafeInteger(quote.credits) ||
        quote.credits < 0 || !Number.isSafeInteger(total + quote.credits)) {
      throw Error("Unable to price the plan. No render was submitted.");
    }
    shot.quote = quote;
    total += quote.credits;
  }
  if (dialog.open || !current()) return;
  title.textContent = "Render " + shots.length + " videos for " + APPLABEL[group[0].app] + "?";
  text.textContent = shots.map(s => s.details + " · " + s.quote.credits + " credits").join("\n\n") +
    "\n\nEstimated total · " + total + " Dreamina credits. Hub rechecks each estimate and skips that video if it changes. Dreamina sets the final charge, even if a download fails. Cancelling leaves the canvases in Dreamina.";
  button.textContent = "Render " + shots.length + " videos";
  if (await confirmRemote(dialog) !== "once" || !current()) return;
  if (!shots.every(s => s.quote.expires > Date.now())) throw Error("A quote expired. Review the plan again.");
  let count = 0;
  try {
    for (const s of shots) {
      const out = await invoke("servers.create",{...s.body,approvalId:s.quote.approvalId,priceKind:"estimate",consent:"once"});
      if (!out?.jobId) throw Error("Missing receipt.");
      count++;
    }
    announce("Queued " + count + " videos. Follow progress in Activity.");
  } catch (err) {
    throw Error("Hub confirmed " + count + " jobs. Check Activity and Dreamina before retrying. " + (err.message || err));
  } finally { await refresh(); }
}

async function runRemote(action, idx, btn) {
  showError("");
  let args;
  try {
    args = buildRemoteArgs(action, remote.inputs[idx] || {});
  } catch (err) {
    showError(err && err.message ? err.message : String(err));
    return;
  }
  const req = activeOpenRequest();
  if (!req) return;
  const host = (snap.servers || []).find((s) => s.id === action.account);
  const label = host && host.label ? host.label : String(action.account);
  const dialog = document.getElementById("serverConsent");
  const local = action.program ? "Launch this program with your user permissions? Only approve programs you trust.\n" +
    [action.program.path, ...action.program.args].join(" ") + "\nSHA-256 " + action.program.digest + "\n" : "";
  document.getElementById("serverConsentText").textContent = local + "Run " + String(action.name) +
    " (" + String(action.kind) + ") on " + label + " (" + (host?.host || "local") + ") with " + JSON.stringify(args) +
    " for " + APPLABEL[req.app] + "? " + (action.declared || action.step !== "generate" ? "" : "Format inferred from the tool name. ") +
    "A charge may apply even if Hub cannot import a result.";
  if (dialog.open) return;
  // Bind consent to this submitter. A queued close from a previous request
  // must never authorize a second one when the dialog is opened again.
  const confirm = () => confirmRemote(dialog);
  const title = document.getElementById("serverConsentTitle");
  const text = document.getElementById("serverConsentText");
  const button = dialog.querySelector('button[value="once"]');
  const same = () => activeOpenRequest()?.id === req.id && remote.actions[idx]?.token === action.token;
  const details = text.textContent;
  const priced = action.videoQuote || action.estimateOnly;
  if (!priced) {
    title.textContent = "Run once on a connected server?";
    button.textContent = "Run once";
    if (action.approvalReason === "unverifiedEndpoint") {
      text.textContent = "Automatic lookups are off for this server. " + details;
    } else if (action.approvalReason === "unverifiedCostOrEffects") {
      text.textContent = "Hub couldn’t verify that this step is free and leaves existing work unchanged. " + details;
    }
    if (await confirm() !== "once" || !same()) return;
  }
  btn.disabled = true;
  try {
    let approvalId;
    if (action.estimateOnly && action.agentEntries && estimateLabel(action.reviewEstimate)) {
      if (!same() || btn.textContent !== "Generate once") return;
      approvalId = action.reviewEstimate.approvalId;
    } else if (priced) {
      let quote;
      btn.textContent = "Getting price…";
      do {
        if (!same()) return;
        quote = await invoke("servers.quote", { id: req.id, account: action.account, token: action.token, args, consent: "quote" });
        if (quote.state === "pricing") await new Promise(resolve => setTimeout(resolve, 1000));
      } while (quote.state === "pricing");
      if (quote.error === "OUTCOME_UNKNOWN") throw Error("Check provider history before trying again. A render may already exist.");
      if (!estimateLabel(quote)) {
        throw Error("Couldn't verify the price (" + (quote.error || "unknown") + "). No render was submitted.");
      }
      if (dialog.open || !same()) return;
      title.textContent = action.videoQuote ? "Render one Dreamina video?" : "Generate one result?";
      const provider = action.videoQuote ? "Dreamina" : label;
      const price = action.videoQuote ? "Estimated cost for one video · " + quote.credits + " Dreamina credits" : "Estimated cost · " + estimateLabel(quote);
      text.textContent = details + "\n\n" + price + ". Hub rechecks the estimate before submitting and stops if it changes. " + provider + " sets the final charge." +
        (action.videoQuote ? " Cancelling leaves the new canvas in Dreamina." : "");
      button.textContent = action.videoQuote ? "Render once" : "Generate once";
      if (await confirm() !== "once" || !same()) return;
      approvalId = quote.approvalId;
    }
    const out = await invoke("servers.create", {
      id: req.id, account: action.account, token: action.token, args, consent: "once", programDigest: action.program?.digest || "",
      ...(approvalId ? {approvalId,priceKind:"estimate"} : {})
    });
    if (!out?.jobId) throw Error("No job receipt. Check Activity before retrying.");
    if (ui.requestId === req.id) ui.requestId = "";
    await refresh();
    ui.result = { kind: "delivery", message: "Follow progress in Activity. " +
      (action.step && action.step !== "generate" ? "The editor agent can check the result." : "Review the first compatible result in " + APPLABEL[req.app] + ".") };
    announce(ui.result.message);
  } catch (err) {
    ui.result = null;
    showError(err && err.message ? err.message : String(err));
  } finally {
    btn.disabled = false;
    if (priced && !action.reviewEstimate) btn.textContent = action.estimateOnly || action.agentEntries ? "Review price…" : "Create canvas and get quote…";
  }
  renderResult();
}

function buildArgs() {
  const fields = OP_FIELDS[ui.operation] || [];
  const args = {};
  if (fields.includes("query")) args.query = String(ui.args.query || "").trim();
  if (fields.includes("seed")) args.seed = String(ui.args.seed || "").trim();
  if (fields.includes("frequency")) args.frequency = Number(ui.args.frequency);
  if (fields.includes("duration")) args.duration = Number(ui.args.duration);
  return args;
}

async function runPreview() {
  showError("");
  const args = buildArgs();
  const operation = ui.operation, id = ui.requestId, editor = ui.editor;
  if (!operation) return showError("No compatible operation is available.");
  let consent;
  if (REMOTE.has(operation) && !(id && snap.connections.some(c => c.operation === operation && c.remembered?.includes(editor)))) {
    const dialog = document.getElementById("disclosure");
    const target = id ? APPLABEL[editor] : "Neural Hub";
    document.getElementById("outbound").textContent = target + " requests " +
      (operation==="font.find.v1" ? "web font names for language " : operation==="icon.find.v1" ? "symbol names matching " : "a color scheme for ") + (args.seed || args.query);
    document.getElementById("always").hidden = !id;
    dialog.returnValue="cancel";
    dialog.showModal();
    consent=await new Promise(resolve=>dialog.addEventListener("close",()=>resolve(dialog.returnValue),{once:true}));
    if(!["once","always"].includes(consent))return;
  }
  if (args.query !== undefined && !args.query) {
    showError("Enter a query before running a preview.");
    return;
  }
  if (args.seed !== undefined && !/^#[0-9a-fA-F]{6}$/.test(args.seed)) {
    showError("Seed must be a hex color like #16697A.");
    return;
  }
  const btn = document.getElementById("runBtn");
  btn.disabled = true;
  try {
    let out;
    if (id) {
      await invoke("composer.submit", { id, operation, args, consent });
      ui.requestId = "";
      await refresh();
      out = {kind:"delivery",message:"Follow progress in Activity. Review the result in " + APPLABEL[editor] + "."};
    } else {
      out = await invoke("preview.run", { operation, args, consent });
      if (out.jobId) {
        const jobId = out.jobId;
        for(let i=0; i<120; i++) {
          const job=await invoke("jobs.get",{jobId});
          if(job.state==="ready"){out=job.output;break}
          if(!["queued","dispatching"].includes(job.state))throw Error("The lookup stopped. Check Activity.");
          await new Promise(resolve=>setTimeout(resolve,500));
        }
        if(out.jobId)throw Error("Lookup still pending. Check Activity.");
      }
    }
    ui.result = out || {};
    announce("Preview result received.");
  } catch (err) {
    ui.result = null;
    showError(err && err.message ? err.message : String(err));
  } finally {
    btn.disabled = false;
  }
  renderResult();
}

function renderResult() {
  const box = document.getElementById("resultBox");
  while (box.firstChild) box.removeChild(box.firstChild);
  if (!ui.result) { box.hidden = true; return; }
  box.hidden = false;
  box.appendChild(el("h3", null, ui.result.kind==="delivery"?"Request sent":"Preview"));
  if (ui.result.roles && typeof ui.result.roles === "object") {
    const dl = el("dl");
    Object.keys(ui.result.roles).forEach((k) => {
      dl.appendChild(el("dt", null, k));
      const value = el("dd", null, String(ui.result.roles[k]));
      const swatch = el("span","swatch");
      swatch.style.backgroundColor = ui.result.roles[k];
      value.prepend(swatch); dl.appendChild(value);
    });
    box.appendChild(dl);
  }
  if (Array.isArray(ui.result.matches)) {
    const list = el("ul");
    ui.result.matches.forEach((m) => list.appendChild(el("li", null, String(m))));
    box.appendChild(el("p", "muted", "Matches:"));
    box.appendChild(list);
  }
  if (ui.result.message) box.appendChild(el("p", null, String(ui.result.message)));
  if (!ui.result.roles && !ui.result.matches && !ui.result.message) {
    box.appendChild(el("p", "muted", "No displayable payload returned."));
  }
}

function filteredCatalog() {
  const q = ui.search.trim().toLowerCase();
  return snap.catalog.filter((c) => {
    if (ui.category !== "all" && c.category !== ui.category) return false;
    if (ui.app !== "all" && !(c.apps || []).includes(ui.app)) return false;
    if (ui.status !== "all" && c.status !== ui.status) return false;
    if (!q) return true;
    const hay = [c.name, c.description, c.id, (c.operations || []).join(" ")].join(" ").toLowerCase();
    return hay.includes(q);
  });
}

function renderCatalog() {
  const catSel = document.getElementById("catSel");
  const cats = Array.from(new Set(snap.catalog.map((c) => c.category).filter(Boolean))).sort();
  const keep = ui.category;
  while (catSel.firstChild) catSel.removeChild(catSel.firstChild);
  const all = document.createElement("option");
  all.value = "all";
  all.textContent = "All";
  catSel.appendChild(all);
  cats.forEach((c) => {
    const o = document.createElement("option");
    o.value = c;
    o.textContent = c;
    catSel.appendChild(o);
  });
  ui.category = cats.includes(keep) ? keep : "all";
  catSel.value = ui.category;
  document.getElementById("appSel").value = ui.app;
  document.getElementById("statusSel").value = ui.status;

  const list = filteredCatalog();
  document.getElementById("catalogCount").textContent =
    list.length + " of " + snap.catalog.length + " capabilities shown.";
  const wrap = document.getElementById("cards");
  while (wrap.firstChild) wrap.removeChild(wrap.firstChild);
  if (!list.length) {
    wrap.appendChild(el("p", "muted", "No capabilities match these filters."));
    return;
  }
  list.forEach((c) => {
    const card = el("article", "card");
    card.appendChild(el("h3", null, c.name || c.id));
    const matched = snap.servers.filter(s => s.provider === c.id);
    const status = c.status === "available" ? "Available" : matched.length ? "Account added" : "Connect in Connections";
    card.appendChild(el("span", "badge", status));
    if (ui.app === "all" || c.status === "available") {
      if (c.description) card.appendChild(el("p",null,c.description));
      card.appendChild(el("p","muted",(c.apps || []).map(id=>APPLABEL[id]).join(" · ")));
    }
    for (const account of matched) {
      const n = account.editorTools?.[ui.app] || 0;
      const info = account.expired ? "Sign in again" : account.error ? "Check failed" :
        ui.app === "all" || c.id === "google.design" ? account.count + " server tools" :
        n ? n + " compatible " + (n === 1 ? "tool" : "tools") : "No supported creation tools";
      card.appendChild(el("p","muted",account.label + " · " + info));
    }
    if (c.offline) card.appendChild(el("p", "muted", "Works offline."));
    if (c.id === "google.design" && snap.googleDisabled) card.appendChild(el("p","muted","Reconnect Google Design in Connections to use these tools."));
    else if (!c.offline && snap.offline && c.status==="available") card.appendChild(el("p","muted","Choose Go online in Settings to use this service."));
    if (Array.isArray(c.operations) && c.operations.length) {
      const ul = el("ul", "ops");
      for (const op of c.operations) {
        const choice=Array.from(document.getElementById("opSel").options).find(o=>o.value===op);
        if (!choice || choice.hidden) continue;
        const use=el("button","chip",choice.textContent);
        use.disabled=choice.disabled;
        use.onclick=()=>{ui.operation=op;ui.result=null;renderComposer();document.getElementById("opSel").focus()};
        ul.appendChild(use);
      }
      card.appendChild(ul);
    }
    wrap.appendChild(card);
  });
}

function renderConnections() {
  const wrap = document.getElementById("connList");
  while (wrap.firstChild) wrap.removeChild(wrap.firstChild);
  if (!snap.connections.length) {
    wrap.appendChild(el("p", "muted", "No connections yet."));
    return;
  }
  snap.connections.forEach((conn) => {
    const card = el("div", "row-card");
    card.appendChild(el("strong", null, (conn.name || conn.id) + " · " + (conn.state || "unknown")));
    if (snap.googleDisabled && REMOTE.has(conn.operation)) {
      card.replaceChildren(el("strong",null,conn.name + " · Disconnected"),
        el("p","microcopy","Choose Add MCP server and select Google Design to reconnect this service."));
      wrap.appendChild(card);
      return;
    }
    const grants = el("div", "grants");
    (conn.eligible || APPS).forEach((app) => {
      const label = el("label", "grant");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.checked = (conn.apps || []).includes(app);
      box.setAttribute("aria-label", "Grant " + app + " on " + conn.id);
      box.addEventListener("change", async () => {
        box.disabled = true;
        try {
          await invoke("grants.set", {
            connectionId: conn.id, app, enabled: box.checked, expectedEpoch: conn.epoch
          });
          announce("Grant updated for " + app + ".");
          await refresh();
        } catch (err) {
          box.checked = !box.checked;
          showError(err && err.message ? err.message : String(err));
        } finally {
          box.disabled = false;
        }
      });
      label.appendChild(box);
      label.appendChild(document.createTextNode(APPLABEL[app]));
      grants.appendChild(label);
    });
    card.appendChild(grants);
    wrap.appendChild(card);
  });
}

function renderActivity() {
  const wrap = document.getElementById("jobList");
  while (wrap.firstChild) wrap.removeChild(wrap.firstChild);
  if (!snap.jobs.length) {
    wrap.appendChild(el("p", "muted", "No jobs."));
    return;
  }
  snap.jobs.forEach((j) => {
    const card = el("div", "row-card");
    const rejection = j.error === "DREAMINA_SUBMISSION_REJECTED" ?
      "Dreamina rejected the video submission" + (Number.isInteger(j.providerCode) ? " (code " + j.providerCode + ")" : "") +
      "." + (j.parameter === "clientRequestId" ? " Hub manages the request ID." : j.parameter ? " Field “" + j.parameter + "”." : "") +
      " Check Dreamina history before retrying." :
      j.error === "QUOTE_CHANGED" ? "The estimate changed. Hub stopped the request. Review a new estimate before generating." :
      ["QUOTE_MISMATCH","UNVERIFIED_QUOTE"].includes(j.error) ? "Hub couldn’t verify the estimate for these settings. Check the provider’s history before trying again." : "";
    card.appendChild(el("strong", null, APPLABEL[j.app] + " · " + (j.error === "RESULT_UNAVAILABLE" ? "No supported file received. Check provider history before trying again." : j.state==="outcome_unknown"?"Outcome unknown. Check provider history.":rejection || j.error || j.delivery || j.state)));
    card.appendChild(el("span", "muted", (j.planId ? "Plan " + j.planId.slice(0,6) + " · " : "") +
      (j.toolName || j.operation || "—") + (j.step ? " · " + j.step : "") + " · revision " + (j.revision === undefined ? "—" : j.revision)));
    const btn = el("button", "btn secondary", "Cancel job");
    btn.type = "button";
    if (j.additionalResults) card.appendChild(el("p","microcopy","First compatible result returned. Check the provider for any others."));
    btn.disabled = !["queued","dispatching","running","pending"].includes(j.state);
    btn.addEventListener("click", async () => {
      btn.disabled = true;
      try {
        await invoke("jobs.cancel", { jobId: j.jobId });
        announce("Cancel requested for " + j.jobId + ".");
        await refresh();
      } catch (err) {
        showError(err && err.message ? err.message : String(err));
        btn.disabled = false;
      }
    });
    if (j.state === "ready" && !["offered","delivered"].includes(j.delivery) && ["chroma","audacity"].includes(j.app)
        && ["image.swatch.v1","audio.tone.v1"].includes(j.operation)) {
      const share = el("button","btn secondary","Send to OVP Studio");
      share.addEventListener("click", async () => {
        share.disabled = true;
        try {
          await invoke("handoffs.create",{jobId:j.jobId,recipient:"ovp"});
          announce("Choose Import from Neural Hub in OVP Studio within ten minutes.");
          await refresh();
        } catch(e) {showError(String(e)); share.disabled=false;}
      });
      card.appendChild(share);
    } else if (!btn.disabled) card.appendChild(btn);
    wrap.appendChild(card);
  });
}

function renderSettingsOut() {
  const box = document.getElementById("settingsOut");
  while (box.firstChild) box.removeChild(box.firstChild);
  if (!ui.settingsOut) { box.hidden = true; return; }
  box.hidden = false;
  box.appendChild(el("p", null, ui.settingsOut));
}

function bind() {
  document.getElementById("manageTools").onclick = () => setRoute("connections");
  document.getElementById("manageHelp").onclick = () => setRoute("local");
  document.querySelectorAll(".nav-btn").forEach((b) => {
    b.addEventListener("click", () => setRoute(b.dataset.route));
  });
  document.getElementById("refreshBtn").addEventListener("click", refresh);
  document.getElementById("searchInput").addEventListener("input", (e) => {
    ui.search = e.target.value;
    renderCatalog();
  });
  document.getElementById("catSel").addEventListener("change", (e) => {
    ui.category = e.target.value;
    renderCatalog();
  });
  document.getElementById("appSel").addEventListener("change", (e) => {
    ui.app = e.target.value;
    renderCatalog();
  });
  document.getElementById("statusSel").addEventListener("change", (e) => {
    ui.status = e.target.value;
    renderCatalog();
  });
  document.getElementById("editorSel").addEventListener("change", (e) => {
    ui.editor = e.target.value;
    ui.requestId = "";
    renderComposer();
  });
  document.getElementById("requestSel").addEventListener("change", (e) => {
    ui.requestId = e.target.value;
    renderComposer();
  });
  document.getElementById("opSel").addEventListener("change", (e) => {
    ui.operation = e.target.value;
    ui.result = null;
    renderComposer();
  });
  document.getElementById("argQuery").addEventListener("input", (e) => { ui.args.query = e.target.value; });
  document.getElementById("argSeed").addEventListener("input", (e) => { ui.args.seed = e.target.value; });
  document.getElementById("argFreq").addEventListener("input", (e) => { ui.args.frequency = e.target.value; });
  document.getElementById("argDur").addEventListener("input", (e) => { ui.args.duration = e.target.value; });
  document.getElementById("runBtn").addEventListener("click", runPreview);
  document.getElementById("offlineToggle").addEventListener("click", async () => {
    try {
      await invoke("settings.set", { offline: !snap.offline });
      await refresh();
    } catch (err) {
      showError(err && err.message ? err.message : String(err));
    }
  });
  document.getElementById("diagBtn").addEventListener("click", async () => {
    try {
      const out = await invoke("diagnostics.export", {});
      ui.settingsOut = (out && out.message) ? out.message : "Diagnostics exported.";
    } catch (err) {
      ui.settingsOut = err && err.message ? err.message : String(err);
    }
    renderSettingsOut();
  });
  document.getElementById("pruneBtn").addEventListener("click", async () => {
    try {
      const out = await invoke("storage.prune", {});
      ui.settingsOut = (out && out.message) ? out.message : "Storage pruned.";
      await refresh();
    } catch (err) {
      ui.settingsOut = err && err.message ? err.message : String(err);
    }
    renderSettingsOut();
  });
}

document.addEventListener("DOMContentLoaded", () => {
  bind();
  serverDirectory.bind();
  updateNotices.bind();
  // A second launch should route immediately, even when this window is
  // already focused. The regular polling loop remains a fallback.
  window.__TAURI__?.event?.listen("hub-wake", refresh).catch(() => {});
  document.getElementById("modelDialog").addEventListener("close", () => refresh());
  refresh();
  startPolling();
});
