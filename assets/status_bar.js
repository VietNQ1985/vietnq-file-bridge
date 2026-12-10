/* One operation clock for every tab. Background health/sync polling is excluded. */
(() => {
  const active = new Map(), history = [], cancelHandlers = new Map();
  const byId = id => document.getElementById(id);
  const labels = {
    '/api/gemini/ask':'Phân tích tài liệu', '/api/gemini/extract-grid':'Trích xuất kết quả',
    '/api/gemini/compare-sample':'Đối chiếu file mẫu', '/api/gemini/batch-audit':'Soát lỗi cả lưới',
    '/api/file':'Đọc file xem trước', '/api/tool':'Copy / tạo shortcut',
    '/api/pick-pdf-files':'Chọn nhiều PDF', '/api/browse-folder':'Chọn thư mục', '/api/browse-file':'Chọn file',
    '/api/pdf/rename/pick-files':'Chọn PDF', '/api/pdf/rename/apply':'Đổi tên PDF',
    '/api/pdf/rename/undo':'Hoàn tác đổi tên', '/api/pdf/merge':'Gộp PDF',
    '/api/pdf/rename/preview':'Xem trước trang PDF','/api/diagnostics':'Đọc log chẩn đoán',
    '/api/esign/sign':'Ký PDF', '/api/esign/create-cert':'Tạo chứng thư',
    '/api/records/workbook':'Đọc sheet hồ sơ', '/api/records/save':'Lưu PDF hồ sơ', '/api/records/pick-excel':'Chọn Excel', '/api/update/check':'Kiểm tra cập nhật', '/api/update/install':'Cài cập nhật', '/api/update/rollback':'Khôi phục phiên bản', '/api/update/save':'Lưu phiên bản',
    '/api/config/export':'Xuất cấu hình', '/api/config/import/preview':'Kiểm tra cấu hình nhập',
    '/api/config/import':'Nhập cấu hình', '/api/diagnostics/open':'Mở thư mục log',
    '/api/settings':'Lưu cấu hình', '/api/gemini/config':'Lưu cấu hình Gemini',
    '/api/pdf/rename/rules':'Lưu rules PDF', '/api/pdf/rename/rebuild':'Kiểm tra tên PDF',
    '/api/gemini/models':'Tải danh sách model', '/api/sync/apply':'Ghi kết quả sang Arito',
    '/api/sync/m1a/command':'Gửi lệnh M1A / ĐKKN', '/api/open':'Mở file', '/api/explorer':'Mở Explorer'
  };
  const states = {running:'Đang chạy',success:'Hoàn tất',error:'Lỗi',cancelled:'Đã hủy',blocked:'Đã chặn'};
  let latest = null, timer = null;
  const time = ms => ms < 1000 ? `${Math.round(ms)} ms` : ms < 60000 ? `${(ms/1000).toFixed(2)} s` : `${Math.floor(ms/60000)}:${(ms/1000%60).toFixed(1).padStart(4,'0')}`;
  const sourceName = value => ({file:'File gốc',cache:'Cache', 'offline-cache':'Cache khi offline', 'preview-text':'Nội dung đã đọc', text:'Chữ trong file',ocr:'OCR máy','text+ocr':'Chữ + OCR',gemini:'Gemini'})[value] || value || '—';
  function currentTab() { return document.querySelector('.tab-btn.active')?.dataset.tab || 'search'; }
  function previous(task) { if(!['running','success'].includes(task.state))return null;const index=history.findIndex(other=>other.id===task.id);return history.slice(index+1).find(other=>other.label===task.label&&other.tab===task.tab&&other.state==='success'); }
  function snapshot(task) {
    const {start, ...safe} = task;
    return {...safe,elapsedMs:task.elapsedMs ?? Math.max(0,performance.now()-start)};
  }
  function render() {
    const task = [...active.values()].at(-1) || latest;
    const running = !!active.size;
    byId('appStatusBar').dataset.state = task?.state || 'idle';
    byId('appStatusState').textContent = task ? states[task.state] : 'Sẵn sàng';
    byId('appStatusTask').textContent = task ? `${task.label}${task.message ? ' · '+task.message : ''}` : 'Chọn file hoặc tác vụ để bắt đầu';
    byId('appStatusTask').title = byId('appStatusTask').textContent;
    byId('appStatusSource').textContent = task ? sourceName(task.source)+(task.model ? ' · '+task.model : '') : '—';
    byId('appStatusElapsed').textContent = task ? time(task.elapsedMs ?? performance.now()-task.start) : '0 ms';
    byId('appStatusActive').textContent = active.size > 1 ? `${active.size} tác vụ` : '';
    const cancellable=[...active.values()].filter(task=>cancelHandlers.has(task.id)).at(-1);
    byId('appStatusStopBtn').hidden=!cancellable;
    byId('appStatusStopBtn').title=cancellable?'Dừng '+cancellable.label:'';
    const progress = byId('appStatusProgress');
    progress.hidden = !running;
    if (task?.total > 0) { progress.max = task.total; progress.value = Math.min(task.completed || 0,task.total); }
    else progress.removeAttribute('value');
    byId('appStatusCount').textContent = task?.total > 0 ? `${task.completed||0}/${task.total}` : '';
    const prev = task && previous(task);
    byId('appStatusPrevious').textContent = prev ? `Lần trước: ${time(prev.elapsedMs)}` : '';
    if (!running && timer) { clearInterval(timer); timer = null; }
  }
  function finish(task, state = 'success', details = {}) {
    if (!active.has(task.id)) return;
    Object.assign(task,details,{state,elapsedMs:Math.max(0,performance.now()-task.start)});
    active.delete(task.id); latest = task;
    cancelHandlers.delete(task.id);
    history.unshift(snapshot(task)); history.length = Math.min(history.length,100);
    render();
    if (byId('appStatusHistory').open) renderHistory();
  }
  function begin(label, details = {}) {
    const task = {id:crypto.randomUUID(),label,tab:currentTab(),startedAt:new Date().toISOString(),start:performance.now(),state:'running',...details};
    active.set(task.id,task); latest=task;
    if (!timer) timer=setInterval(render,100);
    render();
    return {id:task.id,onCancel(handler){if(active.has(task.id)){cancelHandlers.set(task.id,handler);render();}},update(details){if(active.has(task.id)){Object.assign(task,details);render();}},
      finish(state,details){finish(task,state,details);},elapsed(){return task.elapsedMs ?? performance.now()-task.start;}};
  }
  function notice(message, state = 'blocked', label = 'Kiểm tra đầu vào') { const task=begin(label); task.finish(state,{message}); }
  function resultDetails(data) {
    return {source:data.inputSource || (data.fromCache ? 'cache' : data.textSource) || (data.cacheHits ? `${data.cacheHits} cache / ${data.fileCount||data.scannedFiles?.length||0} file` : ''),
      model:data.model || '',total:data.fileCount ?? data.total ?? data.scannedFiles?.length ?? 0,
      message:data.ok === false ? String(data.error || 'Tác vụ thất bại').slice(0,240) : data.partial ? 'Hoàn tất một phần; có file chưa đọc được' : ''};
  }
  async function request(endpoint, options, execute) {
    const route = endpoint.split('?')[0], method=options.method || 'GET';
    const silentGet = ['/api/settings','/api/gemini/config','/api/pdf/rename/rules','/api/pdf/rename/undo'].includes(route) && method === 'GET';
    const task = !options.statusTask && options.statusTask !== false && !silentGet && labels[route] ? begin(labels[route]) : null;
    try {
      const response=await execute();
      if(task) {
        let data={};
        if((response.headers.get('Content-Type')||'').includes('application/json')) data=await response.clone().json();
        const failed=!response.ok || data.ok === false;
        task.finish(failed ? 'error' : 'success',resultDetails(data));
      }
      return response;
    } catch(error) { task?.finish(error.name === 'AbortError' ? 'cancelled' : 'error',{message:error.name==='AbortError'?'Đã hết thời gian chờ':String(error.message).slice(0,240)});throw error; }
  }
  function renderHistory() {
    const tbody=byId('appStatusHistoryRows'); tbody.replaceChildren();
    for(const task of history) {
      const row=tbody.insertRow();
      const prev=previous(task),delta=prev ? task.elapsedMs-prev.elapsedMs : null;
      const tabName={search:'Hồ sơ & Kết quả',m1a:'M1A / ĐKKN',tool:'Công cụ File',esign:'Công cụ PDF',settings:'Cấu hình'}[task.tab]||task.tab;
      const values=[new Date(task.startedAt).toLocaleTimeString('vi-VN'),tabName,task.label,states[task.state],sourceName(task.source),task.model||'—',time(task.elapsedMs),delta===null?'—':`${delta>0?'+':'−'}${time(Math.abs(delta))}`];
      for(const value of values) row.insertCell().textContent=value;
    }
    byId('appStatusHistoryEmpty').hidden=!!history.length;
  }
  document.body.insertAdjacentHTML('beforeend',`<footer id="appStatusBar" aria-label="Trạng thái tác vụ chung" data-state="idle">
    <span id="appStatusState" role="status" aria-live="polite">Sẵn sàng</span><span id="appStatusTask"></span>
    <span id="appStatusSource"></span><progress id="appStatusProgress" hidden aria-label="Tiến độ tác vụ"></progress><span id="appStatusCount"></span>
    <span id="appStatusActive"></span><span id="appStatusPrevious"></span><span class="app-time">Thời gian: <strong id="appStatusElapsed">0 ms</strong></span>
    <button id="appStatusStopBtn" type="button" hidden>Dừng</button><button id="appStatusHistoryBtn" type="button">Lịch sử thời gian</button></footer>
    <dialog id="appStatusHistory"><h3>Thời gian thực hiện các tác vụ</h3><p class="hint">Tối đa 100 lượt trong phiên này. Chỉ so chênh lệch giữa các lượt hoàn tất cùng tác vụ và tab. Nguồn file/cache và model giúp so sánh đúng điều kiện; không lưu nội dung tài liệu.</p>
    <div style="overflow:auto;max-height:55vh"><table><thead><tr><th>Bắt đầu</th><th>Tab</th><th>Tác vụ</th><th>Trạng thái</th><th>Nguồn</th><th>Model</th><th>Thời gian</th><th>Chênh lệch</th></tr></thead><tbody id="appStatusHistoryRows"></tbody></table><p id="appStatusHistoryEmpty">Chưa có tác vụ hoàn tất.</p></div>
    <div class="row" style="justify-content:flex-end;margin-top:12px"><button id="appStatusExport" type="button" class="btn">Xuất JSON</button><button id="appStatusHistoryClose" type="button" class="btn primary">Đóng</button></div></dialog>`);
  byId('appStatusHistoryBtn').onclick=()=>{renderHistory();byId('appStatusHistory').showModal();};
  byId('appStatusStopBtn').onclick=()=>{const task=[...active.values()].filter(task=>cancelHandlers.has(task.id)).at(-1);if(task)cancelHandlers.get(task.id)?.();};
  byId('appStatusHistoryClose').onclick=()=>byId('appStatusHistory').close();
  byId('appStatusExport').onclick=()=>{
    const link=document.createElement('a'),url=URL.createObjectURL(new Blob([JSON.stringify({format:'tentamus-operation-timings',version:1,exportedAt:new Date().toISOString(),operations:history.map(({message,...metrics})=>metrics)},null,2)],{type:'application/json'}));
    link.href=url;link.download='Tentamus_Thoi_Gian_Tac_Vu.json';link.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
  };
  globalThis.TentamusStatus={begin,notice,request,resultDetails,time,history:()=>history.map(task=>({...task})),active:()=>[...active.values()].map(snapshot)};
  render();
})();
