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
          {data:{lingua:cmd.id,data:{text:'Sample 123'}}}));
      };
    });
    await page.route('**/*',r => {
      const pathname = new URL(r.request().url()).pathname;
      if (pathname === '/') return r.fulfill({contentType:'text/html',body:html});
      if (pathname === '/assets/translation.js') return r.fulfill({path:'extension/translation.js',contentType:'application/javascript'});
      if (pathname === '/api/gemini/raw') return r.fulfill({json:{ok:true,payload:{candidates:[{content:{parts:[
        {text:JSON.stringify({items:[{text:'Mẫu 123',vi:'Mẫu 123'}]})}
      ]}}]}}});
      if (pathname.endsWith('.js')) return r.fulfill({contentType:'application/javascript',body:''});
      return r.fulfill({json:{}});
    });
    await page.goto('http://127.0.0.1:47892/');
    await page.click('[data-tab="lingua"]');
    await page.waitForFunction(()=>commands.at(-1)?.op==='show');
    for (const width of [1000,1440]) {
      await page.setViewportSize({width,height:760});
      await page.waitForFunction(()=>Math.abs(commands.at(-1).r*innerWidth-document.getElementById('linguaDock').getBoundingClientRect().left)<2);
      const rect = await page.locator('#linguaWeb').boundingBox();
      assert(rect.width>350 && rect.height>450);
    }
    for (const id of [0,1,2]) {
      await page.click('[data-service="'+id+'"]');
      assert.equal(await page.inputValue('#linguaDock #source'),'');
      await page.click('#linguaDock #context');
      assert.equal(await page.inputValue('#linguaDock #source'),'Sample 123');
      await page.click('#linguaDock #run');
      await page.getByText('Chèn bản nháp',{exact:true}).click();
      assert.deepEqual(await page.evaluate(()=>commands.filter(x=>x.op==='insert').at(-1)),{op:'insert',id,text:'Mẫu 123'});
    }
    await page.click('[data-tab="search"]');
    await page.waitForFunction(()=>commands.at(-1).op==='hide');
    const fixtures = [
      ['outlook.office.com','<div id="UniqueMessageBody_a">ABC</div><div role="textbox" aria-multiline="true" contenteditable="true"></div>'],
      ['web.whatsapp.com','<main id="main"><div class="message-in"><span class="selectable-text">ABC</span></div><footer><div contenteditable="true"></div></footer></main>'],
      ['teams.microsoft.com','<div data-tid="message"><div data-tid="messageBodyContent">ABC</div></div><div class="ck-editor__editable" contenteditable="true"></div>']
    ];
    for (const [id,[host,body]] of fixtures.entries()) {
      await page.route('https://'+host+'/**',r=>r.fulfill({contentType:'text/html',body}));
      await page.goto('https://'+host+'/');
      const action = op=>page.evaluate('('+reader+')('+JSON.stringify({op,id,text:'Reply'})+')');
      assert.match((await action('read')).text,/ABC/);
      assert.equal((await action('insert')).inserted,true);
      assert.equal((await action('insert')).inserted,false);
    }
    console.log('PASS Lingua tab, resize, switching, context isolation, translation, draft insertion and overwrite protection on three fixtures');
  } finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
