/* Local configuration transfer and diagnostics; no external requests here. */
(() => {
  const $ = id => document.getElementById(id);
  let rules = null, health = null, importConfig = null, diagnostics = null, loadVersion = 0, documentAi = null;
  async function api(path, body) {
    const response = await bridgeFetch(path, body === undefined ? {} : {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body)
    }, 30000);
    const data = await response.json();
    if (!response.ok || data.ok === false) throw Error(data.error || 'Không thực hiện được.');
    return data;
  }
  function download(name, data) {
    const url = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], {type:'application/json;charset=utf-8'}));
    const link = document.createElement('a'); link.href = url; link.download = name; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  }
  function updateRenameStatus() {
    const provider = $('renOcrProvider')?.value || 'local';
    const message = provider === 'local' ? 'Đọc trên máy, không gửi PDF.' :
      !health?.hasKey ? 'Chưa có API key: sẽ dùng chữ PDF/OCR máy.' :
      health.cooldownSeconds ? `Gemini tạm nghỉ ${health.cooldownSeconds}s; dùng OCR máy. ${health.reason || ''}` :
      `Gemini: ${health.model} · gửi ảnh trang cần đọc tới Google; lỗi → OCR máy.`;
    $('renUseGemini').checked=provider!=='local';
    $('renOcrStatus').textContent = message;
    $('renOcrStatus').title = message;
  }
  async function loadHealth() {
    health = (await api('/api/pdf/rename/ocr-status')).gemini;
    $('sdOcrHealth').textContent = (health.hasKey ? 'Đã có API key' : 'Chưa có API key') +
      ` · Model: ${health.model} · Đang gọi: ${health.activeRequests}/${health.maxConcurrent}` +
      (health.cooldownSeconds ? ` · Tạm nghỉ ${health.cooldownSeconds}s: ${health.reason}` : '');
    updateRenameStatus();
  }
  async function loadOcr() {
    const version = ++loadVersion;
    const data = await api('/api/pdf/rename/rules');
    if (version !== loadVersion) return;
    rules = data.rules;
    $('sdOcrProvider').value = rules.ocr_provider || 'local';
    $('sdOcrTimeout').value = rules.gemini_timeout_secs || 25;
    $('sdOcrMaxPages').value = rules.gemini_max_pages || 3;
    $('sdOcrCache').checked = rules.ocr_cache_enabled !== false;
    await loadDocumentAi();await loadHealth();
  }
  function syncDocumentAi(){if(!documentAi)return;for(const [kind,box,prompt,menu] of [['excel','sdExcelGemini','sdExcelPrompt','recordExcelGemini'],['recordPdf','sdRecordPdfGemini','sdRecordPdfPrompt','recordPdfGemini']]){$(box).checked=documentAi[kind].enabled;$(menu).checked=documentAi[kind].enabled;$(prompt).value=documentAi[kind].prompt;}$('sdReportPrompt').value=documentAi.reportPrompt;}
  async function loadDocumentAi(){documentAi=(await api('/api/document-ai')).documentAi;syncDocumentAi();}
  async function toggleDocumentAi(kind,id){const box=$(id),before=!box.checked;box.disabled=true;try{documentAi=(await api('/api/document-ai',{[kind]:{enabled:box.checked}})).documentAi;syncDocumentAi();}catch(e){box.checked=before;$('documentAiStatus').textContent=e.message;}finally{box.disabled=false;}}
  for(const [id,kind]of [['recordExcelGemini','excel'],['recordPdfGemini','recordPdf']])$(id).onchange=()=>toggleDocumentAi(kind,id);
  $('recordAiSettings').onclick=()=>openSettingsDialog('ocr');
  $('renUseGemini').onchange=async()=>{const box=$('renUseGemini'),provider=box.checked?'gemini':'local',before=$('renOcrProvider').value;box.disabled=true;try{await api('/api/settings',{pdfOcr:{ocr_provider:provider}});$('renOcrProvider').value=provider;$('sdOcrProvider').value=provider;updateRenameStatus();}catch(e){$('renOcrProvider').value=before;updateRenameStatus();$('renOcrStatus').textContent=e.message;}finally{box.disabled=false;}};
  function settingsPatch() {
    if (!rules) return {};
    return {documentAi:documentAi?{excel:{enabled:$('sdExcelGemini').checked,prompt:$('sdExcelPrompt').value},recordPdf:{enabled:$('sdRecordPdfGemini').checked,prompt:$('sdRecordPdfPrompt').value},reportPrompt:$('sdReportPrompt').value}:undefined,pdfOcr:{ocr_provider:$('sdOcrProvider').value,
      gemini_timeout_secs:Number($('sdOcrTimeout').value),gemini_max_pages:Number($('sdOcrMaxPages').value),ocr_cache_enabled:$('sdOcrCache').checked}};
  }
  function uiPreferences() {
    return {viewAll:$('all').checked,overwrite:$('overwriteChk').checked,createMissing:$('createMissingChk').checked};
  }
  function importBody() { return {config:importConfig,importPaths:$('cfgImportPaths').checked,importSecrets:$('cfgImportKey').checked}; }
  async function previewImport() {
    $('cfgImport').disabled = true;
    if (!importConfig) return;
    try {
      const data = await api('/api/config/import/preview',importBody());
      $('cfgImportKey').disabled = !data.hasApiKeyInFile;
      if (!data.hasApiKeyInFile) $('cfgImportKey').checked = false;
      $('cfgPreview').textContent = `${data.fieldCount} mục cấu hình · Bộ đọc: ${data.provider} · Model: ${data.model || 'giữ nguyên'}\n` +
        `Thư mục mẫu: ${data.templateFolder || 'giữ nguyên'}\n` +
        (data.hasApiKeyInFile ? (data.willReplaceApiKey ? 'Sẽ thay API key trên máy này.' : 'File có API key; đang giữ nguyên key trên máy này.') : 'File không có API key; giữ nguyên key trên máy này.');
      $('cfgImport').disabled = false;
    } catch (error) { $('cfgPreview').textContent = 'Không nhập: ' + error.message; }
  }
  $('cfgExport').onclick = async () => {
    $('cfgExport').disabled = true;
    try {
      const data = await api('/api/config/export',{includeSecrets:$('cfgIncludeKey').checked,uiPreferences:uiPreferences()});
      download('Tentamus_Lab_Assistant_Config_'+new Date().toISOString().slice(0,10)+'.json',data);
      $('cfgStatus').textContent = data.secretsIncluded ? 'Đã xuất cấu hình có API key. Giữ file ở nơi được phép.' : 'Đã xuất cấu hình, không kèm API key.';
    } catch (error) { $('cfgStatus').textContent = 'Lỗi xuất: ' + error.message; }
    finally { $('cfgExport').disabled = false; }
  };
  $('cfgImportFile').onchange = async () => {
    importConfig = null; $('cfgImport').disabled = true; $('cfgStatus').textContent = '';
    const file = $('cfgImportFile').files[0];
    if (!file) { $('cfgPreview').textContent = 'Chọn file để kiểm tra trước khi nhập.'; return; }
    try {
      if (file.size > 1024*1024) throw Error('File lớn hơn 1 MB.');
      importConfig = JSON.parse((await file.text()).replace(/^\uFEFF/,''));
      await previewImport();
    } catch (error) { importConfig = null; $('cfgPreview').textContent = 'Không đọc được file cấu hình: ' + error.message; }
  };
  for (const id of ['cfgImportPaths','cfgImportKey']) $(id).onchange = previewImport;
  $('cfgImport').onclick = async () => {
    if (!importConfig) return;
    $('cfgImport').disabled = true;
    try {
      const includePaths = $('cfgImportPaths').checked;
      const data = await api('/api/config/import',importBody());
      const ui = data.uiPreferences || {};
      for (const [key,id] of [['viewAll','all'],['overwrite','overwriteChk'],['createMissing','createMissingChk']]) {
        if (typeof ui[key] === 'boolean') $(id).checked = ui[key];
      }
      await openSettingsDialog('backup');
      if (includePaths) { pathInput.value = $('sdTpl').value; winRootPath = ''; relative = null; }
      saveConfig();
      await detectBridge();
      window.dispatchEvent(new Event('tentamus-config-changed'));
      $('cfgStatus').textContent = data.message + ' Thư mục trên máy mới có thể cần chỉnh lại ổ đĩa.';
      importConfig = null; $('cfgImportFile').value = ''; $('cfgPreview').textContent = 'Đã nhập xong.';
    } catch (error) { $('cfgStatus').textContent = 'Lỗi nhập: ' + error.message; $('cfgImport').disabled = false; }
  };
  function renderDiagnostics() {
    const level = $('diagLevel').value;
    const events = (diagnostics?.events || []).filter(event => level === 'all' || event.level === 'ERROR' || (level === 'WARN' && event.level === 'WARN'));
    $('diagLog').textContent = events.map(event => `${event.time} [${event.level}] ${event.event}\n${JSON.stringify(event.details)}`).join('\n\n') || 'Không có log phù hợp.';
  }
  async function loadDiagnostics() {
    diagnostics = await api('/api/diagnostics?limit=200');
    $('diagStatus').textContent = `Phiên bản ${diagnostics.version} · ${diagnostics.events.length} sự kiện gần nhất · ` +
      (diagnostics.loggingHealthy ? 'Đang ghi log.' : 'Không ghi được log; kiểm tra quyền ghi LocalAppData.');
    renderDiagnostics();
  }
  $('diagLevel').onchange = renderDiagnostics;
  $('diagRefresh').onclick = () => loadDiagnostics().catch(error => $('diagStatus').textContent = error.message);
  $('diagExport').onclick = async () => {
    try { const data = await api('/api/diagnostics?limit=2000'); download('Tentamus_Diagnostics_'+new Date().toISOString().replace(/[:.]/g,'-')+'.json',data); $('diagStatus').textContent = 'Đã xuất log chẩn đoán, không kèm nội dung PDF/API key.'; }
    catch (error) { $('diagStatus').textContent = error.message; }
  };
  $('diagOpen').onclick = () => api('/api/diagnostics/open',{}).catch(error => $('diagStatus').textContent = error.message);
  $('sdOcrRefresh').onclick = () => loadHealth().catch(error => $('sdOcrHealth').textContent = error.message);
  $('renOcrProvider').addEventListener('change',updateRenameStatus);
  $('renOcrSettings').onclick = () => openSettingsDialog('ocr');
  document.querySelector('[data-sdtab="backup"]').addEventListener('click',() => loadDiagnostics().catch(error => $('diagStatus').textContent = error.message));
  window.addEventListener('tentamus-config-changed',() => loadOcr().catch(error => $('sdOcrHealth').textContent = error.message));
  window.addEventListener('tentamus-rules-saved',() => loadOcr().catch(error => $('sdOcrHealth').textContent = error.message));
  window.addEventListener('tentamus-gemini-changed',() => loadHealth().catch(error => $('sdOcrHealth').textContent = error.message));
  globalThis.TentamusPreferences = {loadOcr,settingsPatch,updateRenameStatus};
  globalThis.TentamusPreferences.ready=loadOcr().catch(error => $('sdOcrHealth').textContent = error.message);
})();
