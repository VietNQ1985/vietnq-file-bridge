const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),assert=require('node:assert/strict');
function scenario(kind,port='47892'){
 const nodes=new Map(),requests=[],notices=[];
 class Node{
  constructor(){this.children=[];this.open=false;this.dataset={};this.disabled=false;this._text='';}
  set textContent(s){this._text=s;notices.push(s);}get textContent(){return this._text;}
  set innerHTML(_){throw Error('Update notes must never be rendered as HTML');}
  append(...children){this.children.push(...children);}replaceChildren(){this.children=[];}
  showModal(){this.open=true;}close(){this.open=false;}addEventListener(){}
  querySelectorAll(){return [...nodes.values(),...this.children.flatMap(child=>[child,...child.children])];}
 }
 const get=id=>{if(!nodes.has(id))nodes.set(id,new Node());return nodes.get(id);};
 const result={ok:true,hasUpdate:true,updateKind:kind,assetName:kind==='patch'?'update.json':'App_Lite_Setup.exe',assetSize:kind==='patch'?7*1048576:70*1048576,changedFiles:6,reusedFiles:100,currentVersion:'4.20.19',latestVersion:'99.0.0',reviewId:'verified-release',releaseNotes:'Fix\n<img src=x onerror=alert(1)>',checkedAt:Date.now()};
 const context=vm.createContext({window:{},location:{port},document:{getElementById:get,createElement:()=>new Node()},setTimeout(){},setInterval(){},console,
  async bridgeFetch(url,options){requests.push({url,options});return {json:async()=>url.includes('/check')?result:{ok:false,error:'fixture: no real update'}};}});
 vm.runInContext(fs.readFileSync(path.join(__dirname,'../assets/updates.js'),'utf8'),context);
 return{get,requests,notices,api:context.window.TentamusUpdates};
}
(async()=>{
 for(const kind of ['patch','setup']){
  const t=scenario(kind);await t.api.check(true);t.api.review();
  const text=t.get('vdContent').children.map(n=>n.textContent).join('\n');
  assert(text.includes('<img src=x onerror=alert(1)>'),'Notes must remain text');
  if(kind==='patch'){assert(text.includes('Bản vá'));assert(text.includes('Thay 6 file'));assert(text.includes('100 file'));assert(!text.includes('update.json'));}
  else assert(text.includes('App_Lite_Setup.exe'));
  assert.equal(t.requests.length,1,'Review must not install');
  const install=t.get('vdActions').children.find(n=>n.textContent==='Lưu bản hiện tại và cập nhật');assert(install);
  await install.onclick();
  const request=t.requests.find(r=>r.url.endsWith('/install'));assert.deepEqual(JSON.parse(request.options.body),{reviewId:'verified-release',confirmed:true});
  assert.equal(t.get('vdMessage').textContent,'fixture: no real update');assert.equal(install.disabled,false);
  assert(t.notices.some(n=>n.includes(kind==='patch'?'các file thay đổi':'Setup')));
 }
 const local=scenario('patch','47893');await local.api.check(true);local.api.review();local.api.history();
 assert.equal(local.requests.length,0,'Isolated local trial must not check or install releases');assert.equal(local.get('vcReview').hidden,true);
 console.log('PASS update UI: patch size/reuse, legacy Setup, plain-text changelog, explicit click, review proof, failed update recovery and isolated local trial');
})().catch(error=>{console.error(error);process.exitCode=1});
