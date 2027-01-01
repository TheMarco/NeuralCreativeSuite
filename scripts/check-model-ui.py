"""Exercise the portable manager in Chromium with inert, in-memory responses."""
import argparse
from html import unescape
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("browser", type=Path)
args = parser.parse_args()
tests = r"""
const fixture = {
  status: { installed: false, incomplete: false },
  model: {name:"LFM3", bytes:1099627808, license:"LFM Open License", licenseSha256:"terms",sha256:"model"},
  enabledApps: [], studioCopy: true, offline:true, licenseText:"Full <license> text."
};
let calls = [], route = "ovp", access = null, requests = [], fail = false;
window.__TAURI__ = {core:{invoke:async (_, {method, params})=>{
  if (method==="state.snapshot") {
    let manageHelp = route;
    route = null;
    let manageAccess = access; access = null; return {requests:structuredClone(requests),catalog:[],jobs:[],connections:[],offline:fixture.offline,manageHelp,manageAccess};
  }
  if (method==="help.info") { if (fail) throw new Error("Lost connection"); return structuredClone(fixture); }
  if (method==="apps.kitUpdates" || method==="apps.onlineUpdates") return [];
  calls.push({method,params});
  if (method==="help.install") fixture.status.installed=true;
  if (method==="help.revoke") fixture.enabledApps=fixture.enabledApps.filter(x=>x!==params.editor);
  if (method==="help.remove") {fixture.status.installed=false;fixture.enabledApps=[];}
  return {};
}}};
window.addEventListener("load", async ()=>{
  const byId = id=>document.getElementById(id);
  const check = (ok,what)=>{ if(!ok)throw new Error(what); };
  const wait=()=>new Promise(done=>setTimeout(done,30));
  try{
    await wait();
    check(!byId("view-local").hidden && !byId("downloadHelp"),"offline route");
    byId("copyHelp").click();
    check(byId("modelConfirm").disabled && !byId("modelAccepted").checked,"consent off");
    check(byId("modelTerms").textContent===fixture.licenseText,"verbatim terms");
    byId("modelAccepted").click();
    byId("modelDismiss").click();
    byId("copyHelp").click();
    check(byId("modelConfirm").disabled && !calls.length,"cancel clears consent");
    byId("modelAccepted").click();
    byId("modelConfirm").click();
    await wait();
    check(calls[0].method==="help.install" && calls[0].params.source==="studio" &&
      calls[0].params.licenseSha256==="terms" && calls.length===1,"copy with no opt-ins");
    fixture.enabledApps=["ovp","chroma"];
    await localModel.refresh();
    byId("revoke-ovp").click();
    await wait();
    check(fixture.enabledApps.join()==="chroma","individual access");
    byId("removeHelp").click();
    check(byId("modelExplanation").textContent.includes("NeuralChroma"),"name remaining editor");
    byId("modelDismiss").click();
    check(calls.length===2,"dismiss without removing");
    byId("removeHelp").click();
    byId("modelConfirm").click();
    await wait();
    check(calls[2].method==="help.remove" && calls[2].params.apps.join()==="chroma" &&
      calls[2].params.sha256==="model","pin removal to affected list");
    fixture.offline=false;
    fixture.studioCopy=false;
    await localModel.refresh();
    byId("downloadHelp").click();
    check(!byId("modelAccepted").checked && byId("modelConfirm").disabled, "fresh consent");
    byId("modelAccepted").click();
    byId("modelConfirm").click();
    await wait();
    check(calls[3].params.source==="download","download only when explicitly requested");
    fail=true;
    await localModel.refresh();
    check(!byId("helpReadError").hidden,"show loss of connection");
    fail=false;
    await localModel.refresh();
    check(byId("helpReadError").hidden,"clear read error even on identical data");
    fixture.operation="download";
    fixture.status.installed=false;
    fixture.status.work={stage:"download",bytes:1};
    await localModel.refresh();
    const stop=byId("stopHelp");
    stop.focus();
    for(const stage of ["download","verify"]){
      fixture.status.work.stage=stage;
      fixture.status.work.bytes+=200;
      await localModel.refresh();
      check(stop===byId("stopHelp") && document.activeElement===stop,"Cancel replaced during progress");
      check(byId("setupProgress").value===fixture.status.work.bytes,"stale progress");
    }
    fixture.operation=null;
    fixture.status.work=null;
    await localModel.refresh();
    byId("readHelp").click();
    access="audacity";
    requests=[{id:"one",app:"ovp",state:"open",kinds:["audio.wav.v1"]}];
    await refresh();
    check(ui.route==="local" && byId("modelDialog").open,"dialog interrupted");
    byId("modelDismiss").click();
    // A modal close event is tied to a rendering frame. Force the next poll
    // here so Chromium virtual time exercises the same deferred state.
    await refresh();
    check(ui.route==="connections" && ui.editor==="audacity","lost access navigation "+JSON.stringify([ui.route,ui.editor,ui.requestId,deferredNavigation,byId("modelDialog").open]));
    await refresh();
    check(ui.requestId==="one" && ui.route==="discover","lost incoming editor request");
    await checkServers(check,wait,byId);
    await checkUpdates(check,wait,byId);
    document.title="PASS manager model, server and update controls";
  }catch(e){document.title=String(e);}
});
"""
tests += (root/"scripts/test-server-controls.js").read_text()
tests += (root/"scripts/test-update-controls.js").read_text()
with tempfile.TemporaryDirectory(prefix="hub-model-") as folder:
    ui=Path(folder)/"ui"
    shutil.copytree(root/"apps/manager/ui",ui)
    page=ui/"index.html"
    page.write_text(page.read_text().replace("</head>",f"<script>{tests}</script></head>"))
    proc=subprocess.run([args.browser, "--headless","--disable-background-networking","--disable-extensions",
        "--disable-sync","--no-first-run","--no-default-browser-check","--disable-gpu",
        f"--user-data-dir={folder}/profile","--virtual-time-budget=4500","--dump-dom",page.as_uri()],
        check=True, capture_output=True, text=True, timeout=40)
    result=re.search(r"<title>(.*?)</title>",proc.stdout,re.S)
    title=unescape(result[1]) if result else "No result"
    print(title)
    if title!="PASS manager model, server and update controls":
        raise SystemExit(1)
