const fs = require('fs'), vm = require('vm'), assert = require('assert');
const script = fs.readFileSync(require('path').join(__dirname, '../extension/extension_updates.js'), 'utf8');
async function scenario({version='4.8.4', disk='4.8.5', ready=true, rollback=false, stateVersion=disk, name='Tentamus Lab Assistant', fail=false}, expected) {
  let reloads=0;
  const context=vm.createContext({chrome:{runtime:{getManifest:()=>({version}),getURL:p=>'chrome-extension://test/'+p,reload:()=>reloads++}},fetch:async (url, options)=>{
    assert.strictEqual(options.cache,'no-store'); if(fail)throw Error('temporarily unavailable');
    return {ok:true,json:async()=>url.endsWith('update-state.json')?{ready,rollback,version:stateVersion}:{manifest_version:3,name,version:disk}};
  }});
  vm.runInContext(script,context);
  await Promise.all([context.TentamusExtensionUpdates.check(),context.TentamusExtensionUpdates.check()]);
  await context.TentamusExtensionUpdates.check();
  assert.strictEqual(reloads,expected);
}
(async()=>{
  await scenario({},1);
  await scenario({disk:'4.8.4'},0);
  await scenario({disk:'4.8.3'},0);
  await scenario({disk:'4.8.3',rollback:true},1);
  await scenario({disk:'4.8.3',rollback:true,ready:false},0);
  await scenario({ready:false},0);
  await scenario({stateVersion:'4.8.4'},0);
  await scenario({name:'Other extension'},0);
  await scenario({fail:true},0);
  await scenario({disk:'invalid'},0);
  console.log('PASS reload once, same/older/malformed versions, pending/incomplete publish, wrong identity and transient read failure');
})().catch(error=>{console.error(error);process.exit(1)});
