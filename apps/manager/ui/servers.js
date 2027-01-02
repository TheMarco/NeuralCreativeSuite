"use strict";

// Only the authenticated broker has a provider transport. Treat every returned
// name as plain text. Keep keys out of snapshots, error messages and storage.
const serverDirectory = (() => {
  const get = id => document.getElementById(id);
  const modal = get("serverDialog"), content = get("serverContent"), footer = get("serverActions");
  const labels = {
    none:"No sign-in", oauth:"Sign in with browser", key:"API key", token:"MCP token", stdio:"Local program"
  };
  const errors = {
    OFFLINE:"Hub is offline. Go online to check a server.",
    VAULT_LOCKED:"Unlock your system credential store and reopen Hub to save this sign-in.",
    AUTH_REQUIRED:"The server requires sign-in. Check the selected method and credentials.",
    INVALID_LABEL:"Choose a short name without special formatting.",
    INVALID_PARAMS:"Check the address, name and sign-in method.",
    OAUTH_METADATA:"This service did not provide compatible sign-in details.",
    SCOPE_REQUIRED:"The service refused access. Choose Reconnect to review permissions and check your workspace access.",
    OAUTH_SCOPE_MISMATCH:"The service returned different permissions than Hub requested. Hub didn’t save the connection. Try signing in again or choose another sign-in method.",
    CLIENT_ID_REQUIRED:"Hub couldn’t start browser sign-in with this service. Try again later or choose another available sign-in method.",
    SIGN_IN_DENIED:"Sign-in was canceled or the response couldn’t be verified. Try again.",
    SIGN_IN_TIMEOUT:"Sign-in expired. Try again to get a new sign-in request.",
    CALLBACK_UNAVAILABLE:"Hub couldn’t receive the sign-in reply. Check local network permissions.",
    BROWSER_UNAVAILABLE:"Couldn’t open the sign-in page. Check your default browser and try again.",
    LOCAL_APPROVAL:"Check and approve the local address or program first.",
    UNTRUSTED_PROGRAM:"Choose a standalone executable on this computer. Scripts, shortcuts and command interpreters are unsupported.",
    UNSAFE_ARGUMENT:"Use one simple argument per line. Leave out credentials, commands and paths to scripts.",
    PROGRAM_FAILED:"The program stopped or could not start. Check that it can run on its own with these arguments.",
    PROGRAM_CHANGED:"The program changed after inspection. Review the new file before running it.",
    UNSAFE_ADDRESS:"Use a public HTTPS address or a local loopback address. Leave out credentials, query strings and fragments.",
    NOT_MCP:"The service didn’t provide a compatible MCP tool list. Check the endpoint.",
    UNREACHABLE:"Couldn’t reach that server. Check the address and make sure the server is running.",
    PROVIDER_TIMEOUT:"The server took too long. Check the service and try again.",
    RATE_LIMITED:"The service is busy. Try again later.",
    CONNECTION_EXPIRED:"The session ended. Add the connection again.",
    CONNECTION_BUSY:"Another connection is still being checked. Wait a moment and retry.",
    QUOTA_EXCEEDED:"The connection or tool directory exceeds Hub’s limits.",
    HUB_UNAVAILABLE:"Hub lost its connection. Close this dialog, refresh and try again."
  };
  let screen, last, accounts = [], profiles = [];
  function modeLabel(profile,mode) {
    if (mode === "key" && profile?.id === "chroma.scenario") return "Key and secret";
    if (mode === "key" && profile?.id === "chroma.huggingface") return "Access token";
    return labels[mode];
  }
  const byId = id => profiles.find(p => p.id === id);
  const button = (name, click, style = "secondary") => {
    const b = el("button","btn " + style,name);
    b.type = "button";
    b.onclick = click;
    return b;
  };
  const field = (name, input) => {
    const label = el("label","field",name);
    label.append(input);
    return label;
  };
  function input(id, type = "text", placeholder = "") {
    const n = el("input");
    n.id = id;
    n.type = type;
    n.autocomplete = "off";
    n.spellcheck = false;
    n.placeholder = placeholder;
    return n;
  }
  function note(text) {
    return el("p","microcopy",text);
  }
  function issue(code) {
    const box = get("serverError");
    box.hidden = !code;
    box.textContent = code ? errors[String(code)] || "Hub couldn’t verify this server. Check the setup and try again." : "";
  }
  function clearSecret() {
    for (const n of content.querySelectorAll('input[type="password"]')) n.value = "";
  }
  function discard() {
    if (screen?.attempt) cancel(screen.attempt);
    clearTimeout(screen?.timer);
    screen = null;
    get("serverClose").disabled = false;
    clearSecret();
    content.replaceChildren();
    footer.replaceChildren();
    issue("");
  }
  function cancel(id) {
    // A completed or expired attempt is already gone.
    void invoke("servers.cancel",{attempt:id}).catch(() => {});
  }
  function close() {
    if (screen?.finishing) return;
    discard();
    modal.close();
  }
  function page(title) {
    discard();
    screen = {};
    get("serverTitle").textContent = title;
    if (!modal.open) modal.showModal();
    get("serverTitle").focus();
    modal.scrollTop = 0;
    return screen;
  }

  function render() {
    profiles = snap.profiles || [];
    accounts = [...(snap.servers || [])].sort((a,b) => b.verified - a.verified);
    const key = JSON.stringify([profiles,accounts,snap.offline,snap.serverVaultLocked,snap.serverLost]);
    if (key === last) return;
    last = key;
    const root = get("serverDirectory");
    root.replaceChildren();
    get("addServer").disabled = !profiles.length;
    if (snap.serverLost) {
      const {count,confirmation} = snap.serverLost;
      root.append(note("Hub couldn’t open " + count + " saved sign-in(s). Check your system credential store before removing them."),
        button("Remove unreadable sign-ins…",() => {
          const here = page("Remove unreadable sign-ins from this computer?");
          content.append(note("You’ll need to sign in to those services again. Working connections stay in place."));
          footer.append(button("Cancel",close),button("Remove",async () => {
            try {
              await invoke("servers.forgetUnavailable",{confirmation});
              if (screen === here) close();
              void refresh();
            } catch (e) { if (screen === here) issue(e); }
          },"danger"));
        }));
    }
    if (snap.serverVaultLocked) root.append(note("Some saved sign-ins are unavailable. Unlock your system credential store and reopen Hub."));
    if (snap.offline) root.append(note("Offline mode pauses server checks. You can still review saved tool lists."));
    if (!accounts.length && !snap.offline) root.append(note("No servers connected yet. Start with a provider or your own URL."));
    for (const a of accounts) {
      const row = el("div","server-row");
      const info = el("div");
      info.append(el("strong",null,a.label),note(summary(a)));
      const status = a.checking ? "Reconnecting…" : a.expired || ["AUTH_REQUIRED","REAUTH_REQUIRED"].includes(a.error) ? "Sign in again"
        : a.error ? "Check failed" : a.saveFailed ? "Session only" : a.verified ? count(a) : "Saved";
      const action = button("Review",() => details(a));
      action.setAttribute("aria-label","Review " + a.label);
      row.append(info,el("span","microcopy",status),action);
      root.append(row);
    }
  }
  function summary(a) {
    const profile = byId(a.provider);
    const parts = [profile?.name, a.host, modeLabel(profile,a.mode)].filter(n => n && n !== a.label);
    return [...new Set(parts)].join(" · ") || (a.local ? "On this computer" : "This session");
  }
  function count(a) {
    return a.count === 1 ? "1 tool" : a.count + " tools";
  }

  function picker() {
    const here = page("Add MCP server");
    if (snap.offline) {
      content.append(el("p",null,"Hub starts offline. Going online lets Hub contact services when you request a check. It also enables approved online tools. You can switch back in Settings."));
      const online = button("Go online",async () => {
        online.disabled = true;
        try {
          await invoke("settings.set",{offline:false});
          await refresh();
          if (screen === here && !snap.offline) picker();
          else if (screen === here) issue("HUB_UNAVAILABLE");
        } catch (e) { if (screen === here) issue(e); }
        finally { online.disabled = false; }
      },"primary");
      footer.append(online);
      return;
    }
    const query = input("serverSearch","search","Search providers or add your own");
    const choices = el("div","server-options");
    function search() {
      choices.replaceChildren();
      const groups = new Map();
      const candidates = [...profiles].sort((a,b) => a.name.localeCompare(b.name));
      for (const p of candidates) {
        const title = p.id.startsWith("custom.") ? "Your own server" : "Providers";
        const hint = p.id === "custom.http" ? "HTTPS or localhost" : p.id === "custom.stdio" ?
          "Standalone executable" : p.modes.map(mode => modeLabel(p,mode)).join(" · ");
        if (![title, p.name, p.category, hint, p.address].join(" ").toLowerCase().includes(query.value.trim().toLowerCase())) continue;
        if (!groups.has(title)) groups.set(title,[]);
        const b = button(p.name,() => setup(p));
        b.dataset.provider = p.id;
        b.append(el("span","microcopy",hint));
        groups.get(title).push(b);
      }
      for (const [name,items] of [...groups].sort(([a],[b]) => a === "Your own server" ? -1 : b === "Your own server" ? 1 : a.localeCompare(b))) {
        choices.append(el("h3",null,name),...items);
      }
      if (!groups.size) choices.append(note("No match. Clear the search to add a custom URL or local program."));
    }
    query.oninput = search;
    content.append(field("Find a server",query),choices);
    search();
    query.focus();
  }

  function setup(profile,previous) {
    const here = page(profile.name);
    const program = profile.modes.includes("stdio");
    const editable = ["custom.http","chroma.comfyui-local"].includes(profile.id);
    const name = input("serverName");
    name.value = previous?.label ?? profile.name;
    name.maxLength = 60;
    const mode = el("select"), endpoint = el("p","server-address");
    mode.id = "serverMode";
    for (const id of profile.modes) mode.append(new Option(modeLabel(profile,id),id));
    if (previous && profile.modes.includes(previous.mode)) mode.value = previous.mode;
    const address = input("serverAddress","url","Paste the full server address");
    address.value = profile.address || "";
    const secret = input("serverSecret","password");
    const secretField = field("Credential",secret);
    const pair = input("serverKeySecret","password");
    const pairField = field("Scenario API secret",pair);
    const pairNote = note("");
    pairNote.id = "scenarioKeyHint";
    pairNote.setAttribute("role","status");
    const trust = input("serverTrustReads","checkbox");
    trust.checked = !!previous?.trustRoutineReads && !previous.local;
    const trustChoice = field("Trust this server for free lookups",trust);
    trustChoice.className = "server-confirm";
    const remember = input("serverRemember","checkbox");
    remember.checked = !previous || !!previous.remembered || !!previous.saveFailed;
    const rememberChoice = field("Remember this account on this computer",remember);
    rememberChoice.className = "server-confirm";
    const rememberNote = note("Hub protects your sign-in with the system credential store. It reconnects when you open Hub online and renews access when the provider allows it. Disconnect removes the saved sign-in.");
    if (previous && !previous.local && profile.id === "custom.http") address.placeholder = "Leave blank to reuse this server";
    const manual = input("serverManual","checkbox");
    const clientChoice = field("Advanced · Use my own registered client ID",manual);
    clientChoice.className = "server-confirm";
    const scopeNote = note({
      "audio.suno":"Suno requires API access and may include visuals. Connecting only lists tools. It won’t spend credits.",
      "chroma.magnific":"Magnific may include email, profile and offline access.",
      "chroma.higgsfield":"Use your Higgsfield account here. Developer API keys are for a separate service.",
      "chroma.replicate":"Replicate may ask for your API token on its own page. Return to Hub after you approve access."
    }[profile.id] || "");
    const path = input("serverProgram","text","Paste a full file path or drop the program here");
    const args = el("textarea");
    args.id = "serverArgs";
    args.rows = 2;
    args.placeholder = "One argument per line, if needed";
    args.spellcheck = false;
    const review = el("div","server-review");
    const approval = input("serverApproval","checkbox");
    const consent = field(program ? "I trust this file to run with my user permissions." : "I trust this server on my computer.",approval);
    consent.className = "server-confirm";
    const inspect = button("Inspect program",inspectProgram);
    const connect = button("Connect",start,"primary");
    const back = button("Back",previous ? () => details(previous) : picker);
    content.append(field("Connection name",name));
    if (program) {
      content.append(note("Use a standalone executable. Hub runs a temporary copy once to list its tools. It has your file and network access. Never put passwords or keys in arguments."),
        field("Program",path),field("Arguments",args),inspect,review);
      here.drop = file => {
        if (here.busy) return;
        path.value = file;
        changed();
      };
    } else {
      if (editable) content.append(field("Server URL",address),note("Use HTTPS for a public server or a loopback URL for an app running on this computer."));
      else content.append(endpoint);
      if (editable) content.append(trustChoice,note("Enable only if catalog searches, price checks, status checks and downloads are free and leave existing work unchanged. Hub can then run those steps automatically."));
      if (profile.modes.length > 1) content.append(field("Sign-in method",mode));
      content.append(secretField,pairField,pairNote,scopeNote,clientChoice,rememberChoice,rememberNote);
    }
    content.append(consent,note("Hub checks the tool list. The check doesn’t run a tool or send your project. Only supported actions appear in editors."));
    footer.append(back,connect);

    function local() {
      if (program || profile.id === "chroma.comfyui-local") return true;
      if (!editable) return false;
      try { return ["localhost","[::1]","127.0.0.1"].includes(new URL(address.value.trim()).hostname); }
      catch { return false; }
    }
    function changed() {
      issue("");
      secret.value = pair.value = "";
      approval.checked = false;
      here.review = null;
      review.replaceChildren();
      if (local() && !program) mode.value = "none";
      if (mode.value !== "oauth") manual.checked = false;
      sync();
    }
    function sync() {
      const restricted = local();
      mode.disabled = restricted || !!here.busy;
      const needsKey = ["token","key"].includes(mode.value);
      secretField.hidden = !needsKey;
      const both = profile.id === "chroma.scenario" && mode.value === "key";
      pairField.hidden = pairNote.hidden = !both;
      const combined = both && secret.value.includes(":");
      if (both) {
        secret.setAttribute("aria-describedby",pairNote.id);
        const hint = combined ? "Paste only the API key here. Put the secret in the next field."
          : "Paste the key and secret from the same Scenario team. Hub combines them for you.";
        if (pairNote.textContent !== hint) pairNote.textContent = hint;
      } else secret.removeAttribute("aria-describedby");
      secret.setAttribute("aria-invalid", String(combined));
      secretField.firstChild.textContent = both ? "Scenario API key" : modeLabel(profile,mode.value) || "Credential";
      clientChoice.hidden = mode.value !== "oauth";
      rememberChoice.hidden = local() || !(needsKey || mode.value === "oauth");
      rememberNote.hidden = rememberChoice.hidden || !remember.checked;
      scopeNote.hidden = clientChoice.hidden || !scopeNote.textContent;
      endpoint.textContent = profile.address;
      review.hidden = !here.review;
      consent.hidden = program ? !here.review : !restricted;
      inspect.disabled = here.busy || !path.value.trim();
      connect.textContent = program ? "Run once and check" : mode.value === "oauth" ? "Sign in with browser" : "Connect";
      connect.disabled = here.busy || !name.value.trim() || (editable && !address.value.trim() && !(previous && profile.id === "custom.http" && !previous.local)) ||
        (program && !here.review) || (restricted && !approval.checked) || (needsKey && !secret.value.trim()) ||
        (both && !pair.value.trim()) || combined;
    }
    function lock(on) {
      here.busy = on;
      for (const n of [path,args,name,address,secret,pair,manual,approval,trust,back]) n.disabled = on;
      sync();
    }
    async function inspectProgram() {
      changed();
      lock(true);
      inspect.textContent = "Inspecting…";
      try {
        const value = await invoke("servers.inspect",{
          path:path.value.trim().replace(/^"([^"]+)"$/, "$1"),args:args.value.split(/\r?\n/).map(x=>x.trim()).filter(Boolean)
        });
        if (screen !== here) return;
        here.review = value;
        review.append(el("strong",null,"Review before running"),el("code",null,value.path),
          note(value.args.length ? "Arguments · " + value.args.join("  ") : "No arguments"),
          note("SHA-256"),el("code",null,value.digest));
      } catch (e) { if (screen === here) issue(e); }
      finally {
        inspect.textContent = "Inspect program";
        lock(false);
        if (here.review && screen === here) footer.scrollIntoView({block:"nearest"});
      }
    }
    function start() {
      if (connect.disabled) return;
      const params = {provider:profile.id, label:name.value.trim(), local:local(), mode:mode.value,
        manual:mode.value === "oauth" && manual.checked};
      if (previous) params.replaceAccount = previous.id;
      if (!program && !rememberChoice.hidden) params.remember = remember.checked;
      if (editable && (!previous || address.value.trim())) params.address = address.value.trim();
      if (editable) params.trustRoutineReads = trust.checked;
      if (program) Object.assign(params,here.review);
      if (!secretField.hidden) params.secret = secret.value.trim() + (pairField.hidden ? "" : ":" + pair.value.trim());
      secret.value = pair.value = "";
      begin("servers.start",params,profile,previous);
    }
    remember.onchange = changed;
    address.oninput = () => { trust.checked = false; changed(); };
    path.oninput = args.oninput = mode.onchange = changed;
    approval.onchange = secret.oninput = pair.oninput = name.oninput = sync;
    sync();
  }

  async function begin(method, params, profile, previous) {
    const here = page("Checking " + profile.name);
    const status = el("p",null,"Asking the server for its tool list…");
    status.setAttribute("role","status");
    content.append(status);
    footer.append(button("Cancel",close));

    function fail(e) {
      if (screen !== here) return;
      if (here.attempt) cancel(here.attempt);
      here.attempt = null;
      here.finishing = false;
      get("serverClose").disabled = false;
      clearSecret();
      content.replaceChildren();
      issue(e);
      footer.replaceChildren(button("Back",method === "servers.start" ? () => setup(profile,previous) : close));
      void refresh();
    }

    async function poll() {
      if (screen !== here) return;
      try {
        const value = await invoke("servers.poll",{attempt:here.attempt});
        if (screen !== here) return;
        if (value.phase === "ready") {
          // While Cancel was available no credential could be installed.
          // Claim the completed task only if this exact dialog is still live.
          here.finishing = true;
          get("serverClose").disabled = true;
          footer.replaceChildren();
          status.textContent = "Finishing the check…";
          const result = await invoke("servers.progress",{attempt:here.attempt});
          if (result.phase !== "connected") throw "CONNECTION_EXPIRED";
          here.attempt = null;
          announce(result.account.label + " connected");
          void refresh();
          void details(result.account);
          return;
        }
        if (value.phase === "review") {
          status.textContent = "Check these addresses. Only continue if you trust this server to receive an access token from the sign-in service.";
          const {issuer, login, resource, scopes} = value;
          content.append(note("MCP server"),el("code","server-address",resource),
            note("Sign-in service"),el("code","server-address",issuer),note("Browser opens"),el("code","server-address",login),note("Permissions · " + (scopes || "Provider defaults")));
          const approve = button("Trust and continue",async () => {
            if (screen !== here || approve.disabled) return;
            approve.disabled = true;
            try {
              await invoke("servers.approve",{attempt:here.attempt,resource,issuer,login,scopes});
              if (screen !== here) return;
              approve.remove();
              status.textContent = "Preparing browser sign-in…";
              content.replaceChildren(status);
              void poll();
            } catch (e) { fail(e); }
          },"primary");
          footer.append(approve);
          return;
        }
        if (value.phase === "registration") {
          status.textContent = "Use the exact callback below for your public native client with PKCE. For a normal sign-in, cancel and leave the advanced client ID option off.";
          const redirect = el("code","server-address",value.registration.redirect_uris[0]);
          const client = input("serverClient");
          const register = button("Continue",async () => {
            if (!client.value.trim() || register.disabled) return;
            register.disabled = true;
            issue("");
            try {
              await invoke("servers.register",{attempt:here.attempt,client:client.value.trim()});
              if (screen !== here) return;
              status.textContent = "Waiting for browser sign-in…";
              content.replaceChildren(status);
              register.remove();
              void poll();
            } catch (e) { fail(e); }
          },"primary");
          content.append(redirect,field(value.cimd ? "Public client ID or hosted client metadata URL" : "Public client ID",client),note("Never enter a password, API key or client secret here."));
          footer.append(register);
          client.focus();
          return;
        }
        if (value.phase === "browser") status.textContent = "Complete sign-in in your browser. You can return here when you’re done.";
        here.timer = setTimeout(poll,500);
      } catch (e) { fail(e); }
    }

    try {
      const {attempt} = await invoke(method,params).finally(() => { delete params.secret; });
      if (screen !== here) { cancel(attempt); return; }
      here.attempt = attempt;
      await poll();
    } catch (e) { fail(e); }
  }

  async function details(account) {
    const here = page(account.label);
    const profile = byId(account.provider);
    const info = summary(account);
    const meta = el("p","muted",info);
    content.append(meta);
    if (account.editorTools && typeof account.editorTools === "object") {
      const apps = (typeof APPS !== "undefined" ? APPS : Object.keys(account.editorTools));
      const parts = apps.filter((a) => account.editorTools[a] !== undefined).map((a) =>
        ((typeof APPLABEL !== "undefined" && APPLABEL[a]) ? APPLABEL[a] : a) + ": " + account.editorTools[a]);
      if (parts.length) content.append(note("Editor tools · " + parts.join(" · ")));
    }
    const remove = button("Disconnect",() => {
      const confirm = page("Disconnect " + account.label + "?");
      content.append(el("p",null,account.provider === "google.design"
        ? "This also turns off Google Design actions and cancels pending results for all editors."
        : "This removes the tool list and saved sign-in from this computer. You can add the server again."));
      const ok = button("Disconnect",async () => {
        ok.disabled = true;
        try {
          await invoke("servers.disconnect",{account:account.id});
          if (screen === confirm) close();
          else void refresh();
        } catch (e) {
          if (screen === confirm) { issue(e); ok.disabled = false; }
        }
      },"danger");
      footer.append(button("Keep connected",() => details(account)),ok);
    },"danger");
    footer.append(remove);
    if (account.saveFailed) content.append(note("Connected for this session only. Unlock your system credential store and choose Reconnect to save this sign-in."));
    if (account.remembered) content.append(note(account.mode === "oauth" && !account.renewable
      ? "Saved on this computer. Sign in again when this permission expires." : "Saved on this computer."));
    if (profile && !account.checking && !account.local && !account.expired && !snap.offline) {
      footer.append(button("Check again",() => begin("servers.recheck",{account:account.id},profile)));
    }
    if (profile && !account.checking && !snap.offline && (account.mode === "oauth" || account.saveFailed || account.expired || account.local || account.error || profile.id === "custom.http")) {
      footer.append(button(account.local ? "Review again" : "Reconnect",() => setup(profile,account)));
    }
    if (account.local) content.append(note("To check again, review the local server and approve a fresh check."));
    if (account.expired) content.append(note(snap.offline ? "Your sign-in expired. Go online and choose Reconnect." : "Your sign-in expired. Choose Reconnect to sign in again."));
    if (account.error) content.append(note("The latest check failed. Choose Check again or Reconnect when you’re online."));
    try {
      const reply = await invoke("servers.tools",{account:account.id});
      if (screen !== here) return;
      const a = reply.account;
      const names = reply.tools;
      const search = input("serverToolSearch","search","Filter tool names");
      const tools = el("ul","server-tools");
      function filter() {
        const keys = names.filter(name => name.toLowerCase().includes(search.value.trim().toLowerCase()));
        tools.replaceChildren(...keys.map(name => {
          const match = reply.matches?.[name];
          const suffix = Array.isArray(match) ? match.map(id=>APPLABEL[id]).join(" · ") :
            a.provider === "google.design" ? "" : "Browse only";
          return el("li",null,name + (suffix ? " · " + suffix : ""));
        }));
        if (!keys.length) tools.append(el("li","muted",names.length ? "No matching tools." : "No tools listed."));
      }
      content.append(el("h3",null,a.verified ? count(a) + " · Checked " + new Date(a.verified).toLocaleString() : "Awaiting check"),
        note("These are the names the server supplied. You can use compatible actions in your editor."));
      if (names.length > 6) content.append(field("Search tools",search));
      search.oninput = filter;
      filter();
      content.append(tools);
      if (a.provider !== "google.design") {
        const panel = el("details","workflows");
        const body = el("div");
        panel.append(el("summary",null,"Editor workflows and diagnostics"),body);
        panel.ontoggle = async () => {
          if (!panel.open) return;
          body.replaceChildren(note("Reading local diagnostics…"));
          try {
            const info = await invoke("servers.diagnostics",{account:a.id});
            if (screen !== here || !panel.open) return;
            body.replaceChildren(note("Connected means Hub can list tools. Verified means the editor received a validated result from this account and tool version. Other workflows are experimental."));
            if (!info.tools.length) body.append(note("No compatible editor workflows found."));
            for (const row of info.tools) {
              const route = el("details");
              const status = row.verified.length ? "Verified in " + row.verified.map(id => APPLABEL[id]).join(", ") : "Experimental";
              const data = el("pre");
              const review = row.approval === "automatic" ? "Runs automatically" :
                row.approval === "quoteThenOnce" ? "Review price before rendering" : "Requires review";
              route.append(el("summary",null,[row.name,row.step,row.kind,status,review].join(" · ")),
                note("Enabled for " + (row.enabled.map(id => APPLABEL[id]).join(", ") || "no editors")),data);
              route.ontoggle = async () => {
                if (!route.open || data.textContent) return;
                try {
                  const schema = await invoke("servers.diagnostics",{account:a.id,toolId:row.toolId});
                  data.textContent = schema.schema;
                } catch (err) { if (screen === here) issue(err); }
              };
              body.append(route);
            }
            const report = el("details");
            const value = el("textarea");
            value.readOnly = true;
            value.rows = 8;
            value.value = info.report;
            value.setAttribute("aria-label","Diagnostic report");
            const copy = button("Copy report",async () => {
              try { await navigator.clipboard.writeText(info.report); copy.textContent = "Copied"; }
              catch { value.focus(); value.select(); copy.textContent = "Selected. Use Copy."; }
            });
            report.append(el("summary",null,"Review diagnostic report"),
              note("Includes tool names, schema fingerprints, timestamps and error codes. Excludes prompts, files, credentials and provider job IDs."),value,copy);
            body.append(report);
          } catch (err) { body.replaceChildren(note("Could not read diagnostics. Close and reopen this section to retry.")); }
        };
        content.append(panel);
      }
    } catch (e) { if (screen === here) issue(e); }
  }

  function bind() {
    get("addServer").onclick = picker;
    get("serverClose").onclick = close;
    modal.oncancel = e => { e.preventDefault(); close(); };
    modal.onclose = () => { if (!modal.open) { discard(); void refresh(); } };
    window.__TAURI__?.event?.listen("tauri://drag-drop", event => {
      const paths = event.payload?.paths;
      if (modal.open && paths?.length === 1) screen?.drop?.(paths[0]);
    }).catch(() => {});
  }
  return { bind, render };
})();
