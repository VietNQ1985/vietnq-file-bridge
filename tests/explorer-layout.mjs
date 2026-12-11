// Runs actual Explorer DOM and handlers with a test-only DOM; no browser automation.
import fs from 'node:fs';
import vm from 'node:vm';
import assert from 'node:assert/strict';
import {performance} from 'node:perf_hooks';
import {webcrypto} from 'node:crypto';
import {pathToFileURL} from 'node:url';
const {parseHTML}=await import(pathToFileURL(process.argv[2]).href);
const source=fs.readFileSync(new URL('../assets/explorer.js',import.meta.url),'utf8');
const markup=fs.readFileSync(new URL('../assets/viewer_v2.html',import.meta.url),'utf8');
const userA={path:'C:\\Lab',preview:true,previewWidth:440,counts:false,columnWidths:{name:420}};
const userB={path:'C:\\',preview:true,previewWidth:310,counts:false};
const runs=[];
async function boot(prefs){
  const {window,document}=parseHTML(markup),pane=document.getElementById('tab-explorer'),byId=id=>document.getElementById(id);
  pane.classList.add('active');
  const timers=new Set(),later=(fn,ms=0)=>{const id=setTimeout(()=>{timers.delete(id);fn();},ms);timers.add(id);return id;},stop=id=>{timers.delete(id);clearTimeout(id);};
  Object.defineProperty(byId('exFiles'),'clientWidth',{value:1000});Object.defineProperty(byId('exFiles'),'clientHeight',{value:450});
  const workspace=pane.querySelector('.ex-workspace');let availableWidth=1300;
  Object.defineProperty(workspace,'clientWidth',{get:()=>availableWidth});Object.defineProperty(byId('exTree'),'clientWidth',{value:210});
  byId('exPreviewDivider').setPointerCapture=()=>{};
  const observers=[];class MutationObserver{observe(){}disconnect(){}}class ResizeObserver{constructor(fn){this.fn=fn;observers.push(this);}observe(target){this.target=target;}disconnect(){}}
  let serial=0,previewRequests=0;const jobs=new Map(),writes=[];
  class TestURL extends URL{static createObjectURL(){return 'blob:layout-test';}static revokeObjectURL(){}}
  async function fetchMock(url,options={}){
    const parsed=new URL(url),route=parsed.pathname.split('/').pop(),body=options.body?JSON.parse(options.body):{};let data={ok:true};
    if(route==='roots')data={ok:true,roots:[{path:'C:\\',name:'Ổ C:',group:'drive'}],home:'C:\\',preferences:structuredClone(prefs)};
    if(route==='preferences'){Object.assign(prefs,structuredClone(body));writes.push(structuredClone(body));}
    if(route==='list'){const jobId=String(++serial);jobs.set(jobId,body.path);data={ok:true,jobId};}
    if(route==='job'){const path=jobs.get(parsed.searchParams.get('id'));data={ok:true,done:true,cursor:1,events:[{items:[{path:path+'\\record.pdf',name:'record.pdf',isDir:false,size:12,modifiedMs:1}]}],result:{ok:true,path,count:1}};}
    if(route==='release')jobs.delete(body.id);
    if(route==='file'){previewRequests++;return {ok:true,blob:async()=>new Blob(['%PDF-test'])};}
    return {ok:true,json:async()=>data};
  }
  document.querySelector('.tab-btn[data-tab="explorer"]').onclick=()=>window.__explorerOnOpen();
  vm.runInNewContext(source,{window,document,fetch:fetchMock,BRIDGE_URL:'http://127.0.0.1:47893',location:{port:'47893'},crypto:webcrypto,performance,Intl,URL:TestURL,Blob,AbortController,DOMException,MutationObserver,ResizeObserver,CustomEvent:window.CustomEvent,Event:window.Event,setTimeout:later,clearTimeout:stop,requestAnimationFrame:fn=>later(()=>fn(performance.now()),0),cancelAnimationFrame:stop,console});
  const run={window,document,byId,pane,writes,previewRequests:()=>previewRequests,width:()=>pane.style.getPropertyValue('--ex-preview-width'),resize:width=>{availableWidth=width;observers.find(o=>o.target===workspace).fn();},
    send:(target,type,props={})=>{const event=new window.Event(type,{bubbles:true,cancelable:true});Object.assign(event,props);target.dispatchEvent(event);},
    close:()=>{for(const id of timers)clearTimeout(id);timers.clear();}};
  runs.push(run);await window.TentamusExplorer.open();return run;
}
async function waitFor(check){for(let i=0;i<120;i++){if(check())return;await new Promise(r=>setTimeout(r,10));}throw Error('Timed out waiting for preferences/preview');}
try{
  const a=await boot(userA),handle=a.byId('exPreviewDivider');
  assert.equal(a.width(),'440px');assert.equal(a.byId('exAddress').value,'C:\\Lab');
  a.document.querySelector('[data-ex-open]').click();await waitFor(()=>a.previewRequests()===1);
  a.send(handle,'pointerdown',{button:0,pointerId:1,clientX:800});
  a.send(a.window,'pointermove',{pointerId:1,clientX:700});assert.equal(a.width(),'540px');
  a.send(a.window,'pointerup',{pointerId:1,clientX:700});await waitFor(()=>userA.previewWidth===540);
  assert.equal(a.previewRequests(),1,'Resizing reloaded the PDF');assert.equal(handle.getAttribute('aria-valuenow'),'540');
  a.resize(900);assert.equal(a.width(),'422px');assert.equal(userA.previewWidth,540,'Window resize overwrote preferred width');
  a.resize(1300);assert.equal(a.width(),'540px');
  a.byId('exPreviewToggle').click();await waitFor(()=>userA.preview===false);assert.equal(handle.hidden,true);
  a.close();
  const restored=await boot(userA);assert.equal(restored.width(),'540px');assert.equal(restored.byId('exPreview').hidden,true);assert.equal(restored.byId('exPreviewDivider').hidden,true);assert.equal(restored.byId('exAddress').value,'C:\\Lab');
  restored.byId('exPreviewToggle').click();await waitFor(()=>userA.preview===true);
  restored.send(restored.byId('exPreviewDivider'),'keydown',{key:'ArrowLeft'});await waitFor(()=>userA.previewWidth===564);
  restored.send(restored.byId('exPreviewDivider'),'dblclick');await waitFor(()=>userA.previewWidth===310);
  assert.equal(userA.columnWidths.name,420);
  const b=await boot(userB);assert.equal(b.width(),'310px');assert.equal(b.byId('exAddress').value,'C:\\');assert.equal(b.byId('exPreview').hidden,false);
  console.log(JSON.stringify({ok:true,checks:['drag-persists-width','resize-keeps-pdf-loaded','narrow-window-preserves-preferred-width','restart-restores-width-visibility-folder-columns','keyboard-and-double-click','different-user-independent'],writes:userA.previewWidth}));
}finally{for(const run of runs)run.close();}
