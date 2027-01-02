// Chromium fixture for check-model-ui.py. No network or real credentials.
async function checkServers(check, wait, get) {
  const profiles = [
    {id:"custom.http",name:"Custom URL",modes:["oauth","none","token"],address:""},
    {id:"custom.stdio",name:"Local program",modes:["stdio"],address:""},
    {id:"chroma.scenario",name:"Scenario",modes:["oauth","key","token"],address:"https://mcp.scenario.com/mcp"},
    {id:"chroma.huggingface",name:"Hugging Face Spaces",modes:["none","key","oauth"],address:"https://huggingface.co/mcp"},
    {id:"fixture",name:"Browser service",modes:["oauth","token"],address:"https://example.org"}
  ];
  const account = {label:"<Sample>",id:"id",provider:"custom.http",local:true,count:1,verified:1000,mode:"none"};
  let approved,serverLost,serverVaultLocked,removed;
  let offline = true, servers = [], start, pending, cancel, registration, delayPoll, waiting, inspected, reqs = [];
  window.__TAURI__.core.invoke = async (_, {method,params}) => {
    switch(method) {
    case "state.snapshot": return {offline,servers,profiles,googleDisabled:true,serverLost,serverVaultLocked,requests:structuredClone(reqs),catalog:[{id:"suite.image.swatch",name:"Color card",apps:["chroma","ovp"],operations:[],status:"available",category:"image",description:"Create a solid color card."}]};
    case "settings.set": offline=params.offline; return {};
    case "servers.forgetUnavailable": removed=params.confirmation; serverLost=null; return {};
    case "servers.inspect": inspected=params.path; return {...params,digest:"f".repeat(64)};
    case "servers.start":
      start=structuredClone(params);
      if (params.mode==="token") return new Promise(done=>{pending=done;});
      return {attempt:"a"};
    case "servers.approve": approved = params; return {};
    case "servers.poll":
      if (start.provider==="custom.http" && start.mode==="oauth" && !approved && !delayPoll) {
        return {phase:"review",resource:start.address,issuer:"https://issuer.example/",login:"https://login.example",scopes:"mcp:read"};
      }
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
    case "servers.actions": if(params.id!=="r1")throw new Error("actions for wrong request"); return {actions:[{account:"remote",token:"opaque",name:"card",kind:"image.png.v1",fields:[{name:"seed",type:"string",required:true},{name:"count",type:"integer",required:false},{name:"exact",type:"boolean",required:false},{name:"style",type:"string",required:false,choices:["a","b"]}]}]};
    case "servers.create": if(params.consent!=="once"||params.token!=="opaque"||typeof params.args.seed!=="string")throw new Error("create consent"); approved=params; return {jobId:"j1",state:"queued"};
    case "jobs.get": return {state:"ready"};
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
  serverVaultLocked=true; await refresh();
  check(get("serverDirectory").textContent.includes("Unlock your system credential store"),"missing locked vault warning");
  serverVaultLocked=false;
  serverLost={count:1,confirmation:"nonce"}; await refresh();
  get("serverDirectory").querySelector("button").click();
  check(!removed && btn("Remove"),"missing confirmation");
  btn("Remove").click(); await wait();
  check(removed==="nonce" && !serverLost,"unavailable removal");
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
  fill("serverMode","none","change");
  fill("serverAddress","https://example.org");
  btn("Connect").click(); await wait();
  btn("Cancel").click(); waiting({phase:"ready"}); await wait();
  check(!dialog.open && !servers.length && cancel==="a","late poll committed after cancel");
  delayPoll=false;
  get("addServer").click(); choose("custom.http");
  fill("serverAddress","https://example.org/mcp");
  check(get("serverRemember").checked,"remember by default");
  get("serverRemember").click();
  btn("Sign in with browser").click(); await wait();
  check(!start.remember && dialog.textContent.includes("https://login.example") && !approved,"review before browser");
  btn("Trust and continue").click(); await wait();
  check(approved.issuer==="https://issuer.example/" && approved.scopes==="mcp:read" && approved.resource===start.address && approved.login==="https://login.example","review lost binding");
  btn("Disconnect").click(); btn("Disconnect").click(); await wait();
  get("addServer").click(); choose("chroma.scenario");
  check(get("serverMode").value === "oauth" && get("serverKeySecret").parentNode.hidden,"Scenario default login");
  fill("serverMode","key","change");
  check(get("serverMode").selectedOptions[0].text === "Key and secret" && get("serverSecret").parentNode.textContent === "Scenario API key","pair labels");
  fill("serverSecret","first");
  check(btn("Connect").disabled && get("serverKeySecret").type === "password","Scenario requires a masked pair");
  fill("serverKeySecret","second");
  fill("serverMode","oauth","change");
  check(!get("serverSecret").value && !get("serverKeySecret").value,"Scenario credentials retained after switching");
  fill("serverMode","key","change");
  fill("serverSecret","invalid:key");
  fill("serverKeySecret","second");
  check(btn("Connect").disabled && get("serverSecret").getAttribute("aria-invalid") === "true" &&
    get("scenarioKeyHint").textContent.includes("only the API key"),"missing explanation for a combined Scenario key");
  fill("serverSecret","   ");
  check(btn("Connect").disabled,"Scenario accepted a blank key");
  fill("serverSecret","first");
  btn("Connect").click(); await wait();
  check(start.secret==="first:second" && !get("serverKeySecret") && btn("Disconnect"),"Scenario pair delivery");
  btn("Disconnect").click(); btn("Disconnect").click(); await wait();
  get("addServer").click(); choose("chroma.scenario");
  fill("serverMode","key","change"); fill("serverSecret","first"); fill("serverKeySecret","second");
  get("serverClose").click(); await wait();
  get("addServer").click(); choose("chroma.scenario"); fill("serverMode","key","change");
  check(!get("serverKeySecret").value && !get("serverSecret").value,"Scenario pair survived closing the form");
  fill("serverMode","token","change"); fill("serverSecret","test-token");
  check(get("serverKeySecret").parentNode.hidden,"extra field in token mode");
  btn("Connect").click();
  check(start.secret==="test-token","unexpected pair in token mode");
  btn("Cancel").click(); pending({attempt:"late2"}); await wait();
  get("addServer").click(); choose("chroma.huggingface"); fill("serverMode","key","change");
  check(get("serverSecret").parentNode.textContent==="Access token","wrong Hugging Face credential label");
  get("serverClose").click(); await wait();
  get("addServer").click(); choose("fixture");
  check(!get("serverManual").checked,"advanced sign-in must be opt-in");
  get("serverManual").click();
  fill("serverMode","token","change");
  fill("serverMode","oauth","change");
  check(!get("serverManual").checked,"another sign-in method resets the OAuth choice");
  btn("Sign in with browser").click(); await wait();
  check(start.remember===true && start.manual===false && !get("serverClient") && btn("Disconnect"),"normal sign-in requires no client ID");
  btn("Disconnect").click(); btn("Disconnect").click(); await wait();
  get("addServer").click(); choose("fixture");
  get("serverManual").click();
  btn("Sign in with browser").click(); await wait();
  check(start.manual===true && get("serverClient"),"advanced sign-in shows registration");
  fill("serverClient","public-client");
  btn("Continue").click(); await wait();
  check(registration==="public-client" && btn("Disconnect"),"manual registration");
  get("serverClose").click(); await wait();
  servers=[{...account,provider:"chroma.scenario",id:"work",label:"Work",local:false,expired:true,mode:"oauth"}];
  await refresh();
  get("serverDirectory").querySelector("button").click(); await wait();
  check(btn("Reconnect") && !btn("Check again"),"missing expired account recovery");
  btn("Reconnect").click();
  check(get("serverName").value === "Work" && get("serverMode").value === "oauth","reconnect lost the selected account");
  btn("Sign in with browser").click(); await wait();
  check(start.replaceAccount==="work" && !start.secret,"reconnect created a duplicate");
  get("serverClose").click();

  await wait();
  approved = null;
  servers = [{...account,id:"remote",editorTools:{chroma:1,vektor:0,audacity:0,ovp:1}}];
  reqs = [{id:"r1",app:"chroma",state:"open",kinds:["image.png.v1"]}];
  await refresh(); await wait();
  const remoteList=get("remoteList");
  const detail=remoteList.querySelector("details");
  check(!!detail,"no action for matching editor");
  detail.open=true;
  const prompt=detail.querySelector("input");
  prompt.value="draw";prompt.dispatchEvent(new Event("input"));
  await refresh();
  check(detail.isConnected && prompt.value==="draw","polling lost the draft");
  detail.querySelector("button").click();await wait();
  check(get("serverConsent").open && !approved,"missing one-shot approval");
  const answer = async (choice) => {
    const dialog = get("serverConsent");
    check(dialog.open, "approval is not open");
    dialog.querySelector('button[value="' + choice + '"]').click();
    check(!dialog.open, "approval did not close");
    await wait();
  };
  await answer("cancel");
  check(!approved,"cancel sent the request");
  detail.querySelector("button").click();await wait();
  await answer("once");
  check(approved?.args.seed==="draw" && Object.keys(approved.args).length===1,"wrong request fields");
  reqs=[]; await refresh();
}
