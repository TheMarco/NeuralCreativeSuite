"""Check the actual portable guide with Playwright with replies from the Rust library."""
import argparse
import ctypes
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("browser", help="path to Chromium, or the Playwright engine name webkit")
parser.add_argument("--snapshot", type=Path, help="optional screenshot of the active guide")
args = parser.parse_args()
fixture = root / "scripts/help-fixture"
host = (fixture / "host.json").read_bytes()
book = (fixture / "book.json").read_bytes()
name = {"darwin": "libhub_client.dylib", "win32": "hub_client.dll"}.get(sys.platform, "libhub_client.so")
lib = ctypes.CDLL(str(root / "target/debug" / name))
lib.hub_help_manual.restype = ctypes.c_void_p
lib.hub_help_manual.argtypes = [ctypes.c_char_p] * 3
lib.hub_string_free.argtypes = [ctypes.c_void_p]
lib.hub_string_free.restype = None


def reply(flags=(), **fields):
    request = {"scope": "fixture", "flags": list(flags), **fields}
    ptr = lib.hub_help_manual(host, book, json.dumps(request).encode())
    if not ptr:
        raise RuntimeError("No manual reply")
    try:
        result = json.loads(ctypes.string_at(ptr))
        if "error" in result:
            raise ValueError(result)
        return result
    finally:
        lib.hub_string_free(ptr)


q = "How do I make these words quieter?"
gain = reply(text=q)
steps = [reply(topic="gain", index=i) for i in range(2)]
ready = reply(["range"], topic="gain", index=1)
responses = {
    "How do I add reverb?": reply(text="How do I add reverb?"),
    "catalog": reply(catalog=True), q: gain, "gain0": steps[0], "gain1": steps[1], "gain1range": ready,
    "gain0range": reply(["range"], topic="gain", index=0),
    "That didn’t work": reply(["range"], text="That didn’t work", bookmark=ready["answer"]["bookmark"]),
    "Why this step?": reply(["range"], text="Why this step?", bookmark=ready["answer"]["bookmark"]),
    "zzxyzz": reply(text="zzxyzz"), "export0": reply(topic="export"),
    "readexport": reply(topic="export", browse=True)
}
test = r"""
(async()=>{
 const check=(ok,msg)=>{if(!ok)throw Error(msg)};
 const wait=()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>setTimeout(r,5))));
 const calls=[],reveals=[],manuals=[];
 let pause=false, enabled=false, fail=false, release, bookmark, pending=false;
 const guide=createGuide({
   editor:'Audio', reveal:target=>reveals.push(target),
   manual:async req=>{
     manuals.push(req);
     if (fail) {fail=false;throw Error('temporary outage')}
     if (req.bookmark) bookmark=req.bookmark;
     if (pause && req.text) await new Promise(r=>release=r);
     const key=req.catalog?'catalog':req.browse?'read'+req.topic:req.text??(req.topic+(req.index??0)+req.flags.join(''));
     const reply=structuredClone(responses[key]);
     if (reply.answer) reply.answer.bookmark.scope=req.scope;
     if (reply.reference) reply.reference.bookmark.scope=req.scope;
     return reply;
   },
   hub:async request=>{
     calls.push(request);
     if(request.action==='status') return {ready:true,enabled,installed:true,available:true,revision:'r'};
     if(request.action==='begin')return {ticket:'one'};
     if(request.action==='poll') return pending?{state:'pending'}:{state:'ready',choice:1};
     if(request.action==='access') {
       enabled=request.enabled; return {ready:true,enabled,installed:true,available:true,revision:'r'};
     }
   }
 });
 const host=document.querySelector('[data-neural-guide]'), view=host.shadowRoot;
 const find=s=>view.querySelector(s);
 const button=(label,region='dialog')=>Array.from(view.querySelectorAll(region+' button')).reverse()
   .find(b=>b.textContent===label);
 const click=async (label,region)=>{const el=button(label,region);
   check(el&&!el.disabled,'missing '+label+' '+find('.status').textContent);
   el.focus(); el.click(); await wait()};
 const ask=async text=>{
   const input=find('form input');input.value=text;input.dispatchEvent(new Event('input'));
   await click('Ask');
 };
 const card=find('aside'), dialog=find('dialog'), outline=find('.ring');
 const question='How do I make these words quieter?';
 const initial=[];
 new MutationObserver(()=>{
   const notice=Array.from(card.children).find(n=>n.textContent.includes('out of view'));
   if (notice && !card.hidden) initial.push({hidden:notice.hidden,left:card.style.left});
 }).observe(card,{childList:true});
 const doc='/Private/document-name.wav';
 guide.update(doc,[]); guide.open();await wait();
 check(dialog.open && view.activeElement===find('form input'),'focus');
 await ask('How do I add reverb?');
 check(find('article .source').textContent==='Editor manual' &&
   find('article .reading.active').textContent.includes('Add Room Return') && !button('Show me'),
   'read-only manual answer without fake navigation');
 guide.finish();guide.open();await wait();
 await click('Guides');
 const filter=find('input');filter.value='export';filter.dispatchEvent(new Event('input'));
 check(find('main').textContent.includes('Export')&&!find('main').textContent.includes('words'),'filter');
 await click('Back to chat');
 await ask(question);
 check(!calls.some(c=>c.action==='begin') && find('.reading').textContent.includes('Drag'),'manual first');
 await click('Show me');
 check(!dialog.open && !card.hidden && !outline.hidden && reveals.at(-1)==='wave','first step');
 check(initial.length===1 && initial[0].hidden && initial[0].left,'card positioned before measuring');
 const start=card.getBoundingClientRect(), beforeMove=manuals.length;
 check(!button('Move tip','aside').hidden,'large surface needs movable card');
 await click('Move tip','aside');
 const changed=card.getBoundingClientRect();
 check(Math.abs(changed.left-start.left)>=start.width && changed.bottom<=innerHeight &&
   changed.right<=innerWidth && !outline.hidden,'other corner in bounds');
 await click('Move tip','aside');
 check(card.getBoundingClientRect().left===start.left && manuals.length===beforeMove,
   'move back without changing guide state');
 guide.update(doc,['range']);await wait();
 check(view.activeElement===button('Move tip','aside'),'keep Move tip focus after same-step refresh');
 guide.update(doc,[]);await wait();
 guide.completed('unrelated');await wait();
 check(card.textContent.includes('Select the loud words'),'unrelated edit');
 guide.completed('wave');await wait();
 check(!card.hidden && card.textContent.includes('Get ready') && reveals.join()==='wave,wave','reveal same target');
 guide.update(doc,['range']);await wait();
 check(reveals.at(-1)==='volume' && !card.textContent.includes('Get ready'),'range becomes ready');
 check(button('Move tip','aside').hidden,'tip beside slider');
 check(card.contains(view.activeElement) && view.activeElement.matches('button:enabled:not([hidden])'),
   'restore visible action focus when Move tip disappears');
 const positioned=()=>{
   const area=card.getBoundingClientRect(), ring=outline.getBoundingClientRect();
   const element=document.querySelector('[data-guide=volume]').getBoundingClientRect();
   check(area.left>=0 && area.right<=innerWidth && area.top>=0 && area.bottom<=innerHeight,'card fits');
   check(!outline.hidden && ring.left<element.left && ring.right>element.right && ring.top<element.top && ring.bottom>element.bottom &&
     (area.right<ring.left || area.left>ring.right || area.bottom<ring.top || area.top>ring.bottom),'outline and placement');
 };
 positioned();
 document.documentElement.style.overflow='hidden';
 window.dispatchEvent(new Event('resize'));
 await wait(); positioned();
 check(document.body.clientHeight===0,'viewport overflow fixture');
 document.body.appendChild(document.createElement('div')).dispatchEvent(new Event('scroll'));
 check(!outline.hidden,'unrelated scroll must not disturb a guide');
 const panel=document.getElementById('panel');
 panel.scrollTop=78;panel.dispatchEvent(new Event('scroll'));await wait();
 check(outline.hidden && Array.from(card.children).some(n=>!n.hidden && n.textContent.includes('out of view')),'clipped control');
 panel.scrollTop=0;panel.dispatchEvent(new Event('scroll'));await wait();positioned();
 await click('Stuck?','aside');positioned();
 check(card.innerText.includes('Check the highlight'),'recovery next to selected control');
 await click('Why?','aside');positioned();
 check(!card.innerText.includes('Check the highlight'),'why replaces recovery');
 guide.update(doc);await wait();check(card.textContent.includes('Get ready'),'lost range');
 guide.update(doc,['range']);await wait();
 await click('Ask about this','aside');await ask('zzxyzz');
 check(button('Resume guide'),'resume after miss');
 fail=true;await click('Resume guide');
 check(dialog.open && find('.status').textContent.includes('find this step'),'failed resume stays open');
 await click('Resume guide');
 check(card.textContent.includes('Turn down'),'resumed on current step');
 await click('Ask about this','aside');await ask('zzxyzz');await ask('Why this step?');
 check(bookmark.index===1 && bookmark.scope===manuals.at(-1).scope && find('article:last-child').textContent.includes('Step 2'),'follow up bookmark');
 await click('That didn’t work');
 const advice=find('article:last-child');
 check(advice.innerText.includes('Check the highlight') && !advice.innerText.includes('Drag from the beginning'),'short recovery reply');
 advice.querySelector('details summary').click();await wait();
 await click('Show step 2');
 check(card.innerText.includes('Turn down'),'show a chosen step through the normal guide');
 await click('Ask about this','aside');
 await click('Local AI · Off');
 const enable=find('input[type=checkbox]'); enable.focus(); enable.click();await wait();
 check(enabled && view.activeElement===find('input[type=checkbox]'),'access focus');
 await click('Back to chat');
 guide.update(doc,[]);await ask(question);
 check(find('article:last-child .source')?.textContent.includes('LFM3'),'model highlight');
 const choice=calls.find(c=>c.action==='begin').selection;
 check(Object.keys(choice).sort().join()==='candidates,question' && choice.question===question,'limited selection');
 check(!JSON.stringify({calls,manuals}).includes(doc),'no document sent');
 await click('Show me');
 check(card.textContent.includes('Select the loud words'),'highlight never skips a step');
 await click('Ask about this','aside');
 pending=true;await ask(question);
 const scope=manuals.at(-1).scope;
 guide.update('different');await new Promise(r=>setTimeout(r,175));
 check(dialog.open&&!find('article') && calls.some(c=>c.action==='cancel'),'switch cancels pending model');
 pause=true;await ask(question);
 guide.update('third');release();await wait();
 check(!find('article') && find('form input').value==='' && manuals.at(-1).scope!==scope,'discard old document');
 pause=false; pending=false;
 await click('Guides');await click('Export a copy');check(manuals.at(-1).browse,'browse');await click('Show me');
 check(outline.hidden && card.textContent.includes('out of view'),'missing control');
 await click('Done','aside');
 check(!dialog.open && card.hidden && outline.hidden,'finish');
 guide.open();await wait();check(!find('article'),'cleared on close');
 await ask(question);await click('Show me');await click('Next','aside');
 guide.update('third',['range']); await wait(); positioned();
 if (!snapshot) {guide.dispose();check(!host.isConnected,'dispose');}
 document.title='PASS portable guide';
})().catch(e=>document.title='FAIL '+String(e)+' '+e.stack);
"""
with tempfile.TemporaryDirectory(prefix="hub-guide-") as folder:
    page = Path(folder) / "guide.html"
    sources = [(root / "bindings/web" / file).read_text() for file in ("localHelp.js", "guide.js")]
    body = re.sub(r"^import .+;$", "", "\n".join(sources), flags=re.M).replace("export ", "")
    page.write_text("""<!doctype html><meta charset="utf-8"><title>Pending</title>
      <body style="margin:0;overflow:hidden;background:#252936;color:white;font:16px system-ui">
      <main data-guide="wave" style="position:absolute;inset:20px;background:#343947;padding:12px">
      Waveform <section id="panel" style="position:absolute;right:24px;top:235px;height:52px;overflow:auto">
      <label data-guide="volume" style="display:flex;gap:8px">Gain <input type="range"></label>
      <div style="height:185px"></div></section></main><script>""" + body +
      "\nconst responses=" + json.dumps(responses) + ";\nconst snapshot=" +
      json.dumps(bool(args.snapshot)) + ";\n" + test + "</script>")
    # Real compositor frames are essential here. Browser virtual time can
    # advance all the watchdogs without delivering a single intersection.
    runner = r"""
const engine=require('playwright-core');
const [browser,pageURL,snapshot]=process.argv.slice(1);
(async()=>{
  const instance=browser==='webkit'
    ? await engine.webkit.launch()
    : await engine.chromium.launch({executablePath:browser});
  try{
    const page=await instance.newPage({viewport:{width:780,height:640},colorScheme:'dark'});
    page.on('pageerror',e=>{console.error(e);process.exitCode=1});
    await page.goto(pageURL);
    await page.waitForFunction(()=>document.title!=='Pending',undefined,{timeout:12000});
    const result=await page.title();
    console.log(result);
    if (snapshot) await page.screenshot({path:snapshot});
    if (result!=='PASS portable guide') process.exitCode=1;
  }finally{await instance.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
"""
    subprocess.run(["node", "-e", runner, args.browser, page.as_uri(),
                    str(args.snapshot.resolve()) if args.snapshot else ""], check=True, timeout=40)
