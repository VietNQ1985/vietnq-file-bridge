const {chromium} = require(process.argv[2] || 'playwright');
const assert = require('node:assert/strict');
const path = require('node:path');
(async () => {
  const browser = await chromium.launch({channel:'chrome', headless:true});
  try {
    const page = await browser.newPage();
    page.setDefaultTimeout(4000);
    const calls = [];
    await page.route('http://localhost:47892/**', async route => {
      if (route.request().method() === 'GET') return route.fulfill({contentType:'text/html',body:'<button id="translateReply">Open</button>'});
      const prompt = route.request().postDataJSON().contents[0].parts[0].text;
      const data = JSON.parse(prompt.split('\n').at(-1));
      calls.push(data);
      const items = Array(data.mode === 'suggest' ? 3 : 1).fill({text:'<b>ABC-123</b>', vi:'Mẫu ABC-123'});
      const text = data.source === 'error' ? '{}' : JSON.stringify({items});
      await route.fulfill({json:{ok:true,payload:{candidates:[{content:{parts:[{text}]}}]}}});
    });
    await page.goto('http://localhost:47892/');
    // Expose only this disposable test page's shadow tree to Playwright.
    await page.evaluate(() => {
      const attach = Element.prototype.attachShadow;
      Element.prototype.attachShadow = function() {return attach.call(this,{mode:'open'});};
    });
    const script = path.resolve(__dirname,'../extension/translation.js');
    await page.addScriptTag({path:script});
    await page.click('#translateReply');
    await page.fill('#source','ABC-123');
    assert.equal(calls.length,0);
    for (const mode of ['suggest','translate','draft','grammar']) {
      await page.selectOption('#mode',mode);
      if (mode === 'draft') await page.fill('#intent','Thứ sáu');
      await page.click('#run');
      await page.waitForSelector('article');
      assert.equal(await page.locator('article').count(),mode === 'suggest' ? 3 : 1);
      assert.equal(await page.locator('article b').count(),0);
      assert.equal(calls.at(-1).mode,mode);
      assert.equal(calls.at(-1).intent,mode === 'draft' ? 'Thứ sáu' : mode === 'suggest' ? '' : undefined);
    }
    await page.fill('#source','error');
    await page.click('#run');
    await page.getByText(/chưa đầy đủ/).waitFor();
    await page.click('#close');
    await page.waitForSelector('dialog',{state:'detached'});
    await page.evaluate(() => {
      document.body.innerHTML = '<textarea id="editor">Before ABC after</textarea>';
      const field = document.querySelector('#editor');
      field.focus();
      field.setSelectionRange(7,10);
      window.chrome.runtime = {id:'test',sendMessage:async msg => {
        const result = await fetch('/api/gemini/raw',{method:'POST',body:JSON.stringify(msg.body)});
        return result.json();
      }};
    });
    await page.addScriptTag({path:script});
    assert.equal(await page.inputValue('#source'),'ABC');
    await page.click('#run');
    await page.getByText('Chèn vào ô đang soạn').click();
    assert.equal(await page.inputValue('#editor'),'Before Mẫu ABC-123 after');
    for (const [domain,html] of Object.entries({
      'web.whatsapp.com':'<main id="main"><div class="message-in"><div data-pre-plain-text=""><span class="selectable-text">Quoted question</span><span class="selectable-text">ABC</span></div></div><footer><div contenteditable="true" style="height:30px"></div></footer></main>',
      'teams.microsoft.com':'<div data-tid="chat-pane-message"><div data-tid="messageBodyContent">ABC</div></div>',
      'outlook.office.com':'<div id="UniqueMessageBody_1">ABC</div><div hidden id="UniqueMessageBody_2">secret</div>'
    })) {
      await page.route('https://'+domain+'/**',r => r.fulfill({contentType:'text/html',body:html}));
      await page.goto('https://'+domain+'/');
      await page.evaluate(() => {
        const attach = Element.prototype.attachShadow;
        Element.prototype.attachShadow = function() {return attach.call(this,{mode:'open'});};
        window.chrome.runtime = {id:'test',sendMessage:async () => ({
          ok:true,payload:{candidates:[{content:{parts:[{text:JSON.stringify({items:[{text:'XYZ',vi:'XYZ'}]})}]}}]}
        })};
      });
      await page.addScriptTag({path:script});
      await page.click('#context');
      assert.equal(await page.inputValue('#source'),domain.includes('whatsapp') ? 'Đối tác: ABC' : 'ABC');
      if (domain.includes('whatsapp')) {
        await page.click('#run');
        await page.getByText('Chèn vào ô trả lời trống').click();
        assert.equal(await page.innerText('footer div'),'XYZ');
      }
    }
    console.log('PASS translation, suggestions, drafting, grammar, malformed JSON structure, selection and insertion');
  } finally { await browser.close(); }
})().catch(error => {console.error(error);process.exitCode=1;});
