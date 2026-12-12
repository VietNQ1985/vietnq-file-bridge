(() => {
  const el=id=>document.getElementById(id),scanner=new BridgeScanClient('/api/records',BRIDGE_URL);
  const key=p=>p.replace(/\//g,'\\').replace(/^\\\\\?\\UNC\\/i,'\\\\').replace(/^\\\\\?\\/,'').toLowerCase(),base=p=>p.split(/[\\/]/).pop();
  const current=()=>rows.find(r=>r.uid===activeId),pdfPath=r=>r?.savedPath||r?.preview||(r?.pdf?r.path:null);
  let rows=[],activeId=null,operation=null,generation=0,previewPage=0,previewCount=0,previewToken=0,previewLoading=false,canUndo=false,resizeTimer;
  const imageCache=new Map();
  async function api(path,body,timeout=45000,allowPartial=false){
    const response=await bridgeFetch(path,body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)},timeout);
    const data=await response.json();if(!response.ok||(!data.ok&&!allowPartial))throw Error(data.error||data.errors?.map(e=>e.error).join('\n')||'Chưa thực hiện được.');return data;
  }
  function text(tag,value){const n=document.createElement(tag);n.textContent=value;return n;}
  function message(value,state='info'){el('recordStatus').textContent=value;el('recordStatus').dataset.state=state;}
  function validRange(r){return (r.range||'').split(',').length<=16&&(r.range||'').split(',').every(part=>/^\$?[A-Z]{1,3}\$?[1-9][0-9]{0,4}:\$?[A-Z]{1,3}\$?[1-9][0-9]{0,4}$/.test(part.trim()));}
  function validName(r){return !!r.name&&!/[\\/:*?"<>|\x00-\x1f]/.test(r.name)&&!/[. ]$/.test(r.name)&&r.name.length<=240;}
  const selected=()=>rows.filter(r=>r.checked&&!r.saved);
  function controls(){
    const busy=!!operation,row=current(),list=selected(),ready=list.filter(r=>r.pdf||r.id);
    for(const id of ['recordPickExcel','recordPickPdf','recordPickOut','recordOut','recordSelectAll','recordExcelGemini','recordPdfGemini','recordTemplates','recordQuickLearn'])if(el(id))el(id).disabled=busy;
    for(const id of ['recordSheet','recordRange','recordName','recordRebuild','recordAnalyze'])el(id).disabled=busy||!row||(id==='recordRebuild'&&row.pdf);
    el('recordUndo').disabled=busy||!canUndo;el('recordBuild').disabled=busy||!list.some(r=>!r.pdf&&!r.id);
    el('recordSave').disabled=busy||!list.length||ready.length!==list.length||list.some(r=>!validName(r));
    el('recordSave').textContent='Lưu / đổi tên'+(list.length?' '+list.length:'')+' PDF';
    el('recordCancel').hidden=!busy||!['preview','batch','load'].includes(operation.kind);el('recordCancel').disabled=false;
    el('recordSelectAll').disabled=busy||!rows.length;el('recordSelectAll').checked=!!rows.length&&rows.every(r=>r.checked);
    el('recordSelectAll').indeterminate=rows.some(r=>r.checked)&&!rows.every(r=>r.checked);el('recordCount').textContent=rows.length+' file';
    el('recordSelection').textContent=list.length?`Đã chọn ${list.length} · Sẵn sàng ${ready.length}/${list.length}`:'Chọn các file cần lưu / đổi tên.';
    el('recordOpenOut').disabled=!el('recordOut').value.trim()||busy;
    for(const n of document.querySelectorAll('#recordRows input,.record-remove'))n.disabled=busy;
    for(const n of document.querySelectorAll('.record-select'))n.disabled=busy&&!['preview','batch'].includes(operation.kind);
    el('recordPrev').disabled=previewLoading||!previewCount||previewPage===0;el('recordNext').disabled=previewLoading||!previewCount||previewPage+1>=previewCount;
    el('recordPage').disabled=previewLoading||!previewCount;el('recordPage').max=previewCount||1;el('recordPage').value=previewPage+1;
    el('recordPageCount').textContent='/ '+(previewCount||'—');el('recordOpenPdf').disabled=!pdfPath(row);el('recordRetry').disabled=!pdfPath(row);
    const savedPaths=rows.filter(r=>r.savedPath).map(r=>r.savedPath);
    if(el('recordSendToSign'))el('recordSendToSign').hidden=!savedPaths.length||busy;
    if(el('recordSendToMerge'))el('recordSendToMerge').hidden=savedPaths.length<2||busy;
  }
  function renderList(){
    const fragment=document.createDocumentFragment();
    for(const row of rows){
      const card=document.createElement('div');card.className='record-file'+(row.uid===activeId?' active':'');card.dataset.uid=row.uid;card.dataset.error=!!row.error;
      const check=document.createElement('input');check.type='checkbox';check.checked=!!row.checked;check.setAttribute('aria-label','Chọn '+row.oldName);check.onchange=()=>{row.checked=check.checked;if(row.checked)row.saved=false;controls();};
      const choose=text('button','');choose.type='button';choose.className='record-select';choose.setAttribute('aria-pressed',String(row.uid===activeId));choose.title=row.path;
      choose.append(text('strong',row.oldName),text('small',row.error?'Cần kiểm tra':row.exporting?'Đang tạo PDF…':row.saved?'Đã lưu':row.id?row.pages+' trang · Chờ lưu':row.pdf?'PDF · Bấm để xem':'Excel · Bấm để xem PDF'));choose.onclick=()=>select(row.uid);
      const remove=text('button','×');remove.className='record-remove';remove.type='button';remove.title='Bỏ khỏi danh sách';remove.setAttribute('aria-label','Bỏ '+row.oldName);
      remove.onclick=()=>{const wasActive=row.uid===activeId;rows=rows.filter(r=>r!==row);renderList();if(wasActive){activeId=null;clearPreview();renderEditor();if(rows.length)select(rows[0].uid);}};
      card.append(check,choose,remove);fragment.append(card);
    }
    el('recordRows').replaceChildren(fragment);el('recordEmpty').hidden=!!rows.length;controls();
  }
  function updateReadInfo(row){
    const sources={'excel-print-area':'Vùng in đã lưu trong Excel',template:'Vùng in theo mẫu', 'used-range':'Vùng dữ liệu (cần kiểm tra)',gemini:'Gemini gợi ý vùng in',manual:'Nhập vùng in thủ công'};
    el('recordReadInfo').textContent=[row.pdf?'':sources[row.rangeSource]||'',row.nameSource==='template'?'Tên: mẫu '+(row.templateName||'ICP/Fat'):row.nameSource==='manual'?'Tên: nhập tay':row.nameSource==='gemini'?'Tên: Gemini ('+(row.model||'')+')':row.nameSource==='local-fallback'?'Tên: đọc trên máy (dự phòng)':'Tên: đọc trên máy',row.fallbackReason||'',row.aiNote||''].filter(Boolean).join(' · ');
    el('recordReadInfo').title=row.fallbackReason||'';
  }
  function renderEditor(){
    const row=current();el('recordEditor').hidden=!row;if(!row){el('recordPreviewTitle').textContent='Xem trước PDF';controls();return;}
    el('recordSheetFields').hidden=!!row.pdf;el('recordRebuild').hidden=!!row.pdf;
    el('recordSheet').replaceChildren(...(row.sheets||[]).map(n=>new Option(n,n,false,n===row.sheet)));
    el('recordRange').value=row.range||'';el('recordName').value=row.name||'';el('recordKind').textContent=row.pdf?'PDF có sẵn':'Excel → PDF';
    updateReadInfo(row);
    el('recordSource').textContent=row.path;el('recordSource').title=row.path;el('recordWarning').hidden=!row.warning;el('recordWarningText').textContent=row.warning||'';
    if(el('recordUnmatchedBanner'))el('recordUnmatchedBanner').hidden=!!row.templateId;
    el('recordPreviewTitle').textContent=row.name||row.oldName;el('recordPreviewTitle').title=row.name||row.oldName;controls();
  }
  function clearPreview(hint='Chọn một file ở danh sách bên trái.'){
    ++previewToken;previewLoading=false;previewCount=0;previewPage=0;el('recordImage').hidden=true;el('recordImage').removeAttribute('src');
    el('recordPreviewEmpty').hidden=false;el('recordPreviewEmpty').replaceChildren(text('strong',hint));el('recordPreviewInfo').textContent=hint;controls();
  }
  async function preview(force=false){
    const row=current(),path=pdfPath(row),viewport=el('recordPreview');
    if(!path){clearPreview(row?'Nhập vùng in rồi bấm Tạo lại PDF file này.':'Chọn một file ở danh sách bên trái.');return;}
    if(viewport.clientWidth<100||viewport.clientHeight<60)return;
    const token=++previewToken,uid=row.uid,zoom=el('recordZoom').value;
    const width=zoom==='fit-width'?Math.max(100,viewport.clientWidth-24):zoom==='fit-page'?Math.max(800,viewport.clientWidth-24):0;
    const cacheKey=JSON.stringify([path,previewPage,zoom,width]);previewLoading=true;
    el('recordImage').hidden=true;el('recordPreviewEmpty').hidden=false;el('recordPreviewEmpty').replaceChildren(text('strong','Đang dựng trang PDF…'));el('recordPreviewInfo').textContent='Đang tải bản xem trước…';controls();
    try{
      if(force)imageCache.delete(cacheKey);
      // Only an immutable export snapshot may reuse a rendered image. A source
      // or saved PDF can be edited externally between selections.
      const immutable=!row.pdf&&path===row.preview;
      const data=(immutable&&imageCache.get(cacheKey))||await api('/api/pdf/rename/preview',{path,page:previewPage,zoom:Number(zoom)||1.5,fitWidth:width});
      if(token!==previewToken||current()?.uid!==uid)return;
      const decoded=new Image();decoded.src=data.image;await decoded.decode();if(token!==previewToken||current()?.uid!==uid)return;
      if(immutable){imageCache.set(cacheKey,data);if(imageCache.size>8)imageCache.delete(imageCache.keys().next().value);}
      previewCount=data.pageCount;previewPage=data.page;viewport.classList.toggle('record-fit-page',zoom==='fit-page');
      el('recordImage').src=data.image;el('recordImage').alt=(row.name||row.oldName)+' · Trang '+(data.page+1);el('recordImage').hidden=false;el('recordPreviewEmpty').hidden=true;
      viewport.scrollTop=0;viewport.scrollLeft=0;el('recordPreviewInfo').textContent=`Trang ${data.page+1}/${data.pageCount} · ${row.saved?'PDF đã lưu':row.pdf?'PDF gốc':'PDF xem trước, chưa lưu'} · ${zoom.startsWith('fit')?'Cuộn hoặc đổi Zoom để đọc rõ':Number(zoom)*100+'%'}`;
    }catch(e){if(token===previewToken){el('recordPreviewEmpty').replaceChildren(text('strong','Chưa xem được PDF'),text('p',e.message));el('recordPreviewInfo').textContent=e.message;}}
    finally{if(token===previewToken){previewLoading=false;controls();}}
  }
  function cancel(announce=true){
    if(operation&&!['preview','batch','load'].includes(operation.kind))return;
    const wasExporting=current()?.exporting;
    ++generation;scanner.cancel();operation=null;for(const r of rows)r.exporting=false;
    if(wasExporting)clearPreview('Đã dừng tạo PDF. Bấm Tạo lại PDF file này để thử lại.');
    if(announce)message('Đã dừng xử lý. Có thể chọn file khác hoặc thử lại.');renderList();
  }
  async function work(kind,fn){
    if(operation)return;const token=++generation;operation={token,kind};controls();
    try{return await fn(token);}catch(e){if(token===generation)message(e.message,'error');}
    finally{if(token===generation){operation=null;renderList();}}
  }
  async function build(list,kind='batch'){
    return work(kind,async token=>{
      let count=0;const errors=[];
      const pendingExcel=list.filter(r=>!r.pdf&&!r.id);
      if(kind==='batch'&&pendingExcel.length>=2){
        const validItems=[];
        for(const row of pendingExcel){
          if(!validRange(row)){const msg='Nhập vùng in như A1:J23 trước khi tạo PDF.';row.error=msg;errors.push(row.oldName+': '+msg);continue;}
          row.exporting=true;row.error=null;
          validItems.push({path:row.path,sheet:row.sheet,range:row.range,fingerprint:row.fingerprint});
        }
        if(validItems.length>=2){
          renderList();
          message(`Đang mở 1 phiên Excel xuất nhanh ${validItems.length} file PDF…`);
          if(pendingExcel.some(r=>r.uid===activeId))clearPreview(`Excel đang tạo PDF cho ${validItems.length} file… Có thể bấm Dừng xử lý.`);
          try{
            const res=await scanner.run({operation:'export-batch',items:validItems},()=>{});
            if(token!==generation)return;
            for(const row of pendingExcel)row.exporting=false;
            if(!res||!res.ok)throw Error(res?.error||'Không xuất được lô PDF.');
            for(const item of (res.items||[])){
              const row=pendingExcel.find(r=>key(r.path)===key(item.path||''));
              if(!row)continue;
              if(item.ok){Object.assign(row,{id:item.id,preview:item.preview,pages:item.pages,saved:false,error:null});count++;}
              else{row.error=item.error||'Không xuất được PDF.';errors.push(row.oldName+': '+row.error);}
            }
            renderList();
            if(pendingExcel.some(r=>r.uid===activeId))await preview();
            if(errors.length)message(`Đã tạo ${count} PDF. ${errors.join(' · ')}`,'error');else message('PDF xem trước đã sẵn sàng. Kiểm tra từng trang, chọn thư mục rồi lưu.');
            return;
          }catch(e){
            for(const row of pendingExcel)row.exporting=false;
            if(token!==generation)return;
            message(e.message,'error');renderList();
            return;
          }
        }else{
          for(const row of pendingExcel)row.exporting=false;
        }
      }
      for(const row of list){
        if(token!==generation)return;if(row.pdf||row.id){if(row.uid===activeId)await preview();continue;}
        try{
          if(!validRange(row))throw Error('Nhập vùng in như A1:J23 trước khi tạo PDF.');
          row.exporting=true;row.error=null;renderList();message(`Đang tạo PDF ${count+1}/${list.length}: ${row.oldName}…`);
          if(row.uid===activeId)clearPreview('Excel đang tạo PDF xem trước… Có thể bấm Dừng xử lý.');
          const result=await scanner.run({operation:'export',path:row.path,sheet:row.sheet,range:row.range,fingerprint:row.fingerprint},()=>{});
          if(token!==generation||!result)return;if(!result.ok)throw Error(result.error||'Không xuất được PDF.');
          Object.assign(row,{id:result.id,preview:result.preview,pages:result.pages,saved:false,error:null});count++;if(row.uid===activeId)await preview();
        }catch(e){if(token!==generation)return;row.error=e.message;errors.push(row.oldName+': '+e.message);if(row.uid===activeId)clearPreview(e.message);}
        finally{row.exporting=false;if(token===generation)renderList();}
      }
      if(errors.length)message(`Đã tạo ${count} PDF. ${errors.join(' · ')}`,'error');else message('PDF xem trước đã sẵn sàng. Kiểm tra từng trang, chọn thư mục rồi lưu.');
    });
  }
  async function select(uid){
    const row=rows.find(r=>r.uid===uid);if(!row)return;
    if(operation){if(!['preview','batch'].includes(operation.kind))return;if(activeId===uid)return;cancel(false);}
    activeId=uid;clearPreview();renderList();renderEditor();
    if(pdfPath(row))await preview();else if(validRange(row))await build([row],'preview');else message('Nhập vùng in cho sheet đang chọn rồi bấm Tạo lại PDF file này.');
  }
  function invalidate(row){Object.assign(row,{id:null,preview:null,savedPath:null,saved:false,checked:true,error:null});if(row.uid===activeId)clearPreview('Thiết lập đã đổi. Bấm Tạo lại PDF file này.');renderList();}
  async function inspectExcel(body){await globalThis.TentamusPreferences?.ready;const useGemini=el('recordExcelGemini').checked;const d=useGemini?await scanner.run({operation:'inspect',...body,useGemini},()=>{}):await api('/api/records/workbook',body);if(d&&d.ok===false)throw Error(d.error);return d;}
  el('recordAnalyze').onclick=async()=>{const r=current();if(!r)return;let loaded=false;await work('load',async token=>{message('Đang đọc lại nội dung và gợi ý tên…');const d=r.pdf?await scanner.run({operation:'rename',files:[r.path],useGemini:el('recordPdfGemini').checked},()=>{}):await inspectExcel({path:r.path,sheet:r.sheet});if(token!==generation||!d)return;if(!d.ok)throw Error(d.error);invalidate(r);Object.assign(r,{model:"",aiNote:"",fallbackReason:""},r.pdf?d.items[0]:d);loaded=true;renderEditor();message(r.aiNote|| (r.fallbackReason?'Gemini chưa dùng được: '+r.fallbackReason+' · Đã giữ kết quả trên máy.':'Đã đọc lại. Kiểm tra tên và vùng in trước khi lưu.'));});if(loaded){if(r.pdf)await preview();else if(validRange(r))await build([r],'preview');}};
  async function addExcel(paths){
    let first=null,completed=false;const errors=[];await work('load',async token=>{
      for(const path of paths){
        if(token!==generation)return;if(rows.some(r=>key(r.path)===key(path)))continue;
        try{message('Đang đọc '+base(path)+'…');const data=await inspectExcel({path});if(!data)return;if(token!==generation)return;
          const row={...data,uid:crypto.randomUUID(),oldName:base(path),checked:true};rows.push(row);first??=row.uid;renderList();
        }catch(e){errors.push(base(path)+': '+e.message);}
      }
      completed=token===generation;
      if(errors.length)message(errors.join(' · '),'error');else if(!first)message('Các file đã có trong danh sách.');
    });if(completed&&first&&!operation)await select(first);if(completed&&errors.length)message(errors.join(' · '),'error');
  }
  async function addPdf(paths){
    await globalThis.TentamusPreferences?.ready;
    let first=null;await work('load',async token=>{
      const unique=paths.filter((p,i)=>paths.findIndex(x=>key(x)===key(p))===i&&!rows.some(r=>key(r.path)===key(p)));
      if(!unique.length){message('Các file đã có trong danh sách.');return;}message('Đang đọc mã mẫu và chỉ tiêu từ PDF…');
      const result=await scanner.run({operation:'rename',files:unique,useGemini:el('recordPdfGemini').checked},()=>{});if(token!==generation||!result)return;if(!result.ok)throw Error(result.error);
      for(const item of result.items){const row={...item,uid:crypto.randomUUID(),pdf:true,checked:!!item.name};rows.push(row);first??=row.uid;}
      renderList();message('Đã gợi ý tên từ nội dung. Kiểm tra PDF và tên trước khi đổi.');
    });if(first&&!operation)await select(first);
  }
  async function pick(kind,endpoint,action){
    if(operation)return;let paths;await work('picker',async()=>{paths=(await api(endpoint,undefined,0)).paths||[];});
    if(paths?.length)await action(paths);else if(paths)message('Đã hủy chọn '+kind+'.');
  }
  el('recordPickExcel').onclick=()=>pick('Excel','/api/records/pick-excel',addExcel);el('recordPickPdf').onclick=()=>pick('PDF','/api/pick-pdf-files',addPdf);
  el('recordPickOut').onclick=()=>work('picker',async()=>{const d=await api('/api/browse-folder',undefined,0);if(d.path){el('recordOut').value=d.path;rememberOutput();}});
  function rememberOutput(){try{localStorage.setItem('tentamus_record_output',el('recordOut').value.trim());}catch(_){}controls();}
  try{el('recordOut').value=localStorage.getItem('tentamus_record_output')||'';}catch(_){}
  el('recordOut').oninput=rememberOutput;el('recordOpenOut').onclick=async()=>{try{await api('/api/explorer',{path:el('recordOut').value.trim()});}catch(e){message(e.message,'error');}};
  el('recordSelectAll').onchange=()=>{for(const r of rows){r.checked=el('recordSelectAll').checked;if(r.checked)r.saved=false;}renderList();};
  el('recordName').oninput=()=>{const r=current();if(!r)return;r.name=el('recordName').value.trim();r.nameSource='manual';r.fallbackReason='';r.aiNote='';updateReadInfo(r);r.saved=false;r.checked=true;r.error=null;el('recordPreviewTitle').textContent=r.name||r.oldName;renderList();};
  el('recordRange').oninput=()=>{const r=current();if(!r)return;r.range=el('recordRange').value.trim().toUpperCase();r.rangeSource='manual';r.aiNote='';updateReadInfo(r);invalidate(r);};
  el('recordSheet').onchange=async()=>{
    const r=current(),sheet=el('recordSheet').value;if(!r)return;invalidate(r);let loaded=false;
    await work('load',async token=>{const d=await inspectExcel({path:r.path,sheet});if(!d)return;if(token!==generation)return;Object.assign(r,{model:"",aiNote:"",fallbackReason:""},d);loaded=true;renderEditor();});
    if(!loaded)renderEditor();
    if(loaded&&validRange(r))await build([r],'preview');
  };
  el('recordRebuild').onclick=()=>{const r=current();if(r&&!r.pdf){invalidate(r);build([r],'preview');}};
  el('recordBuild').onclick=()=>build(selected().filter(r=>!r.pdf));el('recordCancel').onclick=()=>cancel();
  el('recordPrev').onclick=()=>{if(previewPage>0){previewPage--;preview();}};el('recordNext').onclick=()=>{if(previewPage+1<previewCount){previewPage++;preview();}};
  el('recordPage').onchange=()=>{previewPage=Math.max(0,Math.min(previewCount-1,(parseInt(el('recordPage').value)||1)-1));preview();};
  el('recordZoom').onchange=()=>preview();el('recordRetry').onclick=()=>preview(true);
  el('recordExpand').onclick=()=>{const wide=el('recordPane').classList.toggle('record-preview-wide');el('recordExpand').textContent=wide?'Thu gọn':'Mở rộng';el('recordExpand').setAttribute('aria-pressed',String(wide));};
  el('recordOpenPdf').onclick=async()=>{const path=pdfPath(current());if(path)try{await api('/api/open',{path});}catch(e){message(e.message,'error');}};
  const resize=new ResizeObserver(()=>{clearTimeout(resizeTimer);resizeTimer=setTimeout(()=>{if(pdfPath(current()))preview();},180);});resize.observe(el('recordPreview'));
  async function undoState(){try{const d=await api('/api/pdf/rename/undo');canUndo=!!d.canUndo;controls();}catch(_){}}
  new MutationObserver(()=>{if(el('pdfsub-records').style.display!=='none')undoState();}).observe(el('pdfsub-records'),{attributes:true,attributeFilter:['style']});
  el('recordSave').onclick=()=>work('save',async()=>{
    const list=selected();if(!list.length)return;if(list.some(r=>!validName(r)))throw Error('Nhập tên PDF hợp lệ cho các file đã chọn.');
    if(list.some(r=>!r.pdf&&!r.id))throw Error('Tạo PDF cho các Excel đã chọn trước khi lưu.');
    if(list.some(r=>!r.pdf)&&!el('recordOut').value.trim()){el('recordOut').focus();throw Error('Chọn thư mục lưu PDF từ Excel.');}
    for(const r of list){r.name=r.name.toLowerCase().endsWith('.pdf')?r.name.replace(/\.pdf$/i,'.pdf'):r.name+'.pdf';r.error=null;}
    let count=0;const errors=[],pdfs=list.filter(r=>r.pdf);
    if(pdfs.length){
      const d=await api('/api/pdf/rename/apply',{items:pdfs.map(r=>({path:r.path,newName:r.name}))},45000,true);
      window.TentamusExplorer?.renamed?.(d.results);
      for(const change of d.results||[]){const r=pdfs.find(r=>key(r.path)===key(change.path));if(r){r.renameOriginalPath??=r.path;r.path=change.newPath;r.savedPath=change.newPath;r.saved=true;r.checked=false;count++;}}
      for(const r of pdfs.filter(r=>!r.saved&&base(r.path)===r.name)){r.saved=true;r.checked=false;count++;}
      for(const error of d.errors||[]){const r=pdfs.find(r=>key(r.path)===key(error.path));if(r)r.error=error.error;errors.push(error.error);}
      if(!d.ok&&!d.errors?.length)errors.push(d.error||'Chưa đổi tên được PDF.');canUndo=!!d.canUndo;
    }
    for(const r of list.filter(r=>!r.pdf)){
      try{const d=await api('/api/records/save',{id:r.id,name:r.name,folder:el('recordOut').value.trim()});r.savedPath=d.path;r.saved=true;r.checked=false;count++;}
      catch(e){r.error=e.message;errors.push(r.oldName+': '+e.message);}
    }
    renderList();renderEditor();message('Đã lưu / đổi tên '+count+' PDF.'+(errors.length?' '+errors.length+' lỗi: '+errors.join(' · '):''),errors.length?'error':'success');await preview();
  });
  el('recordUndo').onclick=()=>work('undo',async()=>{
    const d=await api('/api/pdf/rename/undo',{},45000,true);
    window.TentamusExplorer?.renamed?.(d.results);
    for(const result of d.results||[]){const r=rows.find(r=>r.pdf&&key(r.path)===key(result.path));if(r){r.path=result.newPath;r.oldName=base(r.path);delete r.renameOriginalPath;r.savedPath=null;r.saved=false;r.checked=true;}}
    canUndo=!!d.canUndo;renderList();renderEditor();await preview();if(!d.ok)throw Error(d.error||d.errors?.map(e=>e.error).join(' · ')||'Chưa hoàn tác được.');message('Đã hoàn tác '+d.restored+' PDF. PDF xuất từ Excel được giữ nguyên.','success');
  });
  // Retain the report-v13 controls and rules in their separate tab.
  const report=el('reportRenamePane'),settings=report.children[1];const detail=document.createElement('details');detail.className='ren-options';detail.append(text('summary','Cài đặt tên và OCR'));settings.before(detail);detail.append(settings);
  report.querySelector('.ren-results legend').textContent='Danh sách PDF';const editor=report.querySelector('.ren-editor');editor.querySelector('legend').textContent='Tên file đang chọn';
  const metadata=document.createElement('details');metadata.append(text('summary','Chỉnh thông tin nhận diện'));editor.append(metadata);metadata.append(editor.querySelector('.ren-edit-fields'));
  report.querySelector('.ren-group legend').textContent='Chọn nguồn PDF';el('renPreviewZoom').value='fit';
  el('recordSendToSign').onclick=()=>{const paths=rows.filter(r=>r.savedPath).map(r=>r.savedPath);if(paths.length)window.__esignAddFilesAndOpen?.(paths);};
  el('recordSendToMerge').onclick=()=>{const paths=rows.filter(r=>r.savedPath).map(r=>r.savedPath);if(paths.length>=2)window.__mergeAddFilesAndOpen?.(paths);};
  if(el('recordLearnFromCurrent'))el('recordLearnFromCurrent').onclick=()=>globalThis.TentamusRecordTemplates?.openQuick(current()?.path||'');
  async function openFile(path) {
    if(operation){message('Đang xử lý hồ sơ. Vui lòng thử lại khi hoàn tất.');return;}
    const find=()=>rows.find(row=>key(row.path)===key(path));
    if(!find())await (/\.pdf$/i.test(path)?addPdf:addExcel)([path]);
    const row=find();
    if(row && row.uid!==activeId && !operation)await select(row.uid);
  }
  window.TentamusRecords={openFile,addExcel,addPdf,current:()=>current(),rows:()=>rows,select:index=>select(rows[index]?.uid)};window.addEventListener("tentamus-record-templates-changed",e=>{const tpl=e?.detail?.templateName;message(tpl?`Đã lưu mẫu "${tpl}". Đang áp dụng vào file hiện tại…`:"Đã lưu mẫu. Thêm file mới hoặc bấm Đọc lại để dùng config mới.");if(e?.detail?.autoReanalyze&&current()&&!operation)el('recordAnalyze').click();});renderList();undoState();
})();
