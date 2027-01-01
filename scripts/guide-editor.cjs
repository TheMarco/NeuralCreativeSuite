// SPDX-License-Identifier: GPL-3.0-or-later
// A fresh browser with no profile, network or app privileges. Serve built assets
// from memory and let the real SDK answer guide queries. Each host supplies
// only its own fake project state and a short interaction sequence.
const {chromium,webkit}=require('playwright-core');
const {execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');

const lookup=String.raw`
import ctypes as c, json, sys
from pathlib import Path
lib = c.CDLL(sys.argv[1])
lib.hub_help_manual.restype = c.c_void_p
lib.hub_help_manual.argtypes = [c.c_char_p] * 3
lib.hub_string_free.argtypes = [c.c_void_p]
lib.hub_string_free.restype = None
files = Path(sys.argv[2])
p = lib.hub_help_manual((files/'host.json').read_bytes(), (files/'book.json').read_bytes(),sys.stdin.buffer.read())
if not p: raise RuntimeError('Missing reply')
try: sys.stdout.buffer.write(c.string_at(p))
finally: lib.hub_string_free(p)
`;

async function checkEditor(desktop, folder, setup, exercise, viewport={width:1380,height:824}) {
  const library=path.resolve(__dirname,'../target/debug',
    process.platform==='darwin'?'libhub_client.dylib':process.platform==='win32'?'hub_client.dll':'libhub_client.so');
  const files=fs.realpathSync(path.join(desktop,folder));
  const manual=path.join(desktop,'src-tauri/help');
  const browser=process.env.GUIDE_WEBKIT?await webkit.launch():
    await chromium.launch({executablePath:process.env.CHROME});
  const errors=[],queries=[];
  try {
    const page=await browser.newPage({viewport,colorScheme:'dark'});
    page.setDefaultTimeout(6500);
    page.on('pageerror',e=>errors.push(e.message));
    await page.route('**/*',async route=>{
      const url=new URL(route.request().url());
      if(url.origin!=='http://localhost')return route.abort();
      let file;
      try{file=fs.realpathSync(path.join(files,decodeURIComponent(url.pathname==='/'?'index.html':url.pathname)))}
      catch{return route.abort()}
      if(!file.startsWith(files+path.sep)||!fs.statSync(file).isFile())return route.abort();
      return route.fulfill({path:file});
    });
    await page.exposeFunction('lookupGuide',request=>{
      queries.push(request);
      const reply=JSON.parse(execFileSync('python3',['-c',lookup,library,manual],{
        input:JSON.stringify(request),encoding:'utf8'
      }));
      assert(!reply.error,reply.error);
      return reply;
    });
    const snap=async name=>{
      if(process.env.GUIDE_SHOTS)await page.screenshot({path:path.join(process.env.GUIDE_SHOTS,name+'.png')});
    };
    const guide=page.locator('[data-neural-guide]');
    const chat=guide.locator('dialog'), card=guide.locator('aside'), ring=guide.locator('.ring');
    async function ask(question) {
      await chat.getByRole('textbox',{name:'Ask a question'}).fill(question);
      await chat.getByRole('button',{name:'Ask',exact:true}).click();
      await chat.getByRole('button',{name:'Show me',exact:true}).waitFor();
    }
    async function show() {
      await chat.getByRole('button',{name:'Show me',exact:true}).click();
      await card.waitFor();
    }
    const action=label=>card.getByRole('button',{name:label,exact:true}).click();
    async function pointsAt(locator,description) {
      await ring.waitFor();
      await page.waitForFunction(([expected])=>{
        const view=document.querySelector('[data-neural-guide]').shadowRoot;
        const el=document.querySelector(expected);
        if(!el) return false;
        const target=el.getBoundingClientRect();
        const box=view.querySelector('.ring').getBoundingClientRect();
        return box.width>0 && box.height>0 && Math.min(box.right,target.right)>Math.max(box.left,target.left)
          && Math.min(box.bottom,target.bottom)>Math.max(box.top,target.top);
      },[locator]);
      console.log('PASS '+description);
    }
    await setup(page);
    await page.goto('http://localhost/');
    try{
      await exercise({page,chat,card,guide,ring,ask,show,action,pointsAt,snap,queries});
      assert.equal(errors.length,0,errors.join('\n'));
      console.log('PASS '+path.basename(files)+' · '+queries.length+' manual lookups');
    }catch(e){
      await snap('guide-failure');
      console.error(errors,await guide.evaluate(el=>el.shadowRoot.querySelector('aside').textContent).catch(()=>''));
      throw e;
    }
  } finally { await browser.close() }
}
module.exports={checkEditor,assert};
