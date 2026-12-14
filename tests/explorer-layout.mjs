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
const userA={path:'C:\\Lab',preview:true,previewWidth:440,counts:true,columnWidths:{name:420}};
const userB={path:'C:\\',preview:true,previewWidth:310,counts:true};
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
  let serial=0,previewRequests=0,activeChildren=0,maxChildren=0;const jobs=new Map(),writes=[],reads=[],opened=[];
  class TestURL extends URL{static createObjectURL(){return 'blob:layout-test';}static revokeObjectURL(){}}
  const operations=[],scans=[],storage=new Map();
  const localStorage={getItem:k=>storage.get(k),setItem:(k,v)=>storage.set(k,v)};
  const dialog=byId('exDialog');
  dialog.showModal=()=>dialog.open=true;
  dialog.close=()=>{dialog.open=false;dialog.dispatchEvent(new window.Event('close'));};
  byId('exName').setSelectionRange=()=>{};
  class BridgeScanClient{
    constructor(endpoint){this.endpoint=endpoint;}
    cancel(){this.cancelled=true;}
    async run(payload){
      scans.push({endpoint:this.endpoint,payload});
      await new Promise(resolve=>setTimeout(resolve,35));
      return {ok:true,items:[{name:'Lab.pdf',newName:'Report.pdf'}]};
    }
  }
  async function fetchMock(url,options={}){
    const parsed=new URL(url),route=parsed.pathname.split('/').pop(),body=options.body?JSON.parse(options.body):{};let data={ok:true};
    if(route==='roots')data={ok:true,roots:[{path:'C:\\',name:'Ổ C:',group:'drive'}],home:'C:\\',preferences:structuredClone(prefs)};
    if(route==='preferences'){Object.assign(prefs,structuredClone(body));writes.push(structuredClone(body));}
    if(route==='open')opened.push(body.path);
    if(route==='counts')reads.push('unexpected count');
    if(route==='list'){reads.push(body.path);const jobId=String(++serial);jobs.set(jobId,body.path);data={ok:true,jobId};}
    if(route==='operate'){operations.push(body);data={ok:true,jobId:'rename'};}
    if(route==='job'&&parsed.searchParams.has('operation')){
      data={ok:true,done:true,result:operations.at(-1).name==='exists.pdf'?{ok:false,error:'Conflict'}:{ok:true,undoable:true}};
    }else if(route==='job'){
      const path=jobs.get(parsed.searchParams.get('id'));
      if(path==='C:\\Lab\\B')await new Promise(resolve=>setTimeout(resolve,350));
      const dir=name=>({name,path:path+'\\'+name,isDir:true});
      const file=name=>({name,path:path+'\\'+name,isDir:false,size:12,createdMs:Date.UTC(2025,0,15,12),modifiedMs:1});
      if(/^C:\\Perf\\Parallel\\[A-D]$/.test(path)){
        maxChildren=Math.max(maxChildren,++activeChildren);
        await new Promise(r=>setTimeout(r,path.endsWith('A')?90:15));
        activeChildren--;
      }
      const items=path==='C:\\Keys'?[dir('Bacillus'),dir('Báo cáo'),dir('Đồ án'),dir('Tài liệu')]:
        path==='C:\\Keys\\Báo cáo'?[...Array.from({length:40},(_,i)=>file('Đồng '+String(i+1).padStart(2,'0')+'.pdf')),file('Zeta.pdf')]:
        path==='C:\\Large'?Array.from({length:100000},(_,i)=>dir('26-'+String(i).padStart(6,'0'))):
        path==='C:\\Perf'?[dir('Parallel')]:
        path==='C:\\Perf\\Parallel'?[dir('C'),dir('A'),dir('D'),dir('B')]:
        /^C:\\Perf\\Parallel\\[A-D]$/.test(path)?[file(path.at(-1)+'.pdf')]:
        path==='C:\\Lab'?[dir('A'),dir('B'),dir('Empty'),dir('Denied'),{...dir('Link'),reparse:true},file('root.pdf')]:
        path.endsWith('\\A')?[file('record.pdf.lnk'),dir('Nested'),dir('Denied'),{...dir('Junction'),reparse:true}]:path.endsWith('\\Nested')?[file('child.pdf'),dir('Deeper')]:path.endsWith('\\B')?[file('second.pdf')]:[];
      data={ok:true,done:true,cursor:1,events:[{items}],result:{ok:!path.endsWith('\\Denied'),path,count:items.length}};
    }
    if(route==='release')jobs.delete(body.id);
    if(route==='file'){assert.equal(parsed.searchParams.get('resolveLnk'),'1');previewRequests++;return {ok:true,headers:{get:key=>key==='X-Resolved-Name'?'target.pdf':null},blob:async()=>new Blob(['%PDF-test'])};}
    return {ok:true,json:async()=>data};
  }
  document.querySelector('.tab-btn[data-tab="explorer"]').onclick=()=>window.__explorerOnOpen();
  vm.runInNewContext(source,{window,document,BridgeScanClient,localStorage,fetch:fetchMock,BRIDGE_URL:'http://127.0.0.1:47893',location:{port:'47893'},crypto:webcrypto,performance,Intl,URL:TestURL,Blob,AbortController,DOMException,MutationObserver,ResizeObserver,CustomEvent:window.CustomEvent,Event:window.Event,setTimeout:later,clearTimeout:stop,requestAnimationFrame:fn=>later(()=>fn(performance.now()),0),cancelAnimationFrame:stop,console});
  const run={maxChildren:()=>maxChildren,window,document,byId,pane,writes,reads,opened,previewRequests:()=>previewRequests,width:()=>pane.style.getPropertyValue('--ex-preview-width'),resize:width=>{availableWidth=width;observers.find(o=>o.target===workspace).fn();},
    send:(target,type,props={})=>{const event=new window.Event(type,{bubbles:true,cancelable:true});Object.assign(event,props);target.dispatchEvent(event);},
    close:()=>{for(const id of timers)clearTimeout(id);timers.clear();}};
  Object.assign(run,{scans,storage,operations});runs.push(run);await window.TentamusExplorer.open();return run;
}
async function waitFor(check){for(let i=0;i<120;i++){if(check())return;await new Promise(r=>setTimeout(r,10));}throw Error('Timed out waiting for preferences/preview');}
try{
  const a=await boot(userA),handle=a.byId('exPreviewDivider');
  assert.equal(a.width(),'440px');assert.equal(a.byId('exAddress').value,'C:\\Lab');
  assert.equal(a.byId('exPreview').hidden,true);
  const side=a.byId('exSubFiles');assert.equal(side.hidden,false);
  const select=(run,name)=>[...run.document.querySelectorAll('[data-ex-open]')].find(b=>b.dataset.exOpen.endsWith('\\'+name)).click();
  const delay=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  await delay(350);assert.deepEqual(a.reads,['C:\\Lab']);
  select(a,'Link');await delay(200);assert.equal(a.reads.length,1);
  select(a,'Denied');await waitFor(()=>side.querySelector('.ex-sub-error'));
  select(a,'Empty');await waitFor(()=>side.textContent.includes('Không có file'));
  select(a,'B');select(a,'A');await waitFor(()=>side.textContent.includes('2/2 thư mục con'));
  assert.deepEqual([...side.querySelectorAll('.ex-sub-name')].map(b=>b.textContent),['record.pdf.lnk','child.pdf']);
  assert.equal(side.querySelectorAll('.ex-sub-error').length,1);
  assert.deepEqual(a.reads,['C:\\Lab','C:\\Lab\\Denied','C:\\Lab\\Empty','C:\\Lab\\A','C:\\Lab\\A\\Denied','C:\\Lab\\A\\Nested']);
  assert.equal(a.previewRequests(),0);
  assert.equal(a.byId('exPreviewToggle'),null);
  assert.match(side.querySelector('.ex-sub-info').textContent,/12 B.*15\/01\/2025/);
  assert.equal(side.querySelectorAll('.ex-sub-open').length,2);
  side.querySelector('.ex-sub-open').click();await waitFor(()=>a.opened.length===1);
  assert.equal(a.opened[0],'C:\\Lab\\A\\record.pdf.lnk');
  side.querySelector('.ex-sub-name').click();await waitFor(()=>a.previewRequests()===1);
  await waitFor(()=>a.byId('exPreview').querySelector('iframe'));
  assert.equal(a.byId('exPreview').querySelector('.ex-preview-name').textContent,'target.pdf');
  a.byId('exPreview').querySelector('.ex-preview-rename').click();
  assert.equal(a.byId('exName').value,'record.pdf.lnk');
  a.byId('exDialogCancel').click();
  a.send(handle,'pointerdown',{button:0,pointerId:1,clientX:800});
  a.send(a.window,'pointermove',{pointerId:1,clientX:700});assert.equal(a.width(),'540px');
  a.send(a.window,'pointerup',{pointerId:1,clientX:700});await waitFor(()=>userA.previewWidth===540);
  assert.equal(a.previewRequests(),1,'Resizing reloaded the PDF');assert.equal(handle.getAttribute('aria-valuenow'),'540');
  a.resize(900);assert.equal(a.width(),'422px');assert.equal(userA.previewWidth,540,'Window resize overwrote preferred width');
  a.resize(1300);assert.equal(a.width(),'540px');
  a.document.querySelector('#exPreview .ex-preview-title button').click();await waitFor(()=>userA.preview===false);assert.equal(handle.hidden,false);assert.equal(side.hidden,false);assert.equal(side.querySelectorAll(".ex-sub-name").length,2);
  select(a,'B');await waitFor(()=>a.reads.length===7);await delay(25);
  select(a,'A');await delay(450);
  assert.equal(side.querySelector('.ex-sub-name').textContent,'record.pdf.lnk');
  assert.equal(a.reads.length,8,'Only the failed child should need another read');
  assert.equal(a.reads.at(-1),'C:\\Lab\\A\\Denied');
  assert.deepEqual([...a.byId('exFiles').querySelectorAll('th')].map(h=>h.dataset.exHeading),['link','name','modifiedMs','size']);
  assert.equal(a.byId('exCountsToggle'),null);
  assert.equal(a.byId('exFiles').querySelector('[data-ex-count]'),null);
  assert.match(side.textContent,/2 file/);
  a.byId('exRefresh').click();await waitFor(()=>a.reads.length===9&&a.document.querySelector('[data-ex-open]'));
  select(a,'A');await waitFor(()=>a.reads.length===12);assert.match(side.textContent,/2 file/);
  const dialog=a.byId('exDialog'),name=a.byId('exName'),rule=a.byId('exRule'),suggest=a.byId('exSuggest');
  const submit=()=>a.byId('exDialogForm').onsubmit({preventDefault(){}});
  side.querySelector('.ex-sub-rename').click();
  assert.equal(name.value,'record.pdf.lnk');assert.ok(a.byId('exRenameTools').hidden);
  name.value='record.pdf';await submit();assert.equal(a.operations.length,0);dialog.close();
  const edit=()=>side.querySelectorAll('.ex-sub-rename')[1].click();
  edit();assert.equal(name.value,'child.pdf');assert.equal(rule.children.length,5);
  assert.equal(a.scans.length,0);
  const chooseRule=value=>{for(const opt of rule.children)opt.removeAttribute('selected');[...rule.children].find(opt=>opt.value===value).selected=true;rule.onchange();};
  chooseRule('micro');
  // A stop while the Windows preference is pending must prevent the scan,
  // even if the preference resolves to enabled afterwards.
  let resolvePreference;
  a.window.TentamusMicroRecords={geminiEnabled:()=>new Promise(resolve=>{resolvePreference=resolve;})};
  const pending=suggest.onclick();
  await suggest.onclick();
  resolvePreference(true);
  await pending;
  assert.equal(a.scans.length,0);
  assert.equal(name.value,'child.pdf');

  // Also stop a scan that has started. A late result must not change the name.
  a.window.TentamusMicroRecords={geminiEnabled:async()=>false};
  const active=suggest.onclick();
  await waitFor(()=>a.scans.length===1);
  await suggest.onclick();
  await active;
  assert.equal(name.value,'child.pdf');
  assert.equal(a.scans[0].payload.microOnly,true);assert.equal(a.scans[0].payload.useGemini,false);
  delete a.window.TentamusMicroRecords;
  chooseRule('rename:vehicle_report');await suggest.onclick();assert.equal(name.value,'Report.pdf');
  assert.equal(a.scans[1].payload.profile,'vehicle_report');assert.equal(a.scans[1].payload.ocr_provider,'local');
  chooseRule('records');await suggest.onclick();assert.equal(name.value,'Lab.pdf');
  assert.equal(a.scans[2].payload.microOnly,false);assert.equal(a.operations.length,0);
  name.value='exists.pdf';await submit();assert.ok(dialog.open);assert.equal(a.byId('exDialogError').textContent,'Conflict');
  name.value='Lab.pdf';await submit();assert.ok(!dialog.open);
  assert.deepEqual(a.operations.at(-1).paths,['C:\\Lab\\A\\Nested\\child.pdf']);
  assert.equal(a.operations.at(-1).name,'Lab.pdf');assert.equal(a.operations.at(-1).action,'rename');
  assert.equal(a.reads.length,12);assert.equal(side.querySelectorAll('.ex-sub-name')[1].textContent,'Lab.pdf');
  side.querySelectorAll('.ex-sub-open')[1].click();await waitFor(()=>a.opened.length===2);
  assert.equal(a.opened.at(-1),'C:\\Lab\\A\\Nested\\Lab.pdf');
  edit();assert.equal(rule.value,'records');dialog.close();
  side.querySelectorAll('.ex-sub-name')[1].click();
  const preview=a.byId('exPreview');
  await waitFor(()=>preview.querySelector('iframe'));
  const pdf=preview.querySelector('iframe');
  preview.querySelector('.ex-preview-rename').click();
  assert.equal(name.value,'Lab.pdf');assert.equal(rule.value,'records');
  name.value='Preview.pdf';await submit();
  assert.deepEqual(a.operations.at(-1).paths,['C:\\Lab\\A\\Nested\\Lab.pdf']);
  assert.equal(preview.querySelector('.ex-preview-name').textContent,'Preview.pdf');
  assert.equal(preview.querySelector('iframe'),pdf);
  preview.querySelector('.ex-preview-title button').click();
  assert.equal(side.querySelectorAll('.ex-sub-name')[1].textContent,'Preview.pdf');
  assert.equal(a.reads.length,12);
  // The visible buttons should hand the actual file to a module, while F2
  // remains available as the in-place rename shortcut.
  const routed=[];
  for(const [mode,api] of [['micro','TentamusMicroRecords'],['records','TentamusRecords'],['rename','TentamusReports']]){
    a.window[api]={openFile:async path=>routed.push([mode,path])};
    a.document.querySelector('.pdf-sub-btn[data-pdfsub="'+mode+'"]').onclick=()=>routed.push(mode);
  }
  a.document.querySelector('.tab-btn[data-tab="esign"]').onclick=()=>routed.push('esign');
  const nested='C:\\Lab\\A\\Nested\\Preview.pdf';
  edit();assert.deepEqual(routed.splice(0),['esign','records',['records',nested]]);
  a.storage.clear();
  side.querySelectorAll('.ex-sub-name')[1].click();
  preview.querySelector('.ex-preview-rename').click();
  assert.deepEqual(routed.splice(0),['esign','micro',['micro',nested]]);
  a.pane.querySelector('[data-ex-action="rename"]').click();
  assert.deepEqual(routed.splice(0),['esign','micro',['micro',nested]]);
  assert.equal(dialog.open,false);
  a.send(preview.querySelector('.ex-preview-rename'),'keydown',{key:'F2'});
  assert.ok(dialog.open);assert.equal(name.value,'Preview.pdf');dialog.close();
  a.window.TentamusExplorer.renamed([{path:nested,newPath:'C:\\Lab\\A\\Nested\\AR_report.pdf'}]);
  preview.querySelector('.ex-preview-rename').click();
  assert.deepEqual(routed.splice(0),['esign','rename',['rename','C:\\Lab\\A\\Nested\\AR_report.pdf']]);
  assert.equal(a.scans.length,3);assert.equal(a.reads.length,12);
  for(const api of ['TentamusMicroRecords','TentamusRecords','TentamusReports'])delete a.window[api];
  a.close();
  const restored=await boot(userA);assert.equal(restored.width(),'540px');assert.equal(restored.byId('exPreview').hidden,true);assert.equal(restored.byId('exPreviewDivider').hidden,false);assert.equal(restored.byId('exAddress').value,'C:\\Lab');
  select(restored,'root.pdf');assert.equal(restored.byId('exPreview').hidden,false);
  restored.send(restored.byId('exPreviewDivider'),'keydown',{key:'ArrowLeft'});await waitFor(()=>userA.previewWidth===564);
  restored.send(restored.byId('exPreviewDivider'),'dblclick');await waitFor(()=>userA.previewWidth===310);
  assert.equal(userA.columnWidths.name,420);
  restored.byId('exPreview').querySelector('.ex-preview-rename').click();
  restored.byId('exName').value='Updated.pdf';
  await restored.byId('exDialogForm').onsubmit({preventDefault(){}});
  assert.deepEqual(restored.operations[0].paths,['C:\\Lab\\root.pdf']);
  assert.equal(restored.byId('exPreview').querySelector('.ex-preview-name').textContent,'Updated.pdf');
  assert.ok([...restored.document.querySelectorAll('[data-ex-open]')].some(b=>b.dataset.exOpen==='C:\\Lab\\Updated.pdf'));
  const b=await boot(userB);assert.equal(b.width(),'310px');assert.equal(b.byId('exAddress').value,'C:\\');assert.equal(b.byId('exPreview').hidden,true);
  const c=await boot({...userA});select(c,'A');await c.window.TentamusExplorer.open('D:\\');
  await new Promise(resolve=>setTimeout(resolve,300));assert.equal(c.reads.length,2);
  assert.equal(c.byId('exSubFiles').querySelectorAll('.ex-sub-row').length,0);
  const perf=await boot({...userA,path:'C:\\Perf'});
  select(perf,'Parallel');
  const groups=perf.byId('exSubFiles');
  await waitFor(()=>groups.textContent.includes('4/4 thư mục con'));
  assert.equal(perf.maxChildren(),3);
  assert.deepEqual([...groups.querySelectorAll('.ex-sub-name')].map(b=>b.textContent),['A.pdf','B.pdf','C.pdf','D.pdf']);
  const requests=perf.reads.length;
  await perf.window.TentamusExplorer.open('C:\\Perf\\Parallel');
  await perf.window.TentamusExplorer.open('C:\\Perf\\Parallel\\A');
  assert.equal(perf.reads.length,requests,'Opening a recently listed subfolder should reuse its entries');
  assert(perf.byId('exFiles').textContent.includes('A.pdf'));
  // Type-to-select must stay within its own panel and must not open a file while typing.
  const typing=await boot({path:'C:\\Keys'}),middle=typing.byId('exFiles'),tree=typing.byId('exTree'),right=typing.byId('exSubFiles');
  const keypress=(element,key,extra={})=>typing.send(element,'keydown',{key,...extra});
  const type=(element,text)=>{for(const key of text)keypress(element,key);};
  const chosen=()=>middle.querySelector('.ex-selected [data-ex-open]')?.textContent;
  const cursor=box=>box.querySelector('.ex-type-hit .ex-tree-name,.ex-type-hit .ex-sub-name')?.textContent;
  const clear=box=>keypress(box,'Escape');
  for(const el of [tree,middle,right])assert.equal(el.getAttribute('tabindex'),'0');
  type(tree,'do');assert.equal(cursor(tree),'Đồ án');
  assert.equal(typing.reads.length,1);
  keypress(tree,'ArrowDown');assert.ok(cursor(tree));assert.equal(chosen(),undefined);
  type(middle,'b');assert.equal(chosen(),'Bacillus');
  type(middle,'b');assert.equal(chosen(),'Báo cáo');
  type(middle,'b');assert.equal(chosen(),'Bacillus');
  clear(middle);
  type(middle,'BAO C');assert.equal(chosen(),'Báo cáo');
  type(middle,'z');assert.match(typing.byId('exTypeHint').textContent,/Không tìm thấy/);
  keypress(middle,'Enter');assert.equal(typing.byId('exFolderHeading').textContent,'Keys');
  keypress(middle,'Backspace');assert.equal(chosen(),'Báo cáo');
  assert.equal(typing.byId('exSearch').value,'');
  await waitFor(()=>right.textContent.includes('41 file'));
  assert.equal(typing.reads.length,2,'typing should only read the final selected folder');
  assert.equal(right.querySelectorAll('.ex-sub-row').length,15);
  type(right,'dong');assert.equal(cursor(right),'Đồng 01.pdf');
  assert.equal(chosen(),'Báo cáo');
  clear(right);type(right,'z');
  assert.equal(cursor(right),'Zeta.pdf');
  assert.equal(right.querySelectorAll('.ex-sub-row').length,16);
  keypress(right,'ArrowUp');assert.equal(cursor(right),'Đồng 40.pdf');
  keypress(right,'ArrowDown');assert.equal(cursor(right),'Zeta.pdf');
  assert.equal(typing.previewRequests(),0);assert.equal(typing.opened.length,0);
  keypress(right,'Delete');assert.ok(!typing.byId('exDialog').open);
  keypress(right,'Enter');await waitFor(()=>typing.opened.length===1);
  assert.ok(typing.opened[0].endsWith('\\Báo cáo\\Zeta.pdf'));
  assert.equal(typing.reads.length,2);
  const more=[...right.querySelectorAll('button')].find(b=>b.textContent==='Xem thêm file');
  more.click();assert.equal(right.querySelectorAll('.ex-sub-row').length,30);
  type(middle,'do');assert.equal(chosen(),'Đồ án');
  for(const id of ['exSearch','exAddress'])type(typing.byId(id),'bac');
  keypress(middle,'B',{isComposing:true});
  keypress(middle,'b',{altKey:true});
  assert.equal(chosen(),'Đồ án');
  type(tree,'bac');assert.equal(cursor(tree),'Bacillus');
  keypress(tree,'Enter');await waitFor(()=>typing.byId('exAddress').value==='C:\\Keys\\Bacillus');
  assert.equal(typing.opened.length,1);

  // Selecting a folder must not promote it above its siblings.
  const treeNames=el=>[...el.querySelectorAll('.ex-tree-name')].map(b=>b.title);
  const order=await boot({path:'C:\\Perf\\Parallel'}),branch=order.byId('exTree');
  const originalOrder=treeNames(branch);
  for(const name of ['D','B','C','A','D']){
    const path='C:\\Perf\\Parallel\\'+name;
    [...branch.querySelectorAll('.ex-tree-name')].find(b=>b.title===path).click();
    await waitFor(()=>branch.querySelector('.current .ex-tree-name')?.title===path);
    assert.deepEqual(treeNames(branch),originalOrder,'Selecting '+name+' reordered its siblings');
  }
  assert.deepEqual(originalOrder.slice(-4).map(p=>p.at(-1)),['A','B','C','D']);

  // The highlighted item may be many screens away and not mounted yet.
  const big=await boot({path:'C:\\Large'}),box=big.byId('exFiles');
  const typeBig=text=>{for(const key of text)big.send(box,'keydown',{key});};
  const selectedName=()=>box.querySelector('.ex-selected [data-ex-open]')?.textContent;
  const startTyping=performance.now();
  typeBig('26-099999');
  const typingMs=Math.round(performance.now()-startTyping);
  assert.equal(selectedName(),'26-099999');
  assert.ok(box.scrollTop>4000000);
  assert.ok(box.querySelectorAll('[data-ex-path]').length<40);
  assert.equal(big.reads.length,1);
  big.send(box,'keydown',{key:'Escape'});
  const treeLarge=big.byId('exTree');
  for(const key of '26-089900')big.send(treeLarge,'keydown',{key});
  assert.equal(cursor(treeLarge),'26-089900');
  assert.ok(treeLarge.querySelectorAll('.ex-tree-node').length<90);
  assert.equal(big.reads.length,1);
  big.byId('exIcons').click();
  typeBig('26-099999');
  assert.equal(selectedName(),'26-099999');
  big.send(box,'keydown',{key:'Escape'});
  typeBig('26-000555');assert.equal(selectedName(),'26-000555');
  assert.ok(box.scrollTop>13000&&box.scrollTop<14500);
  assert.ok(box.querySelectorAll('.ex-tile').length<=42);
  assert.equal(big.reads.length,1);
  const filter=big.byId('exSearch');
  filter.value='00321';filter.oninput({target:filter});
  typeBig('26-000321');
  assert.equal(selectedName(),'26-000321');
  assert.equal(filter.value,'00321');
  big.send(box,'keydown',{key:'Enter'});
  await waitFor(()=>big.byId('exAddress').value==='C:\\Large\\26-000321');
  await waitFor(()=>treeLarge.querySelector('.current .ex-tree-name')?.title==='C:\\Large\\26-000321');
  const visibleSamples=treeNames(treeLarge).filter(p=>p.includes('26-'));
  assert.equal(visibleSamples.length,81);
  assert.equal(visibleSamples[0],'C:\\Large\\26-000000');
  assert.equal(visibleSamples.at(-1),'C:\\Large\\26-000321');
  assert.equal(new Set(visibleSamples).size,visibleSamples.length);
  console.log(JSON.stringify({typeToSelect:true,panels:3,sampleFolders:100000,typingMs}));
  console.log(JSON.stringify({ok:true,checks:['stable-tree-order','bounded-parallel-order','shared-shallow-cache','shortcut-pdf','four-columns-and-side-total','cache-retry-and-refresh','selected-plus-immediate-children','skip-junctions','read-error','cancel-on-navigation','preview-opt-in','drag-persists-width','resize-keeps-pdf-loaded','narrow-window-preserves-preferred-width','restart-restores-width-visibility-folder-columns','keyboard-and-double-click','different-user-independent'],writes:userA.previewWidth}));
}finally{for(const run of runs)run.close();}
