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
const source=fs.readFileSync(before?process.argv[4]:new URL('../assets/explorer.js',import.meta.url),'utf8');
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
const jobs=new Map();
const root='C:\\';
const makeFolder=(path,name)=>({path,name,isDir:true,size:0,modifiedMs:1,reparse:false});
const makeFile=(path,name)=>({path,name,isDir:false,size:100,modifiedMs:1,reparse:false});
const samples='C:\\Sample Code 2026';
let sampleLookups=0,sampleStarts=0,continueScan,firstBatch;
function listing(path){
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
    let data={ok:true};
    if(route==='roots')data={ok:true,roots:['Z','C','Y','D'].map(letter=>({path:letter+':\\',name:'Ổ '+letter+':',group:'drive'})),home:root,preferences:{path:root,preview:false,counts:false}};
    if(route==='list'){
      const id=String(++serial);
      if(body.sampleCode){
        sampleLookups++;
        jobs.set(id,{path:body.path,lookup:body.sampleCode});
      }else{
        if(body.path===samples)sampleStarts++;
        const items=listing(body.path);
        jobs.set(id,{path:body.path,items:body.compactFolders?items.map(n=>[n.name,1,1]):items});
      }
      data={ok:true,jobId:id,folderBase:body.compactFolders?body.path:undefined};
    }
    if(route==='job'){
      const j=jobs.get(u.searchParams.get('id'));
      if(j.lookup){
        if(j.lookup==='26-099999')await new Promise(r=>later(r,140));
        const item=makeFolder(j.path+'\\'+j.lookup,j.lookup);
        return {ok:true,json:async()=>({done:true,result:{ok:true,item}})};
      }
      let items=j.items;
      if(j.path===samples&&sampleStarts===1){
        if(u.searchParams.get('cursor')==='0')return {ok:true,json:async()=>({cursor:1,hasMore:true,events:[{items:items.slice(0,1000)}]})};
        await new Promise(resolve=>{continueScan=resolve;firstBatch();});
        items=items.slice(1000);
      }
      data={ok:true,done:true,cursor:2,hasMore:false,events:[{items}],result:{ok:true,path:j.path,count:j.items.length,elapsedMs:1}};
    }
    if(route==='release')jobs.delete(body.id);
    return {ok:true,json:async()=>data};
  }finally{liveRequests--;}
}
document.querySelector('.tab-btn[data-tab="explorer"]').onclick=()=>window.__explorerOnOpen();
const context={window,document,fetch:fetchMock,BRIDGE_URL:'http://127.0.0.1:47893',location:{port:'47893'},crypto:webcrypto,performance,Intl,URL:TestURL,Blob,AbortController,DOMException,
  MutationObserver,ResizeObserver,CustomEvent:window.CustomEvent,Event:window.Event,
  setTimeout:later,clearTimeout:stop,requestAnimationFrame:fn=>later(()=>fn(performance.now()),0),cancelAnimationFrame:stop,console};
const instrumented=source.replace('window.TentamusExplorer={',`window.__navigationTest={
  stats:()=>({treeNodes:document.getElementById('exTree').querySelectorAll('.ex-tree-node').length,treeCache:treeCache.size,expanded:expanded.size,
    treeEntries:[...treeCache.values()].reduce((n,v)=>n+(Array.isArray(v)?v.length:v.items?.length||0),0),tabRows:tabs.reduce((n,t)=>n+t.items.length,0),
    listCache:typeof listCache==='undefined'?0:listCache.size,history:Math.max(...tabs.map(t=>t.history.length)),rows:document.getElementById('exFiles').querySelectorAll('[data-ex-path]').length}),
  refresh:()=>load(tab().path,false,true),preview:()=>renderPreview(),controls:()=>controls(),expand:path=>expandTree(path)
};window.TentamusExplorer={`);
vm.runInNewContext(instrumented,context,{filename:'explorer.js'});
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
