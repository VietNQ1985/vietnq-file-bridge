// UI selection and signing-request tests use a fixture picker/certificate response.
// The final merge runs against the real Rust engine with synthetic PDFs.
const fs=require('fs'),path=require('path'),assert=require('assert');
const {chromium}=require(process.argv[2]),output=process.argv[3],app=process.argv[4],base='http://127.0.0.1:47892';
const post=async(url,body)=>(await fetch(base+url,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})).json();
(async()=>{
 assert.equal(path.resolve((await(await fetch(base+'/api/ping')).json()).installDirectory),path.resolve(app));
 await post('/api/workspace',{hiddenFeatures:[],lastTab:'esign',lastPdfTab:'records',sidebarCollapsed:false});
 const browser=await chromium.launch({channel:'chromium',headless:true});
 try{
  const page=await browser.newPage({viewport:{width:1500,height:950}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
  // Compress the former two-minute deadline to 50 ms. The fixture dialog takes
  // 120 ms: selection must still complete while the user is browsing.
  await page.addInitScript(()=>{const nativeSetTimeout=window.setTimeout;window.setTimeout=(callback,delay,...args)=>nativeSetTimeout(callback,delay===120000?50:delay,...args);});
  let certCalls=0,pickerCalls=0,contentReads=0,mode='success',signed=null;
  let selection=Array.from({length:500},(_,i)=>'C:\\fixture\\sample-'+i+'.pdf');
  const expected=[...selection];
  selection.push('C:\\FIXTURE\\SAMPLE-0.PDF','C:\\fixture\\wrong.txt');
  await page.route('**/api/sync/**',r=>r.fulfill({json:{ok:true,changed:false,hasPending:false,seq:0}}));
  await page.route('**/api/esign/certs',async r=>{certCalls++;await new Promise(done=>setTimeout(done,150));await r.fulfill({json:{ok:true,certs:[{thumbprint:'TEST-ONLY-UI',subject:'Synthetic certificate for request validation',pdfSigningCapable:true}]}});});
  await page.route('**/api/pick-pdf-files',async r=>{pickerCalls++;await new Promise(done=>setTimeout(done,120));await r.fulfill({json:mode==='error'?{ok:false,error:'Synthetic picker error'}:{ok:true,paths:mode==='cancel'?[]:selection}});});
  await page.route('**/api/file?**',r=>{contentReads++;return r.abort();});
  await page.route('**/api/esign/sign',r=>{signed=r.request().postDataJSON();return r.fulfill({json:{ok:true,okCount:signed.files.length,errCount:0,results:[]}});});
  await page.goto(base+'/?tab=records');await page.evaluate(()=>TentamusWorkspace.ready);
  await page.waitForTimeout(250);assert.equal(certCalls,0,'Records must not enumerate certificates');
  await page.click('[data-pdfsub=merge]');await page.waitForTimeout(180);assert.equal(certCalls,0,'Merge must not enumerate certificates');
  await page.click('[data-pdfsub=sign]');await page.waitForFunction(()=>document.querySelector('#esignCertSel').value==='TEST-ONLY-UI');
  await page.click('#esignPickFile');await page.evaluate(()=>document.getElementById('esignPickFile').click());
  await page.waitForFunction(()=>!document.getElementById('esignPickFile').disabled);
  assert.equal(pickerCalls,1);assert.equal(await page.locator('#esignFileList .pill').count(),500);
  const signLoad=await page.locator('#esignStatus').innerText();assert.match(signLoad,/Tổng 500 file/);
  assert.equal(contentReads,0);await page.click('#esignRunBtn');await page.waitForFunction(()=>!document.getElementById('esignRunBtn').disabled);
  assert.deepStrictEqual(signed.files,expected); // No real signing or certificate creation occurs.
  await page.click('[data-pdfsub=records]');await page.click('[data-pdfsub=sign]');await page.waitForTimeout(100);assert.equal(certCalls,1,'Use cached certificate list');
  await page.click('#esignRefreshCerts');await page.waitForFunction(()=>!document.getElementById('esignRefreshCerts').disabled);assert.equal(certCalls,2);
  await page.click('[data-pdfsub=merge]');await page.click('#mergePickFile');await page.waitForFunction(()=>!document.getElementById('mergePickFile').disabled);
  assert.equal(await page.locator('#mergeList>div').count(),500);
  const mergeLoad=await page.locator('#mergeStatus').innerText();assert.match(mergeLoad,/Tổng 500 file/);
  await page.click('#mergePickFile');await page.waitForFunction(()=>!document.getElementById('mergePickFile').disabled);assert.equal(await page.locator('#mergeList>div').count(),500,'Repeated selection must not duplicate paths');
  mode='cancel';await page.click('#mergePickFile');await page.waitForFunction(()=>!document.getElementById('mergePickFile').disabled);assert.equal(await page.locator('#mergeList>div').count(),500);
  mode='error';await page.click('#mergePickFile');await page.waitForFunction(()=>!document.getElementById('mergePickFile').disabled);assert.match(await page.locator('#mergeStatus').innerText(),/Synthetic picker error/);
  assert.equal(contentReads,0);
  mode='success';selection=[path.resolve(__dirname,'fixtures/embedded.pdf'),path.resolve(__dirname,'fixtures/scanned.pdf')];
  await page.click('#mergeClear');await page.click('#mergePickFile');await page.waitForFunction(()=>!document.getElementById('mergePickFile').disabled);
  await page.locator('#mergeList>div').first().getByRole('button',{name:'↓',exact:true}).click();
  await page.locator('#mergeOutDir').fill(output);const name='merged-'+Date.now()+'.pdf';await page.locator('#mergeOutName').fill(name);
  const resultPromise=page.waitForResponse(r=>r.url()===base+'/api/pdf/merge');
  await page.click('#mergeRunBtn');const result=await(await resultPromise).json();assert(result.ok,JSON.stringify(result));assert.equal(result.fileCount,2);assert(fs.existsSync(result.output));
  await page.waitForFunction(()=>!document.getElementById('mergeRunBtn').disabled);
  await page.screenshot({path:path.join(output,'multi-pdf-merge.png')});
  const ms=text=>Number(text.match(/Nạp danh sách (\d+) ms/)[1]);
  assert(ms(signLoad)<2000&&ms(mergeLoad)<2000);
  assert.deepStrictEqual(errors,[]);
  const report={signRequestPathsVerified:500,mergeSelectionPaths:500,signListLoadMs:ms(signLoad),mergeListLoadMs:ms(mergeLoad),longPickerSurvivesFormerDeadline:true,noReadBeforeProcessing:true,certificateLoadOnSignOnly:true,duplicateGuard:true,cancelAndErrorRecovery:true,realMerge:result,mergeOrder:[selection[1],selection[0]],pageErrors:errors};
  fs.writeFileSync(path.join(output,'pdf-picker-results.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report));
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
