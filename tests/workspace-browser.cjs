const fs=require('fs'),path=require('path'),assert=require('assert');
const {chromium}=require(process.argv[2]);
const output=process.argv[3],app=process.argv[4],restart=process.argv[5]==='restart';
const base='http://127.0.0.1:47892';
const post=async(route,body)=>(await fetch(base+route,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})).json();
(async()=>{
 const ping=await(await fetch(base+'/api/ping')).json();
 assert.equal(path.resolve(ping.installDirectory),path.resolve(app));assert.equal(ping.version,'4.20.21');
 fs.mkdirSync(output,{recursive:true});
 if(!restart)assert((await post('/api/workspace',{hiddenFeatures:[],lastTab:'esign',lastPdfTab:'records',lastSettingsTab:'gen',sidebarCollapsed:false})).ok);
 const browser=await chromium.launch({channel:'chromium',headless:true});
 try{
  const context=await browser.newContext({viewport:{width:1500,height:950}}),page=await context.newPage(),errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  await page.route('**/api/settings',r=>r.fulfill({json:{ok:true}})); // Avoid changing Windows startup during a UI-only settings test.
  await page.route('**/api/sync/**',r=>r.fulfill({json:{ok:true,changed:false,hasPending:false,seq:0}}));
  await page.goto(base+(restart?'/':'/?tab=records'));await page.evaluate(()=>TentamusWorkspace.ready);
  if(restart){
   assert.equal(await page.locator('.pdf-sub-btn.primary').getAttribute('data-pdfsub'),'records');
   assert(await page.locator('#recordPane').isVisible());assert(await page.locator('#appSidebar').evaluate(n=>n.classList.contains('collapsed')));
   assert(await page.locator('[data-pdfsub=rename]').isHidden());
   assert.deepStrictEqual(errors,[]);console.log('PASS EXE restart and fresh browser restore last visible screen and settings');return;
  }
  assert(await page.locator('[data-pdfsub=rename]').isVisible());assert(await page.locator('[data-pdfsub=records]').isVisible());assert(await page.locator('[data-pdfsub=micro]').isVisible());
  assert.equal(await page.locator('[data-record-mode]').count(),0);
  await page.click('[data-pdfsub=rename]');assert(await page.locator('#reportRenamePane').isVisible());assert(await page.locator('#recordPane').isHidden());
  await page.click('[data-pdfsub=records]');assert(await page.locator('#reportRenamePane').isHidden());assert(await page.locator('#recordPane').isVisible());
  await page.click('[data-pdfsub=sign]');
  await page.click('#navSettingsBtn');await page.click('[data-sdtab=features]');
  await page.waitForFunction(()=>!document.getElementById('sdSaveBtn').disabled);
  assert.equal(await page.locator('#featureChoices input').count(),10);
  await page.screenshot({path:path.join(output,'feature-settings.png')});
  for(const box of await page.locator('#featureChoices input').all())await box.setChecked((await box.getAttribute('data-feature'))==='records');
  await page.click('#sdSaveBtn');await page.waitForFunction(()=>document.getElementById('featuresStatus').textContent.startsWith('Đã lưu'));
  const h=(await(await fetch(base+'/api/workspace')).json()).workspace;
  assert.deepStrictEqual(h.hiddenFeatures.sort(),['search','rawobs','m1a','tool','sign','merge','rename','micro','gemini'].sort());
  assert(await page.locator('.tab-btn[data-tab=search]').isHidden());assert(await page.locator('[data-pdfsub=rename]').isHidden());assert(await page.locator('#navSettingsBtn').isVisible());
  await page.click('.tab-btn[data-tab=esign]');assert(await page.locator('#recordPane').isVisible());
  await page.evaluate(()=>document.querySelector('[data-pdfsub=rename]').click());assert.equal(await page.locator('.pdf-sub-btn.primary').getAttribute('data-pdfsub'),'records');
  assert.equal(await page.locator('#appStatusBar').getAttribute('data-state'),'blocked');
  await page.click('#sidebarToggle');await page.evaluate(()=>new Promise(r=>setTimeout(r,60)));await page.evaluate(()=>TentamusWorkspace.flush());
  await page.screenshot({path:path.join(output,'records-only.png')});
  // A separate browser profile proves preferences are in config.ini.
  const fresh=await browser.newContext(),second=await fresh.newPage();await second.goto(base+'/');await second.evaluate(()=>TentamusWorkspace.ready);
  assert.equal(await second.locator('.pdf-sub-btn.primary').getAttribute('data-pdfsub'),'records');assert(await second.locator('[data-pdfsub=sign]').isHidden());await fresh.close();
  const bundle=await post('/api/config/export',{});
  assert.equal(bundle.workspace.lastPdfTab,'records');assert(bundle.workspace.hiddenFeatures.includes('rename'));
  await page.evaluate(()=>TentamusWorkspace.flush());
  await post('/api/workspace',{hiddenFeatures:[]});
  assert.equal((await post('/api/config/import',{config:bundle,importPaths:false,importSecrets:false})).ok,true);
  assert((await(await fetch(base+'/api/workspace')).json()).workspace.hiddenFeatures.includes('rename'));
  await page.evaluate(()=>TentamusWorkspace.reload());
  const bad=await post('/api/workspace',{hiddenFeatures:['settings']});assert.equal(bad.ok,false);
  const badBundle=JSON.parse(JSON.stringify(bundle));badBundle.workspace.lastPdfTab='<script>';
  assert.equal((await post('/api/config/import/preview',{config:badBundle})).ok,false);
  // Hide every working feature, then use the persistent Settings entry to restore one.
  await page.click('#sidebarToggle');await page.click('#navSettingsBtn');await page.click('[data-sdtab=features]');
  for(const box of await page.locator('#featureChoices input').all())await box.setChecked(false);
  await page.waitForFunction(()=>!document.getElementById('sdSaveBtn').disabled);await page.click('#sdSaveBtn');
  await page.waitForFunction(()=>document.querySelector('.tab-btn[data-tab=esign]').hidden);
  assert(await page.locator('#navSettingsBtn').isVisible());
  await page.locator('[data-feature=records]').check();await page.click('#sdSaveBtn');await page.waitForFunction(()=>!document.querySelector('.tab-btn[data-tab=esign]').hidden);
  await page.click('.tab-btn[data-tab=esign]');await page.click('[data-pdfsub=records]');await page.click('#sidebarToggle');
  await page.waitForTimeout(100);await page.evaluate(()=>TentamusWorkspace.flush());
  assert.deepStrictEqual(errors,[]);
  fs.writeFileSync(path.join(output,'workspace-results.json'),JSON.stringify({separatePdfTabs:true,featureVisibilitySaved:true,freshProfileRestore:true,allHiddenRecovery:true,portableConfiguration:true,hiddenShortcutBlocked:true,pageErrors:errors},null,2));
  console.log('PASS separate PDF tabs, persistent feature choices, fresh profile restore, all-hidden recovery, portable config validation');
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exit(1)});
