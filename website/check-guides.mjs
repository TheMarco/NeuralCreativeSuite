import assert from 'node:assert/strict';
export async function checkGuides({page,url,open,img,widthCheck,engine}){
  const get=(key,suffix='')=>new URL("guides/"+key+"/"+(key==='hub'?"":"manual/")+"index.html"+suffix,url).href;
  const keys = [
    ["video","neural-hub","Mix and export stems","mix"],
    ["vector","neural-hub","Image Trace","image-trace"],
    ["image","neural-hub","Index A–Z","index-az"],
    ["audio","neural-hub","First session","first-session"],
    ["hub","connect","Add your own MCP server","custom"]
  ];
  const settle=()=>page.evaluate(()=>new Promise(done=>requestAnimationFrame(()=>requestAnimationFrame(done))));
  const at=async (id)=>{
    await page.waitForFunction(id=>{
      const target=document.getElementById(id);
      if(!target||target.closest('[hidden]')||decodeURIComponent(location.hash.slice(1))!==id)return false;
      const header=document.querySelector('header').getBoundingClientRect().bottom;
      const y=target.getBoundingClientRect().top;
      return y>=header-4 && y<innerHeight-8;
    },id,{timeout:2600}).catch(async err=>{
      const reason = await page.evaluate(id=>{
        const e=document.getElementById(id);
        return {id,hash:location.hash,y:e?.getBoundingClientRect().top,header:document.querySelector("header")?.getBoundingClientRect().bottom,hidden:e?.closest("[hidden]")?.tagName,scrollY};
      },id);
      await img('missed-'+id);
      throw new Error(JSON.stringify(reason)+" "+err.message);
    });
  };
  for(const [key,id,term,result] of keys){
    console.log(engine,"reading",key);
    await page.setViewportSize({width:1320,height:885});
    await open(get(key));
    await settle();
    assert.equal(await page.locator('.bar').count(),1);
    assert.equal(await page.locator('.nav .guides a').count(),6);
    assert.equal(await page.locator('#manual-topics a').count(),await page.locator('article > section').count());
    assert(await page.locator('img.manual-art').evaluate(el=>el.complete && el.naturalWidth>900));
    assert(await page.isVisible('#manual-query'));
    assert(await page.isVisible('#manual-topics a:first-child'));
    assert(await page.locator('#manual-topics [aria-current=true]').count()===1);
    if(engine==='chrome')await img('reader-'+key);
    await widthCheck(key+' desktop');
    await page.click('.appearance');
    assert(await page.locator('html[data-light]').count()===1);
    if(key==='image'&&engine==='chrome')await img('reader-light');
    await page.click('.appearance');
    assert.equal(await page.locator('html[data-light]').count(),0);
    await page.click('.guides summary');
    assert(await page.isVisible('.guides .all'));
    await page.keyboard.press('Escape');
    assert(!await page.isVisible('.guides .all'));
    await page.keyboard.press('/');
    assert(await page.evaluate(()=>document.activeElement.id==='manual-query'));
    await page.fill('#manual-query','abracadabra-nothing-matches-qq');
    assert.equal(await page.locator('#matches a').count(),0);
    const questions = {
      vector: [['how do I draw curves?', 'pen'], ['how do I do a gradient', 'gradient']],
      image: [['How do I rotate an image?', 'rotate']],
      audio: [['How do I fade out?', 'fade']]
    };
    for (const [question, id] of questions[key] || []) {
      await page.fill('#manual-query',question);
      assert.equal(await page.locator('#matches a').first().getAttribute('href'),'#mac-ask-'+id);
    }
    await page.fill('#manual-query',term);
    assert.equal(await page.locator('#matches a').first().getAttribute('href'),'#'+result);
    await page.keyboard.press("Enter");
    await at(result);
    await page.locator("#manual-query").press('Escape');
    assert.equal(await page.locator('#manual-query').inputValue(),'');
    const shot=page.locator('article .enlarge').first();
    if(await shot.count()){
      await shot.click();
      await page.locator('#zoom[open] img').evaluate(el=>el.decode());
      await page.keyboard.press('Escape');
      await page.waitForSelector('#zoom[open]',{state:'hidden'});
    }
    if(key==='image'){
      assert(await page.locator('dl.index dt a').count() >= 283);
      const term=page.locator('dl.index dt a').first();
      const fragment=await term.getAttribute('href');
      await term.click(); await at(fragment.slice(1));
      assert.equal(await page.locator('article figure img').count()>=27,true);
    }
    if(key==='vector'){
      const para=page.locator('#image-trace-1');
      assert.equal(await para.count(),1);
      await page.evaluate(()=>{location.hash='image-trace-1'});
      await at('image-trace-1');
    }
    if(key==='hub')assert.equal(await page.locator('article .providers li').count(),15);
    for(const w of [1101,901,768,390,320]){
      await page.setViewportSize({width:w,height:845});
      await page.evaluate(()=>scrollTo(0,0)); await settle();
      await widthCheck(key+' '+w);
      const issues=await page.evaluate(()=>{
        const outside=[];
        for(const el of document.querySelectorAll('.bar .nav>*,.doc-hero h1, .doc-hero .actions a, article h2, article h3,#manual-query,.platform-choice [role=group]')){
          if(!el.getClientRects().length)continue;
          const r=el.getBoundingClientRect();
          if(r.right>window.innerWidth+1||r.left< -1||el.scrollWidth>el.clientWidth+2)outside.push(el.textContent.slice(0,50));
        }
        return outside;
      });
      assert.deepEqual(issues,[],key+' content overflow at '+w+' '+JSON.stringify(issues));
      if(engine==='chrome' && (w===390 || w===901))await img('manual-'+key+'-'+w);
    }
    await page.setViewportSize({width:390,height:844});
    await page.click('button.mobile');
    assert(await page.isVisible('#navigation'));
    await page.click('.guides summary');
    assert(await page.isVisible('.guides .all'));
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    assert(!await page.isVisible('#navigation'));
    await page.click('.topic-toggle');
    const label=page.locator('#manual-topics a:visible').nth(1);
    const jump=await label.getAttribute('href');
    await label.click();
    await at(jump.slice(1));
    assert(!await page.isVisible('#manual-topics'));
    await open(get(key,'#'+id));
    await at(id);
    await widthCheck(key+' phone jump');
    if(engine==='chrome')await img('topic-'+key);
    if(key!=='hub'){
      const link=await page.locator('article .to-hub a').first().evaluate(a=>a.href);
      assert.equal(link,get('hub','#connect'));
    }
  }
  await page.setViewportSize({width:1320,height:885});
  console.log(engine,'switching Audacity editions');
  await open(get('audio','?platform=mac#agent-hub'));
  await at('agent-hub');
  assert(!await page.isVisible('#desktop-mcp'));
  for(const [platform,heading] of [['desktop','desktop-mcp'],['mac','agent-hub'],['both','agent-hub']]){
    await page.click('[data-show="'+platform+'"]');
    await at(heading);
    await page.waitForSelector('[data-show="'+platform+'"][aria-pressed=true]');
    assert.equal(new URL(page.url()).searchParams.get('platform'),platform);
    assert.equal(await page.isVisible('#install'),platform!=='desktop');
    assert.equal(await page.isVisible('#desktop'),platform!=='mac');
    if(platform==='desktop'&&engine==='chrome')await img('reader-edition');
  }
  await open(get('audio','?platform=mac#desktop'));
  await at('desktop');
  assert(await page.isVisible('[data-show=desktop][aria-pressed=true]'));
  await page.click('[data-show=mac]');
  await at('install');
  assert(!await page.isVisible('#desktop'));
  await page.fill('#manual-query','Connect an assistant on Windows and Linux');
  assert.equal(await page.locator('#matches [href="#desktop-mcp"]').count(),0);
  await page.locator('#manual-query').press('Escape');
  await page.click('.guides summary');
  await page.locator('.guides a[href*="/hub/"]').click();
  await page.waitForURL(get('hub'));
  await page.waitForSelector('#manual-query');
  await page.click('.suite-logo');
  await page.waitForSelector('#intro');
}
