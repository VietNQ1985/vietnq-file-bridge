(() => {
  if(location.port==='47893'){
    document.getElementById('vcState').textContent='Bản thử Explorer trên máy · Chưa phát hành';
    document.getElementById('vcReview').hidden=true;
    const localNotice=()=>{document.getElementById('vcState').textContent='Cập nhật bị tắt trong bản thử local. Bản ổn định đang dùng được giữ riêng.';};
    for(const id of ['vcRefresh','vcHistory','vcCompact'])document.getElementById(id).onclick=localNotice;
    window.TentamusUpdates={check:async()=>localNotice(),review:localNotice,history:localNotice};return;
  }
  const el = id => document.getElementById(id);
  const dlg = el('versionDialog');
  let release = null, checking = null, page = 0, submitting = false;
  const mb = bytes => (bytes / 1048576).toLocaleString('vi-VN',{maximumFractionDigits:1}) + ' MB';
  const date = value => new Date(value).toLocaleString('vi-VN');
  function notice(message) { el('vdMessage').textContent = message; }
  function button(parent,label,click,primary=false) {
    const btn=document.createElement('button');
    btn.type='button'; btn.className='btn sm'+(primary?' primary':''); btn.textContent=label;
    btn.onclick=click; parent.append(btn); return btn;
  }
  function screen(title,meta) {
    page++; el('vdTitle').textContent=title; el('vdMeta').textContent=meta;
    el('vdContent').replaceChildren(); el('vdActions').replaceChildren(); notice('');
    if(!dlg.open) dlg.showModal();
    return page;
  }
  function paragraph(message,cls='') {
    const p=document.createElement('p');p.textContent=message;p.className=cls;el('vdContent').append(p);
  }
  async function api(path,body,background=false) {
    const options=body ? {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)} : {};
    if(background) options.statusTask=false;
    const response=await bridgeFetch('/api/update/'+path,options,body?360000:20000);
    const result=await response.json();if(!result.ok) throw Error(result.error||'Thao tác chưa hoàn tất.');
    return result;
  }
  function display(result) {
    release=result;
    const message=result.hasUpdate?'Có bản mới v'+result.latestVersion:
      result.localAhead?'Bản trên máy mới hơn GitHub v'+result.latestVersion:'Đang dùng bản mới nhất';
    el('versionCard').dataset.new=String(result.hasUpdate);
    el('vcState').textContent=message;el('vcState').title='Đã kiểm tra '+date(result.checkedAt);
    el('vcCompact').title=message+' · Quản lý phiên bản';
    el('vcReview').hidden=false;el('vcReview').textContent=result.hasUpdate?'Xem thay đổi và cập nhật':'Xem changelog GitHub';
    el('sdUpdateStatus').textContent=message;el('sdUpdateActions').hidden=!result.hasUpdate;
  }
  async function check(force=false) {
    if(checking) return checking;
    el('vcRefresh').disabled=true;el('vcState').textContent='Đang kiểm tra GitHub…';
    checking=(async()=>{
      try {display(await api('check'+(force?'?refresh=1':''),null,!force));}
      catch(e){ release=null;el('vcState').textContent='Chưa kiểm tra được GitHub';el('vcState').title=e.message;el('versionCard').dataset.new='false';el('vcReview').hidden=true;el('sdUpdateActions').hidden=true;el('sdUpdateStatus').textContent=e.message;}
      finally{checking=null;el('vcRefresh').disabled=false;}
    })();return checking;
  }
  async function submit(action,body) {
    if(submitting)return;
    submitting=true;[...dlg.querySelectorAll('button')].forEach(b=>b.disabled=true);
    notice(action==='install'?(release?.updateKind==='patch'?'Đang tải các file thay đổi và lưu bản hiện tại…':'Đang tải và kiểm tra Setup, sau đó lưu bản hiện tại…'):'Đang kiểm tra bản lưu và chuẩn bị khôi phục…');
    try {const result=await api(action,{...body,confirmed:true});notice(result.message);
      const start=Date.now()-1000,end=Date.now()+150000;
      const poll=async()=>{
        try {const p=await (await bridgeFetch('/api/ping',{statusTask:false},1500)).json();
          if(p.version===result.version){location.reload();return;}
          const current=await api('versions',null,true);
          if(current.lastResult?.ok===false && current.lastResult.at>start){notice(current.lastResult.message);unlock();return;}
        }catch(_){}
        if(Date.now()<end)setTimeout(poll,1000);
        else {notice('Mở ứng dụng từ EXE trên Desktop để kiểm tra kết quả.');unlock();}
      };setTimeout(poll,1800);
    }catch(e){notice(e.message);unlock();}
  }
  function unlock(){submitting=false;[...dlg.querySelectorAll('button')].forEach(b=>b.disabled=false);}
  function review() {
    if(!release){history();return;}
    const r=release;
    screen('Thay đổi trong v'+r.latestVersion,'Đang dùng v'+r.currentVersion+(r.publishedAt?' · Phát hành '+date(r.publishedAt):''));
    paragraph(r.releaseNotes?.trim()||'Tác giả chưa nhập changelog cho bản phát hành này.','vd-notes');
    if(r.hasUpdate)paragraph(r.updateKind==='patch'
      ? 'Bản vá · Tải '+mb(r.assetSize)+' · Thay '+r.changedFiles+' file, dùng lại '+r.reusedFiles+' file trên máy.\nỨng dụng sẽ lưu phiên bản hiện tại và mở lại sau khi cập nhật.'
      : r.assetName?r.assetName+' · '+mb(r.assetSize)+'\nỨng dụng sẽ lưu phiên bản hiện tại và mở lại sau khi cài.':'Release này chưa có gói cập nhật tương thích.','vd-notes');
    button(el('vdActions'),'Phiên bản đã lưu',history);
    if(r.hasUpdate&&r.assetName)button(el('vdActions'),'Lưu bản hiện tại và cập nhật',()=>submit('install',{reviewId:r.reviewId}),true);
  }
  function confirmRestore(item,current) {
    screen('Khôi phục v'+item.version,'Đang dùng v'+current+' · Bản lưu ngày '+date(item.createdAt));
    paragraph('Ứng dụng sẽ lưu v'+current+', khôi phục chương trình cùng extension v'+item.version+' và mở lại. Cấu hình và rules hiện tại được giữ.');
    button(el('vdActions'),'Quay lại',history);
    button(el('vdActions'),'Khôi phục v'+item.version,()=>submit('rollback',{id:item.id}),true);
  }
  async function history() {
    const request=screen('Phiên bản đã lưu','Đang đọc danh sách trên máy…');
    try{const h=await api('versions',null,true);if(page!==request||!dlg.open)return;
      el('vdMeta').textContent='Đang dùng v'+h.currentVersion;
      if(!h.versions.length)paragraph('Chưa có bản lưu. Chọn Lưu phiên bản để tạo bản đầu tiên.');
      for(const item of h.versions) {
        const row=document.createElement('div');row.className='vd-row';const title=document.createElement('strong');
        title.textContent='v'+item.version;const desc=document.createElement('small');desc.textContent=date(item.createdAt)+' · '+mb(item.bytes);
        title.append(desc);row.append(title);el('vdContent').append(row);
        if(item.version!==h.currentVersion)button(row,'Khôi phục',()=>confirmRestore(item,h.currentVersion));
      }
      if(h.damaged)paragraph('Có '+h.damaged+' danh mục bản lưu bị hỏng.');
      if(h.lastResult)notice(date(h.lastResult.at)+' · '+h.lastResult.message);
      if(release)button(el('vdActions'),'Changelog GitHub',review);
      button(el('vdActions'),'Lưu v'+h.currentVersion,async e=>{
        e.target.disabled=true;notice('Đang lưu chương trình và extension…');
        try{await api('save',{});if(page===request&&dlg.open){await history();notice('Đã lưu v'+h.currentVersion+' trên máy.');}}
        catch(error){notice(error.message);e.target.disabled=false;}
      },true);
    }catch(e){if(page===request){el('vdMeta').textContent='';notice(e.message);button(el('vdActions'),'Thử lại',history);}}
  }
  el('vcRefresh').onclick=()=>check(true);el('vcReview').onclick=review;el('vcHistory').onclick=history;
  el('vcCompact').onclick=()=>release?.hasUpdate?review():history();
  el('vdClose').onclick=()=>dlg.close();dlg.addEventListener('cancel',e=>{if(submitting)e.preventDefault();});
  window.TentamusUpdates={check,review,history};
  setTimeout(()=>check(),800);setInterval(()=>check(),6*60*60*1000);
})();
