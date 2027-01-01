"use strict";

// Manager only. Each editor must opt itself in from its own help UI.
const localModel = (() => {
  const get = id => document.getElementById(id);
  const modal = get("modelDialog");
  const accept = get("modelAccepted");
  const confirm = get("modelConfirm");
  let revision = 0, changing = false, snapshot = "", timer;
  const size = bytes => new Intl.NumberFormat(undefined, {
    style: "unit", unit: "gigabyte", minimumFractionDigits: 2, maximumFractionDigits: 2
  }).format(bytes / 1e9);

  const button = (id, label, onClick, kind = "secondary") => {
    const node = el("button", "btn " + kind, label);
    node.type = "button";
    node.id = id;
    node.addEventListener("click", onClick);
    return node;
  };

  function issue(text) {
    get("helpIssue").hidden = !text;
    get("helpIssue").textContent = text;
  }

  async function change(method, params) {
    if (changing) return;
    changing = true;
    ++revision;
    issue("");
    try {
      await invoke(method, params);
    } catch (e) {
      issue({
        OFFLINE: "Offline Mode is on. Turn it off in Settings before downloading.",
        HELP_BUSY: "Let the current operation finish first.",
        HELP_RECONFIRM: "Access changed. Review the current list before removing the model.",
        HELP_TERMS: "Review the current license before installing.",
        HELP_UNAVAILABLE: "Source or helper unavailable. Check the installation."
      }[String(e)] || "Hub couldn’t apply this change. Check the model status and try again.");
    } finally {
      changing = false;
      await refresh();
    }
  }

  function ask(info, source) {
    if (changing || modal.open) return;
    const remove = source === "remove", read = source === "read";
    const { model, enabledApps } = info;
    const names = enabledApps.map(app => APPLABEL[app]).join(", ");
    get("modelTitle").textContent = remove ? "Remove the shared model?" : model.license + " · " + model.licensor;
    get("modelExplanation").textContent = remove ?
      (names ? "Local AI will turn off in " + names + ". " : "No editors have local AI turned on. ") +
      "The manuals, projects and any earlier Studio copy will stay on this computer." : model.summary;
    get("modelTerms").hidden = remove;
    get("modelTerms").textContent = remove ? "" : info.licenseText;
    get("modelConsent").hidden = remove || read;
    accept.checked = false;
    confirm.hidden = read;
    confirm.disabled = !remove;
    confirm.className = "btn " + (remove ? "danger" : "primary");
    confirm.textContent = remove ? "Remove for all editors" :
      source === "studio" ? "Copy and verify" : "Download " + size(model.bytes);
    accept.onchange = () => { confirm.disabled = !accept.checked; };
    confirm.onclick = () => {
      if (read || (!remove && !accept.checked)) return;
      modal.close();
      if (remove) change("help.remove", {sha256: model.sha256, apps: enabledApps});
      else change("help.install", {licenseSha256: model.licenseSha256, source});
    };
    get("modelDismiss").textContent = read ? "Done" : "Cancel";
    get("modelDismiss").onclick = () => modal.close();
    modal.showModal();
    get("modelTerms").scrollTop = 0;
  }

  function render(info) {
    const {model, status, operation, offline, studioCopy, enabledApps} = info;
    const panel = get("helpModel"), access = get("helpAccess");
    panel.replaceChildren(el("h2", "", model.name),
      el("p", "muted", size(model.bytes) + " on disk · " + model.license));
    if (info.issue) panel.append(el("p", "model-error", info.issue));
    if (status.unavailable) panel.append(el("p", "model-error", status.unavailable));
    const row = el("div", "row");
    if (operation) {
      const stage = el("p");
      stage.id = "setupStage";
      stage.setAttribute("role","status");
      panel.append(stage);
      if (operation !== "remove") {
        const progress = el("progress");
        progress.setAttribute("aria-label", "Model setup progress");
        progress.max = model.bytes;
        progress.id = "setupProgress";
        row.append(progress, button("stopHelp", "Cancel", () => change("help.stop", {})));
      }
    } else {
      if (status.installed || status.incomplete) {
        panel.append(el("p", "", status.incomplete ?
          "Installation didn’t finish. Remove the incomplete copy before trying again." :
          "Installed. Open Ask in any editor and choose Use local AI to turn it on there."));
        row.append(button("removeHelp", "Remove model…", () => ask(info, "remove"), "danger"));
      } else if (!status.unavailable) {
        panel.append(el("p", "", "One optional installation serves all four editors. After setup it works offline. Each question can take a few seconds and use extra memory, processing power and battery."));
        if (studioCopy) {
          panel.append(el("p", "", "Hub can copy and verify your existing Studio model offline. Allow another " + size(model.bytes) + " for the separate copy. Studio keeps the original."));
          row.append(button("copyHelp", "Review & copy from Studio…", () => ask(info, "studio"), "primary"));
        }
        if (offline) {
          panel.append(el("p", "muted", "Offline Mode is on. Turn it off in Settings to download. You can turn it on again after setup."));
          row.append(button("goSettings", "Open network settings", () => setRoute("settings")));
        } else {
          row.append(button("downloadHelp", "Review & download…", () => ask(info, "download"), studioCopy ? "secondary" : "primary"));
        }
      }
      row.append(button("readHelp", "Read license", () => ask(info, "read")));
    }
    panel.append(row);
    access.replaceChildren();
    for (const app of APPS) {
      const enabled = enabledApps.includes(app);
      const line = el("div", "row-inline");
      line.append(el("span", "", APPLABEL[app]));
      if (enabled) {
        const revoke = button("revoke-" + app, "Turn off", () => change("help.revoke", { editor: app }));
        revoke.setAttribute("aria-label", "Turn off local AI in " + APPLABEL[app]);
        line.append(revoke);
      } else line.append(el("span", "muted", "Manual only"));
      access.append(line);
    }
  }

  async function refresh() {
    if (changing || ui.route !== "local" || modal.open) return;
    const ticket = ++revision;
    clearTimeout(timer);
    try {
      const info = await invoke("help.info", {});
      if (ticket !== revision || ui.route !== "local" || modal.open) return;
      get("helpReadError").hidden = true;
      get("helpReadError").textContent = "";
      // A progress tick must never move focus or replace a pressed Cancel button.
      const structure = JSON.stringify({ ...info, status: { ...info.status, work: null } });
      if (structure !== snapshot) {
        const focus = document.activeElement?.id;
        render(info);
        snapshot = structure;
        if (focus && document.activeElement === document.body) get(focus)?.focus({ preventScroll:true });
      }
      if (info.operation) {
        const work = info.status.work;
        const stage = work?.stage || info.operation;
        const message = ({
          copy:"Copying from Studio…", verify:"Checking the model…", remove:"Removing the model…",
          download:"Downloading the model…"
        })[stage] || "Preparing…";
        if (get("setupStage").textContent !== message) get("setupStage").textContent = message;
        const bar = get("setupProgress");
        if (bar && work) bar.value = work.bytes;
        else if (bar) bar.removeAttribute("value");
      }
      if (info.operation) timer = setTimeout(refresh, 500);
    } catch {
      if (ticket === revision) {
        get("helpReadError").textContent = "Can’t read model settings. Reconnect to Neural Hub and refresh.";
        get("helpReadError").hidden = false;
      }
    }
  }
  return { refresh };
})();
