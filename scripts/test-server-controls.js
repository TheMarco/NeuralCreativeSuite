// Chromium fixture for check-model-ui.py. No network or real credentials.
async function checkServers(check, wait, get) {
  const profiles = [
    {id:"custom.http",name:"Custom URL",modes:["none","token"],address:""},
    {id:"custom.stdio",name:"Local program",modes:["stdio"],address:""},
    {id:"fixture",name:"Browser service",modes:["oauth","token"],address:"https://example.org"}
  ];
  const account = {label:"<Sample>",id:"id",provider:"custom.http",local:true,count:1,verified:1000,mode:"none"};
  let offline = true, servers = [], start, pending, cancel, registration, delayPoll, waiting, inspected;
  window.__TAURI__.core.invoke = async (_, {method,params}) => {
    switch(method) {
    case "state.snapshot": return {offline,servers,profiles,googleDisabled:true};
    case "settings.set": offline=params.offline; return {};
    case "servers.inspect": inspected=params.path; return {...params,digest:"f".repeat(64)};
    case "servers.start":
      start=structuredClone(params);
      if (params.mode==="token") return new Promise(done=>{pending=done;});
      return {attempt:"a"};
    case "servers.poll":
      if (delayPoll) return new Promise(resolve=>{waiting=resolve;});
      if (start.mode==="oauth" && start.manual && !registration) {
        return {phase:"registration",registration:{redirect_uris:["http://localhost/cb"]}};
      }
      return {phase:"ready"};
    case "servers.progress":
      servers=[{...account,mode:start.mode}];
      return {phase:"connected",account:servers[0]};
    case "servers.register": registration=params.client; return {};
    case "servers.tools": return {account:servers[0],tools:["<plain-text>"]};
    case "servers.cancel": cancel=params.attempt; return {};
    case "servers.disconnect": servers=[]; return {};
    default: return {};
    }
  };
  const dialog=get("serverDialog");
  const btn=txt => [...dialog.querySelectorAll("button")].find(b=>b.textContent===txt);
  const choose=id=>dialog.querySelector('[data-provider="'+id+'"]').click();
  function fill(id,s,kind="input") {
    get(id).value=s;
    get(id).dispatchEvent(new Event(kind));
  }
  await refresh();
  setRoute("connections");
  get("addServer").click();
  check(!start && offline && btn("Go online"),"offline consent");
  btn("Go online").click();
  await wait();
  choose("custom.stdio");
  fill("serverProgram",'"C:\\Test Path\\server.exe"');
  btn("Inspect program").click(); await wait();
  check(inspected==="C:\\Test Path\\server.exe","quoted Explorer path");
  check(btn("Run once and check").disabled, "local program requires approval");
  get("serverApproval").click();
  check(!btn("Run once and check").disabled, "approved executable unavailable");
  fill("serverArgs","--different");
  check(!get("serverApproval").checked && btn("Run once and check").disabled,"stale program approval");
  btn("Back").click(); choose("custom.http");
  fill("serverAddress","http://127.0.0.1:9999/");
  check(!get("serverApproval").checked && btn("Connect").disabled && get("serverMode").disabled,"loopback consent");
  get("serverApproval").click();
  btn("Connect").click(); await wait();
  check(start.local && start.mode==="none" && !start.secret && dialog.textContent.includes("<plain-text>") &&
    !dialog.querySelector("plain-text"),"tool display must be plain text");
  btn("Disconnect").click(); btn("Disconnect").click(); await wait();
  check(!servers.length && !dialog.open,"disconnect failed");
  get("addServer").click(); choose("custom.http");
  fill("serverAddress","https://example.org");
  fill("serverMode","token","change");
  fill("serverSecret","fixture");
  btn("Connect").click();
  check(pending && !get("serverSecret") && start.secret==="fixture","secret retained or dropped before submit");
  btn("Cancel").click(); pending({attempt:"late"}); await wait();
  check(!dialog.open && cancel==="late","orphaned connection after cancel");
  get("addServer").click(); choose("custom.http");
  delayPoll = true;
  fill("serverAddress","https://example.org");
  btn("Connect").click(); await wait();
  btn("Cancel").click(); waiting({phase:"ready"}); await wait();
  check(!dialog.open && !servers.length && cancel==="a","late poll committed after cancel");
  delayPoll=false;
  get("addServer").click(); choose("fixture");
  check(!get("serverManual").checked,"advanced sign-in must be opt-in");
  get("serverManual").click();
  fill("serverMode","token","change");
  fill("serverMode","oauth","change");
  check(!get("serverManual").checked,"another sign-in method resets the OAuth choice");
  btn("Sign in with browser").click(); await wait();
  check(start.manual===false && !get("serverClient") && btn("Disconnect"),"normal sign-in requires no client ID");
  btn("Disconnect").click(); btn("Disconnect").click(); await wait();
  get("addServer").click(); choose("fixture");
  get("serverManual").click();
  btn("Sign in with browser").click(); await wait();
  check(start.manual===true && get("serverClient"),"advanced sign-in shows registration");
  fill("serverClient","public-client");
  btn("Continue").click(); await wait();
  check(registration==="public-client" && btn("Disconnect"),"manual registration");
  get("serverClose").click();
}
