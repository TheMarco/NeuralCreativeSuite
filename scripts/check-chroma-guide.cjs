// SPDX-License-Identifier: GPL-3.0-or-later
const {checkEditor,assert}=require('./guide-editor.cjs');
const path=require('node:path');

checkEditor(path.resolve(process.argv[2],'modernization/desktop'),'dist',async () => {},
  async({page,card,chat,ask,show,action,pointsAt,snap,queries})=>{
    const attach=async()=>{
      await page.waitForFunction(()=>window.__TAURI_INTERNALS__?.invoke);
      await page.evaluate(()=>{
        const bridge=window.__TAURI_INTERNALS__;
        const base=bridge.invoke.bind(bridge);
        window.edits=[];
        bridge.invoke=async(cmd,args)=>{
          if(cmd==='guide_query')return window.lookupGuide(args.request);
          if(cmd==='hub_help')throw Error('Offline');
          if(cmd==='doc_command')window.edits.push(args);
          return base(cmd,args);
        };
      });
    };
    const askButton=page.getByRole('button',{name:'Ask NeuralChroma',exact:true});
    await page.goto('http://localhost/?showcase=1');
    await attach();
    await askButton.click();
    await ask('How do I crop an image?');
    await show();
    await pointsAt('[data-guide=open]','missing photo leads to Open or Import');
    await action('Done');

    await page.goto('http://localhost/?showcase=1&autoOpen=1');
    await attach();
    await page.locator('[data-guide=crop]').waitFor();
    await page.getByRole('button',{name:'Select Iceland Pavilion — RAW Master pixels',exact:true}).click();
    await snap('chroma-start');
    await page.evaluate(()=>window.edits=[]);
    await askButton.click();
    await ask('How do I correct a blue color cast?');
    await show();
    await pointsAt('[data-guide=layers]','choose the picture before adjusting its color');
    await action('Next');
    await pointsAt('[data-guide=color]','Color and Effects category');
    await page.locator('[data-guide=color]').click();
    await action('Next');
    await pointsAt('[data-guide=balance]','Temp tile');
    await action('Next');
    await card.getByText('Get ready',{exact:true}).waitFor();
    await pointsAt('[data-guide=balance]','a skipped Temp tile cannot highlight Exposure');
    await page.locator('[data-guide=balance]').click();
    await pointsAt('#wb-intended','actual Temperature slider');
    await snap('chroma-temperature');
    await action('Next');
    await pointsAt('[data-guide=effect-preview]','preview action');
    await action('Ask about this');
    await chat.getByRole('button',{name:'Resume guide'}).waitFor();
    await chat.getByRole('button',{name:'Close help'}).click();
    assert(!JSON.stringify(queries).includes('Iceland'));
    const documented=await page.evaluate(()=>window.edits.map(x=>x.command??x.method??x.op??Object.keys(x).join(',')));
    assert.deepEqual(documented,[]);
    await page.setViewportSize({width:995,height:672});
    await askButton.click();
    await ask('How do I crop an image?');
    await show();
    await pointsAt('[data-guide=crop]','small window still finds the crop tool');
    await action('Next');
    await card.getByText('Get ready',{exact:true}).waitFor();
    await page.locator('[data-guide=crop]').click();
    await pointsAt('[data-guide=canvas]','picking Crop advances to the canvas');
    const initial=await card.boundingBox();
    const count=queries.length;
    await snap('chroma-crop-before');
    await action('Move tip');
    const moved=await card.boundingBox();
    assert(Math.abs(moved.x-initial.x)>=initial.width || Math.abs(moved.y-initial.y)>=initial.height);
    await pointsAt('[data-guide=canvas]','tip moves without changing the crop step');
    assert.equal(queries.length,count);
    await snap('chroma-crop-moved');
    await action('Done');
  }).catch(e=>{console.error(e);process.exitCode=1});
