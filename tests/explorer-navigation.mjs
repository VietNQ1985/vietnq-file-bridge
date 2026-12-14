// DOM regression only; does not drive a browser or access the user's files.
import fs from 'node:fs';
import vm from 'node:vm';
import assert from 'node:assert/strict';
import {performance} from 'node:perf_hooks';
import {webcrypto} from 'node:crypto';
import {pathToFileURL} from 'node:url';
if(!process.argv[2])throw Error('Pass a path to linkedom/worker.js (test dependency only).');
const {parseHTML}=await import(pathToFileURL(process.argv[2]).href);
const before=process.argv.includes('--before');
const qa=process.argv.includes('--qa');
const source=fs.readFileSync(qa&&process.argv[5]?process.argv[5]:before?process.argv[4]:new URL('../assets/explorer.js',import.meta.url),'utf8');
const markup=fs.readFileSync(new URL('../assets/viewer_v2.html',import.meta.url),'utf8');
const {window,document}=parseHTML(markup);
const pane=document.getElementById('tab-explorer');pane.classList.add('active');
const box=document.getElementById('exFiles');
Object.defineProperty(box,'clientWidth',{value:1000});Object.defineProperty(box,'clientHeight',{value:450});
const timers=new Set();
const later=(fn,ms=0)=>{let id=setTimeout(()=>{timers.delete(id);fn();},ms);timers.add(id);return id;};
const stop=id=>{timers.delete(id);clearTimeout(id);};
const observers=[];
class MutationObserver {constructor(fn){this.fn=fn;observers.push(this);}observe(target){this.target=target;}disconnect(){}}
class ResizeObserver {observe(){}disconnect(){}}
let serial=0,requests=0,liveRequests=0,abortedRequests=0,previewRequests=0;
const activeUrls=new Set();
class TestURL extends URL {static createObjectURL(){const value='blob:explorer-test-'+(++serial);activeUrls.add(value);return value;}static revokeObjectURL(value){activeUrls.delete(value);}}
const jobs=new Map(),calls=new Map();
let pausedBatch, resumeBatch, writeAttempts=0;
const instant='C:\\Inline',branch='C:\\Branch';
let extraPolls=0,unneededReleases=0;
let now=1000000, names=['old.txt','delete.txt'], failure='', revision=0;
const small='C:\\Retained', large='C:\\BigQA';
class Clock extends Date{static now(){return now;}}
const root='C:\\';
const makeFolder=(path,name)=>({path,name,isDir:true,size:0,modifiedMs:1,reparse:false});
const makeFile=(path,name)=>({path,name,isDir:false,size:100,modifiedMs:1,reparse:false});
const samples='C:\\Sample Code 2026';
let sampleLookups=0,sampleStarts=0,continueScan,firstBatch;
function listing(path,hidden){
  if(path===small)return [...names,...(hidden?['hidden.txt']:[])].map(n=>makeFile(path+'\\'+n,n));
  if(path===large)return Array.from({length:100003},(_,i)=>{
    const n='F'+String(i).padStart(6,'0')+'-'+revision;
    return makeFolder(path+'\\'+n,n);
  });
  if(path===samples)return Array.from({length:100003},(_,i)=>{
    const name='26-'+String(i).padStart(6,'0');
    return makeFolder(path+'\\'+name,name);
  });
  if(path.includes('Large'))return Array.from({length:5000},(_,i)=>makeFile(path+'\\Record'+i+'.txt','Record'+i+'.txt'));
  if(path.includes('Preview'))return [makeFile(path+'\\record.pdf','record.pdf')];
  if(path===root)return [makeFolder('C:\\Lab','Lab')];
  if(path==='C:\\Lab')return Array.from({length:240},(_,i)=>{const name='Batch'+String(i).padStart(3,'0');return makeFolder(path+'\\'+name,name);});
  if(/^C:\\Lab\\Batch\d+$/.test(path))return Array.from({length:80},(_,i)=>makeFolder(path+'\\Sub'+i,'Sub'+i));
  return Array.from({length:20},(_,i)=>makeFile(path+'\\Record'+i+'.txt','Record'+i+'.txt'));
}
async function fetchMock(url,options={}){
  requests++;liveRequests++;
  try{
    if(options.signal?.aborted){abortedRequests++;throw new DOMException('Aborted','AbortError');}
    const u=new URL(url),route=u.pathname.split('/').pop(),body=options.body?JSON.parse(options.body):{};
    const delayed=route==='list'&&body.path.includes('SlowStart')||route==='job'&&jobs.get(u.searchParams.get('id'))?.path.includes('SlowJob');
    if(delayed)await new Promise((resolve,reject)=>{const abort=()=>{stop(timer);abortedRequests++;reject(new DOMException('Aborted','AbortError'));};const timer=later(()=>{options.signal?.removeEventListener('abort',abort);resolve();},80);options.signal?.addEventListener('abort',abort,{once:true});});
    if(route==='file'){previewRequests++;return {ok:true,blob:async()=>new Blob(['%PDF-test'],{type:'application/pdf'})};}
    if(['operate','clipboard'].includes(route))writeAttempts++;
    let data={ok:true};
    if(route==='roots')data={ok:true,roots:['Z','C','Y','D'].map(letter=>({path:letter+':\\',name:'Ổ '+letter+':',group:'drive'})),home:root,preferences:{path:root,preview:false,counts:false}};
    if(route==='list'){
      const id=String(++serial);
      if(body.path===instant||body.path===branch){
        assert(body.waitForBatch);
        const done=body.path===instant;
        const items=Array.from({length:done?1:120},(_,i)=>makeFolder(body.path+'\\item'+i,'item'+i));
        if(!done)jobs.set(id,{path:branch,items:[]});
        data={ok:true,jobId:done?'inline':id,released:done,initial:{done,cursor:1,hasMore:!done,
          events:[{items}],result:done?{ok:true,path:body.path,count:1}:null}};
        return {ok:true,json:async()=>data};
      }
      if(body.sampleCode){
        sampleLookups++;
        jobs.set(id,{path:body.path,lookup:body.sampleCode});
      }else{
        if(body.path===samples)sampleStarts++;
        calls.set(body.path,(calls.get(body.path)||0)+1);
        const items=listing(body.path,body.showHidden);
        jobs.set(id,{path:body.path,items:body.compactFolders?items.map(n=>[n.name,1,1]):items});
      }
      data={ok:true,jobId:id,folderBase:body.compactFolders?body.path:undefined};
    }
    if(route==='job'){
      const j=jobs.get(u.searchParams.get('id'));
      if(!j||j.path===branch)extraPolls++;
      if(j.lookup){
        if(j.lookup==='26-099999')await new Promise(r=>later(r,140));
        const item=makeFolder(j.path+'\\'+j.lookup,j.lookup);
        return {ok:true,json:async()=>({done:true,result:{ok:true,item}})};
      }
      if(failure&&(j.path===small||j.path===large)){
        if(failure==='abort')throw new DOMException('interrupted','AbortError');
        if(failure==='pause'&&u.searchParams.get('cursor')!=='0'){
          await new Promise(resolve=>{resumeBatch=resolve;pausedBatch();});
          return {ok:true,json:async()=>({done:true,events:[{items:j.path===large?j.items.slice(1):j.items}],result:{ok:true,path:j.path}})};
        }
        if(['mid','pause'].includes(failure)&&u.searchParams.get('cursor')==='0')
          return {ok:true,json:async()=>({cursor:1,hasMore:true,events:[{items:j.path===large?j.items.slice(0,1):[makeFile(small+'\\partial','partial')]}]})};
        throw Error('offline');
      }
      let items=j.items;
      if(j.path===samples&&sampleStarts===1){
        if(u.searchParams.get('cursor')==='0')return {ok:true,json:async()=>({cursor:1,hasMore:true,events:[{items:items.slice(0,1000)}]})};
        await new Promise(resolve=>{continueScan=resolve;firstBatch();});
        items=items.slice(1000);
      }
      data={ok:true,done:true,cursor:2,hasMore:false,events:[{items}],result:{ok:true,path:j.path,count:j.items.length,elapsedMs:1}};
    }
    if(route==='release'&&body.id==='inline')unneededReleases++;
    if(route==='release')jobs.delete(body.id);
    return {ok:true,json:async()=>data};
  }finally{liveRequests--;}
}
document.querySelector('.tab-btn[data-tab="explorer"]').onclick=()=>window.__explorerOnOpen();
const context={Date:qa?Clock:Date,window,document,fetch:fetchMock,BRIDGE_URL:'http://127.0.0.1:47893',location:{port:'47893'},crypto:webcrypto,performance,Intl,URL:TestURL,Blob,AbortController,DOMException,
  MutationObserver,ResizeObserver,CustomEvent:window.CustomEvent,Event:window.Event,
  setTimeout:later,clearTimeout:stop,requestAnimationFrame:fn=>later(()=>fn(performance.now()),0),cancelAnimationFrame:stop,console};
const instrumented=source.replace('window.TentamusExplorer={',`window.__navigationTest={
  state:()=>({busy,tab:tab(),active,retained:tabs.reduce((n,t)=>n+t.items.length,0)}),
  stats:()=>({treeNodes:document.getElementById('exTree').querySelectorAll('.ex-tree-node').length,treeCache:treeCache.size,expanded:expanded.size,
    treeEntries:[...treeCache.values()].reduce((n,v)=>n+(Array.isArray(v)?v.length:v.items?.length||0),0),tabRows:tabs.reduce((n,t)=>n+t.items.length,0),
    listCache:typeof listCache==='undefined'?0:listCache.size,history:Math.max(...tabs.map(t=>t.history.length)),rows:document.getElementById('exFiles').querySelectorAll('[data-ex-path]').length}),
  refresh:()=>load(tab().path,false,true),preview:()=>renderPreview(),controls:()=>controls(),expand:path=>expandTree(path)
};window.TentamusExplorer={`);
vm.runInNewContext(instrumented,context,{filename:'explorer.js'});
async function regression(){
  const ex=window.TentamusExplorer,h=window.__navigationTest,by=id=>document.getElementById(id);
  const results=[],timings=[],count=p=>calls.get(p)||0;
  const check=(name,fn)=>{
    try{assert(fn(),name);results.push({name,pass:true});}
    catch(e){results.push({name,pass:false,error:e.message});}
  };
  const settle=async()=>{
    for(let i=0;i<1000&&h.state().busy;i++)await new Promise(r=>later(r,2));
    assert(!h.state().busy);
    await new Promise(r=>later(r,4));
  };
  const click=i=>by('exTabs').children[i].firstChild.click();
  const change=async i=>{click(i);await settle();};
  const f5=async()=>{
    const e=new window.Event('keydown',{bubbles:true,cancelable:true});
    Object.assign(e,{key:'F5'});box.dispatchEvent(e);await settle();
  };
  const matches=expected=>{
    const t=h.state().tab;
    return t.items.length===expected.length&&t.itemMap.size===expected.length&&
      t.fileCount===expected.length&&t.folderCount===0&&t.treePreview.length===0&&
      expected.every(n=>t.itemMap.has(small+'\\'+n)&&box.textContent.includes(n));
  };
  await ex.open(root);await ex.open(small);
  by('exTabs').lastChild.click();await settle();await ex.open(root);
  names=['new.txt','added.txt'];
  now+=7999;await change(0);
  check('7999 cached',()=>count(small)===1&&matches(['old.txt','delete.txt']));
  await change(1);now++;await change(0);
  check('8000 expires and sees rename/add/delete',()=>count(small)===2&&matches(names));
  const before=count(small);names=['complete.txt'];await f5();
  check('real F5 updates map and counts',()=>count(small)===before+1&&matches(names));
  failure='offline';await f5();
  check('offline fallback',()=>matches(names)&&!by('exMessage').hidden&&/cũ/.test(by('exMessage').textContent));
  check('fallback blocks writes',()=>pane.querySelector('[data-ex-action="new"]').disabled);
  failure='';names=['online.txt'];await change(1);await change(0);
  check('retry on tab',()=>matches(names));
  failure='mid';await h.refresh();
  check('mid-stream fallback',()=>matches(names)&&!box.textContent.includes('partial'));
  failure='';names=['restored.txt'];await f5();
  check('reconnect F5',()=>matches(names));
  await change(1);by('exHidden').click();await settle();await change(0);
  check('hidden mode invalidates inactive tab',()=>matches([...names,'hidden.txt']));
  await change(1);names=['external.txt'];ex.renamed([{path:small+'\\restored.txt',newPath:small+'\\external.txt'}]);
  const prior=count(small);await change(0);
  check('operation invalidation',()=>count(small)===prior+1&&matches([...names,'hidden.txt']));
  failure='offline';by('exHidden').click();await settle();
  check('offline no compatible snapshot',()=>!by('exMessage').hidden&&!box.textContent.includes('trống')&&!h.state().tab.items.length);
  failure='';await f5();
  await change(1);const slow=ex.open('C:\\SlowJobRetained');await new Promise(r=>later(r,5));await change(0);await slow;
  check('delayed tab read cancelled',()=>matches(names)&&abortedRequests>0&&!jobs.size);
  await change(1);await ex.open(root);await change(0);
  for(let i=-1;i<5;i++){
    now+=120001;revision++;
    global.gc?.();
    const start=performance.now();await ex.open(large);
    const initial=performance.now()-start,base=count(large);
    await change(1);now+=119999;
    const t=performance.now();await change(0);const cached=performance.now()-t;
    check('119999 cached '+i,()=>count(large)===base&&h.stats().rows<=40&&h.state().tab.items.length===100003);
    const q=performance.now();by('exSearch').oninput({target:{value:'F086402'}});const search=performance.now()-q;
    assert(box.textContent.includes('F086402'));
    await change(1);revision++;now++;await change(0);
    check('120000 expires '+i,()=>count(large)===base+1&&box.textContent.includes('F000000-'+revision));
    const r=performance.now();await f5();const refresh=performance.now()-r;
    await new Promise(resolve=>later(resolve,40));
    const heapBeforeGC=process.memoryUsage().heapUsed;
    global.gc?.();
    if(i>=0)timings.push({heapBeforeGC,initial,cached,search,refresh,rows:h.stats().rows,retained:h.state().retained,heap:process.memoryUsage().heapUsed});
  }
  // Hold the refresh after an incomplete page. The old list stays visible
  // and read-only until a complete new snapshot is available.
  await change(1);now+=120001;revision++;
  failure='pause';
  const paused=new Promise(r=>{pausedBatch=r;});
  click(0);await paused;
  check('expired large snapshot remains visible',()=>box.textContent.includes('F000000-'+(revision-1))&&!box.textContent.includes('F000000-'+revision));
  check('refresh guards writes',()=>h.state().busy&&pane.querySelector('[data-ex-action="new"]').disabled);
  resumeBatch();await settle();
  check('complete snapshot replaces expired rows',()=>!h.state().tab.readError&&box.textContent.includes('F000000-'+revision));
  failure='offline';await f5();
  check('large offline fallback',()=>h.state().tab.items.length===100003&&h.state().tab.itemMap.size===100003&&h.stats().rows<=40&&!by('exMessage').hidden);
  failure='';await f5();
  await ex.open(small);await change(1);await ex.open(small);
  names=['shared.txt'];await f5();const shared=count(small);await change(0);
  check('F5 shared across tabs',()=>matches(names)&&count(small)===shared);
  // Stop midway through a refresh. A late reply deliberately ignores AbortSignal.
  const holdRefresh=async()=>{
    const paused=new Promise(r=>pausedBatch=r);
    failure='pause';by('exRefresh').click();await paused;
    await new Promise(r=>later(r,5));
  };
  const releaseLate=async()=>{
    failure='';resumeBatch();await settle();
  };
  await holdRefresh();by('exCancel').click();await releaseLate();
  check('cancel restores complete snapshot',()=>matches(names)&&!box.textContent.includes('partial'));
  check('cancelled refresh stays read only',()=>pane.querySelector('[data-ex-action="new"]').disabled);
  const stopped=count(small);await change(1);
  check('cancelled snapshot revalidates',()=>count(small)===stopped+1&&matches(names));
  await holdRefresh();
  names=['latest.txt'];failure='';await f5();await releaseLate();
  check('superseded F5 reply ignored',()=>matches(names)&&!jobs.size);
  await holdRefresh();failure='';by('exHidden').click();await settle();await releaseLate();
  check('late job cannot change hidden mode',()=>matches([...names,'hidden.txt'])&&!jobs.size);
  by('exHidden').click();await settle();
  const startCalls=count(small);
  for(let i=0;i<6;i++){now+=1250;await change(i%2);}
  check('six switches do not fetch early',()=>count(small)===startCalls);
  names=['changed.txt'];now+=500;await change(0);
  check('six switches do not reset TTL',()=>count(small)===startCalls+1&&matches(names));
  failure='offline';await f5();
  const writes=writeAttempts;
  for(const key of ['v','x','z']){
    const e=new window.Event('keydown',{bubbles:true,cancelable:true});
    Object.assign(e,{key,ctrlKey:true});box.dispatchEvent(e);
  }
  await settle();
  check('offline keyboard blocks clipboard and undo',()=>writeAttempts===writes);
  failure='';await f5();
  names=['Độ ẩm.txt','FOO.txt'];await f5();
  for(const [query,match] of [['do am','Độ ẩm.txt'],['foo','FOO.txt']]){
    by('exSearch').oninput({target:{value:query}});
    check('filter '+query,()=>box.querySelectorAll('[data-ex-path]').length===1&&box.textContent.includes(match));
  }
  await change(1);
  // Two 5000-item reads evict the small shared listing without trimming tab 0.
  await ex.open('C:\\LargeEvict1');await ex.open('C:\\LargeEvict2');
  failure='offline';await change(0);
  check('eviction fallback',()=>matches(names)&&!by('exMessage').hidden);
  await f5();
  check('repeated offline F5 keeps evicted snapshot',()=>matches(names)&&!by('exMessage').hidden);
  failure='';names=['recovered.txt'];await f5();
  check('offline eviction reconnect',()=>matches(names)&&!h.state().tab.readError);
  failure='abort';await h.refresh();
  check('active request abort restores complete data',()=>!h.state().busy&&matches(names)&&!by('exMessage').hidden);
  failure='';names=[];await f5();
  check('successful empty result replaces old rows',()=>matches([])&&box.textContent.includes('trống')&&by('exMessage').hidden);
  failure='offline';await f5();
  check('empty snapshot offline is marked unavailable',()=>!by('exMessage').hidden&&!box.textContent.includes('trống'));
  failure='';await ex.open(instant);
  check('inline listing needs no poll or release',()=>!extraPolls&&!unneededReleases&&box.textContent.includes('item0'));
  await h.expand(branch);
  check('tree stops after one visible page',()=>!extraPolls&&!jobs.size);
  check('no outstanding requests',()=>!jobs.size&&!liveRequests);
  const report={results,timings,calls:Object.fromEntries(calls),jobs:jobs.size};
  fs.writeFileSync(process.argv[3],JSON.stringify(report,null,2));
  console.log(results.filter(x=>!x.pass).map(x=>x.name));
  assert(results.every(x=>x.pass)&&!jobs.size,'Regression failures');
}
if(qa){
  try{await regression();}finally{for(const timer of timers)clearTimeout(timer);}
}else{
const snapshots=[];
try{
  await window.TentamusExplorer.open(root);await window.TentamusExplorer.open('C:\\Lab');
  const cycles=before?80:180;
  for(let i=0;i<cycles;i++){
    await window.TentamusExplorer.open('C:\\Lab\\Batch'+String(i%120).padStart(3,'0'));
    if((i+1)%20===0)snapshots.push({visits:i+1,...window.__navigationTest.stats()});
  }
  const navigationFinal=window.__navigationTest.stats();
  let extraChecks=[];
  if(!before){
    const ex=window.TentamusExplorer;
    const ready=new Promise(resolve=>{firstBatch=resolve;});
    const pending=ex.open(samples);
    await ready;
    const search=document.getElementById('exSearch');
    search.oninput({target:{value:'26-000950'}});
    assert(box.textContent.includes('26-000950'),'Already received items beyond 300 must be searchable');
    await ex.open(samples+'\\26-000950');
    assert(!box.textContent.includes('26-000950'),'Child should have independent rows');
    const returning=ex.open(samples);
    await new Promise(resolve=>later(resolve,5));
    assert.equal(window.__navigationTest.stats().tabRows,1000);
    search.oninput({target:{value:'26-099999'}});
    await new Promise(r=>later(r,95));
    search.oninput({target:{value:'26-086402'}});
    await new Promise(r=>later(r,175));
    assert.equal(sampleLookups,2);
    assert.equal(box.querySelector('[data-ex-path]').dataset.exPath,samples+'\\26-086402');
    assert(!box.textContent.includes('26-099999'),'Stale lookup replaced a newer code');
    continueScan();await Promise.all([returning,pending]);
    assert.equal(box.querySelectorAll('[data-ex-path]').length,1,'Direct result duplicated after enumeration');
    extraChecks.push('compact-folders-and-exact-lookup');
    assert(box.textContent.includes('26-086402'),'Search must include later batches');
    assert.equal(sampleStarts,1);
    await ex.open(samples+'\\26-000950');await ex.open(samples);
    assert.equal(sampleStarts,1);
    assert.equal(window.__navigationTest.stats().tabRows,100003);
    assert(window.__navigationTest.stats().rows<=40);
    await window.__navigationTest.refresh();assert.equal(sampleStarts,2);
    extraChecks.push('stream-and-filter-100003','return-during-scan','large-cache-and-refresh');
    const storm=Array.from({length:30},(_,i)=>window.TentamusExplorer.open('C:\\SlowStart'+i));await Promise.all(storm);
    assert(abortedRequests>=29,'Old listing HTTP requests stayed alive');
    const old=window.TentamusExplorer.open('C:\\SlowJob');await new Promise(r=>later(r,5));await window.TentamusExplorer.open('C:\\Fast');await old;
    assert(document.getElementById('exAddress').value==='C:\\Fast','Late folder replaced current folder');
    extraChecks.push('rapid-start-and-poll-abort');
    const hidden=ex.open('C:\\SlowJobHidden');
    await new Promise(r=>later(r,10));
    const observer=observers.find(o=>o.target===pane);
    pane.classList.remove('active');observer.fn();
    await hidden;
    pane.classList.add('active');observer.fn();
    for(let i=0;i<100&&!box.querySelector('[data-ex-path]');i++)await new Promise(r=>later(r,10));
    assert(box.textContent.includes('Record0.txt'),'Partial list did not reload after returning to Explorer');
    extraChecks.push('resume-after-tab-change');
    for(let i=0;i<20;i++)await window.__navigationTest.expand('C:\\Manual'+i);
    assert(window.__navigationTest.stats().expanded<=12);extraChecks.push('manual-tree-branches-bounded');
    await window.TentamusExplorer.open('C:\\Preview');document.querySelector('[data-ex-open]').click();
    await new Promise(r=>later(r,240));assert.equal(previewRequests,1);assert.equal(activeUrls.size,1);
    for(let i=0;i<12;i++){pane.classList.toggle('ex-tree-open');observers.find(o=>o.target===pane).fn();window.__navigationTest.preview();}
    await new Promise(r=>later(r,240));assert.equal(previewRequests,1,'Same PDF was fetched repeatedly');
    await window.TentamusExplorer.open('C:\\Fast');assert.equal(activeUrls.size,0);assert.equal(document.querySelectorAll('#exPreview iframe').length,0);
    extraChecks.push('preview-deduplicated-and-url-frame-released');

    for(let i=0;i<9;i++){document.getElementById('exTabs').lastChild.click();await window.TentamusExplorer.open('C:\\Large'+i);}
    assert(window.__navigationTest.stats().tabRows<=17000,'Inactive tabs retained too many files');extraChecks.push('inactive-tab-budget');
    for(const letter of ['D','Y','Z','C']){await window.TentamusExplorer.open(letter+':\\');const drives=[...document.querySelectorAll('#exTree .ex-tree-name')].map(b=>b.title).filter(path=>/^[a-z]:\\$/i.test(path));assert.deepEqual(drives,['C:\\','D:\\','Y:\\','Z:\\'],'Drive order changed after navigation');}
    extraChecks.push('fixed-alphabetical-drive-order-after-navigation');
  }
  const final=window.__navigationTest.stats();
  if(before)assert(final.treeNodes>5000,JSON.stringify(final));
  else{
    assert(final.treeNodes<=424,JSON.stringify(final));assert(final.treeCache<=32,JSON.stringify(final));
    assert(final.treeEntries<=2560,JSON.stringify(final));assert(final.expanded<=12,JSON.stringify(final));
    assert(final.history<=100,JSON.stringify(final));assert(final.rows<=40,JSON.stringify(final));
    assert(jobs.size<=2,'Completed jobs were not released');
  }
  const result={mode:before?'before':'fixed',snapshots,navigationFinal,final,extraChecks,requests,liveRequests,abortedRequests,pendingJobs:jobs.size,activeUrls:activeUrls.size};
  fs.writeFileSync(process.argv[3]||new URL('./explorer-navigation-results.json',import.meta.url),JSON.stringify(result,null,2));
  console.log(JSON.stringify(result));
}finally{for(const timer of timers)clearTimeout(timer);timers.clear();}

}
