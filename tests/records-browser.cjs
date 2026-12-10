// Real local Excel/PDF engines and supplied read-only sources, isolated app only.
const fs=require('fs'),path=require('path'),assert=require('assert');
const {chromium}=require(process.argv[2]),out=process.argv[3],app=process.argv[4],base='http://127.0.0.1:47892';
const input=process.env.TENTAMUS_RECORD_FIXTURES||'C:/Users/VietNguyenQuoc/Desktop/File record pdf for rename';
const files=fs.readdirSync(input),excel=files.filter(n=>n.endsWith('.xlsx')).map(n=>path.join(input,n));
const expected=files.filter(n=>n.endsWith('_Testing record.pdf')||n.endsWith('_FAT_RECORD.pdf')).sort();assert.equal(excel.length,2);assert.equal(expected.length,2);
const post=async(route,body)=>(await fetch(base+route,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})).json();
(async()=>{
 assert.equal(path.resolve((await(await fetch(base+'/api/ping')).json()).installDirectory),path.resolve(app));
 const browser=await chromium.launch({channel:'chromium',headless:true});
 try{
  const page=await browser.newPage({viewport:{width:1366,height:768}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
  let openedPdf=null;await page.route('**/api/open',r=>{openedPdf=r.request().postDataJSON().path;return r.fulfill({json:{ok:true}});});
  await page.route('**/api/sync/**',r=>r.fulfill({json:{ok:true,changed:false,hasPending:false,seq:0}}));
  const imageReady=()=>page.waitForFunction(()=>!document.getElementById('recordImage').hidden&&document.getElementById('recordImage').naturalWidth>0&&!document.getElementById('recordRetry').disabled);
  const idle=()=>page.waitForFunction(()=>!document.getElementById('recordPickExcel').disabled,{},{timeout:160000});
  const choose=async index=>{await page.locator('.record-select').nth(index).click();await idle();await imageReady();};
  async function footerFits(label){
   const result=await page.evaluate(()=>{const r=id=>{const b=document.getElementById(id).getBoundingClientRect();return {x:b.x,y:b.y,right:b.right,bottom:b.bottom,width:b.width,height:b.height}};return {save:r('recordSave'),folder:r('recordPickOut'),preview:r('recordPreview'),bar:r('appStatusBar'),width:innerWidth};});
   assert(result.save.width>50&&result.save.bottom<=result.bar.y+1,label+': Save clipped '+JSON.stringify(result));
   assert(result.folder.bottom<=result.bar.y+1&&result.folder.right<=result.width,label+': Folder clipped');
   assert(result.preview.height>120,label+': Preview too small '+JSON.stringify(result));
  }
  await page.goto(base+'/?tab=records');await page.evaluate(()=>TentamusWorkspace.ready);await footerFits('empty');
  await page.evaluate(paths=>TentamusRecords.addExcel(paths),excel);await idle();await imageReady();
  let rows=await page.evaluate(()=>TentamusRecords.rows());assert.deepStrictEqual(rows.map(r=>r.name).sort(),expected);
  assert(rows[0].id&&!rows[1].id,'First Excel must preview automatically');assert.equal(await page.locator('#recordPageCount').innerText(),'/ 2');
  await page.click('#recordOpenPdf');assert.equal(openedPdf,rows[0].preview,'Open PDF must open the rendered PDF, not the workbook');
  await footerFits('auto preview');await page.screenshot({path:path.join(out,'excel-auto-preview.png')});
  await page.click('#recordNext');await page.waitForFunction(()=>document.getElementById('recordPage').value==='2'&&!document.getElementById('recordImage').hidden);await imageReady();
  await page.locator('#recordPage').fill('1');await page.locator('#recordPage').press('Enter');await imageReady();
  await page.selectOption('#recordZoom','2');await page.waitForFunction(()=>document.getElementById('recordPreviewInfo').textContent.includes('200%'));await imageReady();
  assert(await page.locator('#recordPreview').evaluate(n=>n.scrollWidth>n.clientWidth),'200% must really magnify and allow horizontal scroll');
  await page.selectOption('#recordZoom','fit-page');await imageReady();
  assert(await page.locator('#recordImage').evaluate(img=>{const b=img.getBoundingClientRect(),p=img.parentElement.getBoundingClientRect();return b.width<=p.width&&b.height<=p.height;}),'Fit page must fit both dimensions');
  const before=(await page.locator('#recordPreview').boundingBox()).width;await page.click('#recordExpand');await page.waitForTimeout(300);await imageReady();
  assert((await page.locator('#recordPreview').boundingBox()).width>before+150);await footerFits('expanded');await page.click('#recordExpand');
  await page.selectOption('#recordZoom','fit-width');await imageReady();
  await page.click('#recordBuild');await idle();rows=await page.evaluate(()=>TentamusRecords.rows());assert.deepStrictEqual(rows.map(r=>r.pages).sort(),[1,2]);
  assert.equal(await page.locator('.record-select[aria-pressed=true] strong').textContent(),rows[0].oldName,'Batch build must keep selected preview');
  for(const [width,height] of [[1920,1080],[1280,720],[1024,768],[1280,600],[1024,600]]){await page.setViewportSize({width,height});await page.waitForTimeout(280);await footerFits(width+'x'+height);}
  await page.screenshot({path:path.join(out,'compact-layout.png')});await page.setViewportSize({width:1366,height:768});await page.waitForTimeout(300);
  // A response started before a range edit must never restore the obsolete image.
  let release,started;const began=new Promise(r=>started=r);let hold=true;
  const staleRoute=async route=>{if(!hold)return route.continue();hold=false;const response=await route.fetch();started();await new Promise(r=>release=r);await route.fulfill({response});};
  await page.route('**/api/pdf/rename/preview',staleRoute);await page.click('#recordRetry');await began;
  await page.locator('#recordRange').fill('invalid');release();await page.waitForTimeout(350);
  assert(await page.locator('#recordImage').isHidden());assert(await page.locator('#recordSave').isDisabled());
  await page.unroute('**/api/pdf/rename/preview',staleRoute);await page.locator('#recordRange').fill('A8:AA150');await page.click('#recordRebuild');await idle();await imageReady();
  // Cancel a real export while its poll response is delayed, then view another file.
  let pollRelease,pollStarted;const pollBegan=new Promise(r=>pollStarted=r);let pollHold=true;
  const pollRoute=async route=>{if(!pollHold)return route.continue();pollHold=false;pollStarted();await new Promise(r=>pollRelease=r);await route.continue();};
  await page.route('**/api/records/job?*',pollRoute);await page.click('#recordRebuild');await pollBegan;
  await page.click('#recordCancel');pollRelease();await page.unroute('**/api/records/job?*',pollRoute);await choose(1);
  assert.equal(await page.locator('#recordPageCount').innerText(),'/ 1');assert(!(await page.evaluate(()=>TentamusRecords.rows()[0].id)),'Cancelled export must not become ready');
  await choose(0);await imageReady();
  // Missing output and collisions must report errors, preserve files and allow retry.
  await page.locator('#recordOut').fill('');await page.click('#recordSave');await idle();assert.match(await page.locator('#recordStatus').innerText(),/Chọn thư mục/);
  const collision=path.join(out,'collision.pdf');fs.writeFileSync(collision,'DO NOT OVERWRITE SYNTHETIC FILE');
  await page.locator('#recordName').fill('collision.pdf');await page.locator('#recordOut').fill(out);await page.click('#recordSave');await idle();
  assert.equal(fs.readFileSync(collision,'utf8'),'DO NOT OVERWRITE SYNTHETIC FILE');assert.equal(await page.locator('#recordStatus').getAttribute('data-state'),'error');
  rows=await page.evaluate(()=>TentamusRecords.rows());assert(!rows[0].saved&&rows[1].saved);await page.locator('#recordName').fill(expected.find(n=>n.endsWith('_Testing record.pdf')));
  await page.click('#recordSave');await idle();await imageReady();for(const n of expected)assert(fs.existsSync(path.join(out,n)));
  await page.screenshot({path:path.join(out,'saved-excel-pdfs.png')});
  const renameDir=path.join(out,'rename');fs.mkdirSync(renameDir);const copies=expected.map((n,i)=>{const dest=path.join(renameDir,'source-'+i+'.pdf');fs.copyFileSync(path.join(input,n),dest);return dest;});
  await page.evaluate(p=>TentamusRecords.addPdf(p),copies);await idle();await imageReady();rows=await page.evaluate(()=>TentamusRecords.rows());
  assert.deepStrictEqual(rows.filter(r=>r.pdf).map(r=>r.name).sort(),expected);assert(await page.locator('#recordSheetFields').isHidden());
  const duplicateCount=rows.length;await page.evaluate(p=>TentamusRecords.addPdf(p),copies);assert.equal((await page.evaluate(()=>TentamusRecords.rows())).length,duplicateCount);
  await page.click('#recordSave');await idle();for(const n of expected)assert(fs.existsSync(path.join(renameDir,n)));
  await page.click('#recordUndo');await idle();for(const p of copies)assert(fs.existsSync(p));assert(await page.locator('#recordUndo').isDisabled());
  assert((await page.evaluate(()=>TentamusRecords.rows().filter(r=>r.pdf))).every(r=>!r.saved));
  // A partial rename followed by another batch must undo only that latest batch.
  const occupied=path.join(renameDir,expected[0]);fs.copyFileSync(path.join(input,expected[0]),occupied);
  await page.click('#recordSave');await idle();assert.equal(await page.locator('#recordStatus').getAttribute('data-state'),'error');
  let pdfRows=await page.evaluate(()=>TentamusRecords.rows().filter(r=>r.pdf));assert(!pdfRows[0].saved&&pdfRows[1].saved);
  fs.unlinkSync(occupied);await page.click('#recordSave');await idle();await page.click('#recordUndo');await idle();
  pdfRows=await page.evaluate(()=>TentamusRecords.rows().filter(r=>r.pdf));assert(!pdfRows[0].saved&&pdfRows[1].saved,'Undo must not mark a prior batch restored');
  assert(fs.existsSync(copies[0])&&!fs.existsSync(copies[1]));assert(fs.existsSync(path.join(renameDir,expected[1])));
  await choose(2);assert.equal(await page.locator('#recordPageCount').innerText(),'/ 2');
  fs.copyFileSync(path.join(__dirname,'fixtures/scanned.pdf'),copies[0]);await choose(2);
  assert.equal(await page.locator('#recordPageCount').innerText(),'/ 1','Selecting an externally changed PDF must refresh its content');
  // Removing the active file switches preview; removing the last file clears it.
  await page.locator('.record-file.active .record-remove').click();await idle();await imageReady();
  for(let i=0;i<3;i++){await page.locator('.record-file.active .record-remove').click();await idle();}
  assert(await page.locator('#recordImage').isHidden());assert(await page.locator('#recordSave').isDisabled());
  // Custom sheets remain usable without automatic template recognition.
  const vm=require('vm'),module={exports:{}};vm.runInNewContext(await(await fetch(base+'/assets/xlsx.js')).text(),{module,exports:module.exports,Buffer,Uint8Array,ArrayBuffer,require,console,TextDecoder,TextEncoder});
  const XLSX=module.exports,book=XLSX.utils.book_new(),custom=path.join(out,'custom.xlsx');
  for(const n of ['Manual','Other'])XLSX.utils.book_append_sheet(book,XLSX.utils.aoa_to_sheet([['Code','Result'],['SYNTHETIC',12.5]]),n);
  fs.writeFileSync(custom,XLSX.write(book,{type:'buffer',bookType:'xlsx'}));
  await page.evaluate(p=>TentamusRecords.addExcel([p]),custom);await idle();await imageReady();assert.equal((await page.evaluate(()=>TentamusRecords.rows()))[0].rangeSource,'used-range');
  await page.selectOption('#recordSheet','Other');await idle();assert.equal(await page.locator('#recordSheet').inputValue(),'Other');
  await page.locator('#recordRange').fill('A1:B2');await page.locator('#recordName').fill('bad/name.pdf');assert(await page.locator('#recordSave').isDisabled());
  await page.locator('#recordName').fill('custom.PDF');await page.click('#recordRebuild');await idle();await imageReady();
  await page.click('#recordSave');await idle();assert(fs.existsSync(path.join(out,'custom.pdf')));
  const secondFolder=path.join(out,'copies');fs.mkdirSync(secondFolder);await page.locator('#recordRows input[type=checkbox]').check();await page.locator('#recordOut').fill(secondFolder);
  await page.click('#recordSave');await idle();assert.deepStrictEqual(fs.readFileSync(path.join(secondFolder,'custom.pdf')),fs.readFileSync(path.join(out,'custom.pdf')));
  await page.evaluate(p=>TentamusRecords.addExcel([p]),path.join(out,'missing.xlsx'));assert.equal((await page.evaluate(()=>TentamusRecords.rows())).length,1);assert.equal(await page.locator('#recordStatus').getAttribute('data-state'),'error');
  // Cancelling metadata loading must not start an automatic export afterwards.
  await page.reload();await page.evaluate(()=>TentamusWorkspace.ready);
  let metadataRelease,metadataStarted;const metadataBegan=new Promise(r=>metadataStarted=r);let exportStarts=0;
  page.on('request',r=>{if(r.url()===base+'/api/records/start')exportStarts++;});
  const metadataRoute=async route=>{if(route.request().postDataJSON().path!==custom)return route.continue();const response=await route.fetch();metadataStarted();await new Promise(r=>metadataRelease=r);await route.fulfill({response});};
  await page.route('**/api/records/workbook',metadataRoute);
  const adding=page.evaluate(paths=>TentamusRecords.addExcel(paths),[excel[0],custom]);await metadataBegan;await page.click('#recordCancel');metadataRelease();await adding;
  await page.unroute('**/api/records/workbook',metadataRoute);await page.waitForTimeout(250);
  assert.equal(exportStarts,0);assert.equal((await page.evaluate(()=>TentamusRecords.rows())).length,1);assert(await page.locator('#recordImage').isHidden());
  await page.setViewportSize({width:700,height:800});await page.locator('#recordSave').scrollIntoViewIfNeeded();assert(await page.locator('#recordSave').isVisible());
  assert.deepStrictEqual(errors,[]);const report={version:'4.20.17',automaticExcelPreview:true,correctReferenceNames:true,exportPages:[2,1],pageNavigation:true,realZoomAndFitPage:true,expandedPreview:true,footerVisibleAtDesktopSizes:true,obsoleteImageRejected:true,externalPdfChangeRefreshed:true,exportCancellationAndRetry:true,metadataCancellation:true,collisionPreservedAndPartialRetry:true,pdfRenameAndUndo:true,partialRenameLatestUndoAccurate:true,customSheetAndRange:true,uppercasePdfExtension:true,resaveToAnotherFolder:true,openRenderedPdf:true,duplicateSelectionGuard:true,removeClearsPreview:true,pageErrors:errors};
  fs.writeFileSync(path.join(out,'records-results.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report));
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
