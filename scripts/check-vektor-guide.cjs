// SPDX-License-Identifier: GPL-3.0-or-later
// Route only these in-memory operations to the real SVG engine. A help action
// must never call the agent bridge, run an edit or open files.
const {checkEditor,assert}=require('./guide-editor.cjs');
const path=require('node:path');
const {pathToFileURL}=require('node:url');
const studio=path.resolve(process.argv[2],'studio');
const engine=name=>import(pathToFileURL(path.join(studio,'engine',name+'.mjs')));
let session, reject=true;
const calls=[];

checkEditor(path.join(studio,'desktop'),'dist',async page=>{
  const {Session}=await engine('session');
  session=new Session('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300">'+
    '<rect id="box" width="117" height="95" x="30" y="45" fill="#22aabb"/>'+
    '<text id="copy" x="8" y="258" font-size="22">Practice words</text>'+
    '<circle id="disc" cx="190" cy="190" r="60" fill="#cb2968"/></svg>');
  await page.exposeFunction('svgSession',request=>{
    calls.push(request.op);
    if(request.op==='edit') {
      assert.equal(request.edits.length,1);
      assert.equal(request.edits[0].type,'group');
      if(reject) { reject=false; throw Error('Try the group again') }
    } else assert(['state','select','new'].includes(request.op),request.op);
    return {...session.handle(request),mode:'off',activity:[],tools:[],mcpConfig:'{}'};
  });
  await page.addInitScript(()=>{
    window.__TAURI_INTERNALS__={invoke:async(cmd,{request})=>{
      if(cmd==='guide_query')return window.lookupGuide(request);
      if(cmd==='hub_help')throw Error('Offline');
      if(cmd==='studio')return window.svgSession(request);
      throw Error('Unexpected bridge request: '+cmd);
    }};
  });
},async({page,card,chat,ask,show,action,pointsAt,snap,queries})=>{
  const control=id=>page.locator('[data-guide='+id+']');
  const button=control('help');
  await button.click();
  const document=session.identity;
  const revision=session.revision;
  const input=chat.getByRole('textbox',{name:'Ask a question'});
  await input.click();
  await page.keyboard.press('Control+s');
  await ask('how do I draw curves?');
  await show();
  await pointsAt('[data-guide=pen]','draw curves starts with Pen');
  await action('Done');
  await button.click();
  await input.fill('How do I use global colors?');
  await chat.getByRole('button',{name:'Ask',exact:true}).click();
  await chat.getByText('Editor manual',{exact:true}).waitFor();
  assert.equal(await chat.getByRole('button',{name:'Show me',exact:true}).count(),0);
  await chat.getByText('Global colors',{exact:true}).waitFor();
  await ask('How do I import a PDF?');
  await show();
  await pointsAt('[data-guide=save]','protect existing drawing first');
  await action('Next');
  await pointsAt('[data-guide=pdf-open]','PDF input options, separate from Export');
  await action('Next');
  await pointsAt('[data-guide=place]','Place keeps the current drawing');
  await action('Done');
  await button.click();
  await ask('How do I change the color of a shape?');
  await show();
  await pointsAt('[data-guide=layers]','choose in Layers');
  await action('Next');
  await card.getByText('Get ready',{exact:true}).waitFor();
  await pointsAt('[data-guide=layers]','empty selection blocks painting');
  await snap('vektor-layers');
  assert(calls.every(op=>op==='state'));
  await page.locator('.nv-layer-name').first().click();
  await pointsAt('[data-guide=fill]','selection now leads to Fill');
  await snap('vektor-fill');
  await action('Done');
  assert.equal(session.revision,revision);
  assert.equal(session.current.selected.length,1);

  await button.click();
  await ask('how do I do a gradient');
  await show();
  await pointsAt('[data-guide=layers]','gradient starts by selecting a shape');
  await action('Next');
  await pointsAt('[data-guide=fill]','gradient targets the fill');
  await action('Next');
  await pointsAt('[data-guide=gradient]','linear and radial gradient buttons');
  await action('Done');
  await button.click();
  await ask('How do I draw a rectangle?');
  await show();
  await pointsAt('[data-guide=rect]','Rectangle tool');
  await action('Next');
  await card.getByText('Get ready',{exact:true}).waitFor();
  assert.equal(await control('select').getAttribute('class'),'active');
  await control('rect').click();
  await pointsAt('[data-guide=canvas]','drawing surface after choosing tool');
  await snap('vektor-canvas');
  assert.equal(session.revision,revision);
  assert.equal(session.identity,document);
  assert.deepEqual(calls.filter(op=>op!=='state'),['select']);
  assert(!JSON.stringify(queries).includes(document));
  await action('Done');
  await button.click();
  await ask('How can I group two objects?');
  await show();
  await action('Next');
  await card.getByText('Get ready',{exact:true}).waitFor();
  await page.locator('.nv-layer-name').last().click({modifiers:['Shift']});
  await pointsAt('[data-guide=group]','pair enables Group');
  await control('group').click();
  await page.locator('.nv-banner').waitFor();
  assert.equal(session.revision,revision);
  await pointsAt('[data-guide=group]','a failed group leaves the step open');
  await control('group').click();
  await pointsAt('[data-guide=select]','successful group advances even when the pair is consumed');
  assert.equal(session.revision,revision+1);
  assert.equal(session.current.selected.length,1);
  await action('Done');
  await button.click();
  await ask('Can I fix a spelling mistake?');
  await show();
  await action('Next');
  await card.getByText('Get ready',{exact:true}).waitFor();
  await pointsAt('[data-guide=layers]','an existing label is required');
  await page.locator('.nv-layer-name[title^="text "]').first().click();
  await pointsAt('[data-guide=edit-copy]','correct an existing label without creating another one');
  await action('Stuck?');
  assert((await card.innerText()).includes('paths or part of a picture'));
  assert.equal(session.revision,revision+1);
  assert(!JSON.stringify(queries).includes('Practice words'));
  await control('new').click();
  await card.waitFor({state:'hidden'});
  assert.notEqual(session.identity,document);
  await button.click();
  assert(!(await chat.textContent()).includes('How do I draw a rectangle?'));
  assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth>innerWidth),false);
  console.log('PASS modal shortcut, local flags, no unsolicited edit, reset on new document');
},{width:1000,height:700}).catch(e=>{console.error(e);process.exitCode=1});
