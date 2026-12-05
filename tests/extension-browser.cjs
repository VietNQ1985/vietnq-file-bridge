// Run with the bundled Playwright module path as argv[2]. Uses a disposable
// Chrome for Testing profile, no real ERP data or user browser/profile changes.
const fs=require('fs'),path=require('path'),os=require('os'),assert=require('assert'),{execFileSync}=require('child_process');
const {chromium}=require(process.argv[2]||'playwright');
const repo=path.resolve(__dirname,'..'),root=fs.mkdtempSync(path.join(os.tmpdir(),'tentamus-ext-test-'));
const loaded=path.join(root,'loaded'),next=path.join(root,'next');
fs.cpSync(path.join(repo,'extension'),loaded,{recursive:true});fs.cpSync(loaded,next,{recursive:true});
const manifest=JSON.parse(fs.readFileSync(path.join(next,'manifest.json')));
const original=manifest.version;
const parts=original.split('.').map(Number);parts[parts.length-1]++;manifest.version=parts.join('.');
fs.writeFileSync(path.join(next,'manifest.json'),JSON.stringify(manifest));
fs.writeFileSync(path.join(next,'update-state.json'),JSON.stringify({ready:true,version:manifest.version}));
fs.appendFileSync(path.join(next,'arito_hook.js'),`\nwindow.__tentamusFixtureRevision=${JSON.stringify(manifest.version)};\n`);
const pwsh=path.join(process.env.WINDIR,'System32/WindowsPowerShell/v1.0/powershell.exe');
function publish(commit=false){
  execFileSync(pwsh,['-NoProfile','-ExecutionPolicy','Bypass','-File',path.join(__dirname,'publish-extension-fixture.ps1'),'-SourceDirectory',next,'-TargetDirectory',loaded,'-BackupDirectory',path.join(root,'backup'),...(commit?['-CommitOnly']:[])],{stdio:'pipe',windowsHide:true});
}
(async()=>{
  const context=await chromium.launchPersistentContext(path.join(root,'profile'),{channel:'chromium',headless:true,args:[`--disable-extensions-except=${loaded}`,`--load-extension=${loaded}`]});
  try{
    await context.route('http://127.0.0.1:47892/**',route=>route.fulfill({contentType:'application/json',headers:{'Access-Control-Allow-Origin':'*'},body:JSON.stringify({ok:true,version:'TEST',changed:false,hasPending:false,seq:1})}));
    // Initialize only this disposable development profile through Chrome's own
    // extension UI API, equivalent to the initial Load unpacked prerequisite.
    // Production Setup never invokes this API or changes any user preference.
    const settings=await context.newPage();
    await settings.goto('chrome://extensions/');
    await settings.evaluate(()=>new Promise(resolve=>chrome.developerPrivate.updateProfileConfiguration({inDeveloperMode:true},resolve)));
    await settings.close();
    let worker=context.serviceWorkers()[0]||await context.waitForEvent('serviceworker');
    const id=new URL(worker.url()).host;
    assert.strictEqual(await worker.evaluate(()=>chrome.runtime.getManifest().version),original);
    const alarms=await worker.evaluate(()=>chrome.alarms.getAll());
    assert(alarms.some(a=>a.name==='tentamus-check-installed-extension'&&a.periodInMinutes===1));
    publish();
    assert.strictEqual(await worker.evaluate(()=>TentamusExtensionUpdates.check()),false);
    assert.strictEqual(await worker.evaluate(()=>chrome.runtime.getManifest().version),original);
    console.log('PASS real browser keeps old runtime while Setup publish is pending');
    publish(true);
    // Schedule the real production alarm handler early, rather than waiting a
    // full minute. No runtime.reload call or folder re-selection in the test.
    await worker.evaluate(()=>chrome.alarms.create('tentamus-check-installed-extension',{when:Date.now()+1000,periodInMinutes:1}));
    console.log('Published browser fixture:',JSON.stringify(await worker.evaluate(async()=>({current:chrome.runtime.getManifest().version,disk:(await(await fetch(chrome.runtime.getURL('manifest.json'),{cache:'no-store'})).json()).version,state:await(await fetch(chrome.runtime.getURL('update-state.json'),{cache:'no-store'})).json()}))));
    let updated;
    const deadline=Date.now()+20000;
    while(Date.now()<deadline&&!updated){
      for(const candidate of context.serviceWorkers()){
        try{if(await candidate.evaluate(()=>chrome.runtime.getManifest().version)===manifest.version){updated=candidate;break}}catch(_){}
      }
      if(!updated)await new Promise(resolve=>setTimeout(resolve,100));
    }
    if(!updated){
      console.log('Worker diagnostics:',JSON.stringify(await worker.evaluate(async()=>({current:chrome.runtime.getManifest().version,alarms:await chrome.alarms.getAll(),now:Date.now(),state:TentamusExtensionUpdates.state(),direct:await TentamusExtensionUpdates.check()})).catch(e=>({error:String(e)}))));
      const debugPage=await context.newPage();
      try{await debugPage.goto(`chrome-extension://${id}/popup.html`);console.log('Popup diagnostics:',JSON.stringify(await debugPage.evaluate(()=>({version:chrome.runtime.getManifest().version,body:document.body.innerText}))));}catch(e){console.log('Popup error:',String(e))}
      throw Error('The real browser did not adopt the new version after commit/alarm');
    }
    worker=updated;
    assert.strictEqual(new URL(worker.url()).host,id);
    assert.strictEqual(await worker.evaluate(()=>chrome.runtime.getManifest().version),manifest.version);
    console.log('PASS real alarm reloads updated extension automatically; extension ID unchanged');
    const page=await context.newPage();
    await context.route('https://test.arito.vn/**',route=>route.fulfill({contentType:'text/html',body:'<!doctype html><html><body><h1>Isolated Arito fixture</h1></body></html>'}));
    await page.goto('https://test.arito.vn/extension-test');
    await page.waitForFunction(()=>window.__vietnqAritoHookLoaded===true);
    assert.strictEqual(await page.evaluate(()=>window.__tentamusFixtureRevision),manifest.version);
    console.log('PASS Arito content script still loads after automatic update');
    const report={browser:await context.browser().version(),oldVersion:original,newVersion:manifest.version,id,automaticReload:true,manualFolderSelection:false,aritoScriptLoaded:true};
    // Emulate the first upgrade from a legacy manifest with no service worker.
    // The updated popup must bootstrap runtime.reload without choosing a folder.
    const legacyRoot=path.join(root,'legacy');fs.cpSync(path.join(repo,'extension'),legacyRoot,{recursive:true});
    const legacyManifest=JSON.parse(fs.readFileSync(path.join(legacyRoot,'manifest.json')));
    legacyManifest.version='4.8.3';delete legacyManifest.background;delete legacyManifest.permissions;
    fs.writeFileSync(path.join(legacyRoot,'manifest.json'),JSON.stringify(legacyManifest));
    fs.writeFileSync(path.join(legacyRoot,'update-state.json'),JSON.stringify({ready:true,version:'4.8.3'}));
    const oldContext=await chromium.launchPersistentContext(path.join(root,'legacy-profile'),{channel:'chromium',headless:true,args:[`--disable-extensions-except=${legacyRoot}`,`--load-extension=${legacyRoot}`]});
    try{
      await oldContext.route('http://127.0.0.1:47892/**',route=>route.fulfill({contentType:'application/json',headers:{'Access-Control-Allow-Origin':'*'},body:JSON.stringify({ok:true,version:'TEST',changed:false,hasPending:false,seq:1})}));
      const extensionSettings=await oldContext.newPage();await extensionSettings.goto('chrome://extensions/');
      await extensionSettings.evaluate(()=>new Promise(resolve=>chrome.developerPrivate.updateProfileConfiguration({inDeveloperMode:true},resolve)));
      const entries=await extensionSettings.evaluate(()=>new Promise(resolve=>chrome.developerPrivate.getExtensionsInfo({},resolve)));
      const legacyId=entries.find(e=>e.name==='Tentamus Lab Assistant').id;
      assert.strictEqual(oldContext.serviceWorkers().length,0);
      execFileSync(pwsh,['-NoProfile','-ExecutionPolicy','Bypass','-File',path.join(__dirname,'publish-extension-fixture.ps1'),'-SourceDirectory',path.join(repo,'extension'),'-TargetDirectory',legacyRoot,'-BackupDirectory',path.join(root,'legacy-backup')],{stdio:'pipe',windowsHide:true});
      execFileSync(pwsh,['-NoProfile','-ExecutionPolicy','Bypass','-File',path.join(__dirname,'publish-extension-fixture.ps1'),'-SourceDirectory',path.join(repo,'extension'),'-TargetDirectory',legacyRoot,'-CommitOnly'],{stdio:'pipe',windowsHide:true});
      const popup=await oldContext.newPage();await popup.goto(`chrome-extension://${legacyId}/popup.html`).catch(()=>{});
      const limit=Date.now()+10000;let bootstrapped=false;
      while(Date.now()<limit&&!bootstrapped){for(const candidate of oldContext.serviceWorkers()){try{bootstrapped=new URL(candidate.url()).host===legacyId&&await candidate.evaluate(()=>chrome.runtime.getManifest().version)===original}catch(_){}}if(!bootstrapped)await new Promise(r=>setTimeout(r,100))}
      assert(bootstrapped,'Legacy popup did not enable the new updater');
      report.legacyPopupBootstrap=true;
      console.log('PASS first legacy upgrade activates the updater from the popup, same ID/path, no folder selection');
    }finally{await oldContext.close()}
    fs.writeFileSync(path.join(repo,'target/extension-browser-results.json'),JSON.stringify(report,null,2));
    console.log(JSON.stringify(report));
  }finally{await context.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
