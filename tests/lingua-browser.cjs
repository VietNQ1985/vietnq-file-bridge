const {chromium} = require(process.argv[2] || 'playwright');
const fs = require('node:fs'), assert = require('node:assert/strict');
const html = require('node:zlib').gunzipSync(fs.readFileSync('assets/viewer_v2.html.gz'));
const reader = fs.readFileSync('assets/lingua-reader.js','utf8');
(async () => {
  const browser = await chromium.launch({channel:'chrome',headless:true});
  try {
    const page = await browser.newPage();
    page.setDefaultTimeout(3500);
    await page.addInitScript(() => {
      const attach = Element.prototype.attachShadow;
      Element.prototype.attachShadow = function() {return attach.call(this,{mode:'open'});};
      window.commands = [];
      window.chrome.webview = new EventTarget();
      chrome.webview.postMessage = message => {
        if (!message.startsWith('lingua:')) return;
        const cmd = JSON.parse(message.slice(7));
        commands.push(cmd);
        if (cmd.op === 'read') chrome.webview.dispatchEvent(new MessageEvent('message',
          {data:{lingua:cmd.id,action:cmd.action,data:{text:'Sample 123',messages:['Sample 123']}}}));
      };
    });
    await page.route('**/*',r => {
      const pathname = new URL(r.request().url()).pathname;
      if (pathname === '/') return r.fulfill({contentType:'text/html',body:html});
      if (pathname === '/assets/translation.js') return r.fulfill({body:fs.readFileSync('assets/lingua.js','utf8')+'\n'+fs.readFileSync('extension/translation.js','utf8'),contentType:'application/javascript'});
      if (pathname === '/api/gemini/raw') return r.fulfill({json:{ok:true,payload:{candidates:[{content:{parts:[
        {text:JSON.stringify({items:[{text:r.request().postDataJSON().contents[0].parts[0].text.includes('"mode":"batch"')?'Sample 123':'English draft',vi:'Mẫu 123'}]})}
      ]}}]}}});
      if (pathname.endsWith('.js')) return r.fulfill({contentType:'application/javascript',body:''});
      return r.fulfill({json:{}});
    });
    await page.goto('http://127.0.0.1:47892/');
    await page.click('[data-tab="lingua"]');
    await page.waitForFunction(()=>commands.at(-1)?.op==='show');
    for (const width of [1000,1440]) {
      await page.setViewportSize({width,height:760});
      await page.waitForFunction(()=>Math.abs(commands.at(-1).r*innerWidth-document.getElementById('linguaSplit').getBoundingClientRect().left)<2);
      const rect = await page.locator('#linguaWeb').boundingBox();
      assert(rect.width>350 && rect.height>450);
      await page.click('#linguaDock #live');
      for (const sel of ['#cancel','#allow']) {
        const button = await page.locator('#linguaDock '+sel).boundingBox();
        assert(button.x >= rect.x+rect.width-1 && button.x+button.width <= width);
      }
      await page.click('#linguaDock #cancel');
    }
    const width=()=>page.locator('#linguaDock').evaluate(el=>el.offsetWidth);
    const initial=await width();
    const handle=page.locator('#linguaSplit');
    const box=await handle.boundingBox();
    await page.mouse.move(box.x+6,box.y+120);
    await page.mouse.down();
    await page.mouse.move(box.x-114,box.y+120,{steps:12});
    // Simulate a final move that was coalesced before release.
    await handle.evaluate(el=>el.dispatchEvent(new PointerEvent('pointermove',{pointerId:1,clientX:10})));
    await page.mouse.up();
    assert.equal(await width(),initial+120);
    await page.click('#linguaToggle');
    assert.equal(await handle.isVisible(),false);
    await page.click('#linguaToggle');
    assert.equal(await width(),initial+120);
    await page.reload();
    await page.click('[data-tab="lingua"]');
    await page.waitForFunction(expected=>document.getElementById('linguaDock').offsetWidth===expected,initial+120);
    await handle.press('ArrowRight');
    assert.equal(await width(),initial+96);
    await handle.dblclick();
    assert.equal(await width(),initial);
    await page.click('#linguaDock summary');
    await page.locator('#linguaDock').hover();
    await page.mouse.wheel(0,400);
    await page.waitForFunction(()=>document.querySelector('#linguaDock').scrollTop>0);
    await page.click('#linguaDock summary');
    for (const id of [0,1,2,3]) {
      await page.click('[data-service="'+id+'"]');
      assert.equal(await page.inputValue('#linguaDock #source'),'');
      const reads = () => page.evaluate(()=>commands.filter(c=>c.op==='read').length);
      const before = await reads();
      await page.click('#linguaDock #live');
      await page.click('#linguaDock #cancel');
      await page.click('#linguaDock #live');
      await page.keyboard.press('Escape');
      assert.equal(await reads(),before);
      assert.equal(await page.isVisible('#linguaDock #consent'),false);
      await page.click('#linguaDock #live');
      await page.click('#linguaDock #allow');
      await page.locator('#linguaDock #feed article').getByText('Mẫu 123').waitFor();
      await page.click('#linguaDock #live');
      await page.locator('#linguaDock nav button').first().click();
      assert.match(await page.inputValue('#linguaDock #intent'),/nhận được/);
      await page.locator('#linguaDock #intent').press('Control+Enter');
      await page.getByText('Chèn bản nháp',{exact:true}).click();
      assert.deepEqual(await page.evaluate(()=>commands.filter(x=>x.op==='insert').at(-1)),{op:'insert',id,text:'English draft'});
    }
    await page.click('[data-tab="search"]');
    await page.waitForFunction(()=>commands.at(-1).op==='hide');
    await page.evaluate(()=>chrome.webview.dispatchEvent(new MessageEvent('message',{data:{lingua:0,data:{counts:[1,2,3,4]}}})));
    assert.equal(await page.innerText('#linguaTotal'),'10');
    for(const index of [2,1,0,3]){
      await page.evaluate(lingua=>chrome.webview.dispatchEvent(new MessageEvent('message',{data:{lingua,data:{openService:true}}})),index);
      assert.equal(await page.locator('[data-service][aria-pressed="true"]').getAttribute('data-service'),String(index));
      assert.equal(await page.innerText('[data-service="'+index+'"] .linguaBadge'),String(index+1));
    }
    await page.click('[data-service="1"]');
    await page.click('#linguaBell');
    const lastMode=()=>page.evaluate(()=>commands.filter(c=>c.op==='waPermission').at(-1));
    const reply=waPermission=>page.evaluate(waPermission=>chrome.webview.dispatchEvent(new MessageEvent('message',
      {data:{lingua:1,data:{waPermission,changed:true}}})),waPermission);
    assert.deepEqual(await lastMode(),{id:1,op:'waPermission',mode:'check'});
    await reply('denied');
    await page.click('#waAllow');
    assert.equal((await lastMode()).mode,'allow');
    await reply('granted');
    assert.equal(await page.isDisabled('#waAllow'),true);
    await page.click('#waBlock');
    assert.equal((await lastMode()).mode,'block');
    await reply('error');
    assert.equal(await page.isEnabled('#waAllow'),true);
    await page.click('[data-service="2"]');
    assert.equal(await page.isVisible('#waAllow'),false);
    assert.equal(await page.isChecked('[data-notice="preview"]'),false);
    await page.uncheck('[data-notice="sound"]');
    await page.uncheck('[data-notice="2"]');
    await page.reload();
    await page.waitForFunction(()=>commands.some(c=>c.op==='warm'));
    const warmed=await page.evaluate(()=>commands.filter(c=>c.op==='warm').map(c=>c.id));
    assert.deepEqual(warmed,[0,1,3]);
    assert.equal(await page.isChecked('[data-notice="sound"]'),false);
    console.log('PASS notification routing, badge totals, opt-out, settings and background restore');
    const fixtures = [
      ['outlook.office.com','<div id="UniqueMessageBody_a">ABC</div><div role="textbox" aria-multiline="true" contenteditable="true"></div>'],
      ['web.whatsapp.com','<main id="main"><div class="message-in"><div data-pre-plain-text=""><span class="selectable-text">Quoted question</span><span class="selectable-text">ABC</span></div></div><footer><div contenteditable="true"></div></footer></main>'],
      ['teams.microsoft.com','<div data-tid="message"><div data-tid="messageBodyContent">ABC</div></div><div class="ck-editor__editable" contenteditable="true"></div>'],
      ['chat.zalo.me','<div id="messageView"><div class="chat-item"><span class="text">ABC</span></div></div><div id="richInput" contenteditable="true"></div>']
    ];
    for (const [id,[host,body]] of fixtures.entries()) {
      await page.route('https://'+host+'/**',r=>r.fulfill({contentType:'text/html',body}));
      await page.goto('https://'+host+'/');
      const action = op=>page.evaluate('('+reader+')('+JSON.stringify({op,id,text:'Reply'})+')');
      assert.match((await action('read')).text,/ABC/);
      if(id===1){
        await page.locator('.selectable-text').last().evaluate(el=>el.innerHTML='Hi Viet<br>same COA');
        await page.locator('#main').evaluate(el=>el.insertAdjacentHTML('beforeend','<div class="message-in" data-pre-plain-text=""><span class="selectable-text">Next message</span></div>'));
        const live=await page.evaluate('('+reader+')({op:"read",id:1,live:true})');
        assert.deepEqual(live.messages.map(line=>line.split(': ').pop()),['Hi Viet\nsame COA','Next message']);
      }
      assert.equal((await action('insert')).inserted,true);
      assert.equal((await action('insert')).inserted,false);
      if(id===0){
        const live=()=>page.evaluate('('+reader+')({op:"read",id:0,live:true})');
        const mail=body=>page.setContent('<div id="MailList"><div role="document">Inbox preview</div></div><main id="ReadingPaneContainerId"><div contenteditable="true" role="document">Draft</div><div hidden role="document">Closed</div>'+body+'</main>');
        await mail('<div role="document"><div class="allowTextSelection">First message</div></div>');
        assert.deepEqual((await live()).messages,['First message']);
        await mail('<div class="allowTextSelection">Second message</div>');
        assert.deepEqual((await live()).messages,['Second message']);
        await mail('');
        assert.equal((await live()).text,'');
        await mail('<div id="UniqueMessageBody_2">'+('A'.repeat(3900))+'</div>');
        assert.deepEqual((await live()).messages.map(t=>t.length),[3500,400]);
        await mail('<iframe srcdoc="<div role=document>Embedded message</div>"></iframe>');
        assert.deepEqual((await live()).messages,['Embedded message']);
        await page.route('https://outlook.cloud.microsoft/**',r=>r.fulfill({contentType:'text/html',body:'<main aria-label="Email"><div role="document">Cloud mail</div></main>'}));
        await page.goto('https://outlook.cloud.microsoft/mail/');
        assert.deepEqual((await live()).messages,['Cloud mail']);
      }
      if(id===2){
        await page.setContent(`<aside><div id="message-body-10">Unrelated chat</div></aside>
          <div id="chat-pane-list">
            <div id="message-body-11"><div id="content-11">First</div>Edited</div>
            <div hidden id="message-body-12">Hidden</div>
            <div id="message-body-13"><div id="content-13">Second</div></div>
            <div contenteditable="true">Unsent draft</div>
          </div>`);
        assert.deepEqual((await action('read')).messages,['First','Second']);
        await page.locator('#chat-pane-list').evaluate(el=>el.insertAdjacentHTML('beforeend','<div id="message-body-14"><div id="content-14">Latest</div></div>'));
        assert.deepEqual((await action('read')).messages,['First','Second','Latest']);
        await page.setContent('<div data-tid="message-pane-body"><div role="listitem"><span dir="auto">Part A</span><span dir="auto">Part B</span></div></div>');
        assert.deepEqual((await action('read')).messages,['Part A\nPart B']);
      }
    }
    console.log('PASS Lingua tab, resize, switching, context isolation, translation, draft insertion and overwrite protection on four fixtures');
  } finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
