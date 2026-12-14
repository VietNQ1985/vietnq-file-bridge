/* Native Explorer workspace: shallow streaming reads, bounded DOM, Shell transfers. */
(() => {
  'use strict';
  const pane=document.getElementById('tab-explorer');
  if(!pane)return;
  const $=id=>document.getElementById(id), $$=s=>[...pane.querySelectorAll(s)];
  const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  const normalize=s=>String(s).normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLowerCase().replace(/đ/g,'d');
  const key=s=>String(s).replace(/\//g,'\\').replace(/\\+$/,'').toLowerCase();
  const leaf=s=>s.replace(/[\\/]+$/,'').split(/[\\/]/).pop()||s;
  const parent=s=>{const p=s.replace(/[\\/]+$/,'');if(/^[a-z]:$/i.test(p)||/^\\\\[^\\]+\\[^\\]+$/i.test(p))return '';const i=p.lastIndexOf('\\');return i===2?p.slice(0,3):i>0?p.slice(0,i):'';};
  const pathParts=path=>{const out=[];let p=path;while(p){out.unshift(p);const next=parent(p);if(next===p)break;p=next;}return out;};
  const bytes=n=>n<1024?`${n} B`:n<1048576?`${Math.round(n/1024)} KB`:`${(n/1048576).toLocaleString('vi-VN',{maximumFractionDigits:1})} MB`;
  const dateFormat=new Intl.DateTimeFormat('vi-VN',{day:'2-digit',month:'2-digit',year:'numeric',hour:'2-digit',minute:'2-digit'});
  const collator=new Intl.Collator('vi',{numeric:true,sensitivity:'base'});
  // Windows' installed symbol font; no web font or icon package is downloaded.
  const glyphs={tree:'e700',back:'e72b',forward:'e72a',up:'e74a',refresh:'e72c',new:'e8f4',folder:'e8b7',file:'e8a5',cut:'e8c6',copy:'e8c8',paste:'e77f',rename:'e8ac',trash:'e74d',undo:'e7a7',link:'e71b',preview:'e8ff',details:'e8fd',icons:'e8a9',show:'e890',add:'e710',close:'e711',right:'e76c',down:'e70d',drive:'eda2'};
  const glyph=name=>`<span class="ex-glyph" aria-hidden="true">&#x${glyphs[name]||glyphs.file};</span>`;
  const fileIcon=n=>`<img class="ex-system-icon" alt="" aria-hidden="true" draggable="false" src="${BRIDGE_URL}/api/explorer/icon?folder=${n.isDir?1:0}&amp;ext=${encodeURIComponent(n.isDir?'':n.name.includes('.')?n.name.split('.').pop():'')}">`;
  function labelButton(button,icon,label){if(button.dataset.exLabel===label&&button.dataset.exCurrentIcon===icon)return;button.dataset.exLabel=label;button.dataset.exCurrentIcon=icon;if(label)button.setAttribute('aria-label',label);button.innerHTML=glyph(icon);if(label){const text=document.createElement('span');text.className='ex-button-label';text.textContent=label;button.append(text);}}
  const type=n=>n.isDir?'Thư mục':/\.lnk$/i.test(n.name)?'Shortcut':n.name.split('.').length>1?n.name.split('.').pop().toUpperCase():'File';
  const clientId='explorer-'+crypto.randomUUID(), treeClient=clientId+'-tree';
  let generation=0, treeGeneration=0, roots=[], home='', initialized=false, initializing=null;
  let tabs=[], active=0, tabSerial=0, busy=false, operationBusy=false, undoable=false;
  let view='details', preview=false, previewWidth=310, showHidden=false, query='', sortKey='name', sortDir=1;
  let resizing=false;
  const columnWidths={};
  const columnSpecs=[['link','Link',42,36],['name','Tên',null,220],['modifiedMs','Ngày sửa',158,120],['size','Kích thước',92,74]];
  let selected=new Set(),anchor='',lead='', cutPaths=new Set(), cacheRows=[], dirty=true, frame=0, paintGeneration=0,rowsVersion=0,renderSignature='';
  let previewGeneration=0,previewController=null,previewUrl='',previewTimer=0,saveTimer=0,saveTail=Promise.resolve();
  let dialogAction='',treeCache=new Map(),expanded=new Set(),clipboardMode='copy';
  const metrics=[];
  const LIMITS={treeFolders:32,treeChildren:80,treeNodes:360,manualBranches:12,listFolders:96,listEntries:6000,history:100,inactiveEntries:12000};
  const listCache=new Map(),searchNames=new WeakMap();
  let autoExpanded=new Set(),collapsed=new Set(),lastTreeSignature='',treeVersion=0,activeRead=null,sampleRead=null,treeAbort=null,previewSignature='';
  const normalizedName=n=>{if(/^[0-9-]+$/.test(n.name))return n.name;let value=searchNames.get(n);if(value===undefined){value=normalize(n.name);searchNames.set(n,value);}return value;};
  let directSample=null,lookup=null,lookupGeneration=0;
  const itemAt=path=>tab()?.itemMap?.get(path)||(directSample?.path===path?directSample:null);
  const touch=(map,k,value,limit)=>{map.delete(k);map.set(k,value);while(map.size>limit)map.delete(map.keys().next().value);};
  function storeTree(path,dirs,total=dirs.length){
    // Sort only the bounded branch, independently of selection and panel 2.
    const items=dirs.slice(0,LIMITS.treeChildren).map(n=>({path:n.path,name:n.name,isDir:true,reparse:n.reparse}));
    items.sort((a,b)=>collator.compare(a.name,b.name));
    touch(treeCache,key(path),{items,total,at:Date.now()},LIMITS.treeFolders);treeVersion++;
  }
  function setTreePath(path){treeMatch=null;autoExpanded=new Set(pathParts(path).map(key));collapsed.clear();lastTreeSignature='';}
  const treeOpen=path=>!collapsed.has(key(path))&&(autoExpanded.has(key(path))||expanded.has(key(path)));
  // Keep one large directory in memory. Never cache partial scans or share
  // snapshots across hidden-file modes. F5 and file operations invalidate it.
  let largeListing=null;
  const listingKey=path=>(showHidden?'1:':'0:')+key(path);
  function clearListings(){
    listCache.clear();largeListing=null;
    for(const t of tabs)t.snapshotKey=null;
    if(sampleRead && sampleRead!==activeRead)abortListing(sampleRead);
  }
  // Expired snapshots are read-only. A manual refresh always starts clean.
  // Keep at most one large snapshot and never advance its timestamp on reuse.
  function lastComplete(path){
    const k=listingKey(path);
    return largeListing?.key===k?largeListing:listCache.get(k);
  }
  function cachedListing(path,fresh=false){
    const entry=lastComplete(path);
    if(!entry)return null;
    if(fresh)entry.invalid=true;
    const age=Date.now()-entry.at;
    return !entry.invalid&&age>=0&&age<(entry===largeListing?120000:8000)?entry:null;
  }
  function storeListing(t){
    const k=listingKey(t.path);
    listCache.delete(k);
    if(largeListing?.key===k)largeListing=null;
    if(t.items.length>LIMITS.listEntries){
      if(t.items.length<=120000)largeListing={key:k,items:t.items,path:t.path,parent:t.parent,at:Date.now(),
        itemMap:t.itemMap,treePreview:t.treePreview,fileCount:t.fileCount,folderCount:t.folderCount};
      return;
    }
    touch(listCache,k,{items:t.items.slice(),path:t.path,parent:t.parent,at:Date.now()},LIMITS.listFolders);
    while([...listCache.values()].reduce((sum,v)=>sum+v.items.length,0)>LIMITS.listEntries)listCache.delete(listCache.keys().next().value);
  }
  function trimTabs(){let total=0;for(const t of [...tabs].filter(t=>t!==tab()).sort((a,b)=>(b.used||0)-(a.used||0))){total+=t.items.length;if(total>LIMITS.inactiveEntries){t.items=[];t.itemMap=new Map();t.treePreview=[];t.loaded=false;t.snapshotKey=null;t.fileCount=t.folderCount=0;}}}
  function appendItems(t,items){for(const n of items){t.items.push(n);t.itemMap.set(n.path,n);if(n.isDir){t.folderCount++;if(t.treePreview.length<LIMITS.treeChildren)t.treePreview.push(n);}else t.fileCount++;}}
  const tab=()=>tabs[active];
  function message(text,error=false){$('exMessage').textContent=text;$('exMessage').hidden=!text;$('exMessage').classList.toggle('ex-error',error);}
  async function api(route,body,signal){
    const options=body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)};
    if(['cancel','release','preferences'].includes(route))options.keepalive=true;
    if(signal)options.signal=signal;
    const response=await fetch(BRIDGE_URL+'/api/explorer/'+route,options), data=await response.json();
    if(!response.ok||data.ok===false)throw Error(data.error||'Không xử lý được yêu cầu Explorer.');return data;
  }
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  // New bridges include the first page in /list, often the entire folder.
  // A bridge without that page still uses the original polling protocol.
  async function job(start,onBatch,valid,operation=false,counts=false,signal){
    const {jobId:id,initial,released}=start;
    let cursor=0,page=initial;
    try{
      while(valid()){
        const d=page||await api('job?id='+encodeURIComponent(id)+'&cursor='+cursor+(operation?'&operation=1':'')+(counts?'&counts=1':''),undefined,signal);
        if(!valid()||d.cancelled)return {cancelled:true};
        page=null;
        for(const event of d.events||[])if(event.items||event.counts){
          if(onBatch(event.items||event.counts)===false)return {truncated:true};
        }
        cursor=d.cursor;
        if(d.done&&!d.hasMore){
          if(d.result?.ok===false)throw Error(d.result.error||'Thao tác không hoàn tất.');
          return d.result||{};
        }
        if(!initial&&!d.hasMore)await pause(operation?150:20);
      }
      return {cancelled:true};
    }finally{
      if(!released)api('release',{id,operation,counts}).catch(()=>{});
    }
  }
  function save(immediate=false){
    clearTimeout(saveTimer);saveTimer=0;
    const commit=()=>{saveTimer=0;const value={path:tab()?.path||'',view,preview,previewWidth,showHidden,columnWidths:{...columnWidths}};return saveTail=saveTail.then(()=>api('preferences',value)).catch(e=>message(e.message,true));};
    if(immediate)return commit();saveTimer=setTimeout(commit,350);
  }
  function previewBounds(){const width=pane.querySelector('.ex-workspace').clientWidth;return {min:220,max:width?Math.max(220,Math.min(1000,width-$('exTree').clientWidth-8-260)):1000};}
  function applyPreviewWidth(){const bounds=previewBounds(),width=Math.max(bounds.min,Math.min(bounds.max,previewWidth)),divider=$('exPreviewDivider');pane.style.setProperty('--ex-preview-width',width+'px');divider.setAttribute('aria-valuemin',String(bounds.min));divider.setAttribute('aria-valuemax',String(bounds.max));divider.setAttribute('aria-valuenow',String(width));return width;}
  // The two right-hand views share the saved splitter width. Preview is opt-in.
  const side=document.createElement('aside'),sideToggle=document.createElement('button');
  side.id='exSubFiles';side.setAttribute('aria-label','File trong thư mục con');
  $('exPreview').before(side);
  sideToggle.id='exSubToggle';sideToggle.className='btn sm';sideToggle.type='button';
  labelButton(sideToggle,'folder','File trong sub');$('exPick').after(sideToggle);
  $('exPreviewDivider').setAttribute('aria-controls','exPreview exSubFiles');
  $('exPreviewDivider').setAttribute('aria-label','Đổi độ rộng khung bên phải');
  $('exPreviewDivider').title='Kéo để đổi độ rộng · Nhấp đúp để khôi phục';
  let sideVisible=true,sideSession=null,sideGeneration=0,sideItem=null;
  const sideClient=clientId+'-sub';
  // Both panes reuse complete shallow listings. Never cache errors or preview bytes.
  const refreshSideRow=new WeakMap(),sideGroups=new WeakMap(),sideFiles=new WeakMap();
  function stopSide(){
    const old=sideSession;sideSession=null;
    if(!old)return;
    clearTimeout(old.timer);old.controller.abort();
    for(const [clientId,generation] of old.reading)api('cancel',{clientId,generation}).catch(()=>{});
    side.replaceChildren();
  }
  function sideButton(label,action,icon){
    const b=document.createElement('button');b.type='button';b.className='btn sm';
    b.onclick=action;b.title=label;b.setAttribute('aria-label',label);
    if(icon)b.innerHTML=glyph(icon);else b.textContent=label;
    return b;
  }
  const createdDate=new Intl.DateTimeFormat('vi-VN',{day:'2-digit',month:'2-digit',year:'numeric'});
  function addGroup(box,dir,files,total,rank,error){
    if(!total&&!error)return;
    const group=document.createElement('section');
    const head=sideButton(dir.name,()=>load(dir.path));head.className='ex-sub-head';
    head.innerHTML=fileIcon(dir)+'<span>'+esc(dir.name)+'</span><b>'+(error?'—':total)+'</b>';
    group.append(head);
    if(error){const note=document.createElement('div');note.className='ex-sub-error';note.textContent='Chưa đọc được thư mục';note.title=error;group.append(note);}
    files.sort((a,b)=>collator.compare(a.name,b.name));
    function makeRow(file){
      const row=document.createElement('div');row.className='ex-sub-row';
      const link=sideButton('Copy link',()=>copyLink([file.path]).catch(e=>message(e.message,true)),'link');
      const name=sideButton(file.name,()=>{sideItem=file;togglePreview();});
      name.className='ex-sub-name';name.innerHTML=fileIcon(file)+'<span>'+esc(file.name)+'</span>';
      name.title=file.name+' · '+bytes(file.size)+' · Bấm để xem trước';
      const info=document.createElement('div');info.className='ex-sub-info';
      const size=document.createElement('span'),created=document.createElement('span');
      size.textContent=bytes(file.size);
      created.textContent='Ngày tạo '+(file.createdMs?createdDate.format(file.createdMs):'—');
      created.title=file.createdMs?dateFormat.format(file.createdMs):'Không có ngày tạo';
      info.append(size,created);
      if(/\.lnk$/i.test(file.name))info.title='Dung lượng và ngày tạo của shortcut';
      const open=sideButton('Mở',()=>openNative(file));open.classList.add('ex-sub-open');
      open.setAttribute('aria-label','Mở '+file.name);open.title='Mở bằng ứng dụng mặc định';
      const rename=sideButton('Đổi tên',()=>sendToRename(file,()=>showFileRename(file,refreshRow)),'rename');
      function refreshRow(){
        searchNames.delete(file);
        // Keep the active group, scroll position and loaded pages on network drives.
        name.querySelector('span').textContent=file.name;
        name.title=file.name+' · '+bytes(file.size)+' · Bấm để xem trước';
        name.setAttribute('aria-label',file.name);
        open.setAttribute('aria-label','Mở '+file.name);
        rename.setAttribute('aria-label','Đổi tên '+file.name);
      }
      row.renameManually=()=>showFileRename(file,refreshRow);
      refreshSideRow.set(file,refreshRow);
      rename.classList.add('ex-sub-rename');rename.setAttribute('aria-label','Đổi tên '+file.name);
      const actions=document.createElement('div');actions.className='ex-sub-actions';
      actions.append(rename,open);row.append(link,name,info,actions);
      sideFiles.set(row,file);return row;
    }
    const visible=[];
    let extra=null;
    const more=sideButton('Xem thêm file',showRows);
    function showRows(){
      extra?.remove();extra=null;more.remove();
      for(const file of files.slice(visible.length,visible.length+15)){
        const row=makeRow(file);visible.push(row);group.append(row);
      }
      if(visible.length<files.length)group.append(more);
    }
    // A distant match costs at most one extra DOM row, even in a huge group.
    sideGroups.set(group,{files,reveal(index){
      if(visible[index])return visible[index];
      if(!extra||sideFiles.get(extra)!==files[index]){
        extra?.remove();extra=makeRow(files[index]);group.insertBefore(extra,more);
      }
      return extra;
    }});
    showRows();
    group.dataset.rank=String(rank);
    const next=[...box.children].find(el=>Number(el.dataset.rank)>rank);
    box.insertBefore(group,next||null);
  }
  // Each lane has its own cancellation generation. The bridge runs at most
  // three list workers. Keep one free during a large parent scan.
  async function readSideGroup(s,dir,collectChildren,lane=0,rank=0){
    const clientId=sideClient+'-'+lane;
    const cached=cachedListing(dir.path,false);
    const signal=s.controller.signal,files=[];
    try{
      let entries=cached?.items;
      if(!cached){
        const seq=++sideGeneration;
        s.reading.set(clientId,seq);entries=[];
        const start=await api('list',{waitForBatch:true,path:dir.path,showHidden,clientId,generation:seq,purpose:'sub'},signal);
        if(sideSession!==s){if(start.jobId&&!start.released)api('release',{id:start.jobId}).catch(()=>{});return;}
        if(start.stale)throw Error('Yêu cầu đã hết hạn');
        const result=await job(start,items=>{
          for(const n of items)entries.push(n);
        },()=>sideSession===s,false,false,signal);
        if(sideSession!==s)return;
        if(result.cancelled)throw Error('Đã dừng đọc');
        if(entries.length<=1000)storeListing({path:dir.path,parent:parent(dir.path),items:entries});
      }
      for(const n of entries){
        if(!n.isDir)files.push(n);
        else if(collectChildren&&!n.reparse)s.children.push(n);
      }
      s.total+=files.length;
      addGroup(s.list,dir,files,files.length,rank);
    }catch(e){
      if(sideSession!==s)return;
      if(collectChildren)s.children.length=0;
      s.errors++;
      addGroup(s.list,dir,[],0,rank,e.message);
    }finally{s.reading.delete(clientId);}
  }
  async function readChildren(s){
    if(sideSession!==s)return;
    s.done=false;s.more.hidden=true;
    const end=Math.min(s.index+24,s.children.length);
    let next=s.index;
    const worker=async lane=>{
      while(sideSession===s&&next<end){
        const rank=next++;
        await readSideGroup(s,s.children[rank],false,lane,rank+1);
        if(sideSession!==s)return;
        s.index++;
        s.status.textContent=s.dir.name+' · '+s.total+' file · Đang đọc '+s.index+'/'+s.children.length+'…';
      }
    };
    const lanes=Math.min(sampleRead?2:3,end-next);
    await Promise.all(Array.from({length:lanes},(_,lane)=>worker(lane)));
    if(sideSession!==s)return;
    s.done=true;s.more.hidden=s.index===s.children.length;
    const progress=s.children.length?' · '+s.index+'/'+s.children.length+' thư mục con':'';
    const count=s.total||s.errors||!s.more.hidden?s.total.toLocaleString('vi-VN')+' file':'Không có file';
    s.status.textContent=s.dir.name+' · '+count+progress+(s.errors?' · '+s.errors+' thư mục chưa đọc được':'');
  }
  async function readSelectedFolder(s){
    if(sideSession!==s)return;
    await readSideGroup(s,s.dir,true);
    if(sideSession!==s)return;
    s.children.sort((a,b)=>collator.compare(a.name,b.name));
    await readChildren(s);
  }
  function renderSide(typing=false){
    const t=tab(),dir=selected.size===1?itemAt([...selected][0]):null;
    if(preview&&sideSession?.done&&sideSession.dir===dir)return;
    if(!sideVisible||preview||!pane.classList.contains('active')){stopSide();return;}
    if(sideSession&&sideSession.tab===t&&sideSession.dir===dir){
      if(typing&&sideSession.timer)queueSideRead(sideSession,400);
      return;
    }
    stopSide();
    const title=document.createElement('div');title.className='ex-preview-title';
    title.append(document.createTextNode('File trong thư mục con'),sideButton('Ẩn danh sách file trong sub',()=>sideToggle.click(),'close'));
    const status=document.createElement('div'),list=document.createElement('div');
    status.className='ex-sub-status';list.className='ex-sub-list';side.replaceChildren(title,status,list);
    if(!dir?.isDir){status.textContent='Chọn một thư mục ở giữa để xem file trong đó và các thư mục con liền kề.';return;}
    if(dir.reparse){status.textContent='Không tự đọc thư mục liên kết.';return;}
    status.textContent='Đang đọc '+dir.name+'…';
    const s=sideSession={tab:t,dir,status,list,controller:new AbortController(),children:[],index:0,total:0,errors:0,reading:new Map()};
    s.more=sideButton('Xem thêm thư mục con',()=>readChildren(s));s.more.hidden=true;side.append(s.more);
    queueSideRead(s,typing?400:cachedListing(dir.path,false)?0:65);
  }
  function queueSideRead(s,delay){
    clearTimeout(s.timer);
    s.timer=setTimeout(()=>{s.timer=0;readSelectedFolder(s);},delay);
  }
  function cancelTree(){const controller=treeAbort;treeAbort=null;const old=treeGeneration++;if(controller){controller.abort();api('cancel',{clientId:treeClient,generation:old}).catch(()=>{});}}
  function columnSizes(){const available=$('exFiles').clientWidth-1;const fixed=columnSpecs.filter(c=>c[0]!=='name').reduce((sum,c)=>sum+(columnWidths[c[0]]||c[2]),0);return columnSpecs.map(c=>({key:c[0],label:c[1],width:Math.max(c[3],columnWidths[c[0]]||(c[0]==='name'?available-fixed:c[2])),min:c[3]}));}
  function applyColumnWidths(){const sizes=columnSizes(),table=$('exFiles').querySelector('table');if(!table)return;table.style.width=sizes.reduce((sum,c)=>sum+c.width,0)+'px';for(const c of sizes){const col=table.querySelector('col[data-ex-col="'+c.key+'"]');if(col)col.style.width=c.width+'px';const handle=table.querySelector('[data-ex-resize="'+c.key+'"]');if(handle)handle.setAttribute('aria-valuenow',String(c.width));}}
  function abortListing(read){
    if(sampleRead===read)sampleRead=null;
    read.controller.abort();
    api('cancel',{clientId:read.clientId,generation:read.seq}).catch(()=>{});
  }
  // A complete sample code can be verified directly while enumeration is
  // still running. Keep it out of the cached listing and discard stale replies.
  function clearLookup(){
    if(lookup){
      clearTimeout(lookup.timer);
      lookup.controller.abort();
      if(lookup.started)api('cancel',{clientId:lookup.clientId,generation:lookup.generation}).catch(()=>{});
      lookup=null;
    }
    if(directSample&&!tab()?.itemMap.has(directSample.path))selected.delete(directSample.path);
    directSample=null;
  }
  function findSample(){
    clearLookup();
    const read=activeRead,code=query;
    if(!busy||!read?.folderBase||read!==sampleRead||!/^\d{2}-\d{6}$/.test(code))return;
    const path=read.folderBase+code;
    if(itemAt(path))return;
    const request=lookup={controller:new AbortController(),generation:++lookupGeneration,clientId:clientId+'-lookup'};
    const valid=()=>lookup===request&&activeRead===read&&busy&&query===code;
    request.timer=setTimeout(async()=>{
      if(!valid()||itemAt(path)){if(lookup===request)lookup=null;return;}
      const {clientId,generation,controller:{signal}}=request;
      try{
        request.started=true;
        const started=await api('list',{waitForBatch:true,path:read.path,showHidden,clientId,generation,sampleCode:code},signal);
        if(!valid()||started.stale){
          if(started.jobId&&!started.released)api('release',{id:started.jobId}).catch(()=>{});
          return;
        }
        const {item}=await job(started,()=>{},valid,false,false,signal);
        if(valid()&&item?.path===path&&item.isDir&&!itemAt(path)){
          directSample=item;dirty=true;renderRows();
        }
      }catch(_){/* The regular listing still supplies all matching rows. */}
      finally{if(lookup===request)lookup=null;}
    },65);
  }
  function cancelRead(show=true,nextPath='',fresh=false){
    clearLookup();++generation;
    // Keep just the sample root scan alive while browsing inside that tree.
    // Its own client and buffers prevent late batches from changing a child.
    const read=activeRead;
    activeRead=null;
    const onStop=read?.onStop;
    if(read){read.onBatch=null;read.onStop=null;}
    if(read && read!==sampleRead)abortListing(read);
    if(sampleRead){
      const root=key(sampleRead.path),next=key(nextPath);
      if(next===root?fresh:!next.startsWith(root+'\\'))abortListing(sampleRead);
    }
    if(!busy)return;
    busy=false;dirty=true;
    if(show&&onStop){onStop('Đã dừng đọc thư mục.');return;}
    if(show){
      renderRows();controls();$('exTiming').textContent='Đã dừng · F5 để đọc lại';
      message('Đã dừng đọc thư mục.');
    }
  }
  function useListing(t,{items,itemMap,treePreview,fileCount,folderCount}){
    Object.assign(t,{items,itemMap,treePreview,fileCount,folderCount});
  }
  function startListing(path,seq){
    if(sampleRead && key(sampleRead.path)===key(path))return sampleRead;
    const sample=/^Sample Code \d{4}$/i.test(leaf(path));
    const read={path,seq,controller:new AbortController(),clientId:sample?clientId+'-samples':clientId,
      items:[],itemMap:new Map(),treePreview:[],fileCount:0,folderCount:0};
    if(sample)sampleRead=read;
    const signal=read.controller.signal;
    read.done=(async()=>{
      try{
        const started=await api('list',{waitForBatch:true,path,showHidden,compactFolders:sample,clientId:read.clientId,generation:seq},signal);
        if(started.stale||signal.aborted){
          if(started.jobId&&!started.released)api('release',{id:started.jobId}).catch(()=>{});
          return {cancelled:true};
        }
        if(sample&&started.folderBase){
          read.folderBase=started.folderBase.replace(/[\\/]+$/,'')+'\\';
          if(activeRead===read&&query)findSample();
        }
        const result=await job(started,items=>{
          if(read.folderBase)for(let i=0;i<items.length;i++){
            if(!Array.isArray(items[i]))continue;
            const [name,createdMs,modifiedMs]=items[i];
            items[i]={name,path:read.folderBase+name,isDir:true,createdMs,modifiedMs,size:0,isLink:false,reparse:false};
          }
          appendItems(read,items);
          read.onBatch?.();
        },()=>!signal.aborted,false,false,signal);
        if(!signal.aborted && !result.cancelled && (activeRead===read||sampleRead===read)){
          read.path=result.path||path;read.parent=result.parent||parent(read.path);
          storeListing(read);
        }
        return result;
      }finally{if(sampleRead===read)sampleRead=null;}
    })();
    return read;
  }
  let scannedRows=0;
  function sorted(){
    const items=tab()?.items||[];
    if(busy&&!tab().refreshing){
      // Append in enumeration order. Filtering only new batches leaves visible
      // rows and double-click targets stable until the final sort.
      if(dirty){cacheRows=query?(directSample?[directSample]:[]):items;scannedRows=0;dirty=false;rowsVersion++;}
      if(query){
        const needle=normalize(query);
        for(;scannedRows<items.length;scannedRows++){
          const n=items[scannedRows];
          if(directSample&&n.path===directSample.path){cacheRows[0]=n;directSample=null;}
          else if(normalizedName(n).includes(needle))cacheRows.push(n);
        }
      }
      return cacheRows;
    }
    if(dirty){
      const needle=normalize(query);
      const ascii=/^[\x00-\x7f]*$/;
      const matches=n=>ascii.test(n.name)?n.name.toLowerCase().includes(needle):normalizedName(n).includes(needle);
      const snapshot=largeListing?.items===items?largeListing:null;
      const order=sortKey+':'+sortDir;
      if(snapshot?.order===order){
        cacheRows=needle?snapshot.sorted.filter(matches):snapshot.sorted;
      }else{
        cacheRows=needle?items.filter(matches):items.slice();
        // Fixed-width sample codes have the same lexical and numeric order.
        // Keep locale-aware ordering for all other names, including files.
        if(sortKey==='name'&&cacheRows.length>LIMITS.listEntries&&cacheRows.every(n=>n.isDir&&/^\d{2}-\d{6}$/.test(n.name))){
          cacheRows.sort((a,b)=>a.name===b.name?0:a.name<b.name?-sortDir:sortDir);
        }else{
          cacheRows.sort((a,b)=>a.isDir!==b.isDir?(a.isDir?-1:1):sortDir*(sortKey==='size'?a.size-b.size:sortKey==='modifiedMs'?a.modifiedMs-b.modifiedMs:collator.compare(a.name,b.name)));
        }
        if(snapshot&&!needle){snapshot.order=order;snapshot.sorted=cacheRows;}
      }
      if(needle&&directSample)cacheRows.unshift(directSample);
      dirty=false;rowsVersion++;
    }
    return cacheRows;
  }
  function scheduleRows(){if(!frame)frame=requestAnimationFrame(()=>{frame=0;if(pane.classList.contains('active'))renderRows();});}
  function makeTab(path=''){return {id:++tabSerial,path,items:[],itemMap:new Map(),treePreview:[],fileCount:0,folderCount:0,history:[],historyIndex:-1,loaded:false,parent:'',used:Date.now()};}
  function drawTabs(){const box=$('exTabs');box.replaceChildren();tabs.forEach((t,index)=>{const wrap=document.createElement('div');wrap.className='ex-tab'+(index===active?' active':'');const b=document.createElement('button');b.type='button';b.innerHTML=fileIcon({isDir:true})+'<span>'+esc(t.path?leaf(t.path):'Thư mục mới')+'</span>';b.title=t.path;b.setAttribute('aria-pressed',String(index===active));b.onclick=()=>switchTab(index);wrap.append(b);if(tabs.length>1){const close=document.createElement('button');close.innerHTML=glyph('close');close.type='button';close.setAttribute('aria-label','Đóng tab '+leaf(t.path));close.onclick=()=>{if(index===active)cancelRead(false);tabs.splice(index,1);if(active>=tabs.length)active=tabs.length-1;else if(index<active)active--;activateTab();};wrap.append(close);}box.append(wrap);});const add=document.createElement('button');add.type='button';add.className='btn sm ex-icon-only';add.innerHTML=glyph('add');add.setAttribute('aria-label','Tab thư mục mới');add.title='Tab thư mục mới · Ctrl+T';add.onclick=()=>{if(tabs.length>=12){message('Đang mở tối đa 12 tab.');return;}cancelRead(false);tabs.push(makeTab(tab()?.path||home));active=tabs.length-1;activateTab();};box.append(add);}
  function switchTab(index){if(index===active)return;cancelRead(false);active=index;activateTab();}
  function activateTab(){
    // Reuse the same TTL, hidden-mode and invalidation rules as navigation.
    load(tab().path||home,tab().historyIndex<0);
  }
  function drawLocation(){const t=tab();if(!t)return;$('exAddress').value=t.path;$('exFolderHeading').textContent=leaf(t.path);const box=$('exCrumbs');box.replaceChildren();pathParts(t.path).forEach((path,i)=>{if(i)box.append(document.createTextNode(' › '));const b=document.createElement('button');b.type='button';b.textContent=i?leaf(path):path;b.onclick=()=>load(path);box.append(b);});}
  async function load(path,record=true,fresh=false,treeButton=null){
    path=String(path||'').trim().replace(/^"|"$/g,'').replace(/\//g,'\\');if(!path)return;
    resetTyping();
    const focused=keyPanel(document.activeElement);
    if(focused)(focused===treeBox?treeBox:fileBox).focus({preventScroll:true});
    stopSide();sideItem=null;preview=false;cancelTree();cancelRead(false,path,fresh);const seq=++generation,t=tab(),began=performance.now();let firstPaint=null;
    let previous=lastComplete(path);
    // A retained tab may outlive the bounded folder cache. Reuse only its
    // complete snapshot from this mode, never a cancelled or partial scan.
    let retained=!previous&&(t.loaded||t.readError)&&listingKey(path)===t.snapshotKey&&key(t.path)===key(path)
      ?{items:t.items,itemMap:t.itemMap,treePreview:t.treePreview,fileCount:t.fileCount,folderCount:t.folderCount}:null;
    const cached=cachedListing(path,fresh),hit=!!cached;
    // Show the last complete large folder while refreshing it in a separate
    // buffer. Never promote a partial or explicitly invalidated snapshot.
    t.refreshing=!!(!hit&&!fresh&&previous?.itemMap&&!previous.invalid);
    t.readError=t.refreshing;t.snapshotKey=null;
    function failRead(reason){
      clearLookup();stopSide();clearPreview();sideItem=null;preview=false;
      selected.clear();busy=false;dirty=true;t.loaded=false;t.refreshing=false;t.readError=true;
      const fallback=previous&&previous===lastComplete(path)?previous:retained;
      t.items=[];t.itemMap=new Map();t.treePreview=[];t.fileCount=t.folderCount=0;
      // Keep the identity, never a fresh timestamp, across repeated offline retries.
      t.snapshotKey=fallback?listingKey(path):null;
      if(fallback?.itemMap)useListing(t,fallback);
      else if(fallback)appendItems(t,fallback.items);
      renderRows();controls();renderSide();
      const note=fallback?'Đang xem dữ liệu cũ, chỉ đọc':'Chưa đọc được thư mục';
      $('exTiming').textContent=note+' · F5 để thử lại';
      message(note+'. '+reason,true);
    }
    t.path=path;t.items=[];t.itemMap=new Map();t.treePreview=[];t.fileCount=t.folderCount=0;t.loaded=false;t.used=Date.now();selected.clear();query='';$('exSearch').value='';dirty=true;busy=!hit;
    if(cached?.itemMap)useListing(t,cached);
    else if(hit)appendItems(t,cached.items);
    else{
      const read=activeRead=startListing(path,seq);
      useListing(t,t.refreshing?previous:read);
      read.onStop=failRead;
      read.onBatch=()=>{
        if(t.refreshing)return;
        t.fileCount=read.fileCount;t.folderCount=read.folderCount;
        scheduleRows();
        if(firstPaint===null){firstPaint=-1;const ticket=paintGeneration;requestAnimationFrame(()=>requestAnimationFrame(()=>{if(seq===generation&&ticket===paintGeneration)firstPaint=performance.now()-began;}));}
      };
    }
    if(record&&(t.history[t.historyIndex]!==path)){t.history=t.history.slice(0,t.historyIndex+1);t.history.push(path);if(t.history.length>LIMITS.history)t.history.splice(0,t.history.length-LIMITS.history);t.historyIndex=t.history.length-1;}
    setTreePath(path);trimTabs();
    clearPreview();drawLocation();drawTabs();$('exFiles').scrollTop=0;renderRows();renderPreview();controls();message('');$('exTiming').textContent=t.refreshing?'Danh sách lưu tạm · Chỉ đọc · Đang cập nhật…':'Đang đọc thư mục…';
    try{
      const result=hit?{path:cached.path,parent:cached.parent,count:t.items.length,cached:true}:await activeRead.done;
      if(seq!==generation)return;
      if(result.cancelled){failRead('Đã dừng đọc thư mục.');return;}
      if(t.refreshing){
        useListing(t,activeRead);
        for(const path of selected)if(!t.itemMap.has(path))selected.delete(path);
        t.refreshing=false;t.readError=false;
      }
      clearLookup();
      t.loaded=true;t.path=result.path||path;t.snapshotKey=listingKey(t.path);t.parent=result.parent||parent(t.path);dirty=true;busy=false;
      storeTree(t.path,t.treePreview,t.folderCount);trimTabs();
      drawLocation();renderRows();drawTree(treeButton);controls();renderSide();save();
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      if(seq!==generation)return;
      const complete=performance.now()-began;
      const m={path:t.path,count:t.items.length,engineMs:result.elapsedMs,firstPaintMs:firstPaint>0?firstPaint:complete,completeMs:complete};metrics.push(m);if(metrics.length>50)metrics.shift();
      $('exTiming').textContent=cached?.itemMap?'Danh sách lưu tạm · F5 để cập nhật':'Gõ đầu tên để chọn · Enter để mở · Ctrl/Shift chọn nhiều';
      pane.dispatchEvent(new CustomEvent('tentamus-explorer-rendered',{detail:m}));
    }catch(e){
      // User cancellation/navigation already advanced generation. A transport
      // abort of the current generation must also leave the busy state.
      if(seq===generation)failRead(e.name==='AbortError'?'Kết nối bị gián đoạn.':e.message);
    }
    finally{
      previous=retained=null;
      if(seq===generation){
        if(activeRead){activeRead.onBatch=null;activeRead.onStop=null;}
        activeRead=null;
      }
    }
  }
  function renderRows(){
    if(resizing||!pane.classList.contains('active'))return;
    const rows=sorted(),box=$('exFiles'),top=box.scrollTop,height=box.clientHeight||450;
    if(!rows.length){
      const label=busy?'Đang đọc thư mục…':tab()?.readError?'Chưa đọc được thư mục. Nhấn F5 để thử lại.':query?'Không có mục phù hợp.':'Thư mục trống.';
      if(renderSignature!==label){renderSignature=label;box.innerHTML='<div class="ex-empty">'+label+'</div>';}
      controls();return;
    }
    const name=n=>`<button type="button" class="ex-file-name" data-ex-open="${esc(n.path)}" title="${esc(n.name)}"><span class="ex-file-icon" aria-hidden="true">${fileIcon(n)}</span><span>${esc(n.name)}</span></button>`;
    if(view==='icons'){
      const cols=Math.max(1,Math.floor((box.clientWidth-16)/160)),rowHeight=150,start=Math.max(0,Math.floor(top/rowHeight)-2),end=Math.min(Math.ceil(rows.length/cols),start+Math.ceil(height/rowHeight)+4);
      const signature=[rowsVersion,view,cols,start,Math.min(rows.length,end*cols)].join(':');if(signature===renderSignature){
        if(busy){
          const gap=box.querySelector('.ex-icon-grid > div:last-child');
          if(gap)gap.style.height=Math.max(0,Math.ceil(rows.length/cols)-end)*rowHeight+'px';
          selectionSummary(tab());return;
        }
        selectionState();controls();return;
      }renderSignature=signature;
      box.innerHTML=`<div class="ex-icon-grid" style="grid-template-columns:repeat(${cols},minmax(0,1fr))"><div style="grid-column:1/-1;height:${start*rowHeight}px"></div>`+rows.slice(start*cols,end*cols).map(n=>`<div class="ex-tile ${selected.has(n.path)?'ex-selected':''}" data-ex-path="${esc(n.path)}">${name(n)}</div>`).join('')+`<div style="grid-column:1/-1;height:${Math.max(0,Math.ceil(rows.length/cols)-end)*rowHeight}px"></div></div>`;
    }else{
      const rowHeight=44,start=Math.max(0,Math.floor((top-36)/rowHeight)-5),end=Math.min(rows.length,start+Math.ceil(height/rowHeight)+12),sizes=columnSizes();
      const signature=[rowsVersion,view,start,end,...sizes.map(c=>c.width)].join(':');if(signature===renderSignature){
        if(busy){
          const gap=box.querySelector('tr.ex-gap:last-child td');
          if(gap)gap.style.height=(rows.length-end)*rowHeight+'px';
          selectionSummary(tab());return;
        }
        selectionState();controls();return;
      }renderSignature=signature;
      const heading=c=>`<th scope="col" data-ex-heading="${c.key}">${['name','modifiedMs','size'].includes(c.key)?`<button type="button" data-ex-sort="${c.key}">${c.label}${sortKey===c.key?(sortDir===1?' ↑':' ↓'):''}</button>`:`<span>${c.label}</span>`}<button type="button" role="separator" aria-orientation="vertical" class="ex-col-resizer" data-ex-resize="${c.key}" aria-label="Kéo đổi độ rộng cột ${c.label}" aria-valuemin="${c.min}" aria-valuemax="1800" aria-valuenow="${c.width}" title="Kéo để đổi độ rộng · Nhấp đúp để tự cân cột"></button></th>`;
      box.innerHTML=`<table aria-label="Danh sách file Explorer" style="width:${sizes.reduce((sum,c)=>sum+c.width,0)}px"><colgroup>${sizes.map(c=>`<col data-ex-col="${c.key}" style="width:${c.width}px">`).join('')}</colgroup><thead><tr>${sizes.map(heading).join('')}</tr></thead><tbody>`+`<tr class="ex-gap" aria-hidden="true"><td colspan="4" style="height:${start*rowHeight}px"></td></tr>`+rows.slice(start,end).map(n=>`<tr data-ex-path="${esc(n.path)}" aria-selected="${selected.has(n.path)}" class="${selected.has(n.path)?'ex-selected':''} ${cutPaths.has(n.path)?'ex-cut':''}"><td class="ex-link-cell"><button type="button" class="ex-link-btn" data-ex-link="${esc(n.path)}" aria-label="Copy link ${esc(n.name)}" title="Copy link">${glyph('link')}</button></td><td>${name(n)}</td><td class="ex-date-cell">${n.modifiedMs?esc(dateFormat.format(n.modifiedMs)):'—'}</td><td class="ex-size-cell">${n.isDir?'—':bytes(n.size)}</td></tr>`).join('')+`<tr class="ex-gap" aria-hidden="true"><td colspan="4" style="height:${(rows.length-end)*rowHeight}px"></td></tr></tbody></table>`;
    }
    box.scrollTop=top;selectionState();controls();
  }
  function selectionState(){
    $$('[data-ex-path]').forEach(row=>{const on=selected.has(row.dataset.exPath);row.classList.toggle('ex-selected',on);row.classList.toggle('ex-cut',cutPaths.has(row.dataset.exPath));row.setAttribute('aria-selected',String(on));});
  }
  function choose(path,e={},typing=false){
    sideItem=null;lead=path;
    const rows=e.shiftKey?sorted():null,from=rows?rows.findIndex(n=>n.path===anchor):-1;
    if(from>=0){const index=rows.findIndex(n=>n.path===path);if(!e.ctrlKey&&!e.metaKey)selected.clear();rows.slice(Math.min(index,from),Math.max(index,from)+1).forEach(n=>selected.add(n.path));}
    else if(e.ctrlKey||e.metaKey){selected.has(path)?selected.delete(path):selected.add(path);anchor=path;}
    else{selected=new Set([path]);anchor=path;}
    if(sideVisible)preview=!typing&&selected.size===1&&!itemAt([...selected][0])?.isDir;
    selectionState();controls();renderPreview(typing);
  }
  function controls(){
    const t=tab();if(!t)return;
    $('exBack').disabled=t.historyIndex<=0;$('exForward').disabled=t.historyIndex>=t.history.length-1;$('exUp').disabled=!parent(t.path);
    $('exCancel').hidden=!busy;
    $('exHidden').setAttribute('aria-pressed',String(showHidden));
    side.hidden=preview||!sideVisible;sideToggle.setAttribute('aria-pressed',String(!side.hidden));
    pane.classList.toggle('ex-preview-off',!preview&&!sideVisible);$('exPreview').hidden=!preview;$('exPreviewDivider').hidden=!preview&&!sideVisible;$('exDetails').setAttribute('aria-pressed',String(view==='details'));$('exIcons').setAttribute('aria-pressed',String(view==='icons'));
    for(const b of $$('[data-ex-action]')){const action=b.dataset.exAction;b.disabled=operationBusy||t.readError||(busy&&['new','paste','rename','trash','undo'].includes(action))||(['cut','copy','trash','link'].includes(action)&&!selected.size)||(action==='rename'&&selected.size!==1)||(action==='undo'&&!undoable);}
    selectionSummary(t);
  }
  function selectionSummary(t){
    let total=0;for(const path of selected)total+=t.itemMap.get(path)?.size||0;
    $('exSelection').textContent=`${t.fileCount.toLocaleString('vi-VN')} file · ${t.folderCount.toLocaleString('vi-VN')} thư mục`+(query?` · ${sorted().length} phù hợp`:'')+(selected.size?` · Chọn ${selected.size}${total?' · '+bytes(total):''}`:'');
  }
  function drawTree(treeButton=null){
    const signature=[tab()?.path,treeVersion,...expanded,'/',...collapsed].join('|');if(signature===lastTreeSignature)return;lastTreeSignature=signature;
    const box=$('exTree');
    // The same path can appear under Quick Access and under its drive.
    // Anchor the exact row clicked if a branch above it opens or closes.
    const anchored=treeButton&&box.contains(treeButton);
    const matchingRows=()=>[...box.querySelectorAll('.ex-tree-name')].filter(b=>b.title===treeButton.title);
    const occurrence=anchored?matchingRows().indexOf(treeButton):-1;
    const top=anchored?treeButton.getBoundingClientRect().top:0;
    box.replaceChildren();
    const activeParts=pathParts(tab()?.path||'');let nodes=0;
    const groups=['quick','drive'].map(group=>({group,items:roots.filter(r=>r.group===group).sort((a,b)=>group==='drive'?collator.compare(a.path,b.path):0)}));
    const remote=tab()?.path.startsWith('\\\\')&&!roots.some(r=>key(tab().path).startsWith(key(r.path)))?pathParts(tab().path)[0]:null;
    const rootCost=path=>1+Math.min(16,activeParts.filter(p=>key(p).startsWith(key(path)+'\\')).length);
    let reserved=groups.flatMap(g=>g.items).reduce((n,r)=>n+rootCost(r.path),0)+(remote?rootCost(remote):0),branchBudget=LIMITS.treeNodes;
    function rootNode(path,label){reserved-=rootCost(path);branchBudget=LIMITS.treeNodes-reserved;node(path,label);}
    function node(path,label,depth=0){
      if(nodes>=branchBudget)return;nodes++;
      const row=document.createElement('div');row.className='ex-tree-node'+(key(path)===key(tab()?.path)?' current':'');row.style.paddingLeft=depth*12+'px';
      const open=treeOpen(path),arrow=document.createElement('button');arrow.className='ex-expand';arrow.innerHTML=glyph(open?'down':'right');arrow.setAttribute('aria-label','Mở rộng '+label);arrow.setAttribute('aria-expanded',String(open));arrow.onclick=()=>expandTree(path);
      const b=document.createElement('button');b.className='ex-tree-name';b.innerHTML=(label.startsWith('Ổ ')?glyph('drive'):fileIcon({isDir:true}))+'<span>'+esc(label)+'</span>';b.title=path;b.dataset.label=label;b.onclick=()=>load(path,true,false,b);row.append(arrow,b);box.append(row);
      if(open&&depth<16){const cached=treeCache.get(key(path)),children=(cached?.items||[]).slice();
        const nextIndex=activeParts.findIndex(p=>key(parent(p))===key(path));
        const next=activeParts[nextIndex];
        const target=next?{path:next,name:leaf(next)}:path===tab().path?treeMatch:null;
        // Preserve sibling order. A code beyond the visible 80 gets one
        // temporary slot in name order, never a promotion to the first row.
        if(target&&!children.some(n=>key(n.path)===key(target.path))){
          const at=children.findIndex(n=>collator.compare(n.name,target.name)>0);
          children.splice(at<0?children.length:at,0,target);
        }
        // Reserve space for the active path even when earlier branches
        // approach the DOM limit. Restore the budget at the target row.
        const budget=branchBudget;
        if(target)branchBudget-=next?Math.min(16-depth,activeParts.length-nextIndex):1;
        for(const child of children){
          if(target&&key(child.path)===key(target.path))branchBudget=budget;
          node(child.path,child.name,depth+1);
        }
        branchBudget=budget;
        if(cached&&cached.total>cached.items.length){const more=document.createElement('button');more.textContent=cached.total===Infinity?'Mở tất cả thư mục…':`Mở đủ ${cached.total.toLocaleString('vi-VN')} thư mục…`;more.onclick=()=>load(path);box.append(more);}
      }
    }
    for(const {group,items} of groups){const heading=document.createElement('h4');heading.textContent=group==='quick'?'Truy cập nhanh':'Trên máy & mạng';box.append(heading);items.forEach(r=>rootNode(r.path,r.name));}
    if(remote){const title=document.createElement('h4');title.textContent='Thư mục mạng';box.append(title);rootNode(remote,remote);}
    if(occurrence>=0){
      const row=matchingRows()[occurrence];
      if(row)box.scrollTop+=row.getBoundingClientRect().top-top;
    }
  }
  async function expandTree(path){const k=key(path);if(treeOpen(path)){expanded.delete(k);collapsed.add(k);while(collapsed.size>16)collapsed.delete(collapsed.values().next().value);drawTree();return;}collapsed.delete(k);expanded.delete(k);expanded.add(k);while(expanded.size>LIMITS.manualBranches)expanded.delete(expanded.values().next().value);drawTree();
    if(sampleRead&&key(sampleRead.path)===k)return;
    const cached=treeCache.get(k);if(cached&&Date.now()-cached.at<30000)return;
    const listing=cachedListing(path,false);
    if(listing){
      const dirs=listing.treePreview||listing.items.filter(n=>n.isDir);
      storeTree(path,dirs,listing.folderCount??dirs.length);drawTree();return;
    }
    cancelTree();const seq=++treeGeneration,controller=new AbortController();treeAbort=controller;
    try{const started=await api('list',{waitForBatch:true,path,showHidden,purpose:'tree',clientId:treeClient,generation:seq},controller.signal),dirs=[];let total=0;if(started.stale)return;if(seq!==treeGeneration){if(!started.released)api('release',{id:started.jobId}).catch(()=>{});return;}
      // Only the first branch is visible. Release the read as soon as
      // we know there are more children, without caching a partial listing.
      const result=await job(started,items=>{
        for(const n of items)if(n.isDir){
          if(++total>LIMITS.treeChildren)return false;
          dirs.push(n);
        }
      },()=>seq===treeGeneration,false,false,controller.signal);
      if(seq===treeGeneration&&!result.cancelled){
        storeTree(path,dirs,result.truncated?Infinity:total);drawTree();
      }
    }
    catch(e){if(seq===treeGeneration&&e.name!=='AbortError'){expanded.delete(k);drawTree();message(e.message,true);}}
    finally{if(seq===treeGeneration)treeAbort=null;}
  }
  function clearPreview(){++previewGeneration;++paintGeneration;previewSignature='';clearTimeout(previewTimer);previewController?.abort();previewController=null;for(const frame of $('exPreview').querySelectorAll('iframe')){frame.removeAttribute('src');frame.remove();}for(const image of $('exPreview').querySelectorAll('img'))if(image.src?.startsWith('blob:'))image.removeAttribute('src');if(previewUrl){URL.revokeObjectURL(previewUrl);previewUrl='';}}
  const previewKey=item=>JSON.stringify([preview,item?.path,item?.size,item?.modifiedMs,selected.size]);
  function renamePreviewFile(item){
    const oldPath=item.path,t=tab();
    showFileRename(item,()=>{
      if(t.itemMap.get(oldPath)===item){
        t.itemMap.delete(oldPath);t.itemMap.set(item.path,item);searchNames.delete(item);
        if(selected.delete(oldPath))selected.add(item.path);
        if(anchor===oldPath)anchor=item.path;
        if(lead===oldPath)lead=item.path;
        dirty=true;renderRows();
      }else refreshSideRow.get(item)?.();
      // Keep the loaded PDF (and current page) when only its filename changes.
      const box=$('exPreview'),label=box.querySelector('.ex-preview-name');
      if(!label||!box.querySelector('iframe,img,pre')){renderPreview();return;}
      if(/\.lnk$/i.test(item.name))label.title=item.name;
      else label.textContent=item.name;
      const frame=box.querySelector('iframe');
      if(frame)frame.title='Xem trước '+item.name;
      previewSignature=previewKey(item);
    });
  }
  function renderPreview(typing=false){
    renderSide(typing);
    const item=sideItem||(selected.size===1?itemAt([...selected][0]):null);
    const signature=previewKey(item);if(signature===previewSignature)return;
    clearPreview();previewSignature=signature;const box=$('exPreview');box.replaceChildren();if(!preview)return;
    const title=document.createElement('div');title.className='ex-preview-title';title.append(document.createTextNode('Xem trước'));const close=document.createElement('button');close.className='btn sm ex-icon-only';close.innerHTML=glyph('close');close.setAttribute('aria-label','Ẩn xem trước');close.onclick=()=>togglePreview();title.append(close);box.append(title);
    if(!item){const info=document.createElement('div');info.className='ex-info';info.textContent=selected.size?`Đã chọn ${selected.size} mục`:'Chọn một file để xem trước';box.append(info);return;}
    const name=document.createElement('div');name.className='ex-preview-name';name.textContent=item.name;box.append(name);
    const surface=document.createElement('div');surface.className='ex-preview-surface';box.append(surface);
    const meta=document.createElement('dl');for(const [label,value] of [['Loại',type(item)],['Kích thước',item.isDir?'—':bytes(item.size)],['Ngày sửa',item.modifiedMs?new Date(item.modifiedMs).toLocaleString('vi-VN'):'—']]){const dt=document.createElement('dt'),dd=document.createElement('dd');dt.textContent=label;dd.textContent=value;meta.append(dt,dd);}box.append(meta);
    const actions=document.createElement('div');actions.className='ex-preview-actions';
    function button(label,fn,primary=false){const b=document.createElement('button');b.className='btn sm'+(primary?' primary':'');b.textContent=label;b.type='button';b.onclick=fn;actions.append(b);}
    if(item.isDir){surface.innerHTML=fileIcon(item);surface.classList.add('ex-folder-preview');button('Mở thư mục',()=>load(item.path),true);}
    else{
      button('Hồ sơ & Kết quả',()=>sendToRecords(item),true);
      const rename=sideButton('Đổi tên',()=>sendToRename(item,()=>renamePreviewFile(item)));
      rename.classList.add('ex-preview-rename');
      rename.innerHTML=glyph('rename')+'<span>Đổi tên</span>';
      if(/\.lnk$/i.test(item.name))rename.title='Đổi tên shortcut, giữ nguyên file gốc';
      actions.append(rename);
      button('Mở app',()=>openNative(item));
    }
    button('Copy link',()=>copyLink([item.path]));box.append(actions);
    if(item.isDir)return;
    const previewable=/\.(pdf|png|jpe?g|gif|webp|bmp|txt|log|csv|md|json|xml|sql|ini)$/i;
    const shortcut=/\.lnk$/i.test(item.name),supported=shortcut||previewable.test(item.name);
    if(!supported||item.size>32*1048576){surface.innerHTML='<div class="ex-info">'+(item.size>32*1048576?'File lớn hơn 32 MB. Bấm Mở app để xem.':'Bấm Mở app hoặc Hồ sơ & Kết quả để đọc file này.')+'</div>';return;}
    surface.innerHTML='<div class="ex-info">Đang tải xem trước…</div>';const seq=previewGeneration;
    previewTimer=setTimeout(async()=>{
      const controller=new AbortController();previewController=controller;
      try{
        const response=await fetch(BRIDGE_URL+'/api/file?path='+encodeURIComponent(item.path)+'&resolveLnk=1',{signal:controller.signal});
        if(!response.ok)throw Error(shortcut?'Không mở được file gốc của shortcut.':'Chưa đọc được file xem trước.');
        if(seq!==previewGeneration)return;
        const resolvedName=decodeURIComponent(response.headers?.get('X-Resolved-Name')||'')||item.name;
        if(!previewable.test(resolvedName)||Number(response.headers?.get('Content-Length'))>32*1048576){
          controller.abort();surface.textContent='Dùng Mở app để xem file này.';return;
        }
        const blob=await response.blob();if(seq!==previewGeneration)return;surface.replaceChildren();
        if(blob.size>32*1048576){surface.textContent='File lớn hơn 32 MB. Bấm Mở app để xem.';return;}
        if(shortcut){name.textContent=resolvedName;name.title=item.name;meta.querySelector('dd').textContent=type({name:resolvedName});meta.querySelectorAll('dd')[1].textContent=bytes(blob.size);}
        if(/\.(txt|log|csv|md|json|xml|sql|ini)$/i.test(resolvedName)){const pre=document.createElement('pre');pre.textContent=(await blob.slice(0,256*1024).text())+(blob.size>256*1024?'\n… Chỉ xem trước 256 KB đầu.':'');if(seq!==previewGeneration)return;surface.append(pre);}
        else{previewUrl=URL.createObjectURL(blob);if(/\.pdf$/i.test(resolvedName)){const frame=document.createElement('iframe');frame.title='Xem trước '+item.name;frame.src=previewUrl+'#toolbar=0';surface.append(frame);}else{const image=document.createElement('img');image.alt=item.name;image.src=previewUrl;surface.append(image);}}
      }catch(e){if(seq===previewGeneration&&e.name!=='AbortError')surface.textContent=e.message;}
    },180);
  }
  sideToggle.onclick=()=>{
    sideVisible=preview||!sideVisible;preview=false;sideItem=null;
    try{localStorage.setItem('explorer.subFiles.hidden',sideVisible?'0':'1');}catch(_){}
    renderPreview();controls();applyPreviewWidth();renderSignature='';renderRows();save(true);
  };
  function togglePreview(){preview=!preview;if(!preview)sideItem=null;renderPreview();controls();applyPreviewWidth();renderSignature="";renderRows();save(true);}
  async function openNative(item){if(tab().readError)return;try{const response=await fetch(BRIDGE_URL+'/api/open',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({path:item.path})});const d=await response.json();if(!d.ok)throw Error(d.error);message('Đã mở '+item.name+'.');}catch(e){message(e.message,true);}}
  async function sendToRecords(item){
    try{await window.TentamusWorkspace?.ready;const nav=document.querySelector('.tab-btn[data-tab="search"]');if(nav.hidden){message('Bật Hồ sơ & Kết quả trong Cấu hình → Chức năng hiển thị.',true);return;}nav.click();
      const index=entries.findIndex(n=>n.displayPath===item.path||n.relPath===item.path);if(index>=0)selectedIndex=index;
      else{
        ++searchId;
        selectedIndex=entries.length;entries.push({name:item.name,displayPath:item.path,relPath:item.path,kind:'File',bridge:true,isLnk:/\.lnk$/i.test(item.name),resolvedName:item.name,sizeKB:item.size/1024,modified:new Date(item.modifiedMs).toLocaleString('vi-VN')});
        const row=document.createElement('tr');row.tabIndex=0;row.dataset.index=selectedIndex;for(let c=0;c<7;c++)row.insertCell();addFileLinkButton(row);row.cells[1].textContent=String(selectedIndex+1);row.cells[2].textContent=item.name;row.cells[3].textContent=leaf(parent(item.path));row.cells[4].textContent=type(item);row.cells[5].textContent=new Date(item.modifiedMs).toLocaleString('vi-VN');row.cells[6].textContent=(item.size/1024).toFixed(1);filesTbody.append(row);document.getElementById('count').textContent=String(entries.length);
      }
      for(const row of filesTbody.rows)row.classList.toggle('active',Number(row.dataset.index)===selectedIndex);await openSelected(false);
    }catch(e){message(e.message,true);}
  }
  async function copyLink(paths){await copyText(paths.join('\r\n'),'link file');message(paths.length>1?`Đã copy ${paths.length} link.`:'Đã copy link.');cutPaths.clear();selectionState();}
  // Use the same scanners and saved templates as the PDF tools, without touching
  // their working lists or starting OCR when a folder is opened.
  const renameTools=document.createElement('section');
  renameTools.id='exRenameTools';renameTools.hidden=true;
  renameTools.innerHTML='<div id="exPdfSuggest"><label for="exRule">Quy tắc đổi tên</label><div class="ex-rule-row"><select id="exRule"></select><button type="button" id="exSuggest" class="btn sm">Gợi ý tên</button></div><small id="exRuleHint"></small></div><button type="button" id="exSendExcel" class="btn sm">Mở trong Đổi tên (Excel–PDF)</button><p id="exScanNote" role="status"></p>';
  $('exDialogField').before(renameTools);
  const scanners=new Map();
  let renameTarget=null,scanTicket=0;
  const visibleTool=id=>document.querySelector('.pdf-sub-btn[data-pdfsub="'+id+'"]')?.hidden===false;
  function stopSuggestion(){
    ++scanTicket;
    renameTarget?.scanner?.cancel();
    if(renameTarget)renameTarget.scanner=null;
    $('exSuggest').textContent='Gợi ý tên';
    $('exName').disabled=$('exRule').disabled=$('exDialogSubmit').disabled=false;
  }
  function ruleScope(path){
    const folders=parent(path).split('\\');
    const sample=folders.findLastIndex(s=>/^\d{2}-\d{5,7}$/.test(s));
    const department=sample>=0?folders[sample+1]:'';
    const scope=department?'department:'+department:'folder:'+parent(path);
    return {department,storage:'explorer.rename.'+key(scope)};
  }
  function moduleFor(file){
    if(/\.xls[xmb]?$/i.test(file.name))return 'records';
    if(!/\.pdf$/i.test(file.name))return '';
    const {department,storage}=ruleScope(file.path);
    let rule='';
    try{rule=localStorage.getItem(storage)||'';}catch(_){}
    if(['rename','micro','records'].includes(rule.split(':')[0]))return rule.split(':')[0];
    const folder=normalize(department||leaf(parent(file.path)));
    if(/(?:^|[-_ ])vs$|vi sinh/.test(folder)||/^(dl|dt)[-_ ]/i.test(normalize(file.name)))return 'micro';
    if(/^AR_|BCKQ/i.test(file.name)||/bckq/.test(folder))return 'rename';
    if(/record|qtg/i.test(file.name))return 'records';
    return 'micro';
  }
  async function sendToRename(file,manual){
    if(tab().readError)return;
    if(operationBusy)return;
    const mode=moduleFor(file);
    if(!mode)return manual();
    try{
      if(window.TentamusWorkspace)await window.TentamusWorkspace.ready;
      const nav=document.querySelector('.tab-btn[data-tab="esign"]');
      const target=document.querySelector('.pdf-sub-btn[data-pdfsub="'+mode+'"]');
      const tool={micro:window.TentamusMicroRecords,records:window.TentamusRecords,rename:window.TentamusReports}[mode];
      if(!nav||nav.hidden||!target||target.hidden||!tool?.openFile)return manual();
      nav.click();target.click();
      if(mode==='rename'){
        const {storage}=ruleScope(file.path);
        let profile;
        try{profile=localStorage.getItem(storage)?.split(':')[1];}catch(_){}
        if(profile&&profile!==$('renProfile').value&&[...$('renProfile').options].some(o=>o.value===profile)){
          $('renProfile').value=profile;$('renProfile').dispatchEvent(new Event('change'));
        }
      }
      await tool.openFile(file.path);
    }catch(e){message(e.message,true);}
  }
  // Module actions and undo can change a path while Explorer is hidden.
  function renamed(changes){
    if(!changes?.length)return;
    clearListings();
    for(const {path,newPath} of changes){
      if(!path||!newPath)continue;
      for(const t of tabs){
        const item=t.itemMap.get(path);
        if(!item)continue;
        t.itemMap.delete(path);t.itemMap.set(newPath,item);
        item.path=newPath;item.name=leaf(newPath);searchNames.delete(item);
        if(t===tab()){
          if(selected.delete(path))selected.add(newPath);
          if(anchor===path)anchor=newPath;
          if(lead===path)lead=newPath;
        }
      }
      if(sideItem&&key(sideItem.path)===key(path)){
        sideItem.path=newPath;sideItem.name=leaf(newPath);
      }
    }
    dirty=true;renderSignature='';previewSignature='';
  }
  function showFileRename(file,updated){
    if(tab().readError)return;
    if(operationBusy||$('exDialog').open)return;
    const dot=file.name.lastIndexOf('.'),ext=dot>0?file.name.slice(dot):'';
    const {department,storage}=ruleScope(file.path);
    renameTarget={file,updated,ext,storage};
    dialogAction='file';
    const pdf=/^\.pdf$/i.test(ext),rule=$('exRule');
    rule.replaceChildren();
    function choice(value,label){
      const option=document.createElement('option');option.value=value;option.textContent=label;rule.append(option);
    }
    if(pdf&&visibleTool('records'))choice('records','Hồ sơ thử nghiệm');
    if(pdf&&visibleTool('micro'))choice('micro','Vi sinh');
    if(pdf&&visibleTool('rename')){
      for(const option of $('renProfile').options)choice('rename:'+option.value,'BCKQ · '+option.textContent);
    }
    let preferred=/(?:^|-)VS$/i.test(department||leaf(parent(file.path)))?'micro':'rename:'+$('renProfile').value;
    try{preferred=localStorage.getItem(storage)||preferred;}catch(_){}
    for(const option of rule.children)if(option.value===preferred)option.selected=true;
    $('exPdfSuggest').hidden=!rule.children.length;
    $('exSendExcel').hidden=!/^\.(xlsx?|xlsm|xlsb)$/i.test(ext)||!visibleTool('records');
    renameTools.hidden=$('exPdfSuggest').hidden&&$('exSendExcel').hidden;
    $('exDialogTitle').textContent='Đổi tên file'+(department?' · '+department:'');
    $('exDialogDescription').textContent=file.name+(/^\.lnk$/i.test(ext)?'\nChỉ đổi tên shortcut, giữ nguyên file gốc.':'');
    $('exRuleHint').textContent='Đọc trên máy · Nhớ quy tắc sau khi lưu tên cho '+(department||'thư mục này');
    $('exDialogField').hidden=false;
    $('exDialogError').textContent=$('exScanNote').textContent='';
    $('exName').value=file.name;
    $('exDialogSubmit').textContent='Lưu tên';
    $('exDialog').showModal();$('exName').focus();$('exName').setSelectionRange(0,file.name.length-ext.length);
  }
  $('exSendExcel').onclick=async()=>{
    const path=renameTarget.file.path;
    if($('recordPickExcel').disabled){$('exDialogError').textContent='Excel–PDF đang xử lý, vui lòng thử lại sau.';return;}
    $('exDialog').close();
    document.querySelector('.tab-btn[data-tab="esign"]').click();
    document.querySelector('.pdf-sub-btn[data-pdfsub="records"]').click();
    await window.TentamusRecords.addExcel([path]);
  };
  $('exRule').onchange=()=>{
    if(renameTarget.suggested===$('exName').value)$('exName').value=renameTarget.file.name;
    renameTarget.usedRule=null;
    $('exScanNote').textContent=$('exDialogError').textContent='';
  };
  $('exSuggest').onclick=async()=>{
    const target=renameTarget,note=$('exScanNote');
    if(target.scanner){stopSuggestion();note.textContent='Đã dừng đọc file.';return;}
    const ticket=++scanTicket,rule=$('exRule').value,files=[target.file.path];
    const [mode,profile]=rule.split(':'),bckq=mode==='rename';
    const endpoint=bckq?'/api/pdf/rename':'/api/records';
    const payload=bckq?{files,profile,ocr_provider:'local'}:{files,operation:'rename',microOnly:mode==='micro',useGemini:false};
    if(bckq&&profile===$('renProfile').value)payload.template=$('renTemplate').value.trim();
    $('exDialogError').textContent='';note.textContent='Đang đọc file…';
    $('exSuggest').textContent='Dừng';
    $('exName').disabled=$('exRule').disabled=$('exDialogSubmit').disabled=true;
    try{
      if(!scanners.has(endpoint))scanners.set(endpoint,new BridgeScanClient(endpoint,BRIDGE_URL));
      target.scanner=scanners.get(endpoint);
      if(mode==='micro') {
        payload.useGemini=(await window.TentamusMicroRecords?.geminiEnabled?.())===true;
        if(ticket!==scanTicket)return;
      }
      const result=await target.scanner.run(payload,page=>{
        if(ticket===scanTicket&&page.progress?.label)note.textContent=page.progress.label;
      });
      if(ticket!==scanTicket)return;
      const item=result?.items?.[0],name=bckq?item?.newName:item?.name;
      if(!result?.ok||!name)throw Error(result?.error||item?.warning||item?.note||'Chưa xác định được tên. Anh có thể nhập tên trực tiếp.');
      const review=item.requiresReview||['check','conflict'].includes(item.status);
      target.usedRule=rule;
      target.suggested=$('exName').value=name.replace(/\.pdf$/i,'')+target.ext;
      note.textContent=[review?'Cần kiểm tra lại thông tin.':name===target.file.name?'Tên không thay đổi.':'Kiểm tra tên trước khi lưu.',item.warning||item.note,item.aiNote].filter(Boolean).join(' ');
    }catch(e){if(ticket===scanTicket){note.textContent='';$('exDialogError').textContent=e.message;}}
    finally{if(ticket===scanTicket){target.scanner=null;stopSuggestion();}}
  };
  $('exDialog').addEventListener('close',()=>{stopSuggestion();renameTarget=null;});
  $('exDialog').addEventListener('cancel',e=>{if(operationBusy)e.preventDefault();else stopSuggestion();});
  async function runOperation(action,extra){
    if(tab().readError)throw Error('Nhấn F5 để kiểm tra lại thư mục trước khi thay đổi.');
    const started=await api('operate',{action,paths:[...selected],destination:tab().path,clientId:clientId+'-op',generation:Date.now(),...extra});
    const result=await job(started,()=>{},()=>true,true);
    if(result.cancelled)throw Error('Đã dừng thao tác.');
    undoable=!!result.undoable;
  }
  async function saveFileName(name){
    const {file,ext,updated,storage,usedRule,scanner}=renameTarget;
    if(operationBusy||scanner)return;
    const error=$('exDialogError');
    if(name===file.name){error.textContent='Tên chưa thay đổi.';return;}
    if(ext&&(!name.toLowerCase().endsWith(ext.toLowerCase())||name.length<=ext.length)){
      error.textContent='Giữ nguyên đuôi file '+ext;return;
    }
    if(/[<>:"/\\|?*\x00-\x1f]|[. ]$/.test(name)||name.length>255){error.textContent='Tên file không hợp lệ trên Windows.';return;}
    operationBusy=true;controls();
    for(const input of $('exDialog').querySelectorAll('button,input,select'))input.disabled=true;
    try{
      await runOperation('rename',{paths:[file.path],name});
      if(usedRule)try{localStorage.setItem(storage,usedRule);}catch(_){}
      clearListings();
      for(const t of tabs)if(t!==tab())t.loaded=false;
      $('exDialog').close();
      if(updated){
        file.path=file.path.slice(0,file.path.lastIndexOf('\\')+1)+name;
        file.name=name;updated();
      }else await load(tab().path,false,true);
      message('Đã đổi tên file.');
    }catch(e){error.textContent=e.message;}
    finally{
      operationBusy=false;controls();
      for(const input of $('exDialog').querySelectorAll('button,input,select'))input.disabled=false;
    }
  }
  function showDialog(action){if(tab().readError)return;dialogAction=action;const item=itemAt([...selected][0]);if(action==='rename'&&item&&!item.isDir)return showFileRename(item);renameTools.hidden=true;const trash=action==='trash';$('exDialogTitle').textContent=trash?'Chuyển vào Thùng rác?':action==='rename'?'Đổi tên':'Tạo thư mục';$('exDialogDescription').textContent=trash?`Chuyển ${selected.size} mục đã chọn vào Thùng rác Windows. Khôi phục từ Thùng rác nếu cần.`:'';$('exDialogField').hidden=trash;$('exDialogError').textContent='';$('exName').value=action==='rename'?item.name:'Thư mục mới';$('exDialogSubmit').textContent=trash?'Chuyển vào Thùng rác':action==='rename'?'Lưu tên':'Tạo';$('exDialog').showModal();if(!trash){$('exName').focus();const dot=$('exName').value.lastIndexOf('.');$('exName').setSelectionRange(0,action==='rename'&&!item.isDir&&dot>0?dot:$('exName').value.length);}}
  async function perform(action,extra={}){
    if(operationBusy)return;operationBusy=true;controls();let success=false;
    try{message('Đang xử lý… Có thể huỷ ở hộp tiến trình Windows khi copy/di chuyển.');await runOperation(action,extra);success=true;message('Đã hoàn tất thao tác.');if(action==='move'){cutPaths.clear();await api('clipboard',{clearIfPaths:extra.paths||[...selected]}).catch(()=>{});}
    }catch(e){message(e.message,true);}finally{operationBusy=false;treeCache.clear();treeVersion++;clearListings();for(const t of tabs)if(t!==tab())t.loaded=false;const text=$('exMessage').textContent,error=$('exMessage').classList.contains('ex-error');await load(tab().path,false,true);message(text,error);controls();}return success;
  }
  async function action(name){if(tab().readError)return;try{
    if(name==='new'||name==='rename'||name==='trash'){if(name!=='new'&&!selected.size)return;if(name==='rename'&&selected.size!==1)return;showDialog(name);}
    else if(name==='cut'||name==='copy'){await api('clipboard',{paths:[...selected],cut:name==='cut'});clipboardMode=name;cutPaths=new Set(name==='cut'?selected:[]);renderRows();message(`Đã ${name==='cut'?'chọn cắt':'copy'} ${selected.size} mục.`);}
    else if(name==='paste'){const data=await api('clipboard');if(!data.paths?.length)throw Error('Clipboard chưa có file.');await perform(data.cut?'move':'copy',{paths:data.paths});}
    else if(name==='undo')await perform('undo');
    else if(name==='link')await copyLink([...selected]);
  }catch(e){message(e.message,true);}}
  $('exAddressForm').onsubmit=e=>{e.preventDefault();load($('exAddress').value);};
  $('exSearch').oninput=e=>{resetTyping();sideItem=null;preview=false;query=e.target.value;selected.clear();findSample();dirty=true;$('exFiles').scrollTop=0;renderRows();renderPreview();};
  $('exBack').onclick=()=>{const t=tab();if(t.historyIndex>0)load(t.history[--t.historyIndex],false);};
  $('exForward').onclick=()=>{const t=tab();if(t.historyIndex<t.history.length-1)load(t.history[++t.historyIndex],false);};
  $('exUp').onclick=()=>{const p=parent(tab().path);if(p)load(p);};$('exRefresh').onclick=()=>{treeCache.delete(key(tab().path));treeVersion++;const prefix=listingKey(tab().path)+'\\';for(const k of listCache.keys())if(k.startsWith(prefix))listCache.delete(k);load(tab().path,false,true);};$('exCancel').onclick=()=>{cancelTree();cancelRead();};
  $('exTreeToggle').onclick=()=>pane.classList.toggle('ex-tree-open');
  $('exHidden').onclick=()=>{showHidden=!showHidden;treeCache.clear();treeVersion++;clearListings();load(tab().path,false,true);};
  $('exDetails').onclick=()=>{view='details';$('exFiles').scrollTop=0;renderRows();save();};$('exIcons').onclick=()=>{view='icons';$('exFiles').scrollTop=0;renderRows();save();};
  $('exPick').onclick=async()=>{try{const r=await fetch(BRIDGE_URL+'/api/browse-folder');const d=await r.json();if(d.path)load(d.path);}catch(e){message(e.message,true);}};
  $('exFiles').addEventListener('scroll',()=>scheduleRows(),{passive:true});
  $('exPreviewDivider').addEventListener('pointerdown',e=>{
    if(e.button!==0||(!preview&&!sideVisible)||resizing)return;e.preventDefault();e.stopPropagation();
    const handle=e.currentTarget,startX=e.clientX,initial=applyPreviewWidth(),bounds=previewBounds();resizing=true;handle.setPointerCapture(e.pointerId);
    const previousCursor=document.documentElement.style.cursor,previousSelection=document.documentElement.style.userSelect;document.documentElement.style.cursor='col-resize';document.documentElement.style.userSelect='none';
    const move=event=>{if(event.pointerId!==e.pointerId)return;previewWidth=Math.round(Math.max(bounds.min,Math.min(bounds.max,initial+startX-event.clientX)));applyPreviewWidth();};
    const finish=event=>{if(event.pointerId!==e.pointerId)return;window.removeEventListener('pointermove',move);window.removeEventListener('pointerup',finish);window.removeEventListener('pointercancel',finish);document.documentElement.style.cursor=previousCursor;document.documentElement.style.userSelect=previousSelection;resizing=false;renderSignature='';renderRows();save(true);};
    window.addEventListener('pointermove',move);window.addEventListener('pointerup',finish);window.addEventListener('pointercancel',finish);
  });
  $('exPreviewDivider').addEventListener('dblclick',e=>{e.preventDefault();previewWidth=310;applyPreviewWidth();renderSignature='';renderRows();save(true);});
  $('exPreviewDivider').addEventListener('keydown',e=>{if(!['ArrowLeft','ArrowRight','Home','End'].includes(e.key))return;e.preventDefault();e.stopPropagation();const bounds=previewBounds();previewWidth=e.key==='Home'?bounds.min:e.key==='End'?bounds.max:Math.max(bounds.min,Math.min(bounds.max,applyPreviewWidth()+(e.key==='ArrowLeft'?24:-24)));applyPreviewWidth();renderSignature='';renderRows();save(true);});
  $('exFiles').addEventListener('pointerdown',e=>{
    const handle=e.target.closest('[data-ex-resize]');if(!handle||e.button!==0)return;
    e.preventDefault();e.stopPropagation();const sizes=columnSizes(),column=handle.dataset.exResize,initial=sizes.find(c=>c.key===column),startX=e.clientX;
    for(const c of sizes)columnWidths[c.key]=c.width;resizing=true;handle.setPointerCapture(e.pointerId);
    const previousCursor=document.documentElement.style.cursor,previousSelection=document.documentElement.style.userSelect;document.documentElement.style.cursor='col-resize';document.documentElement.style.userSelect='none';
    const move=event=>{if(event.pointerId!==e.pointerId)return;columnWidths[column]=Math.max(initial.min,Math.min(1800,Math.round(initial.width+event.clientX-startX)));applyColumnWidths();};
    const finish=event=>{if(event.pointerId!==e.pointerId)return;window.removeEventListener('pointermove',move);window.removeEventListener('pointerup',finish);window.removeEventListener('pointercancel',finish);document.documentElement.style.cursor=previousCursor;document.documentElement.style.userSelect=previousSelection;resizing=false;renderSignature='';if(dirty)renderRows();save();};
    window.addEventListener('pointermove',move);window.addEventListener('pointerup',finish);window.addEventListener('pointercancel',finish);
  });
  $('exFiles').addEventListener('dblclick',e=>{const handle=e.target.closest('[data-ex-resize]');if(handle){delete columnWidths[handle.dataset.exResize];renderSignature='';renderRows();save();}});
  $('exFiles').addEventListener('keydown',e=>{const handle=e.target.closest('[data-ex-resize]');if(!handle||!['ArrowLeft','ArrowRight'].includes(e.key))return;e.preventDefault();e.stopPropagation();const c=columnSizes().find(c=>c.key===handle.dataset.exResize);columnWidths[c.key]=Math.max(c.min,Math.min(1800,c.width+(e.key==='ArrowRight'?16:-16)));applyColumnWidths();save();});
  pane.addEventListener('error',e=>{const image=e.target;if(image.tagName==='IMG'&&image.classList.contains('ex-system-icon')){const fallback=document.createElement('span');fallback.className='ex-icon-fallback';fallback.innerHTML=glyph(image.src.includes('folder=1')?'folder':'file');image.replaceWith(fallback);}},true);
  pane.addEventListener('click',e=>{
    const b=e.target.closest('button');if(b?.dataset.exAction){
      const file=sideItem||itemAt([...selected][0]);
      if(b.dataset.exAction==='rename'&&file&&!file.isDir)sendToRename(file,()=>sideItem?renamePreviewFile(file):action('rename'));
      else action(b.dataset.exAction);
      return;
    }
    if(b?.dataset.exLink){copyLink([b.dataset.exLink]);return;}
    if(b?.dataset.exSort){sortDir=sortKey===b.dataset.exSort?-sortDir:1;sortKey=b.dataset.exSort;dirty=true;renderRows();return;}
    if(e.target.matches('input'))return;const row=e.target.closest('[data-ex-path]');if(row)choose(row.dataset.exPath,e);
  });
  $('exFiles').addEventListener('dblclick',e=>{if(e.target.matches('input')||e.target.closest('[data-ex-link]'))return;const row=e.target.closest('[data-ex-path]');if(!row)return;const item=itemAt(row.dataset.exPath);if(item?.isDir)load(item.path);else if(item)openNative(item);});
  $('exFiles').addEventListener('contextmenu',e=>{e.preventDefault();if(tab().readError)return;const row=e.target.closest('[data-ex-path]');if(row&&!selected.has(row.dataset.exPath))choose(row.dataset.exPath);const menu=$('exMenu');menu.replaceChildren();const item=selected.size===1?itemAt([...selected][0]):null;
    const entriesMenu=[...(item?[['Mở',()=>item.isDir?load(item.path):openNative(item)]]:[]),...(selected.size?[['Copy',()=>action('copy')],['Cắt',()=>action('cut')],['Copy link',()=>action('link')]]:[]),['Dán',()=>action('paste')],['Thư mục mới',()=>action('new')],...(selected.size===1?[['Đổi tên',()=>action('rename')]]:[]),...(selected.size?[['Chuyển vào Thùng rác',()=>action('trash')]]:[]),['Chọn tất cả',()=>{selected=new Set(sorted().map(n=>n.path));selectionState();renderPreview();controls();}]];
    for(const [label,fn] of entriesMenu){const b=document.createElement('button');b.type='button';b.setAttribute('role','menuitem');b.textContent=label;b.disabled=operationBusy;b.onclick=()=>{menu.hidden=true;fn();};menu.append(b);}menu.hidden=false;const rect=pane.getBoundingClientRect();menu.style.left=Math.max(8,Math.min(e.clientX-rect.left,rect.width-menu.offsetWidth-8))+'px';menu.style.top=Math.max(8,Math.min(e.clientY-rect.top,rect.height-menu.offsetHeight-8))+'px';menu.querySelector('button')?.focus();});
  document.addEventListener('pointerdown',e=>{if(!$('exMenu').contains(e.target))$('exMenu').hidden=true;});
  $('exDialogCancel').onclick=()=>$('exDialog').close();$('exDialogForm').onsubmit=async e=>{e.preventDefault();const name=$('exName').value;if(!name.trim()&&dialogAction!=='trash'){$('exDialogError').textContent='Nhập tên trước khi lưu.';return;}if(dialogAction==='file')return saveFileName(name);const op=dialogAction;$('exDialog').close();await perform(op,{name,confirmed:op==='trash'});};
  // Type-to-select is independent from the search filter. Work only on data
  // already in memory, including virtualized rows and collapsed file batches.
  const treeBox=$('exTree'),fileBox=$('exFiles');
  const keyHelp='Gõ đầu tên để chọn · Enter để mở';
  treeBox.title=fileBox.title=side.title=keyHelp;
  const jumpHint=document.createElement('span');
  jumpHint.id='exTypeHint';jumpHint.hidden=true;jumpHint.setAttribute('role','status');
  $('exTiming').before(jumpHint);
  const keyPanel=target=>target?.closest?.('#exTree,#exFiles,#exSubFiles');
  for(const box of [treeBox,fileBox,side])box.tabIndex=0;
  let prefix='',prefixPanel=null,prefixTimer=0,keyboardHit=null,treeMatch=null,missed=false;
  function clearPrefix(){
    clearTimeout(prefixTimer);prefix='';prefixPanel=null;missed=false;jumpHint.hidden=true;
  }
  function resetTyping(){
    clearPrefix();
    keyboardHit?.classList.remove('ex-type-hit');keyboardHit=null;
  }
  function highlight(row,button){
    keyboardHit?.classList.remove('ex-type-hit');
    keyboardHit=row;row.classList.add('ex-type-hit');
    button.focus({preventScroll:true});
    row.scrollIntoView?.({block:'nearest',inline:'nearest'});
  }
  function revealMiddle(index,event,typing){
    const rows=sorted(),item=rows[index];
    if(!item)return;
    const icons=view==='icons',height=icons?150:44;
    const columns=icons?Math.max(1,Math.floor((fileBox.clientWidth-16)/160)):1;
    const top=Math.floor(index/columns)*height,visible=fileBox.clientHeight-(icons?16:36);
    if(top<fileBox.scrollTop||top+height>fileBox.scrollTop+visible){
      fileBox.scrollTop=Math.max(0,top-Math.max(0,(visible-height)/2));
    }
    fileBox.focus({preventScroll:true});
    choose(item.path,event,typing);
    renderRows();
  }
  function keyboardList(box,target){
    if(box===treeBox){
      const rows=[...treeBox.querySelectorAll('.ex-tree-name')];
      const current=target.closest?.('.ex-tree-node')||keyboardHit||treeBox.querySelector('.current');
      return {rows,index:rows.indexOf(current?.querySelector('.ex-tree-name')),
        matches:(b,s)=>normalize(b.dataset.label).startsWith(s)||
          (/^[A-Za-z]:\\?$/.test(b.title)&&b.title.toLowerCase().startsWith(s)),
        select:i=>highlight(rows[i].parentElement,rows[i])};
    }
    if(box===side){
      const groups=sideSession?[...sideSession.list.children].map(g=>sideGroups.get(g)).filter(Boolean):[];
      const rows=groups.flatMap(g=>g.files);
      const current=target.closest?.('.ex-sub-row')||keyboardHit;
      return {rows,index:rows.indexOf(sideFiles.get(current)),matches:startsWithText,
        select:i=>{
          for(const group of groups){
            if(i<group.files.length){
              const row=group.reveal(i);
              highlight(row,row.querySelector('.ex-sub-name'));return;
            }
            i-=group.files.length;
          }
        }};
    }
    const rows=sorted(),path=selected.has(lead)?lead:null;
    return {rows,index:path?rows.findIndex(n=>n.path===path):-1,matches:startsWithText,
      select:i=>revealMiddle(i,{},true)};
  }
  function startsWithText(n,s){
    // Avoid folding or caching every numbered folder on a large sample drive.
    if(s[0]>='0'&&s[0]<='9'&&n.name[0]!==s[0])return false;
    return normalizedName(n).startsWith(s);
  }
  function revealTreeMatch(needle){
    // The tree normally keeps only 80 children. Show one additional match
    // from the current listing without expanding or rescanning its siblings.
    const t=tab();
    if(!t||t.folderCount<=LIMITS.treeChildren||!treeOpen(t.path))return false;
    const match=t.items.find(n=>n.isDir&&startsWithText(n,needle));
    if(!match)return false;
    treeMatch=match;lastTreeSignature='';drawTree();
    const button=[...treeBox.querySelectorAll('.ex-tree-name')].find(b=>b.title===match.path);
    if(!button)return false;
    highlight(button.parentElement,button);
    return true;
  }
  function typeSelect(e,box){
    if(!box||box.hidden||operationBusy||resizing||!$('exMenu').hidden)return false;
    if(prefixPanel&&prefixPanel!==box)resetTyping();
    const hit=keyboardHit&&box.contains(keyboardHit)?keyboardHit:null;
    if(e.key==='Escape'&&prefix){clearPrefix();return true;}
    if(e.ctrlKey||e.metaKey||e.altKey)return false;
    if(e.key==='Enter'&&missed)return true;
    if(e.key==='Enter'&&hit){
      clearPrefix();
      hit.querySelector(box===treeBox?'.ex-tree-name':'.ex-sub-open')?.click();
      return true;
    }
    if(e.key==='ArrowUp'||e.key==='ArrowDown'){
      clearPrefix();
      if(box===fileBox)return false;
      const list=keyboardList(box,e.target);
      if(list.rows.length)list.select(Math.min(list.rows.length-1,Math.max(0,list.index+(e.key==='ArrowDown'?1:-1))));
      return true;
    }
    const back=e.key==='Backspace'&&prefix;
    if(!back&&([...e.key].length!==1||(!prefix&&e.key===' ')))return false;
    const letter=normalize(e.key);
    if(!letter)return false;
    const cycle=!back&&prefix.length===1&&normalize(prefix)===letter&&!/[0-9]/.test(letter);
    const extend=!!prefix&&!cycle;
    prefix=back?[...prefix].slice(0,-1).join(''):cycle?e.key:prefix+e.key;
    if(!prefix){clearPrefix();return true;}
    prefixPanel=box;
    clearTimeout(prefixTimer);prefixTimer=setTimeout(clearPrefix,1000);
    const needle=normalize(prefix),list=keyboardList(box,e.target);
    const count=list.rows.length,start=Math.max(0,list.index+(extend?0:1));
    let result=-1;
    for(let offset=0;offset<count;offset++){
      const i=(start+offset)%count;
      if(list.matches(list.rows[i],needle)){result=i;break;}
    }
    missed=result<0&&!(box===treeBox&&revealTreeMatch(needle));
    jumpHint.textContent=(missed?'Không tìm thấy “':'Gõ tìm “')+prefix+'”';
    jumpHint.hidden=false;
    if(result>=0)list.select(result);
    return true;
  }
  document.addEventListener('pointerdown',resetTyping);
  document.addEventListener('focusin',e=>{
    const box=keyPanel(e.target);
    if((prefixPanel&&prefixPanel!==box)||(keyboardHit&&!keyboardHit.contains(e.target)))resetTyping();
  });
  document.addEventListener('keydown',e=>{
    if(!pane.classList.contains('active')||$('exDialog').open||e.defaultPrevented||e.isComposing||e.keyCode===229||!e.key)return;
    if(e.key==='F5'){e.preventDefault();$('exRefresh').click();return;}
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==='l'){e.preventDefault();$('exAddress').focus();$('exAddress').select();return;}
    if(e.target.closest?.('input,textarea,select,[contenteditable]:not([contenteditable=false])'))return;
    const box=keyPanel(e.target)||(e.target===document.body&&!document.querySelector('dialog[open]')?fileBox:null);
    if(typeSelect(e,box)){e.preventDefault();return;}
    // A sidebar cursor must never delete, rename or cut the middle pane's folder.
    if(box&&box!==fileBox&&keyboardHit&&box.contains(keyboardHit)){
      if(e.key==='Delete'||(box===treeBox&&e.key==='F2')||((e.ctrlKey||e.metaKey)&&['a','c','x','v','z'].includes(e.key.toLowerCase()))){
        e.preventDefault();return;
      }
    }
    if(e.key==='Escape'){if(!$('exMenu').hidden)$('exMenu').hidden=true;else cancelRead();return;}
    if(e.altKey&&['ArrowLeft','ArrowRight','ArrowUp'].includes(e.key)){e.preventDefault();$({ArrowLeft:'exBack',ArrowRight:'exForward',ArrowUp:'exUp'}[e.key]).click();return;}
    if(e.key==='F5'){e.preventDefault();$('exRefresh').click();return;}if(e.key==='F2'){e.preventDefault();const row=e.target.closest('.ex-sub-row');if(!operationBusy){if(row&&!preview)row.renameManually();else if(preview&&sideItem)renamePreviewFile(sideItem);else action('rename');}return;}
    if(e.key==='Delete'){e.preventDefault();if(!operationBusy)action('trash');return;}
    if((e.ctrlKey||e.metaKey)&&['a','c','x','v','z','t','l'].includes(e.key.toLowerCase())){e.preventDefault();const k=e.key.toLowerCase();if(k==='a'){sideItem=null;selected=new Set(sorted().map(n=>n.path));selectionState();renderPreview();controls();}else if(k==='t')$('exTabs').lastChild.click();else if(k==='l'){$('exAddress').focus();$('exAddress').select();}else if(!operationBusy)action({c:'copy',x:'cut',v:'paste',z:'undo'}[k]);return;}
    if(['ArrowDown','ArrowUp'].includes(e.key)&&box===fileBox){
      const rows=sorted();
      if(rows.length){
        e.preventDefault();
        const current=rows.findIndex(n=>n.path===(lead||anchor));
        revealMiddle(Math.min(rows.length-1,Math.max(0,current+(e.key==='ArrowDown'?1:-1))),e,false);
      }
    }
    if(e.key==='Enter'&&box===fileBox&&selected.size===1){e.preventDefault();const item=itemAt([...selected][0]);if(item?.isDir)load(item.path);else if(item)openNative(item);}
  });
  async function init(){const data=await api('roots');roots=data.roots||[];home=data.home;const prefs=data.preferences||{};preview=false;try{sideVisible=localStorage.getItem('explorer.subFiles.hidden')!=='1';}catch(_){}previewWidth=Math.max(220,Math.min(1000,Number(prefs.previewWidth)||310));view=prefs.view==='icons'?'icons':'details';showHidden=!!prefs.showHidden;for(const c of columnSpecs){const width=Number(prefs.columnWidths?.[c[0]]);if(width>=c[3]&&width<=1800)columnWidths[c[0]]=width;}tabs=[makeTab(prefs.path||home)];active=0;initialized=true;$('exLocalBadge').hidden=location.port!=='47893';drawTabs();drawTree();applyPreviewWidth();await load(tab().path);}
  for(const b of $$('[data-ex-glyph]'))labelButton(b,b.dataset.exGlyph,b.textContent.trim());
  window.__explorerOnOpen=()=>{if(!initialized){if(!initializing)initializing=init().catch(e=>{initializing=null;message(e.message,true);});}else{renderRows();controls();}};
  let wasActive=pane.classList.contains('active'),interruptedTab=null;
  new MutationObserver(()=>{
    const activeNow=pane.classList.contains('active');
    if(activeNow===wasActive)return;
    wasActive=activeNow;
    if(!activeNow){
      resetTyping();
      interruptedTab=busy?tab():null;
      stopSide();cancelTree();cancelRead(false);clearPreview();$('exMenu').hidden=true;
    }else if(initialized){
      // A backgrounded, aborted list must not remain a partial result forever.
      if(interruptedTab===tab()&&!busy&&!tab().loaded)load(tab().path,false);
      else renderPreview();
      interruptedTab=null;
    }
  }).observe(pane,{attributes:true,attributeFilter:['class']});
  window.addEventListener('pagehide',()=>{if(initialized)save(true);stopSide();cancelTree();cancelRead(false);clearPreview();});
  new ResizeObserver(()=>{if(pane.classList.contains('active'))scheduleRows();}).observe($('exFiles'));
  new ResizeObserver(()=>{if(pane.classList.contains('active'))applyPreviewWidth();}).observe(pane.querySelector('.ex-workspace'));
  window.TentamusExplorer={renamed,open:async path=>{document.querySelector('.tab-btn[data-tab="explorer"]').click();if(!initialized||!path)await initializing;if(path)await load(path);},metrics,cancel:()=>cancelRead()};
})();
