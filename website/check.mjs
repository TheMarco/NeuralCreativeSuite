import {checkGuides} from './check-guides.mjs';
import {createRequire} from 'node:module';
import {pathToFileURL} from 'node:url';
import path from 'node:path';
import os from 'node:os';
import fs from 'node:fs';
import assert from 'node:assert/strict';
const { chromium, webkit, firefox } = createRequire(import.meta.url)(process.env.SUITE_PLAYWRIGHT || 'playwright-core');
const directory=process.env.SUITE_DIR||path.resolve("target/site");
const out=process.env.SHOTS||path.resolve("target/site-check");
const url=pathToFileURL(path.join(directory,"index.html")).href;
fs.mkdirSync(out,{recursive:true});
const check=async(engine,browser)=>{
  const errors=[];
  const page=await browser.newPage({viewport:{width:1440,height:960},reducedMotion:"reduce",deviceScaleFactor:1});
  page.setDefaultTimeout(6500);
  page.on('pageerror',e=>errors.push(["script",e.message.slice(0,240)]));
  page.on('console',m=>{if(m.type()==="error")errors.push(["console",m.text().slice(0,210)])});
  page.on('requestfailed',req=>{if(!req.failure()?.errorText?.includes("ERR_ABORTED"))errors.push(["resource",req.url().replace(directory,''),req.failure()?.errorText])});
  await page.route(/^https?:\/\//,r=>{errors.push(["external",r.request().url()]);return r.abort()});
  const img=(name,opts={})=>page.screenshot({path:path.join(out,engine+"-"+name+".png"),...opts});
  const open=async(u)=>{
    await page.goto(u,{waitUntil:"load"});
    await page.evaluate(async () => {
      await document.fonts.ready;
      // Finish local images before navigating away, including offscreen manual chapters.
      const images = Array.from(document.images).filter(i=>i.hasAttribute("src"));
      for(const i of images) i.loading="eager";
      await Promise.all(images.map(async i=>{
        await i.decode();
        if (!i.naturalWidth) throw new Error("Image failed to decode "+i.src);
      }));
    });
  };
  const widthCheck=async info=>{
    const [width,viewport]=await page.evaluate(()=>[document.documentElement.scrollWidth,innerWidth]);
    if (width>viewport+1)errors.push([info,width,viewport]);
  };
  const ready=async()=>page.evaluate(async()=>{await document.fonts.ready; await Promise.all(Array.from(document.querySelectorAll("img")).filter(i=>i.loading!=="lazy").map(i=>i.decode().catch(()=>null)))});
  try {
    if(!process.env.GUIDES_ONLY){
    await open(url);
    await ready();
    await img("cover");
    await widthCheck("desktop");
    const film = await page.locator("#film-dialog").count();
    if (film) {
      assert.equal(await page.locator("video").count(),0,"No player until the visitor presses Play");
      assert.equal(await page.locator(".watch").getAttribute("href"),"film.html");
      assert(await page.evaluate(()=>document.querySelector("#film-dialog template").content.querySelector("video").controls));
    }
    for (const w of [1280,1024,833,768,430,390,375,320]){
      await page.setViewportSize({width:w,height:w>750?850:844});
      await widthCheck("viewport "+w);
      if (film) await page.locator(".lens").click({trial:true});
      if ([1024,833,390].includes(w)&&engine==="chrome")await img("width-"+w);
      if(w===390){
        await page.click(".navtoggle");
        assert(await page.isVisible("#nav"));
        await page.click("#nav [href='#hub']");
        assert(!await page.isVisible("#nav"));
        await page.keyboard.press('Escape');
        await page.click(".provider-list summary");
        assert.equal(await page.locator("#providers li").count(),15);
        await page.click(".provider-list summary");
        await page.click("[data-os=windows]");
        await page.click(".release[data-release=audio] summary");
        await page.click(".release[data-release=audio] .extras button");
        assert.equal((await page.locator("[data-release=audio] code").textContent()).length,64);
        await page.keyboard.press("Escape");
        assert.equal(await page.locator(".release details[open]").count(),0);
        await page.evaluate(()=>scrollTo(0,0));
      }
    }
    await page.setViewportSize({width:1320,height:885});
    await open(url);
    for(const key of ["video","vector","image","audio"]){
      await page.click(".rail [data-app="+key+"]");
      await page.waitForFunction(k=>document.querySelector(".rail [aria-current]")?.dataset.app===k,key);
      assert.equal(await page.locator("#tour-get").getAttribute("href"),
        (await page.locator("#mac-start").isVisible())?"#download-"+key:"#downloads");
      for(let i=0;i<3;i++){
        await page.locator(".tour-options button").nth(i).click();
        await page.locator("#workspace").evaluate(el=>el.decode());
        if (engine==='chrome' && i===0) {
          await page.evaluate(()=>document.getElementById('apps').scrollIntoView());
          await img("editor-"+key);
        }
        await page.click("#enlarge");
        assert(await page.isVisible("#gallery"));
        await page.keyboard.press("Escape");
        assert(!await page.isVisible("#gallery"));
      }
    }
    for(const os of ["mac","windows","linux"]){
      await page.click("[data-os="+os+"]");
      let list=await page.locator(".release .package").evaluateAll(links=>links.map(l=>l.href));
      assert.equal(list.length,4);
      assert.equal(await page.isVisible("#mac-start"),os==="mac");
      assert.equal(await page.locator("#tour-get").getAttribute("href"),os==="mac"?"#download-audio":"#downloads");
      for(const key of ["video","audio"]) {
        await page.click(".rail [data-app="+key+"]");
        await page.waitForFunction(k=>document.querySelector(".rail [aria-current]")?.dataset.app===k,key);
        assert.equal(await page.locator("#tour-get").getAttribute("href"),os==="mac"?"#download-"+key:"#downloads");
      }
      assert.equal(await page.isVisible("#desktop-start"),os!=="mac");
      assert.equal(await page.isVisible("#standalone-note"),os!=="mac");
      for(const [platform,file] of [["windows","Windows-x64.zip"],["linux","Linux-x64.tar.gz"]]) {
        const kit=page.locator("#"+platform+"-kit");
        assert.equal(await kit.isVisible(),os===platform);
        assert.equal(await kit.getAttribute("href"),
          "https://github.com/TheMarco/NeuralCreativeSuite/releases/download/desktop-v0.2.5/Neural-Creative-Suite-0.2.5-"+file);
      }
      if(os!=="mac"){
        await widthCheck(os+" downloads");
        if(engine==="chrome") {
          await page.locator("#downloads").scrollIntoViewIfNeeded();
          await img("download-"+os);
        }
      }
      if(os==="mac"){
        const base="https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.6/";
        assert.equal(await page.getAttribute("#get-hub","href"),base+"Install-Neural-Hub-0.2.0-macOS-arm64.zip");
        assert.equal(await page.getAttribute("#get-kit","href"),base+"Neural-Creative-Suite-0.2.6-macOS-arm64.zip");
        assert(list.every(h=>h.startsWith(base+"Install-") && h.endsWith("-macOS-arm64.zip")));
      }else{
        assert(list.every(h=>h.startsWith("https://github.com/TheMarco/") && (os==="windows"?/\.(exe|zip)$/:/\.deb$/).test(h)));
      }
      if(engine==="chrome"&&os==="mac"){
        for(const id of ["hub","downloads","guides","faq"]){
          await page.evaluate(id=>document.getElementById(id).scrollIntoView(),id);
          await img(id);
        }
      }
    }
    await page.click(".download-note a");
    await page.waitForSelector("#source[open]");
    await page.keyboard.press("/");
    assert(await page.evaluate(()=>document.activeElement.id==="search-guides"));
    for(const term of ["SVG","recording","color card","MCP","Neural Hub"]){
      await page.fill("#search-guides",term);
      assert(await page.locator("#topic-list li").count()>0,term);
    }
    if(engine==="chrome")await img("find");
    for (const [text,id] of [["how do I draw curves?","pen"],["how do I do a gradient","gradient"]]) {
      await page.fill("#search-guides",text);
      assert(await page.locator('#topic-list a[href$="/vector/manual/index.html#mac-ask-'+id+'"]').isVisible(),text);
    }
    await page.fill("#search-guides","LFM3");
    const localHelp = page.locator('#topic-list a[href$="/hub/index.html#local-ai"]');
    assert(await localHelp.isVisible());
    await localHelp.click();
    await page.waitForSelector("#local-ai");
    assert.match(await page.innerText("#local-ai"), /Use local AI/);
    assert.doesNotMatch(await page.innerText("#connect"), /1\.1 GB/);
    await open(url);
    await page.fill("#search-guides","zzzzqzzqq");
    assert.equal(await page.locator("#topic-list li").count(),0);
    await page.fill("#search-guides","color card");
    await page.locator('#topic-list a[href*="/image/"]').first().click();
    await page.waitForSelector("#sec-neural-hub");
    }
    await checkGuides({page,url,open,img,widthCheck,engine});
    await page.setViewportSize({width:1360,height:900});
    await open(url);
    await page.locator(".thanks a").scrollIntoViewIfNeeded();
    if(engine==="chrome")await img("thanks");
    await page.locator(".thanks a").click();
    await page.waitForSelector("#find-credit");
    await ready();
    await widthCheck("credits");
    if(engine==="chrome")await img("credits");
    await page.fill("#find-credit","artcraft");
    assert(await page.isVisible("#artcraft"));
    assert(!(await page.isVisible("#models")));
    await page.fill("#find-credit","LFM3");
    for (const app of ["video","image","audio","vector","hub"]) {
      await page.selectOption("#credit-app",app);
      assert(await page.isVisible('#models a[href$="LFM-Open-License-v1.0.txt"]'));
    }
    await page.selectOption("#credit-app","");
    await page.fill("#find-credit","Alexandre Defossez");
    assert(await page.isVisible("#models .research p[data-app='audio']"));
    await page.fill("#find-credit","DPDFNet");
    assert.equal(await page.locator(".model-grid li:visible").count(),2);
    await page.selectOption("#credit-app","video");
    assert.match(await page.textContent("#credit-status"), /No credits/);
    await page.fill("#find-credit","depth anything");
    assert.equal(await page.locator(".model-grid li:visible").count(),1);
    await page.fill("#find-credit","HarfBuzz");
    const shaping = page.locator('#libraries li:visible').filter({hasText:"HarfBuzz"});
    assert.match(await shaping.first().textContent(),/NeuralChroma.*OVP Studio/);
    await page.selectOption("#credit-app","audio");
    assert.equal(await shaping.count(),0);
    await page.fill("#find-credit","WavPack");
    assert(await page.locator('#libraries li:visible a[href="https://github.com/dbry/WavPack"]').isVisible());
    await page.fill("#find-credit","Mazzoni");
    assert(await page.locator("#people details[open] b").filter({hasText:"Dominic Mazzoni"}).first().isVisible());
    await page.fill("#find-credit","LFM3");
    const sharedHelp = page.locator("#models .research p").filter({hasText:"LFM3-1.7B"});
    for (const key of ["hub","image","vector","video","audio"]) {
      await page.selectOption("#credit-app",key);
      assert(await sharedHelp.isVisible(), "Missing shared help attribution for "+key);
    }
    await page.fill("#find-credit","missing-credit-zzzzz");
    await page.click(".credit-search button");
    await page.waitForSelector("#foundations");
    assert.equal(await page.inputValue("#credit-app"),"");
    for (const w of [832,390,320]) {
      await page.setViewportSize({width:w,height:844});
      await widthCheck("credits "+w);
      if(w===390 && engine==="chrome"){
        await page.evaluate(()=>scrollTo(0,0));
        await img("credits-mobile");
      }
    }
    await page.fill("#find-credit","serde");
    const matches = page.locator("#libraries details[open] li:not([hidden])");
    await matches.first().waitFor({state:"visible"});
    assert((await matches.locator("b").allTextContents()).includes("serde"));
    await widthCheck("credit directory");
    await page.click(".wordmark");
    await page.waitForSelector("#intro");
    console.log(engine,process.env.GUIDES_ONLY?"Manual and credit checks passed.":"Homepage, downloads, 12 workspace views, provider list, global search, five manuals and credit checks passed.");
  } finally {
    fs.writeFileSync(path.join(out,engine+"-errors.json"),JSON.stringify(errors,null,2));
    if(errors.length)console.log(engine,errors.slice(0,5),errors.length);
    await page.close();
  }
  assert.equal(errors.length,0,engine+" console, link or layout errors");
};
for(const name of process.argv.slice(2).length?process.argv.slice(2):["chrome","webkit"]){
 let browser;
 try{
  browser=await ({chrome:chromium,webkit,firefox})[name].launch(name==="chrome"?{channel:"chrome",headless:true}:{headless:true});
  await check(name,browser);
 }catch(e){console.error(name,e.stack.slice(0,1000));process.exitCode=1}
 finally{if(browser)await browser.close()}
}
