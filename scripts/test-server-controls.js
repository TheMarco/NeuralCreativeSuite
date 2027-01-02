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
  const quotes = [], renders = [];
  let brokenQuote = false;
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
    case "servers.diagnostics": return params.toolId ? {schema:"<schema>"} :
      {report:"redacted",tools:[{name:"<inert>",toolId:"safe",kind:"image.png.v1",step:"generate",enabled:["chroma"],verified:["chroma"]}]};
    case "servers.quote":
      if (params.consent !== "quote") throw Error("missing quote consent");
      quotes.push(params.id);
      if (brokenQuote && params.id === "b") return {state:"failed"};
      return {state:"quoted",priceKind:"estimate",approvalId:"quote-" + params.id,credits:params.id==="a"?15:17,expires:Date.now()+60000};
    case "servers.actions":
      if (params.id === "sfx") return {actions:[{
        account:"remote",token:"sound",name:"creative_generate_in_flow",step:"generate",kind:"audio.wav.v1",
        structured:true,agentEntries:{},estimateOnly:true,fields:[],schemaText:'{}',proposalText:'{"prompt":"water"}',
        reviewEstimate:{state:"quoted",priceKind:"estimate",estimateText:"4 credits · USD 0.0125",approvalId:"sound-once"}
      }]};
      if (params.id === "structured") return {actions:[{account:"remote",token:"schema",name:"start_image",step:"generate",kind:"image.png.v1",structured:true,agentEntries:{},proposalText:'{"options":{"steps":7,"list":["<inert>"]}}',schemaText:'{"type":"object"}',fields:[]}]};
      if (params.id==="a" || params.id==="b") return {actions:[{account:"remote",token:"video",name:"generate_video",kind:"video.mp4.v1",videoQuote:true,agentEntries:{prompt:"shot-"+params.id},fields:[{name:"prompt",type:"string",required:true}]}]};
      if(params.id!=="r1")throw new Error("actions for wrong request"); return {actions:[{account:"remote",token:"opaque",name:"card",kind:"image.png.v1",fields:[{name:"seed",type:"string",required:true},{name:"count",type:"integer",required:false},{name:"exact",type:"boolean",required:false},{name:"style",type:"string",required:false,choices:["a","b"]}]}]};
    case "servers.create":
      if (params.consent === "once" && params.token === "schema") {approved=params; return {jobId:"structured"};}
      if (params.token === "sound") {
        if (params.consent !== "once" || params.approvalId !== "sound-once" || params.priceKind !== "estimate" || params.args.prompt !== "water") throw Error("wrong sound approval");
        renders.push(params.id);
        reqs=[];
        return {jobId:params.id};
      }
      if (params.token === "video") {
        if (params.consent !== "once" || params.priceKind !== "estimate" || params.approvalId !== "quote-" + params.id || params.args.prompt !== "shot-" + params.id) throw Error("wrong shot approval");
        renders.push(params.id);
        reqs=reqs.filter(r=>r.id!==params.id);
        return {jobId:params.id};
      }
      if(params.consent!=="once"||params.token!=="opaque"||typeof params.args.seed!=="string")throw new Error("create consent"); approved=params; return {jobId:"j1",state:"queued"};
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
  check(!get("serverTrustReads").checked,"a custom endpoint starts untrusted");
  get("serverTrustReads").click();
  fill("serverAddress","http://127.0.0.1:9999/");
  check(!get("serverTrustReads").checked,"address change retained server trust");
  get("serverTrustReads").click();
  check(!get("serverApproval").checked && btn("Connect").disabled && get("serverMode").disabled,"loopback consent");
  get("serverApproval").click();
  btn("Connect").click(); await wait();
  check(start.trustRoutineReads && start.local && start.mode==="none" && !start.secret && dialog.textContent.includes("<plain-text>") &&
    !dialog.querySelector("plain-text"),"tool display must be plain text");
  const workflows = dialog.querySelector(".workflows");
  workflows.open = true; await wait();
  check(workflows.textContent.includes("Verified in NeuralChroma") &&
    workflows.querySelector("textarea")?.value === "redacted" && !workflows.querySelector("inert"),
    "diagnostic report or verification missing");
  workflows.querySelector("details").open = true; await wait();
  check(workflows.querySelector("pre")?.textContent === "<schema>" && !workflows.querySelector("schema"),
    "workflow schema must be plain text");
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
  reqs=[{id:"structured",app:"chroma",agent:true,state:"open",kinds:["image.png.v1"]}];
  ui.requestId="structured";
  await refresh(); await wait();
  const draft=remoteList.querySelector("textarea");
  check(draft?.readOnly && draft.value.includes("<inert>") && !remoteList.querySelector("inert"),"structured draft not read-only");
  remoteList.querySelector("button").click(); await wait();
  check(get("serverConsentText").textContent.includes("<inert>"),"structured values not visible in consent");
  await answer("once");
  check(approved.args.options.steps===7 && approved.args.options.list[0]==="<inert>","nested values changed in transit");
  reqs=[{id:"sfx",app:"ovp",state:"open",agent:true,toolName:"creative_generate_in_flow",kinds:["audio.wav.v1"]}];
  ui.editor="ovp"; ui.requestId="sfx";
  await refresh(); await wait();
  const generate=remoteList.querySelector("button");
  check(!renders.length && !get("serverConsent").open && generate?.textContent==="Generate once" &&
    remoteList.textContent.includes("4 credits · USD 0.0125"),"missing inline sound price or premature approval");
  generate.click(); await wait();
  check(!quotes.length && !get("serverConsent").open && renders.join(",")==="sfx","sound approval repeated or extra dialog shown");
  renders.length=0;
  reqs=[{id:"a",app:"ovp",state:"open",agent:true,toolName:"generate_video",kinds:["video.mp4.v1"]}];
  ui.editor="ovp"; ui.requestId="a";
  await refresh(); await wait();
  remoteList.querySelector("button").click(); await wait();
  const estimateText=get("serverConsentText").textContent;
  check(!renders.length && estimateText.includes("Estimated cost for one video · 15 Dreamina credits") &&
    estimateText.includes("rechecks") && !estimateText.includes("spending limit"),"single estimate or early paid call");
  await answer("cancel");
  check(!renders.length,"cancelling the estimate charged for a render");
  remoteList.querySelector("button").click(); await wait(); await answer("once");
  check(renders.join(",")==="a","individual approval was not bound to one estimate");
  renders.length=0; quotes.length=0;
  reqs=["b","a"].map(id=>({id,app:"ovp",state:"open",agent:true,planId:"plan",toolName:"generate_video",kinds:["video.mp4.v1"]}));
  ui.editor="ovp"; ui.requestId="a";
  await refresh(); await wait();
  const review=()=>Array.from(remoteList.querySelectorAll("button")).find(b=>b.textContent==="Review plan…");
  brokenQuote=true;
  review().click(); await wait();
  check(quotes.length===2 && !renders.length,"plan pricing required consent or sent a render");
  check(!renders.length && !get("serverConsent").open,"unpriced plan allowed");
  brokenQuote=false;
  review().click(); await wait();
  check(!renders.length && get("serverConsentText").textContent.includes("shot-b") && get("serverConsentText").textContent.includes("Estimated total · 32 Dreamina credits"),"incorrect estimate or early paid call");
  await answer("cancel");
  check(!renders.length,"cancel sent paid calls");
  review().click(); await wait(); await answer("once");
  check(renders.join(",")==="a,b","plan did not submit each shot once");
  reqs=[]; await refresh();
}
