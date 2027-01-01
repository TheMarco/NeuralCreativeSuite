(() => {
  "use strict";
  const data = window.suite;
  const $ = selector => document.querySelector(selector);
  const all = selector => Array.from(document.querySelectorAll(selector));
  const node = (tag, text, cls) => {
    const item = document.createElement(tag);
    if (text != null) item.textContent = text;
    if (cls) item.className = cls;
    return item;
  };
  const anchor = (text, url) => {
    const link = node("a", text);
    link.href = url;
    return link;
  };
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  const guide = key => "guides/" + key + "/" + (key === "hub" ? "" : "manual/") + "index.html";
  const title = key => key === "hub" ? "Neural Hub" : data.apps[key][0];
  const tours = {
    video: {
      color:"#9bd8ff", title:"Shape the cut.",
      intro:"Try a second cut without losing the first. Trim clips, adjust color and add captions on the same timeline.",
      views:[
        ["Timeline", "edit.webp", "Trim and arrange shots on the timeline."],
        ["Color grading", "grade.webp", "Shape the color of a shot in the inspector."],
        ["Collaboration", "live.webp", "Review the edits an agent makes while you work."]
      ]
    },
    image: {
      color:"#caa8ff", title:"Edit in layers.",
      intro:"Retouch a photo, make a precise selection and build on the original with masks and layers. Keep an editable XCF for the next pass.",
      views:[
        ["Workspace", "02-main-workspace.jpg", "Work with the canvas, toolbox and layer stack."],
        ["Selections", "03-selection-marching-ants.jpg", "Isolate part of an image for a local edit."],
        ["Type effects", "10-text-warp-studio.jpg", "Bend lettering in the text warp studio."]
      ]
    },
    vector: {
      color:"#7cecec", title:"Draw in paths.",
      intro:"Begin with a shape, trace a bitmap or redraw a mark from a reference. Refine the curves and colors, then export a scalable SVG.",
      views:[
        ["Workspace", "studio.png", "Adjust shapes and paths directly on the canvas."],
        ["Agent Hub", "agent-hub.png", "Connect an agent and choose its editing permissions."],
        ["SVG artwork", "Afterglow.svg", "Afterglow, an editable sample drawing in SVG."]
      ]
    },
    audio: {
      color:"#f4a2c3", title:"Build the mix.",
      intro:"Record a take, line it up with the rest of your tracks and refine the sound. Adjust a single phrase or automate the whole mix.",
      views:[
        ["Multitrack", "multitrack.webp", "Arrange piano, drums and bass across three tracks."],
        ["Mixer", "mix.webp", "Adjust each track’s levels, pan and effects."],
        ["Spectral view", "spectral.webp", "Find and repair a sound by frequency."]
      ]
    }
  };
  let current = "", frame = 0;
  function chooseFrame(index) {
    const view = tours[current].views[index];
    if (!view) return;
    frame = index;
    const photo = $("#workspace");
    const prefix = {video:"assets/",image:"manual/images/",vector:"assets/",audio:"assets/screens/"};
    photo.src = "guides/" + current + "/" + prefix[current] + view[1];
    photo.alt = title(current) + ". " + view[2];
    $("#caption").textContent = view[2];
    $(".frame-count").textContent = "0"+(index+1)+" / 03";
    all(".tour-options button").forEach((button,i)=>button.setAttribute("aria-pressed",String(i === index)));
    if ($("#gallery").open) displayLarge();
  }
  function chooseEditor(key) {
    if (!Object.hasOwn(tours,key) || key === current) return;
    current=key;
    const tour=tours[key];
    all(".rail a").forEach(item=>{
      if(item.dataset.app===key) item.setAttribute("aria-current","true");
      else item.removeAttribute("aria-current");
    });
    $("#studio").style.setProperty("--accent",tour.color);
    $("#tour-name").textContent=title(key);
    $("#tour-title").textContent=tour.title;
    $("#tour-info").textContent=tour.intro;
    $("#tour-guide").href=guide(key);
    const get=$("#tour-get");
    get.lastChild.nodeValue=" Get "+title(key);
    get.href=$("#mac-start").hidden?"#downloads":"#download-"+key;
    $(".tour-options").replaceChildren(...tour.views.map(([name],i)=>{
      const button=node("button",name);
      button.type="button";
      button.addEventListener("click",()=>chooseFrame(i));
      return button;
    }));
    chooseFrame(0);
  }
  const gallery=$("#gallery");
  function displayLarge() {
    const src=$("#workspace");
    const img=gallery.querySelector("img");
    img.src=src.src; img.alt=src.alt;
    gallery.querySelector("b").textContent=title(current)+" · "+tours[current].views[frame][0];
  }
  $("#enlarge").addEventListener("click",()=>{displayLarge();gallery.showModal()});
  gallery.querySelector("button").addEventListener("click",()=>gallery.close());
  gallery.addEventListener("click",e=>{
    const rect=gallery.getBoundingClientRect();
    if (e.target===gallery && (e.clientX<rect.left||e.clientX>rect.right||e.clientY<rect.top||e.clientY>rect.bottom)) gallery.close();
  });
  gallery.addEventListener("keydown",e=>{
    if (["ArrowLeft","ArrowRight"].includes(e.key)){
      e.preventDefault();
      chooseFrame((frame+ (e.key==="ArrowLeft"?2:1))%3);
    }
  });
  $("#providers").replaceChildren(...data.providers.map(name=>node("li",name)));

  const formats = {dmg:"DMG",exe:"EXE",zip:"ZIP",msi:"MSI",deb:"DEB",AppImage:"AppImage"};
  const platforms = {mac:"Mac",windows:"Windows",linux:"Linux"};
  const size = n => (n/1e6).toFixed(n<1e8?1:0)+" MB";
  function os(value) {
    if (!Object.hasOwn(platforms,value)) return;
    const label=platforms[value];
    all(".switch button").forEach(b=>b.setAttribute("aria-pressed",String(b.dataset.os===value)));
    $("#platform-label").textContent=({mac:"Apple silicon",windows:"Windows · x64",linux:"Linux · x86-64"})[value];
    $("#mac-start").hidden=value!=="mac";
    if(current) $("#tour-get").href=value==="mac"?"#download-"+current:"#downloads";
    $("#desktop-start").hidden=$("#standalone-note").hidden=value==="mac";
    $("#windows-kit").hidden=value!=="windows";
    $("#linux-kit").hidden=value!=="linux";
    $("#desktop-instructions").textContent=value==="windows"
      ? "Extract the entire ZIP, then run Install Neural Hub.exe inside Installer. You’ll need WebView2 and the Visual C++ x64 runtime."
      : "On Ubuntu 24.04, install the libraries in the setup guide. Extract the tar.gz, then run Install Neural Hub inside Installer.";
    $("#install-note").textContent=value==="mac"?"Each editor includes Neural Hub. The Mac apps are Developer ID signed and Apple notarized.":"Choose the suite kit to use Neural Hub.";
    if(data.hub) $("#get-hub").title="Neural Hub "+data.hub.version+" · "+size(data.hub.bytes);
    $("#platform-status").textContent="Showing downloads for "+label;
    for (const row of all("[data-release]")) {
      const key=row.dataset.release;
      const {release,version,files,minimum,build}=data.releases[key][value];
      const [asset,...other]=files;
      const link=row.querySelector(".package"), notes=row.querySelector(".version");
      notes.href=release;
      notes.textContent="v"+version+(build?" ("+build+")":"")+(minimum?" · macOS "+minimum+"+":"")+" · Release notes";
      link.href=asset.url;
      link.title=title(key)+" "+version+" · "+label+" · "+formats[asset.kind];
      link.setAttribute("aria-label","Download "+title(key)+" "+version+" for "+label+" ("+formats[asset.kind]+(asset.size?", "+size(asset.size):"")+")");
      link.replaceChildren("Get "+formats[asset.kind],node("span",asset.size?size(asset.size):"Apple silicon"));
      const details=row.querySelector("details"), extras=row.querySelector(".extras");
      details.open=false;
      extras.replaceChildren(...other.map(file=>anchor("Download "+formats[file.kind]+" · "+size(file.size),file.url)));
      extras.append(anchor("All files and release notes",release),anchor("Open the manual",guide(key)));
      if(!asset.digest) {
        extras.append(anchor("Download SHA-256 checksums", "https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.2/SHA256SUMS"));
        continue;
      }
      const hash=node("button","Show SHA-256 for "+formats[asset.kind]);
      hash.type="button"; hash.setAttribute("aria-expanded","false");
      const code=node("code",asset.digest.slice(7));
      code.hidden=true;
      hash.addEventListener("click",()=>{
        code.hidden=!code.hidden;
        hash.textContent=(code.hidden?"Show":"Hide")+" SHA-256 for "+formats[asset.kind];
        hash.setAttribute("aria-expanded",String(!code.hidden));
      });
      extras.append(hash,code);
    }
  }
  const userPlatform=navigator.userAgentData?.platform || navigator.platform;
  os(/win/i.test(userPlatform)?"windows":/linux/i.test(userPlatform)?"linux":"mac");
  all("[data-os]").forEach(b=>b.addEventListener("click",()=>os(b.dataset.os)));
  function closeMenus(except) {
    for (const menu of all(".release details[open]")) if(!menu.contains(except))menu.open=false;
  }
  const search=$("#search-guides");
  let matches=[],limit=6;
  const normalize = text => text.normalize("NFKD").toLowerCase().replace(/[\u0300-\u036f]/g,"").replace(/[^\p{L}\p{N}]+/gu," ").trim();
  const index=data.topics.map(([key,id,name,description])=>{
    const keyText=normalize(title(key)+" "+key);
    return {key,id,name,description,label:normalize(name),text:normalize(name+" "+description+" "+keyText+" "+id+" "+data.terms[key+"/"+id])};
  });
  function renderResults() {
    const list=$("#topic-list");
    const count=matches.length;
    $("#results-label").textContent=count ? "Showing "+Math.min(limit,count)+" of "+count+(count===1?" guide topic":" guide topics") : "No matching topics. Try a tool name or browse the manuals below.";
    list.replaceChildren(...matches.slice(0,limit).map(({key,id,name,description})=>{
      const li=node("li"), link=anchor("",guide(key)+"#"+encodeURIComponent(id));
      const img=node("img");img.alt="";img.src="assets/"+key+".png";
      link.append(img,node("span",title(key)),node("b",name));
      if(description) link.append(node("p",description));
      li.append(link);return li;
    }));
    $("#more-topics").hidden=count<=limit;
  }
  function findGuide() {
    const inputText=normalize(search.value);
    const question = /^(?:(?:how|where) (?:can|do|should) i |how to |can i )(?:do |make |use )?/;
    const query = inputText.replace(question, '').split(' ').filter(w=>!['a','an','the'].includes(w)).join(' ') || inputText;
    $("#results").hidden=!query;
    if(!query)return;
    const terms=query.split(" ");
    const rank=t=>Number(question.test(inputText) && t.id.startsWith('mac-ask-') && terms.every(w=>t.label.includes(w)))*12+Number(t.label===query)*20+Number(t.label.includes(query))*7+Number(t.text.includes(query))*2+terms.filter(term=>t.label.includes(term)).length;
    matches=index.filter(t=>terms.every(term=>t.text.includes(term))).sort((a,b)=>rank(b)-rank(a));
    limit=6;
    renderResults();
  }
  search.addEventListener("input",findGuide);
  search.addEventListener("keydown",e=>{
    if (e.key==="Enter" && !$("#results").hidden) $("#topic-list a")?.click();
  });
  $("#more-topics").addEventListener("click",()=>{
    const old=limit;limit+=8;renderResults();
    $("#topic-list").children[old]?.querySelector("a")?.focus();
  });
  const nav=$("#nav"), toggle=$(".navtoggle");
  function menu(open) {
    nav.classList.toggle("open",open);
    toggle.setAttribute("aria-expanded",String(open));
    toggle.setAttribute("aria-label",open?"Close menu":"Open menu");
    toggle.querySelector("use").setAttribute("href",open?"#close":"#menu");
  }
  toggle.addEventListener("click",()=>menu(!nav.classList.contains("open")));
  document.addEventListener("click",e=>{
    if(!toggle.contains(e.target))menu(false);
    closeMenus(e.target);
  });
  document.addEventListener("focusin",e=>{
    if(!$(".mast").contains(e.target))menu(false);
    closeMenus(e.target);
  });
  document.addEventListener("keydown",e=>{
    if ($("dialog[open]")||e.isComposing||e.ctrlKey||e.metaKey||e.altKey)return;
    if (e.key==="/" && !e.target.matches("input,textarea")) {
      e.preventDefault();search.focus();search.scrollIntoView({block:"center"});
    }
    if (e.key==="Escape"){
      if(nav.classList.contains("open")){menu(false);toggle.focus()}
      const open=$(".release details[open]");
      if(open){open.open=false;open.querySelector("summary").focus()}
    }
  });
  function route() {
    const hash=location.hash.slice(1);
    if (hash==="source")$("#source").open=true;
    const app=hash.match(/^app-(audio|image|vector|video)$/)?.[1];
    if (app) {
      chooseEditor(app);
      const anchor=innerWidth<=800?$("#studio"):$("#apps");
      anchor.scrollIntoView({block:"start",behavior:motion.matches?"instant":"smooth"});
    }
  }
  all(".rail a").forEach(a=>a.addEventListener("click",()=>{if(location.hash===a.hash)route()}));
  chooseEditor("video");
  addEventListener("hashchange",route);
  addEventListener("pageshow",findGuide);
  route();
  if("IntersectionObserver" in window && !motion.matches) {
    document.body.classList.add("enhanced");
    const reveal=new IntersectionObserver(entries=>{
      for(const item of entries) if (item.isIntersecting) {
        item.target.classList.remove("upcoming");
        reveal.unobserve(item.target);
      }
    },{rootMargin:"70px 0px"});
    for(const block of all(".showcase,.hub-main,.handoff,.heading,.shelves")){
      if(block.getBoundingClientRect().top>innerHeight) {
        block.classList.add("upcoming");
        reveal.observe(block);
        block.addEventListener("focusin",()=>block.classList.remove("upcoming"),{once:true});
      }
    }
  }
})();
