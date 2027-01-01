// SPDX-License-Identifier: GPL-3.0-or-later
const {checkEditor,assert}=require('./guide-editor.cjs');
const path=require('node:path');

async function setup(page) {
  await page.addInitScript(()=>{
    window.__TAURI__={
      window:{getCurrentWindow:()=>({onCloseRequested(){}})},
      core:{invoke:async (op,args)=>{
        if(op==='guide_query')return window.lookupGuide(args.request);
        if(op==='hub_help')throw Error('Offline');
        if(op==='get_update_preferences')return {autoCheck:false,autoInstall:false};
        if(op==='engine_available'||op==='mcp_enabled')return false;
        throw Error('Unexpected request '+op);
      }}
    };
  });
}

checkEditor(path.resolve(process.argv[2],'desktop'),'ui',setup,async({
  page,ask,show,action,pointsAt,snap,card,chat,queries
})=>{
  async function insert(sourceFX) {
    await page.evaluate(async effect=>{
      const {makeTrack, projectStream}=await import('/session.js');
      const {freeze}=await import('/source-fx.js');
      const {encodeWav}=await import('/wav.js');
      const audio=[new Float32Array(48000*7)];
      const original=makeTrack('Private recording',audio);
      const printed=freeze(original,[{name:'Fixture',id:'offline',bypass:false,params:{}}],audio);
      const parts=effect?Array.from(projectStream([printed]).parts):[encodeWav(audio,48000)];
      const transfer=new DataTransfer();
      transfer.items.add(new File(parts,'private.'+(effect?'asdp':'wav')));
      const input=document.querySelector('#files');
      input.files=transfer.files;
      input.dispatchEvent(new Event('change'));
    },sourceFX);
    await page.locator('#rows .clip.selected').first().waitFor();
  }
  async function selectWords() {
    const box=await page.locator('#rows .clip.selected').first().boundingBox();
    const x=box.x+42,y=box.y+box.height*0.67;
    await page.mouse.move(x,y);
    await page.mouse.down();
    await page.mouse.move(x+125,y,{steps:12});
    await page.mouse.up();
  }
  const launch=()=>page.locator('#ask-audio').click();
  await launch();
  await ask('How do I make these words quieter?');
  await show();
  await pointsAt('#add','empty session requires audio');
  await action('Stuck?');
  assert((await card.innerText()).includes('short recording'));
  await action('Hide tip');
  await insert(false);
  await pointsAt('#wave','importing audio keeps the guide open');
  await action('Done');
  await page.reload();
  await page.click('#demo');
  await page.locator('#rows .clip.selected').first().waitFor();
  await launch();
  await ask('How do I make these words quieter?');
  await show();
  await pointsAt('#wave','exact Waveform button');
  await page.click('#wave');
  await action('Next');
  await card.getByText('Select only those words',{exact:true}).waitFor();
  await action('Next');
  await card.getByText('Get ready',{exact:true}).waitFor();
  await pointsAt('.clip.selected','select a passage before gain');
  await selectWords();
  await pointsAt('.featured [data-ranges=gain]','range-only gain control');
  await snap('audio-gain');
  assert(await page.locator('#undo').isDisabled(),'guide changed audio');
  await page.locator('.featured [data-ranges=gain]').click();
  await page.getByRole('dialog').getByText('Cancel',{exact:true}).click();
  await pointsAt('.featured [data-ranges=gain]','cancel stays on gain');
  await page.locator('.featured [data-ranges=gain]').click();
  await page.locator('#range-db').fill('-3');
  await page.locator('#range-dialog [value=apply]').click();
  await pointsAt('#play','completed edit advances to listening');
  assert(await page.locator('#undo').isEnabled());
  await action('Ask about this');
  await chat.getByRole('button',{name:'Resume guide'}).waitFor();
  assert(!JSON.stringify(queries).includes('Midnight'));
  await snap('audio-followup');
  await chat.getByRole('button',{name:'Close help'}).click();
  await page.setViewportSize({width:940,height:605});
  await launch();
  await ask('How do I save my work?');
  await show();
  await pointsAt('#save','small window points to Save');
  assert.match(await card.innerText(),/Click Save/);
  await action('Done');
  await page.click('#multi');
  await launch();
  await ask('How do I turn down background music?');
  await show();
  await pointsAt('#multi','track mixing starts in Multitrack');
  await action('Next');
  await pointsAt('.clip.selected','choose a clip to mix');
  await action('Next');
  await pointsAt('#rows .featured .channel input[type=range]','selected track volume');
  await action('Done');
  await page.reload();
  await insert(true);
  await launch();
  await ask('How do I cut out a mistake?');
  await show();
  await page.click('#wave');
  await action('Next');
  await pointsAt('.clip.selected','cut follows current clip');
  await selectWords();
  await action('Next');
  await pointsAt('#inspect','Source FX directs user to track inspector before Delete');
  assert.match(await card.innerText(),/Save a project copy/);
  await page.click('#inspect');
  await pointsAt('#track-source','open inspector points directly at Source FX');
  await page.click('#track-source');
  await page.locator('dialog #commit').click();
  await pointsAt('.clip.selected','restoring sample editing requires a new selection');
  await selectWords();
  await pointsAt('#remove','Delete needs a partial selection');
  await page.click('#remove');
  await pointsAt('#play','successful Delete advances to Play');
  assert(!JSON.stringify(queries).includes('Private recording'));
  await action('Done');
}).catch(e=>{console.error(e);process.exitCode=1});
