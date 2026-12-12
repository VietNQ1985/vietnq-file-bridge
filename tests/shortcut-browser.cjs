const fs=require('fs'),path=require('path'),assert=require('assert'),crypto=require('crypto');
const {chromium}=require(process.argv[2]),output=process.argv[3],app=process.argv[4],base='http://127.0.0.1:47892';
const hash=p=>crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex');
(async()=>{
 const ping=await(await fetch(base+'/api/ping')).json();
 assert.equal(path.resolve(ping.installDirectory),path.resolve(app));assert.equal(ping.version,'4.20.22');
 const root=path.join(output,'shortcut-fixtures'),sourceDir=path.join(root,'Nguồn có dấu'),otherDir=path.join(root,'Nguồn khác');
 const folders=['SAMPLE-A','SAMPLE-B'],template=path.join(root,'TEMPLATE','SG-LSG-HL');
 for(const d of [sourceDir,otherDir,template,...folders.map(f=>path.join(root,f,'SG-LSG-HL'))])fs.mkdirSync(d,{recursive:true});
 const source=path.join(sourceDir,'Phiếu thử nghiệm.txt'),other=path.join(otherDir,path.basename(source));
 fs.writeFileSync(source,'Original test source');fs.writeFileSync(other,'Replacement test source');
 const links=folders.map(f=>path.join(root,f,'SG-LSG-HL',path.basename(source)+'.lnk'));
 const browser=await chromium.launch({channel:'chromium',headless:true});
 try{
  const page=await browser.newPage({viewport:{width:1500,height:950}}),errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.route('**/api/sync/**',r=>r.fulfill({json:{ok:true,changed:false,hasPending:false,seq:0}}));
  await page.goto(base+'/?tab=tool');await page.evaluate(()=>TentamusWorkspace.ready);
  await page.waitForFunction(()=>document.querySelector('#toolModeHelp').textContent.includes('Bridge đang kết nối'));
  const nativeHelp=await page.locator('#toolModeHelp').innerText();assert.match(nativeHelp,/\.lnk thật/);assert(!nativeHelp.includes('.url'));
  await page.evaluate(t=>document.querySelector('#pathInput').value=t,template);
  await page.locator('#bridgeSrcFileInput').fill(source);await page.locator('#folderList').fill(folders.join('\n'));
  await page.locator('input[name=toolMode][value=shortcut]').check();
  async function run(){const response=page.waitForResponse(r=>r.url()===base+'/api/tool'&&r.request().method()==='POST');await page.click('#runToolBtn');const data=await(await response).json();await page.waitForFunction(()=>!document.querySelector('#runToolBtn').disabled);return data;}
  const created=await run();assert.equal(created.success,2);assert.equal(created.error,0);
  const expectedHeader='4c0000000114020000000000c000000000000046';
  for(const lnk of links){assert.equal(fs.readFileSync(lnk).subarray(0,20).toString('hex'),expectedHeader);}
  async function resolve(expected){for(const lnk of links){const res=await fetch(base+'/api/file?path='+encodeURIComponent(lnk));assert(res.ok);assert.equal(await res.text(),fs.readFileSync(expected,'utf8'));}}
  await resolve(source);const before=links.map(hash);
  await page.locator('#bridgeSrcFileInput').fill(other);const skipped=await run();assert.equal(skipped.skip,2);assert.equal(skipped.success,0);assert.deepStrictEqual(links.map(hash),before);await resolve(source);
  await page.locator('#overwriteChk').check();const overwritten=await run();assert.equal(overwritten.success,2);assert.equal(overwritten.error,0);await resolve(other);
  let requests=0;page.on('request',r=>{if(r.url()===base+'/api/tool'&&r.method()==='POST')requests++;});
  await page.locator('#bridgeSrcFileInput').fill('');await page.evaluate(p=>{bridgeSrcFolderPath=p;document.querySelector('#srcDirDisplay').value=p;},sourceDir);
  await page.click('#runToolBtn');assert.match(await page.locator('#toolLog').innerText(),/Chọn file nguồn để tạo shortcut \.lnk/);assert.equal(requests,0);
  await page.evaluate(()=>applyBridgeUi(false));const webHelp=await page.locator('#toolModeHelp').innerText();assert.match(webHelp,/\.url/);assert.match(webHelp,/quyền ghi/);
  await page.evaluate(()=>applyBridgeUi(true));await page.screenshot({path:path.join(output,'native-shortcut.png')});assert.deepStrictEqual(errors,[]);
  const report={version:ping.version,nativeHelp,webHelp,nativeLinksCreated:created.success,unicodeTargetReadback:true,existingLinksSkipped:skipped.skip,skipPreservedHash:true,overwrittenLinks:overwritten.success,overwriteTargetReadback:true,folderOnlyBlockedBeforeRequest:true,pageErrors:errors};
  fs.writeFileSync(path.join(output,'shortcut-results.json'),JSON.stringify(report,null,2));console.log(JSON.stringify(report));
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
