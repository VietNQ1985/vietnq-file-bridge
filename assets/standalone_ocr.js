(() => {
  'use strict';
  const get = id => document.getElementById(id);
  const root = get('tab-standalone-ocr');
  if (!root) return;
  const files = get('standOcrFiles'), start = get('standOcrStart'), stop = get('standOcrStop');
  const layout = get('standOcrLayout');
  const language = get('standOcrLang'), force = get('standOcrForce'), output = get('standOcrOutput');
  const gemini = get('standOcrGemini'), geminiHelp = get('standOcrGeminiHelp');
  const status = get('standOcrStatus'), list = get('standOcrList');
  const copy = get('standOcrCopy'), save = get('standOcrSave'), clear = get('standOcrClear');
  const maxFiles = 30, maxBytes = 32 * 1024 * 1024;
  const imageExt = new Set(['png','jpg','jpeg','jfif','webp','gif','bmp','avif','ico','heic','heif','tif','tiff']);
  const mimeHints = {'image/png':'png','image/jpeg':'jpg','image/webp':'webp','image/gif':'gif','image/bmp':'bmp','image/avif':'avif','image/heic':'heic','image/heif':'heif','image/tiff':'tiff','application/pdf':'pdf'};
  const modeNames = {text:'Trích chữ', ocr:'OCR', mixed:'Trích chữ + OCR'};
  let busy = false, stopping = false, layoutUrl = null;

  function updateControls() {
    files.disabled = language.disabled = force.disabled = gemini.disabled = busy;
    start.disabled = busy || files.files.length === 0 || files.files.length > maxFiles;
    if (layout) layout.disabled = busy || files.files.length !== 1 || !supportsLayout(files.files[0]);
    stop.hidden = !busy;
    stop.disabled = stopping;
    copy.disabled = save.disabled = !output.value.trim() || busy;
    clear.disabled = busy || (files.files.length === 0 && !output.value);
  }
  function resetResults() {
    output.value = '';
    if (layoutUrl) URL.revokeObjectURL(layoutUrl);
    layoutUrl = null;
    list.replaceChildren();
  }
  files.addEventListener('change', () => {
    resetResults();
    const n = files.files.length;
    status.textContent = n > maxFiles ? 'Mỗi lượt tối đa 30 file. Anh chọn lại ít hơn nhé.'
      : n ? 'Đã chọn '+n+' file. Bấm Đọc thành chữ để bắt đầu.' : 'Chưa chọn file.';
    if (n <= maxFiles) {
      for (const file of files.files) {
        const row = document.createElement('li');
        row.textContent = file.name;
        list.append(row);
      }
    }
    updateControls();
    if(n > maxFiles) start.disabled = true;
  });

  async function payloadFor(file, ext) {
    if (!imageExt.has(ext)) return {ext, blob:file};
    // Let the installed WebView decode photos, respect EXIF, then pass bounded PNG bytes.
    // For codecs this WebView lacks (often TIFF and HEIC), tell the user, not the network.
    let bitmap;
    try { bitmap = await createImageBitmap(file); }
    catch {
      if (['png','jpg','jpeg'].includes(ext)) return {ext, blob:file};
      throw new Error('Máy này chưa mở được định dạng ảnh này. Hãy lưu thành PNG/JPG hoặc PDF rồi thử lại.');
    }
    try {
      if (!bitmap.width || !bitmap.height) throw new Error('Ảnh không có kích thước hợp lệ.');
      const ratio = Math.min(1, 3800 / Math.max(bitmap.width, bitmap.height));
      const canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(bitmap.width * ratio));
      canvas.height = Math.max(1, Math.round(bitmap.height * ratio));
      const ctx = canvas.getContext('2d');
      if (!ctx) throw new Error('Không chuẩn bị được ảnh OCR.');
      ctx.fillStyle = '#fff';
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      const blob = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
      if (!blob) throw new Error('Không chuyển được ảnh sang PNG.');
      return {ext:'png', blob};
    } finally { bitmap.close(); }
  }

  function extension(file) {
    const suffix = file.name.match(/\.([A-Za-z0-9]{1,12})$/)?.[1]?.toLowerCase();
    let ext = suffix || mimeHints[file.type] || '';
    // A true PDF/image MIME hint may identify files named without the right extension.
    if (!imageExt.has(ext) && ext !== 'pdf' && mimeHints[file.type]) ext = mimeHints[file.type];
    return ext;
  }
  function supportsLayout(file) {
    if (!file) return false;
    const ext = extension(file);
    return ext === 'pdf' || imageExt.has(ext);
  }
  async function convert(file, lang, reOcr, assist, layoutMode = false) {
    if (!file.size) throw new Error('File rỗng.');
    if (file.size > maxBytes) throw new Error('File vượt giới hạn 32 MiB.');
    const ext = extension(file);
    const input = await payloadFor(file, ext);
    const query = new URLSearchParams({ext:input.ext, lang, force:reOcr ? '1' : '0'});
    if (layoutMode) query.set('output','pdf');
    else if (assist && ['pdf','png','jpg','jpeg'].includes(input.ext)) query.set('gemini','1');
    const response = await fetch('/api/standalone-ocr?' + query, {
      method:'POST', headers:{'Content-Type':'application/octet-stream'}, body:input.blob,
      mode:'same-origin', cache:'no-store'
    });
    if (layoutMode && response.ok && response.headers.get('Content-Type')?.startsWith('application/pdf')) {
      const pdf = await response.blob();
      if (!pdf.size) throw new Error('File PDF kết quả rỗng.');
      return pdf;
    }
    let data;
    try { data = await response.json(); } catch { throw new Error('Không nhận được kết quả từ Tentamus.'); }
    if (layoutMode || !response.ok || !data.ok || typeof data.text !== 'string') {
      throw new Error(data.error || 'Không đọc được file.');
    }
    const helped = Number.isInteger(data.geminiPages) && data.geminiPages > 0;
    const mode = (modeNames[data.mode] || 'Đã đọc') + (helped ? ' + Gemini ('+data.geminiPages+' trang/ảnh)' : '');
    return {text:data.text, mode, warnings:Array.isArray(data.warnings) ? data.warnings : []};
  }

  start.addEventListener('click', async () => {
    const selected = [...files.files];
    if (busy || !selected.length || selected.length > maxFiles) return;
    const lang = language.value, reOcr = force.checked, assist = gemini.checked;
    resetResults();
    busy = true;
    stopping = false;
    updateControls();
    let readCount = 0, errorCount = 0, done = 0;
    const results = [];
    try {
      for (const file of selected) {
        if (stopping) break;
        const row = document.createElement('li');
        row.textContent = file.name + ' · Đang đọc…';
        list.append(row);
        status.textContent = 'Đang đọc ' + (done + 1) + '/' + selected.length + ' file…';
        try {
          const result = await convert(file, lang, reOcr, assist);
          results.push(selected.length === 1 ? result.text : '=== ' + file.name + ' ===\n' + result.text);
          row.textContent = file.name + ' · ' + result.mode + (result.warnings.length ? ' · ' + result.warnings.join(' ') : '');
          readCount++;
        } catch(err) {
          row.textContent = file.name + ' · Không đọc: ' + (err?.message || 'Lỗi không xác định.');
          errorCount++;
        }
        done++;
        output.value = results.join('\n\n');
      }
      status.textContent = 'Đọc được ' + readCount + '/' + selected.length + ' file'
        + (errorCount ? ' · ' + errorCount + ' lỗi (xem bên dưới)' : '')
        + (stopping ? ' · Đã dừng các file còn lại.' : '.');
    } finally {
      busy = false;
      stopping = false;
      updateControls();
    }
  });
  layout?.addEventListener('click', async () => {
    if (busy || files.files.length !== 1 || !supportsLayout(files.files[0])) return;
    const file = files.files[0];
    if (layoutUrl) URL.revokeObjectURL(layoutUrl);
    layoutUrl = null;
    list.replaceChildren();
    const row = document.createElement('li');
    row.textContent = file.name + ' · Đang xuất PDF trên máy…';
    list.append(row);
    busy = true;
    updateControls();
    stop.hidden = true;
    status.textContent = 'Đang tạo PDF giữ bố cục…';
    try {
      const pdf = await convert(file, language.value, force.checked, false, true);
      layoutUrl = URL.createObjectURL(pdf);
      const link = document.createElement('a');
      link.href = layoutUrl;
      link.download = (file.name.replace(/\.[^./\\]+$/, '') || 'Tentamus-OCR') + '-OCR.pdf';
      link.textContent = 'Tải PDF giữ bố cục';
      row.textContent = file.name + ' · ';
      row.append(link);
      status.textContent = 'PDF đã sẵn sàng. Anh đối chiếu chữ nhận dạng với trang gốc.';
    } catch (err) {
      row.textContent = file.name + ' · Không xuất được PDF: ' + (err?.message || 'Lỗi không xác định.');
      status.textContent = 'Chưa tạo được PDF.';
    } finally {
      busy = false;
      updateControls();
    }
  });
  gemini.addEventListener('change', () => { geminiHelp.hidden = !gemini.checked; });
  stop.addEventListener('click', () => {
    stopping = true;
    status.textContent = 'Sẽ dừng sau khi đọc xong file đang chạy…';
    updateControls();
  });
  output.addEventListener('input', updateControls);
  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(output.value);
      status.textContent = 'Đã sao chép chữ.';
    } catch {
      output.focus(); output.select();
      status.textContent = 'Chữ đã được bôi đen. Anh nhấn Ctrl+C để sao chép.';
    }
  });
  save.addEventListener('click', () => {
    const url = URL.createObjectURL(new Blob(['\uFEFF', output.value], {type:'text/plain;charset=utf-8'}));
    const link = document.createElement('a');
    link.href = url;
    link.download = 'Tentamus-OCR.txt';
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  });
  clear.addEventListener('click', () => {
    files.value = '';
    resetResults();
    status.textContent = 'Chưa chọn file.';
    updateControls();
  });
  updateControls();
})();
