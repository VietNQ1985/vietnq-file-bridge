const assert=require('node:assert/strict'),{randomUUID}=require('node:crypto');
globalThis.crypto||=( {randomUUID} );
const Client=require('../assets/gemini_client.js');
const tick=()=>new Promise(r=>setImmediate(r));
(async()=>{
 const pending=[],cancelled=[],busy=[],tasks=[];
 const client=new Client({
  request:(route,options)=>new Promise(resolve=>pending.push({route,options,resolve})),
  cancelRequest:id=>cancelled.push(id),onBusy:value=>busy.push(value),
  status:{begin(label){const states=[];const task={label,id:randomUUID(),states,finish(state){states.push(state)},onCancel(handler){this.cancel=handler}};tasks.push(task);return task;}}
 });
 const old=client.begin('compare all files');
 const result=old.fetch('/api/gemini/compare-sample',{code:'TEST'}).catch(e=>e);
 assert.equal(JSON.parse(pending[0].options.body).operationId,old.id);
 assert.equal(pending[0].options.signal.aborted,false);
 tasks[0].cancel();await tick();
 assert.equal(pending[0].options.signal.aborted,true);
 assert.deepEqual(cancelled,[old.id]);assert.equal(client.active,null);
 const fresh=client.begin('new operation');
 pending[0].resolve({json:async()=>({ok:true,text:'late reply'})});
 assert.equal((await result).name,'AbortError');
 old.finish('cancelled');assert.equal(client.active,fresh,'Old cleanup must not unlock the new operation');
 const next=fresh.fetch('/api/gemini/ask',{});
 pending[1].resolve({json:async()=>({ok:true,text:'current reply'})});
 assert.equal((await next).text,'current reply');fresh.finish();assert.equal(client.active,null);
 const body=client.begin('body arrives late');let sendBody;
 const bodyResult=body.fetch('/api/gemini/ask',{}).catch(e=>e);
 pending[2].resolve({json:()=>new Promise(resolve=>sendBody=resolve)});await tick();
 client.cancel();sendBody({ok:true,text:'late JSON'});
 assert.equal((await bodyResult).name,'AbortError');
 const failed=client.begin('network failed');failed.finish('error');await tick();
 assert.ok(cancelled.includes(failed.id),'Transport failure must cancel the backend too');
 const timed=new Client({request:async()=>{throw new DOMException('deadline','AbortError')},cancelRequest:id=>cancelled.push(id),status:client.status});
 const deadline=timed.begin('timeout');await assert.rejects(deadline.fetch('/api/gemini/ask',{}),{name:'AbortError'});await tick();
 assert.equal(timed.active,null);assert.ok(cancelled.includes(deadline.id));
 assert.equal(busy.at(-1),false);
 // Exercise the actual compare-all button handler from the shipped HTML.
 const fs=require('node:fs'),vm=require('node:vm'),html=fs.readFileSync(require('node:path').join(__dirname,'../assets/viewer_v2.html'),'utf8');
 const block=html.slice(html.indexOf("const compareAllFilesBtn ="),html.indexOf('// ================= BATCH QA AUDIT'));
 const requests=[],messages=[],stopped=[],elements=new Map();let context;
 const actor=new Client({request:(route,options)=>new Promise(resolve=>requests.push({route,options,resolve})),cancelRequest:id=>stopped.push(id),status:client.status,onBusy:value=>context.geminiBusy=value});
 context=vm.createContext({geminiClient:actor,geminiBusy:false,bridgeOnline:true,geminiHasKey:true,
  byId:id=>{if(!elements.has(id))elements.set(id,{dataset:{},disabled:false});return elements.get(id);},
  searchCodeInput:{value:'TEST'},code:'TEST',buildSampleRowsText:()=>'',geminiQuickPrompts:[{}, {prompt:'compare-single'}, {}, {prompt:'compare-all-internal',label:'Đối chiếu tất cả file mẫu'}],
  appendGeminiMsg:(role,text)=>messages.push({role,text}),document:{createElement:()=>({remove(){this.removed=true;}})},
  geminiMessages:{append(){},scrollTop:0,scrollHeight:1},pathInput:{value:'test-folder'},allChk:{checked:true},geminiModelSelect:{value:'test'},escapeHtml:s=>s,
  TentamusStatus:{resultDetails:()=>({}),time:()=>''},refreshCacheBadge(){}
 });
 vm.runInContext(block+';globalThis.compareClick=compareAllFilesBtn.onclick;',context);
 const oldClick=context.compareClick();const oldId=actor.active.id;actor.cancel();await tick();
 assert.equal(JSON.parse(requests[0].options.body).prompt,'compare-all-internal','Bulk comparison must use its own fourth configured prompt');
 assert(!messages.some(m=>m.role==='user'&&m.text.includes('compare-all-internal')),'The internal prompt must not appear in chat');
 const newClick=context.compareClick();const newId=actor.active.id;
 requests[0].resolve({json:async()=>({ok:true,text:'obsolete comparison'})});await oldClick;
 assert.equal(actor.active.id,newId);assert.equal(context.geminiBusy,true);assert.ok(stopped.includes(oldId));
 assert.ok(!messages.some(m=>m.text==='obsolete comparison'));
 requests[1].resolve({json:async()=>({ok:true,text:'fresh comparison'})});await newClick;
 assert.equal(context.geminiBusy,false);assert.ok(messages.some(m=>m.text==='fresh comparison'));
 console.log('PASS stop, request identity, late headers/JSON, stale cleanup, backend cancel and restart');
})().catch(e=>{console.error(e);process.exit(1)});
