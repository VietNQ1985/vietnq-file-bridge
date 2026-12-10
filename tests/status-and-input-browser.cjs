// Real release + disposable profile + synthetic files. Cloud calls are fulfilled
// locally; no document/key is sent to Google and no Arito write is performed.
const {chromium}=require(process.argv[2]);
const fs=require('fs'),path=require('path'),assert=require('assert'),crypto=require('crypto'),vm=require('vm');
const output=path.resolve(process.argv[3]),app=path.resolve(process.argv[4]),base='http://127.0.0.1:47892';
const post=async(route,body)=>(await fetch(base+route,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})).json();
(async()=>{
  fs.mkdirSync(output,{recursive:true});
  const ping=await(await fetch(base+'/api/ping')).json();
  assert.strictEqual(path.resolve(ping.installDirectory).toLowerCase(),app.toLowerCase(),'Refuse to test a non-test installation');
  assert.strictEqual(ping.version,'4.20.17');
  const root=path.join(output,'files'),folder=path.join(root,'TEST-491','KQ');fs.mkdirSync(folder,{recursive:true});
  const note=path.join(folder,'01-note.sql'),blank=path.join(folder,'empty.txt'),bad=path.join(folder,'unsupported.exe'),word=path.join(folder,'02-word.docx'),excel=path.join(folder,'03-excel.xlsx');
  fs.writeFileSync(note,'SYNTHETIC TEST DATA\nSample: TEST-491\nResult: 12.5');fs.writeFileSync(blank,'');fs.writeFileSync(bad,Buffer.from([77,90,0,1,2,3]));
  const module={exports:{}};vm.runInNewContext(await(await fetch(base+'/assets/xlsx.js')).text(),{module,exports:module.exports,Buffer,Uint8Array,ArrayBuffer,require,console,TextDecoder,TextEncoder});
  const XLSX=module.exports,book=XLSX.utils.book_new();XLSX.utils.book_append_sheet(book,XLSX.utils.aoa_to_sheet([['Sample','Result'],['TEST-491',12.5]]),'Results');
  fs.writeFileSync(excel,XLSX.write(book,{type:'buffer',bookType:'xlsx'}));
  const cfb=XLSX.CFB.utils.cfb_new();XLSX.CFB.utils.cfb_add(cfb,'word/document.xml',Buffer.from('<w:document xmlns:w="w"><w:body><w:p><w:r><w:t>SYNTHETIC WORD TEST-491 12.5</w:t></w:r></w:p></w:body></w:document>'));
  fs.writeFileSync(word,XLSX.CFB.write(cfb,{type:'buffer',fileType:'zip',compression:true}));
  for(const body of [{prompt:'Summary',rowInfoText:'Row alone',history:[{role:'model',text:'Stale document'}]},{prompt:'Summary',filePath:path.join(folder,'missing.xlsx'),fileName:'missing.xlsx',extractedText:'Stale preview'},{prompt:'Summary',filePath:blank},{prompt:'Summary',filePath:bad}]) {
    const response=await post('/api/gemini/ask',body);assert.strictEqual(response.ok,false);assert.strictEqual(response.inputUnavailable,true);assert(Number.isFinite(response.elapsedMs));
  }
  for(const file of [note,word,excel]) {const status=await post('/api/gemini/input',{filePath:file});assert.strictEqual(status.usable,true,JSON.stringify(status));}
  console.log('PASS Rust API rejects absent/empty/unreadable inputs, accepts SQL/Word/Excel, returns elapsed time');
  const browser=await chromium.launch({channel:'chromium',headless:true});
  try {
    const context=await browser.newContext({acceptDownloads:true,viewport:{width:1600,height:1000}}),page=await context.newPage(),errors=[];
    page.on('pageerror',error=>errors.push(String(error)));
    await context.route(base+'/api/gemini/models**',route=>route.fulfill({contentType:'application/json',body:JSON.stringify({ok:true,models:[{id:'test-model',displayName:'Test model'}],recommended:'test-model'})}));
    await context.route(base+'/api/sync/**',route=>route.fulfill({contentType:'application/json',body:JSON.stringify({ok:true,changed:false,hasPending:false,seq:0})}));
    let asks=0,source='file',fail=false,lastBody=null;
    await context.route(base+'/api/gemini/ask',async route=>{
      asks++;lastBody=route.request().postDataJSON();await new Promise(resolve=>setTimeout(resolve,260));
      await route.fulfill({contentType:'application/json',body:JSON.stringify(fail?{ok:false,error:'Gemini HTTP 429: quota test'}:{ok:true,model:'test-model',text:'SYNTHETIC RESULT 12.5',fromCache:source.includes('cache'),inputSource:source})});
    });
    await page.goto(base+'/?tab=search');
    await page.waitForFunction(()=>globalThis.TentamusStatus&&bridgeOnline&&geminiHasKey);
    assert(!(await page.evaluate(()=>TentamusStatus.history())).some(task=>task.label==='Hoàn tác đổi tên'),'Undo state query must not look like a running undo operation');
    await page.evaluate(()=>{clearPreview();return openGeminiPane(true);});
    await page.evaluate(()=>sendGeminiPrompt('Tóm tắt tài liệu'));
    assert.strictEqual(asks,0);assert.strictEqual(await page.locator('#geminiSendBtn').isDisabled(),true);
    assert.strictEqual(await page.locator('#appStatusBar').getAttribute('data-state'),'blocked');
    assert.strictEqual(await page.locator('#appStatusPrevious').textContent(),'');
    const frozen=await page.locator('#appStatusElapsed').textContent();await page.waitForTimeout(160);assert.strictEqual(await page.locator('#appStatusElapsed').textContent(),frozen);
    async function select(file) {
      await page.evaluate(async({file,folder})=>{
        entries=[{bridge:true,name:file.split(/[\\/]/).pop(),displayPath:file,kind:'File'}];selectedIndex=0;
        pathInput.value=folder;searchCodeInput.value='TEST-491';await openSelected(false);
      },{file,folder});
      await page.waitForFunction(()=>document.getElementById('geminiCacheBadge').textContent!=='Chưa kiểm tra được nguồn');
    }
    await select(bad);await page.waitForFunction(()=>document.getElementById('geminiCacheBadge').textContent==='Không có nguồn đọc');
    await page.evaluate(()=>sendGeminiPrompt('Tóm tắt tài liệu'));assert.strictEqual(asks,0);
    await select(note);await page.waitForFunction(()=>!document.getElementById('geminiSendBtn').disabled);
    async function ask() {
      const before=asks;await page.locator('#geminiInput').fill('Tóm tắt dữ liệu thử nghiệm');await page.locator('#geminiSendBtn').click();
      await page.waitForFunction(()=>TentamusStatus.active().some(task=>task.label==='Phân tích tài liệu'));
      await page.waitForTimeout(120);assert((await page.locator('#appStatusElapsed').textContent())!=='0 ms');
      await page.waitForFunction(()=>!geminiBusy);assert.strictEqual(asks,before+1);
    }
    await ask();assert.strictEqual(lastBody.filePath,note);assert.strictEqual(await page.locator('#appStatusBar').getAttribute('data-state'),'success');
    const stat=fs.statSync(note,{bigint:true}),signature=`${note.toLowerCase()}|${stat.size}|${stat.mtimeNs}`;
    const cache=path.join(app,'gemini_cache',crypto.createHash('sha256').update(signature).digest('hex').slice(0,16)+'.txt');
    fs.mkdirSync(path.dirname(cache),{recursive:true});fs.writeFileSync(cache,'SYNTHETIC CACHED TEST-491 12.5');
    assert.strictEqual((await post('/api/gemini/input',{filePath:note})).source,'cache');
    source='cache';await page.evaluate(()=>refreshCacheBadge());await ask();
    assert((await page.locator('#appStatusSource').textContent()).includes('Cache'));assert((await page.locator('#appStatusPrevious').textContent()).includes('Lần trước'));
    fs.renameSync(note,note+'.offline');source='offline-cache';
    assert.strictEqual((await post('/api/gemini/input',{filePath:note})).source,'offline-cache');
    assert.strictEqual((await post('/api/gemini/input',{filePath:note,forceRescan:true})).usable,false);
    await page.evaluate(()=>refreshCacheBadge());await ask();assert((await page.locator('#appStatusSource').textContent()).includes('offline'));
    fs.writeFileSync(cache,'CORRUPTED SNAPSHOT');const before=asks;
    await page.evaluate(()=>refreshCacheBadge());await page.evaluate(()=>sendGeminiPrompt('Không được gọi API'));assert.strictEqual(asks,before);
    assert.strictEqual(await page.locator('#appStatusBar').getAttribute('data-state'),'blocked');
    assert.strictEqual(await page.locator('#appStatusPrevious').textContent(),'','A blocked run must not be compared as a faster successful analysis');
    for(const file of [word,excel]) {source='file';await select(file);await page.waitForFunction(()=>!document.getElementById('geminiSendBtn').disabled);await ask();assert(lastBody.extractedText.includes('TEST-491'));}
    fail=true;await ask();assert.strictEqual(await page.locator('#appStatusBar').getAttribute('data-state'),'error');
    assert.strictEqual(await page.locator('#geminiMessages .spinner').count(),0);fail=false;
    // A switched folder cancels a running job and its clock, while other tasks remain valid.
    await page.route(base+'/api/list/start',async route=>{await new Promise(resolve=>setTimeout(resolve,200));await route.continue().catch(()=>{});});
    await page.evaluate(({folder})=>{globalThis.cancelledScan=folderScanner.run({templateFolder:folder,code:'TEST-491',all:false},()=>{});setTimeout(()=>folderScanner.cancel(),30);},{folder});
    await page.waitForFunction(()=>TentamusStatus.history().some(task=>task.label==='Quét thư mục'&&task.state==='cancelled'));
    await page.evaluate(()=>cancelledScan);await page.unroute(base+'/api/list/start');
    const tabs=await page.locator('.tab-btn[data-tab]').evaluateAll(items=>[...new Set(items.map(item=>item.dataset.tab))]);
    for(const tab of tabs) {
      await page.locator(`.tab-btn[data-tab="${tab}"]`).first().click();
      const bar=await page.locator('#appStatusBar').boundingBox(),main=await page.locator('#appMain').boundingBox();
      assert(bar&&bar.y+bar.height<=1001,tab);assert(main.y+main.height<=bar.y+1,tab);
    }
    const stable=await page.evaluate(()=>TentamusStatus.history().length);await page.waitForTimeout(900);assert.strictEqual(await page.evaluate(()=>TentamusStatus.history().length),stable,'Background polling replaced operation history');
    assert(!(await page.evaluate(()=>TentamusStatus.history())).some(task=>task.label==='Hoàn tác đổi tên'));
    await page.locator('#appStatusHistoryBtn').click();
    assert(await page.locator('#appStatusHistoryRows tr').count()>=8);
    const downloadEvent=page.waitForEvent('download');await page.locator('#appStatusExport').click();const download=await downloadEvent;
    const timings=path.join(output,'operation-timings.json');await download.saveAs(timings);const metrics=fs.readFileSync(timings,'utf8');
    assert(!metrics.includes(folder));assert(!metrics.includes('SYNTHETIC CACHED'));assert(!metrics.includes('TEST-ONLY-491-KEY'));
    await page.screenshot({path:path.join(output,'timing-history.png'),fullPage:true});await page.locator('#appStatusHistoryClose').click();
    await page.locator('.tab-btn[data-tab="search"]').click();await page.screenshot({path:path.join(output,'status-and-input.png'),fullPage:true});
    await page.setViewportSize({width:620,height:740});const small=await page.locator('#appStatusBar').boundingBox(),main=await page.locator('#appMain').boundingBox();assert(small.y+small.height<=741);assert(main.y+main.height<=small.y+1);
    await page.setViewportSize({width:1600,height:1000});await page.goto(base+'/?tab=rename');
    await page.waitForFunction(()=>document.getElementById('renDpi').value==='130');
    await page.locator('#renFolder').fill(path.join(__dirname,'fixtures'));await page.locator('#renScanBtn').click();
    await page.waitForFunction(()=>document.getElementById('renSummary').textContent.includes('Tổng 2 PDF')&&document.getElementById('renScanBtn').textContent==='Quét');
    assert.strictEqual(await page.locator('#renTableBody tr[data-index]').count(),2);
    assert((await page.evaluate(()=>TentamusStatus.history())).some(task=>task.label==='Quét và đọc PDF'&&task.state==='success'&&task.elapsedMs>0));
    await page.locator('#renApplyBtn').scrollIntoViewIfNeeded();const apply=await page.locator('#renApplyBtn').boundingBox(),pdfBar=await page.locator('#appStatusBar').boundingBox();assert(apply.y+apply.height<=pdfBar.y+1);
    await page.screenshot({path:path.join(output,'pdf-status.png'),fullPage:true});
    assert.strictEqual(errors.length,0,errors.join('\n'));
    const report={version:ping.version,backendRejectsMissingEmptyUnsupported:true,stalePreviewRejected:true,zeroCloudCallsForInvalidInput:true,wordExcelText:true,verifiedOfflineCache:true,corruptCacheRejected:true,liveClockAndStoppedClock:true,cacheSourceAndPreviousTiming:true,errorStopsSpinner:true,cancelledScanStopsClock:true,statusBarEveryTab:tabs.length,backgroundPollingExcluded:true,timingsExportWithoutDocumentData:true,smallViewport:true,pdfV13ScanAndFooter:true,pageErrors:errors.length};
    fs.writeFileSync(path.join(output,'status-input-results.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report));
  } finally {await browser.close();}
})().catch(error=>{console.error(error);process.exitCode=1;});
