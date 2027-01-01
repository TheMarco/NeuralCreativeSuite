"use strict";

// The native manager verifies installed receipts and signed releases. The UI
// can request a check or open the fixed Releases page, never install software.
const updateNotices = (() => {
  const node = id => document.getElementById(id);
  const hours = 3600000;
  let online = false, connected = false, pending = false, manual = false, interrupted = false;
  let serial = 0, due = 0, local = [], remote = [], offered = [], lastList = "";
  const announced = new Set();
  function read(key, fallback) {
    try { return JSON.parse(localStorage.getItem("hub.updates." + key)) ?? fallback; }
    catch { return fallback; }
  }
  function save(key, value) {
    try { localStorage.setItem("hub.updates." + key, JSON.stringify(value)); }
    catch { /* Settings still work for this session in a read-only webview. */ }
  }
  let deferred = read("deferred", {});
  if (!deferred || typeof deferred !== "object" || Array.isArray(deferred)) deferred = {};
  const enabled = () => node("autoUpdates").checked;
  const title = id => id === "hub" ? "Neural Hub" : APPLABEL[id];
  function compare(a,b) {
    const left = a.version.split(".").map(Number), right = b.version.split(".").map(Number);
    for (let i = 0; i < 4; i++) {
      const diff = (left[i] || 0) - (right[i] || 0);
      if (diff) return diff;
    }
    return a.build - b.build;
  }
  function labels(offer) {
    const label = v => v.version + (v.build ? " (build " + v.build + ")" : "");
    return title(offer.id) + " " + label(offer.current) + " → " + label(offer.latest);
  }
  function render() {
    const best = new Map();
    for (const [source, entries] of [["local", local], ["online", remote]]) {
      for (const item of entries) {
        const existing = best.get(item.id);
        if (!existing || compare(item.latest,existing.latest) > 0)
          best.set(item.id, {...item,source});
      }
    }
    const updates = [...best.values()];
    const list = JSON.stringify(updates);
    if (lastList !== list) {
      lastList = list;
      node("updatesList").replaceChildren(...updates.map(item => el("li",null,labels(item) +
        (item.source === "local" ? " · Use Install Neural Hub in your original kit folder." : " · Get the new kit from Releases."))));
      node("availableUpdates").hidden = !updates.length;
      node("viewReleases").hidden = !updates.some(u => u.source === "online");
      node("updateCount").textContent = String(updates.length);
      node("updateCount").hidden = !updates.length;
      node("updateCount").setAttribute("aria-label", updates.length + " updates available");
    }
    offered = enabled() ? updates.filter(item => {
      const hold = deferred[item.id];
      return !(hold?.until > Date.now() && typeof hold?.version === "string" && compare(item.latest,hold) <= 0);
    }) : [];
    const show = !!offered.length;
    node("updateBanner").hidden = !show;
    node("reviewUpdates").hidden = ui.route === "apps";
    node("checkUpdates").setAttribute("aria-disabled", String(!connected || manual));
    if (!show) return;
    const one = offered.length === 1;
    const heading = one ? title(offered[0].id) + " has an update" : offered.length + " updates available";
    node("updateTitle").textContent = heading;
    node("reviewUpdates").textContent = one ? "Review Update" : "Review Updates";
    const ids = offered.map(item => labels(item));
    if (!document.querySelector("dialog[open]") && ids.some(id => !announced.has(id))) {
      announce(heading + ". Review in Apps.");
      ids.forEach(id => announced.add(id));
    }
  }

  async function run(explicit) {
    if (!connected || manual || (!explicit && (pending || !enabled() || Date.now() < due))) return;
    const ticket = ++serial;
    pending = true;
    manual = explicit;
    if (manual) {
      interrupted = false;
      node("updateStatus").textContent = "Checking…";
    }
    render();
    const checks = [invoke("apps.kitUpdates")];
    if (online) checks.push(invoke("apps.onlineUpdates"));
    const [kit, web] = await Promise.allSettled(checks);
    if (ticket !== serial) return;
    const valid = result => result?.status === "fulfilled" && Array.isArray(result.value);
    const unpublished = web?.status === "rejected" && web.reason === "NO_PUBLISHED_LIST";
    const localOK = valid(kit), webOK = !online || unpublished || valid(web);
    if (localOK) local = kit.value;
    if (!online || unpublished) remote = [];
    else if (webOK) remote = web.value;
    pending = manual = false;
    due = Date.now() + (localOK && webOK ? 6 * hours : hours / 4);
    let message = "";
    if (explicit) {
      if (!localOK || !webOK) {
        message = [!localOK && "Couldn’t verify the installer folder.", !webOK && "Couldn’t check online. Try again later."].filter(Boolean).join(" ");
      } else if (unpublished) {
        message = local.length ? "Local updates available below. No online list for this test kit yet."
          : "No local updates found. No online list for this test kit yet.";
      } else if (!local.length && !remote.length) {
        message = online ? "No newer compatible builds found." : "No local updates found. Go online in Settings to check the website.";
      } else {
        message = "Updates available below.";
      }
    }
    if (!interrupted) node("updateStatus").textContent = message;
    render();
  }
  function reset() {
    ++serial;
    interrupted ||= manual;
    pending = manual = false;
    due = 0;
    node("updateStatus").textContent = interrupted ? "Check interrupted. Please try again." : "";
  }
  function snapshot(offline) {
    if (!connected || online !== !offline) {
      reset();
      connected = true;
      online = !offline;
      if (!online) remote = [];
    }
    if (!document.querySelector("dialog[open]")) void run(false);
  }
  function disconnected() {
    reset();
    connected = online = false;
    local = [];
    remote = [];
  }
  function bind() {
    node("autoUpdates").checked = read("enabled",true) !== false;
    node("autoUpdates").onchange = () => {
      save("enabled",enabled());
      if (!manual) reset();
      if (enabled()) void run(false);
      render();
    };
    node("checkUpdates").onclick = () => run(true);
    node("reviewUpdates").onclick = () => {
      setRoute("apps");
      node("updatesHeading").focus();
    };
    node("laterUpdates").onclick = () => {
      for (const item of offered) deferred[item.id] = {...item.latest,until:Date.now() + 24 * hours};
      save("deferred",deferred);
      announced.clear();
      render();
      document.querySelector('[data-route="apps"]').focus();
    };
    node("viewReleases").onclick = async () => {
      try { await invoke("apps.releases"); }
      catch { node("updateStatus").textContent = "Couldn’t open GitHub. Visit NeuralCreativeSuite on GitHub and choose Releases."; }
    };
  }
  return {bind,snapshot,disconnected,render};
})();
