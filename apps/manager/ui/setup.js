"use strict";
const get = id => document.getElementById(id);
const run = action => window.__TAURI__.core.invoke("setup", {action});
const next = get("install"), back = get("back");
const titles = {hub:"Neural Hub",audacity:"Audacity Studio",chroma:"NeuralChroma",ovp:"OVP Studio",vektor:"NeuralVektor"};
let installed = false;
back.onclick = () => run("close");
next.onclick = async () => {
  next.disabled = back.disabled = true;
  get("status").textContent = installed ? "Opening Neural Hub…" : "Verifying files and installing…";
  try {
    if (installed) return await run("open");
    const result = await run("install");
    installed = true;
    get("heading").textContent = "Neural Hub is ready";
    get("intro").textContent = result.repaired ? "Rebuilt the package list. Run the matching installers for any missing editors." : "Installed for your account.";
    get("status").textContent = result.shortcut ? "" : "A menu shortcut could not be created. Open " + result.manager;
    get("setupNote").textContent = "Start in Apps to open an editor. You can add services in Connections and set up optional help in Local AI.";
    back.textContent = "Close";
    next.textContent = "Open Neural Hub";
  } catch (e) {
    get("status").textContent = String(e);
  } finally {
    next.disabled = back.disabled = false;
  }
};
run("inspect").then(info => {
  get("intro").textContent = info.testing ? "Test build. Uses separate Hub connections and settings." : "These packages are ready to install.";
  for (const {id,version} of info.packages) {
    const item = document.createElement("li"), logo = document.createElement("img");
    logo.src = "icons/"+id+".png";
    logo.alt = "";
    item.append(logo, titles[id]+"  ·  "+version.replace(/\+build\.(\d+)$/, " (build $1)"));
    get("included").append(item);
  }
  next.disabled = false;
  next.focus();
}).catch(err => {
  get("intro").textContent = String(err);
  next.hidden = get("setupNote").hidden = true;
  back.textContent = "Close";
});
