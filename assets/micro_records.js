(() => {
  const el = id => document.getElementById(id);
  const scanner = new BridgeScanClient('/api/records', BRIDGE_URL);
  const key = p => String(p || '').replace(/\//g, '\\').replace(/^\\\\\?\\UNC\\/i, '\\\\').replace(/^\\\\\?\\/, '').toLowerCase();
  const base = p => String(p || '').split(/[\\/]/).pop();
  const current = () => rows.find(r => r.uid === activeId);
  const pdfPath = r => r?.savedPath || r?.path || null;

  let rows = [], activeId = null, operation = null, generation = 0;
  let previewPage = 0, previewCount = 0, previewToken = 0, previewLoading = false, canUndo = false, resizeTimer;
  let editorCollapsed = false;
  try {
    editorCollapsed = localStorage.getItem('tentamus_micro_editor_collapsed') === 'true';
  } catch (_) {}

  function applySplitSizes() {
    const split = el('microSplit'), editor = el('microEditor'), pane = el('microPane');
    if (split && pane) {
      if (pane.classList.contains('record-preview-wide')) {
        split.style.gridTemplateColumns = '';
      } else {
        let pct = null;
        try { pct = parseFloat(localStorage.getItem('tentamus_micro_split_w')); } catch (_) {}
        split.style.gridTemplateColumns = Number.isFinite(pct) && pct >= 28 && pct <= 72
          ? `minmax(280px,${pct}%) 6px minmax(0,1fr)`
          : '';
      }
    }
    if (editor) {
      let h = null;
      try { h = parseFloat(localStorage.getItem('tentamus_micro_editor_h')); } catch (_) {}
      if (Number.isFinite(h) && h >= 120 && h <= 650) {
        editor.style.flex = `0 0 ${h}px`;
        editor.style.maxHeight = 'none';
      } else {
        editor.style.flex = '';
        editor.style.maxHeight = '';
      }
    }
  }

  const gemini = el('microUseGemini');
  const preferencePath = '/api/records/micro-preference';
  let preferenceBusy = false;
  async function syncPreference(value) {
    preferenceBusy = true;
    gemini.disabled = true;
    try {
      const saved = await api(preferencePath, value === undefined ? undefined : { enabled: value }, 5000);
      gemini.checked = saved.enabled === true;
      if (value !== undefined) message(gemini.checked
        ? 'Đã bật cho tài khoản Windows này. Chỉ gửi vùng chưa rõ sau khi OCR trên máy.'
        : 'Đã tắt Gemini cho tài khoản Windows này. Chỉ dùng OCR trên máy.');
    } catch (_) {
      gemini.checked = false;
      message('Không đồng bộ được tùy chọn Gemini. Phiên này chỉ dùng OCR trên máy. Hãy thử lưu lại.', 'error');
    } finally {
      preferenceBusy = false;
      gemini.disabled = !!operation;
    }
  }
  let preferenceReady = syncPreference();
  gemini.onchange = () => (preferenceReady = syncPreference(gemini.checked));
  async function geminiEnabled() {
    await preferenceReady;
    return !preferenceBusy && gemini.checked === true;
  }

  function updateScan(row, item) {
    Object.assign(row, {
      requiresReview: false, dateNeedsReview: false, datePreview: '', dateConfidence: null,
      geminiRepair: null, model: '', aiNote: '', warning: '', fallbackReason: '', ocrInfo: null,
      saved: false, savedPath: null, error: null
    }, item);
    row.checked = validName(item.name) && !item.requiresReview;
  }

  async function api(path, body, timeout = 45000, allowPartial = false) {
    const response = await bridgeFetch(path, body === undefined ? {} : {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body)
    }, timeout);
    const data = await response.json();
    if (!response.ok || (!data.ok && !allowPartial)) {
      throw Error(data.error || data.errors?.map(e => e.error).join('\n') || 'Chưa thực hiện được.');
    }
    return data;
  }

  function text(tag, value) {
    const n = document.createElement(tag);
    n.textContent = value;
    return n;
  }

  function message(value, state = 'info') {
    if (!el('microStatus')) return;
    el('microStatus').textContent = value;
    el('microStatus').dataset.state = state;
  }

  function validName(name) {
    return !!name && !/[\\/:*?"<>|\x00-\x1f]/.test(name) && !/[. ]$/.test(name) && name.length <= 240;
  }

  function sanitizeSeg(s, isMethod = false) {
    let out = String(s || '').trim().replace(/[\\*?\"<>|\x00-\x1f]/g, '');
    out = isMethod ? out.replace(/\s*:\s*/g, '-').replace(/[:/]/g, '-') : out.replace(/[:/]/g, '-');
    return out.replace(/\s+/g, ' ').replace(/^[ _-]+|[ _-]+$/g, '');
  }

  function collapseSeparators(name) {
    if (!name.toLowerCase().endsWith('.pdf')) name += '.pdf';
    let stem = name.slice(0, -4);
    while (stem.includes('--')) stem = stem.replace(/--/g, '-');
    while (stem.includes('__')) stem = stem.replace(/__/g, '_');
    while (stem.includes('-_')) stem = stem.replace(/-_/g, '-');
    while (stem.includes('_-')) stem = stem.replace(/_-/g, '_');
    stem = stem.replace(/ {2,}/g, ' ').replace(/^[ _-]+|[ _-]+$/g, '');
    return stem ? stem + '.pdf' : '';
  }

  function buildNameFromFields(row) {
    const tpl = row.filenameTemplate || '{mode}-{analyte}-{unit}-{method}-{date}.pdf';
    const f = row.fields || {};
    const mode = sanitizeSeg(f.mode || '');
    const analyte = sanitizeSeg(f.analyte || '');
    const unit = sanitizeSeg(f.unit || '');
    const method = sanitizeSeg(f.method || '', true);
    const digits = String(f.date || '').replace(/[\s/.-]/g, '');
    const d = Number(digits.slice(0, 2)), m = Number(digits.slice(2, 4)), y = Number(digits.slice(4));
    const check = new Date(Date.UTC(y, m - 1, d));
    const date = /^\d{8}$/.test(digits) && y >= 1900 && y <= 2199 && check.getUTCFullYear() === y && check.getUTCMonth() === m - 1 && check.getUTCDate() === d ? digits : '';
    const formCode = sanitizeSeg(f.formCode || '');
    if (tpl.includes('{mode}') && !mode) return '';
    if (tpl.includes('{analyte}') && !analyte) return '';
    if (tpl.includes('{method}') && !method) return '';
    if (tpl.includes('{date}') && !date) return '';
    const built = tpl
      .replace(/\{codes\}/g, (row.codes || []).join(row.codesSeparator || ' '))
      .replace(/\{elements\}/g, (row.elements || []).join(row.elementsSeparator || ' '))
      .replace(/\{mode\}/g, mode)
      .replace(/\{analyte\}/g, analyte)
      .replace(/\{unit\}/g, unit)
      .replace(/\{method\}/g, method)
      .replace(/\{date\}/g, date)
      .replace(/\{form_code\}/g, formCode);
    return collapseSeparators(built);
  }

  const selected = () => rows.filter(r => r.checked && !r.saved);
  const bulkReady = r => !r.saved && !r.requiresReview && !r.error && validName(r.name);

  function dedupePendingNames() {
    const used = new Set();
    for (const r of rows) {
      if (r.saved) continue;
      const name = String(r.name || '').trim();
      if (!validName(name)) continue;
      const dir = String(r.path || '').replace(/[\\/][^\\/]+$/, '').toLowerCase();
      let k = dir + '|' + name.toLowerCase();
      if (!used.has(k)) {
        used.add(k);
        continue;
      }
      const stem = name.replace(/\.pdf$/i, '');
      let n = 2, candidate = `${stem}-${n}.pdf`;
      while (used.has(dir + '|' + candidate.toLowerCase())) {
        n++;
        candidate = `${stem}-${n}.pdf`;
      }
      used.add(dir + '|' + candidate.toLowerCase());
      r.name = candidate;
      const note = `Trùng tên trong cùng thư mục; đã thêm hậu tố -${n}.`;
      if (!String(r.warning || '').includes('Trùng tên trong cùng thư mục')) {
        r.warning = [r.warning, note].filter(Boolean).join(' ');
      }
    }
  }

  function controls() {
    const busy = !!operation, row = current(), list = selected();
    const canSave = !busy && !!list.length && !list.some(r => !validName(r.name));
    const saveLabel = '✔ Đổi tên hàng loạt' + (list.length ? ` (${list.length} PDF)` : '');
    for (const id of ['microPickPdf', 'microPickFolder', 'microUseGemini', 'microQuickLearn', 'microTemplates']) {
      if (el(id)) el(id).disabled = busy || (id === 'microUseGemini' && preferenceBusy);
    }
    if (el('microClear')) el('microClear').disabled = busy || !rows.length;
    if (el('microAnalyzeAll')) el('microAnalyzeAll').disabled = busy || !rows.some(r => !r.saved);
    for (const id of ['microFieldMode', 'microFieldUnit', 'microFieldAnalyte', 'microFieldMethod', 'microFieldDate', 'microName', 'microAnalyze']) {
      if (el(id)) el(id).disabled = busy || !row;
    }
    el('microUndo').disabled = busy || !canUndo;
    el('microSave').disabled = !canSave;
    el('microSave').textContent = saveLabel;
    if (el('microSaveTop')) {
      el('microSaveTop').disabled = !canSave;
      el('microSaveTop').textContent = saveLabel;
    }
    el('microCancel').hidden = !busy || operation.kind !== 'load';
    el('microCancel').disabled = false;
    const bulk = el('microSelectAll');
    const ready = rows.filter(bulkReady);
    bulk.disabled = busy || (!ready.length && !list.length);
    bulk.checked = !!list.length && ready.every(r => r.checked);
    bulk.indeterminate = !!list.length && !bulk.checked;
    bulk.title = 'Chỉ chọn file có tên hợp lệ và không cần đối chiếu. Có thể chọn riêng từng dòng đã kiểm tra.';
    el('microCount').textContent = rows.length + ' file';
    el('microSelection').textContent = list.length ? `Đã chọn ${list.length} file sẵn sàng đổi tên` : 'Chọn các file PDF Vi sinh cần đổi tên.';
    for (const n of document.querySelectorAll('#microRows input,.micro-remove')) n.disabled = busy;
    el('microPrev').disabled = previewLoading || !previewCount || previewPage === 0;
    el('microNext').disabled = previewLoading || !previewCount || previewPage + 1 >= previewCount;
    el('microPage').disabled = previewLoading || !previewCount;
    el('microPage').max = previewCount || 1;
    el('microPage').value = previewPage + 1;
    el('microPageCount').textContent = '/ ' + (previewCount || '—');
    el('microOpenPdf').disabled = !pdfPath(row);
    el('microRetry').disabled = !pdfPath(row);
    const savedPaths = rows.filter(r => r.savedPath).map(r => r.savedPath);
    if (el('microSendToSign')) el('microSendToSign').hidden = !savedPaths.length || busy;
    if (el('microSendToMerge')) el('microSendToMerge').hidden = savedPaths.length < 2 || busy;
  }

  function renderList() {
    const fragment = document.createDocumentFragment();
    for (const row of rows) {
      const card = document.createElement('div');
      card.className = 'record-file' + (row.uid === activeId ? ' active' : '');
      card.dataset.uid = row.uid;
      card.dataset.error = !!(row.error || !validName(row.name));
      const check = document.createElement('input');
      check.type = 'checkbox';
      check.checked = !!row.checked;
      check.setAttribute('aria-label', 'Chọn ' + row.oldName);
      check.onchange = () => {
        row.checked = check.checked;
        if (row.checked) row.saved = false;
        controls();
      };
      const choose = text('button', '');
      choose.type = 'button';
      choose.className = 'record-select';
      choose.setAttribute('aria-pressed', String(row.uid === activeId));
      const subText = row.error
        ? row.error
        : row.saved
          ? '✅ Đã đổi tên: ' + (row.name || '')
          : row.name
            ? (row.requiresReview ? '⚠ Cần kiểm tra: ' : '→ ') + row.name
            : '⚠ Thiếu thông tin — bấm để điền';
      choose.title = row.path + (row.name ? '\n' + subText : '');
      choose.append(text('strong', row.oldName), text('small', subText));
      choose.onclick = () => select(row.uid);
      const remove = text('button', '×');
      remove.className = 'record-remove';
      remove.type = 'button';
      remove.title = 'Bỏ khỏi danh sách';
      remove.setAttribute('aria-label', 'Bỏ ' + row.oldName);
      remove.onclick = () => {
        const wasActive = row.uid === activeId;
        rows = rows.filter(r => r !== row);
        renderList();
        if (wasActive) {
          activeId = null;
          clearPreview();
          renderEditor();
          if (rows.length) select(rows[0].uid);
        }
      };
      card.append(check, choose, remove);
      fragment.append(card);
    }
    el('microRows').replaceChildren(fragment);
    el('microEmpty').hidden = !!rows.length;
    controls();
  }

  // Codes on the first page are an aid to checking a scan. Handwriting
  // suggestions never feed the filename, row selection or the Gemini prompt.
  let samplePanel;
  function updateSamplePanel(row) {
    const info = row.ocrInfo || {};
    const printed = Array.isArray(info.printedCodes) ? info.printedCodes : [];
    const pen = Array.isArray(info.penSamples) ? info.penSamples : [];
    if (!samplePanel) {
      if (!printed.length && !pen.length) return;
      samplePanel = document.createElement('details');
      samplePanel.className = 'micro-samples';
      el('microReadInfo').after(samplePanel);
    }
    if (samplePanel.dataset.uid !== row.uid) samplePanel.open = false;
    samplePanel.dataset.uid = row.uid;
    samplePanel.hidden = !printed.length && !pen.length;
    samplePanel.replaceChildren();
    if (samplePanel.hidden) return;
    const labels = ['Mã mẫu trang 1'];
    if (printed.length) labels.push(printed.length + ' mã in');
    if (pen.length) labels.push(pen.length + ' dòng viết tay cần xem');
    samplePanel.append(text('summary', labels.join(' · ')));
    if (printed.length) samplePanel.append(text('p', printed.join(' · ')));
    for (const entry of pen) {
      const line = document.createElement('div');
      const guess = entry?.suggestion;
      const label = /^[0-9?]{2}-[0-9?]{6}$/.test(guess || '') ? 'Đối chiếu ' + guess : 'Chưa rõ mã';
      line.append(text('span', label));
      if (typeof entry?.preview === 'string' && entry.preview.startsWith('data:image/png;base64,')) {
        const img = document.createElement('img');
        img.src = entry.preview;
        img.alt = 'Ảnh mã mẫu viết tay trên phiếu';
        line.append(img);
      }
      samplePanel.append(line);
    }
  }

  function updateReadInfo(row) {
    updateSamplePanel(row);
    const srcLabel = row.nameSource === 'manual'
      ? 'Tên: chỉnh tay'
      : row.nameSource === 'local-gemini'
        ? 'OCR trên máy + Gemini: ' + (row.geminiRepair?.fields || []).map(f => ({date:'ngày',analyte:'chỉ tiêu',method:'phương pháp',unit:'đơn vị',mode:'DL/DT',formCode:'mã phiếu'}[f] || f)).join(', ')
      : row.nameSource === 'local-ocr'
        ? 'OCR trong phần mềm' + (row.ocrInfo?.cacheHit ? ' · đã lưu kết quả' : '')
        : row.nameSource === 'local-fallback'
          ? 'Tên: OCR trên máy (dự phòng)'
          : 'Tên: mẫu ' + (row.templateName || 'Vi sinh');
    el('microReadInfo').textContent = [srcLabel, row.fallbackReason || '', row.aiNote || ''].filter(Boolean).join(' · ');
    el('microReadInfo').title = [row.model, row.fallbackReason, row.aiNote].filter(Boolean).join(' · ');
  }

  function syncMissingHighlights() {
    for (const id of ['microFieldAnalyte', 'microFieldMethod', 'microFieldDate']) {
      if (el(id)) el(id).classList.toggle('micro-missing', !el(id).value.trim());
    }
  }

  function renderEditor() {
    const row = current();
    const showEditor = !!row && !editorCollapsed;
    el('microEditor').hidden = !showEditor;
    if (el('microVDivider')) el('microVDivider').hidden = !showEditor;
    if (el('microToggleEditor')) {
      el('microToggleEditor').disabled = !row;
      el('microToggleEditor').textContent = editorCollapsed ? 'Mở ô sửa' : 'Thu gọn ô sửa';
    }
    if (!row) {
      el('microPreviewTitle').textContent = 'Xem trước PDF';
      controls();
      return;
    }
    const f = row.fields || {};
    el('microFormBadge').textContent = f.formCode || (row.scanned ? 'PDF scan' : 'PDF Vi sinh');
    el('microFieldMode').value = (f.mode === 'DT') ? 'DT' : 'DL';
    el('microFieldUnit').value = f.unit || '';
    el('microFieldAnalyte').value = f.analyte || '';
    el('microFieldMethod').value = f.method || '';
    el('microFieldDate').value = f.date || '';
    const dateImage = el('microDateImage');
    if (typeof row.datePreview === 'string' && row.datePreview.startsWith('data:image/png;base64,')) {
      dateImage.src = row.datePreview;
      el('microDateReview').hidden = false;
    } else {
      dateImage.removeAttribute('src');
      el('microDateReview').hidden = true;
    }
    el('microName').value = row.name || '';
    syncMissingHighlights();
    updateReadInfo(row);
    el('microSource').textContent = row.path;
    el('microSource').title = row.path;
    el('microWarning').hidden = !row.warning;
    el('microWarningText').textContent = row.warning || '';
    el('microUnmatchedBanner').hidden = !!row.templateId;
    el('microPreviewTitle').textContent = row.name || row.oldName;
    el('microPreviewTitle').title = row.name || row.oldName;
    controls();
  }

  function clearPreview(hint = 'Chọn một file PDF ở danh sách bên trái.') {
    ++previewToken;
    previewLoading = false;
    previewCount = 0;
    previewPage = 0;
    el('microImage').hidden = true;
    el('microImage').removeAttribute('src');
    el('microPreviewEmpty').hidden = false;
    el('microPreviewEmpty').replaceChildren(text('strong', hint));
    el('microPreviewInfo').textContent = hint;
    controls();
  }

  async function preview() {
    const row = current(), path = pdfPath(row), viewport = el('microPreview');
    if (!path) {
      clearPreview();
      return;
    }
    if (viewport.clientWidth < 100 || viewport.clientHeight < 60) return;
    const token = ++previewToken, uid = row.uid, zoom = el('microZoom').value;
    const width = zoom === 'fit-width'
      ? Math.max(100, viewport.clientWidth - 24)
      : zoom === 'fit-page'
        ? Math.max(800, viewport.clientWidth - 24)
        : 0;
    previewLoading = true;
    el('microImage').hidden = true;
    el('microPreviewEmpty').hidden = false;
    el('microPreviewEmpty').replaceChildren(text('strong', 'Đang dựng trang PDF…'));
    el('microPreviewInfo').textContent = 'Đang tải bản xem trước…';
    controls();
    try {
      const data = await api('/api/pdf/rename/preview', { path, page: previewPage, zoom: Number(zoom) || 1.5, fitWidth: width });
      if (token !== previewToken || current()?.uid !== uid) return;
      const decoded = new Image();
      decoded.src = data.image;
      await decoded.decode();
      if (token !== previewToken || current()?.uid !== uid) return;
      previewCount = data.pageCount;
      previewPage = data.page;
      viewport.classList.toggle('record-fit-page', zoom === 'fit-page');
      el('microImage').src = data.image;
      el('microImage').alt = (row.name || row.oldName) + ' · Trang ' + (data.page + 1);
      el('microImage').hidden = false;
      el('microPreviewEmpty').hidden = true;
      viewport.scrollTop = 0;
      viewport.scrollLeft = 0;
      el('microPreviewInfo').textContent = `Trang ${data.page + 1}/${data.pageCount} · ${row.saved ? 'PDF đã đổi tên' : 'PDF gốc'} · ${zoom.startsWith('fit') ? 'Cuộn hoặc đổi Zoom để đọc rõ' : Number(zoom) * 100 + '%'}`;
    } catch (e) {
      if (token === previewToken) {
        el('microPreviewEmpty').replaceChildren(text('strong', 'Chưa xem được PDF'), text('p', e.message));
        el('microPreviewInfo').textContent = e.message;
      }
    } finally {
      if (token === previewToken) {
        previewLoading = false;
        controls();
      }
    }
  }

  function cancel(announce = true) {
    if (operation && operation.kind !== 'load') return;
    ++generation;
    scanner.cancel();
    operation = null;
    if (announce) message('Đã dừng xử lý. Anh có thể chọn lại file hoặc thư mục.');
    renderList();
  }

  async function work(kind, fn) {
    if (operation) return;
    const token = ++generation;
    operation = { token, kind };
    controls();
    try {
      return await fn(token);
    } catch (e) {
      if (token === generation) message(e.message, 'error');
    } finally {
      if (token === generation) {
        operation = null;
        renderList();
      }
    }
  }

  async function select(uid) {
    const row = rows.find(r => r.uid === uid);
    if (!row) return;
    activeId = uid;
    previewPage = 0;
    clearPreview();
    renderList();
    renderEditor();
    if (pdfPath(row)) await preview();
  }

  async function runMicroScan(payload, label) {
    await globalThis.TentamusPreferences?.ready;
    let first = null, added = 0;
    const upsertStreamed = item => {
      if (!item?.path) return;
      const existing = rows.find(r => key(r.path) === key(item.path));
      if (existing) {
        if (!existing.saved) updateScan(existing, item);
        return existing;
      }
      const row = { ...item, uid: crypto.randomUUID(), pdf: true, checked: validName(item.name) && !item.requiresReview };
      rows.push(row);
      first ??= row.uid;
      added++;
      return row;
    };
    await work('load', async token => {
      message(label);
      const useGemini = await geminiEnabled();
      if (token !== generation) return;
      const result = await scanner.run({
        operation: 'rename',
        microOnly: true,
        ...payload,
        useGemini
      }, page => {
        if (token !== generation || !page) return;
        if (page.progress?.label) message(page.progress.label);
        let changed = false;
        for (const ev of page.events || []) {
          if (ev.kind === 'append') {
            for (const item of ev.items || []) {
              const beforeLen = rows.length;
              const row = upsertStreamed(item);
              if (row && rows.length > beforeLen) changed = true;
            }
          }
        }
        if (changed) {
          renderList();
          if (!activeId && first) {
            activeId = first;
            previewPage = 0;
            renderEditor();
            preview();
          }
        }
      });
      if (token !== generation || !result) return;
      if (!result.ok) throw Error(result.error || 'Chưa đọc được file PDF Vi sinh.');
      for (const item of result.items || []) {
        upsertStreamed(item);
      }
      dedupePendingNames();
      renderList();
      if (activeId) renderEditor();
      if (!added) {
        message('Các file PDF đã có trong danh sách.');
      } else {
        message(`Đã đọc ${added} PDF Vi sinh. Kiểm tra ngày & tên file rồi bấm Đổi tên hàng loạt.`);
      }
    });
    if (first && !activeId && !operation) await select(first);
  }

  async function addPdf(paths) {
    const unique = paths.filter((p, i) => paths.findIndex(x => key(x) === key(p)) === i && !rows.some(r => key(r.path) === key(p)));
    if (!unique.length) {
      message('Các file đã có trong danh sách.');
      return;
    }
    await runMicroScan({ files: unique }, 'Đang đọc phiếu thử nghiệm Vi sinh…');
  }

  async function scanFolder(folder) {
    if (!folder) return;
    await runMicroScan({ folder }, 'Đang quét PDF Vi sinh trong thư mục…');
  }

  el('microPickPdf').onclick = async () => {
    if (operation) return;
    let paths;
    await work('picker', async () => {
      paths = (await api('/api/pick-pdf-files', undefined, 0)).paths || [];
    });
    if (paths?.length) await addPdf(paths);
    else if (paths) message('Đã hủy chọn PDF.');
  };

  el('microPickFolder').onclick = async () => {
    if (operation) return;
    let folder = '';
    await work('picker', async () => {
      const d = await api('/api/browse-folder', undefined, 0);
      folder = d.path || '';
    });
    if (folder) await scanFolder(folder);
    else message('Đã hủy chọn thư mục.');
  };

  el('microClear').onclick = () => {
    if (operation) return;
    rows = [];
    activeId = null;
    clearPreview();
    renderList();
    renderEditor();
    message('Đã xóa danh sách.');
  };

  el('microSelectAll').onchange = () => {
    const selecting = el('microSelectAll').checked;
    for (const r of rows) {
      if (!selecting || bulkReady(r)) r.checked = selecting;
    }
    renderList();
  };

  function onFieldEdit(fieldId) {
    const r = current();
    if (!r) return;
    r.fields = {
      ...(r.fields || {}),
      mode: el('microFieldMode').value,
      unit: el('microFieldUnit').value.trim(),
      analyte: el('microFieldAnalyte').value.trim(),
      method: el('microFieldMethod').value.trim(),
      date: el('microFieldDate').value.trim()
    };
    const rebuilt = buildNameFromFields(r);
    r.name = rebuilt;
    el('microName').value = rebuilt;
    if (fieldId === 'microFieldDate') r.dateNeedsReview = false;
    r.requiresReview = !!r.dateNeedsReview;
    if (rebuilt && !r.requiresReview) {
      r.warning = '';
      el('microWarning').hidden = true;
    }
    r.nameSource = 'manual';
    r.fallbackReason = '';
    r.aiNote = '';
    r.saved = false;
    r.checked = validName(r.name) && !r.requiresReview;
    r.error = null;
    updateReadInfo(r);
    el('microPreviewTitle').textContent = r.name || r.oldName;
    syncMissingHighlights();
    renderList();
  }

  for (const id of ['microFieldMode', 'microFieldUnit', 'microFieldAnalyte', 'microFieldMethod', 'microFieldDate']) {
    if (el(id)) el(id).addEventListener(id === 'microFieldMode' ? 'change' : 'input', () => onFieldEdit(id));
  }

  el('microName').oninput = () => {
    const r = current();
    if (!r) return;
    r.name = el('microName').value.trim();
    r.dateNeedsReview = false;
    r.requiresReview = false;
    r.nameSource = 'manual';
    r.fallbackReason = '';
    r.aiNote = '';
    r.saved = false;
    r.checked = validName(r.name) && !r.requiresReview;
    r.error = null;
    updateReadInfo(r);
    el('microPreviewTitle').textContent = r.name || r.oldName;
    syncMissingHighlights();
    renderList();
  };

  el('microAnalyze').onclick = async () => {
    const r = current();
    if (!r) return;
    let reloaded = false;
    await work('load', async token => {
      message('Đang đọc lại phiếu PDF Vi sinh…');
      const useGemini = await geminiEnabled();
      if (token !== generation) return;
      const d = await scanner.run({
        operation: 'rename',
        files: [r.path],
        microOnly: true,
        forceRefresh: true,
        useGemini
      }, () => {});
      if (token !== generation || !d) return;
      if (!d.ok) throw Error(d.error || 'Chưa đọc được file.');
      updateScan(r, d.items[0]);
      reloaded = true;
      renderList();
      renderEditor();
      message(r.aiNote || (r.nameSource === 'local-gemini' ? 'Đã đối chiếu vùng chưa rõ với Gemini.' : 'Đã đọc lại phiếu Vi sinh trên máy.'));
    });
    if (reloaded) await preview();
  };

  if (el('microSaveTop')) el('microSaveTop').onclick = () => el('microSave').click();
  if (el('microAnalyzeAll')) {
    el('microAnalyzeAll').onclick = async () => {
      const targets = rows.filter(r => !r.saved);
      if (!targets.length) return;
      await work('load', async token => {
        message(`Đang đọc lại ${targets.length} phiếu Vi sinh…`);
        const useGemini = await geminiEnabled();
        if (token !== generation) return;
        const d = await scanner.run({
          operation: 'rename',
          files: targets.map(r => r.path),
          microOnly: true,
          forceRefresh: true,
          useGemini
        }, page => {
          if (token !== generation || !page) return;
          if (page.progress?.label) message(page.progress.label);
          let changed = false;
          for (const ev of page.events || []) {
            if (ev.kind === 'append') {
              for (const item of ev.items || []) {
                const row = rows.find(r => key(r.path) === key(item.path));
                if (row) {
                  updateScan(row, item);
                  changed = true;
                }
              }
            }
          }
          if (changed) {
            renderList();
            if (current()) renderEditor();
          }
        });
        if (token !== generation || !d) return;
        if (!d.ok) throw Error(d.error || 'Chưa đọc lại được danh sách.');
        for (const item of d.items || []) {
          const row = rows.find(r => key(r.path) === key(item.path));
          if (row) {
            updateScan(row, item);
          }
        }
        dedupePendingNames();
        renderList();
        if (current()) renderEditor();
        message(`Đã đọc lại ${targets.length} phiếu Vi sinh. Kiểm tra rồi bấm Đổi tên hàng loạt.`);
      });
    };
  }

  el('microCancel').onclick = () => cancel();
  el('microPrev').onclick = () => { if (previewPage > 0) { previewPage--; preview(); } };
  el('microNext').onclick = () => { if (previewPage + 1 < previewCount) { previewPage++; preview(); } };
  el('microPage').onchange = () => {
    previewPage = Math.max(0, Math.min(previewCount - 1, (parseInt(el('microPage').value, 10) || 1) - 1));
    preview();
  };
  el('microZoom').onchange = () => preview();
  el('microRetry').onclick = () => preview();
  el('microExpand').onclick = () => {
    const wide = el('microPane').classList.toggle('record-preview-wide');
    el('microExpand').textContent = wide ? 'Thu gọn' : 'Mở rộng';
    el('microExpand').setAttribute('aria-pressed', String(wide));
    applySplitSizes();
  };
  if (el('microToggleEditor')) {
    el('microToggleEditor').onclick = () => {
      editorCollapsed = !editorCollapsed;
      try { localStorage.setItem('tentamus_micro_editor_collapsed', String(editorCollapsed)); } catch (_) {}
      renderEditor();
    };
  }
  const hDiv = el('microHDivider'), microSplit = el('microSplit');
  if (hDiv && microSplit) {
    hDiv.onpointerdown = e => {
      if (e.button !== 0 || el('microPane')?.classList.contains('record-preview-wide')) return;
      hDiv.setPointerCapture(e.pointerId);
      hDiv.classList.add('dragging');
      hDiv.onpointermove = ev => {
        const rect = microSplit.getBoundingClientRect();
        if (rect.width <= 0) return;
        const pct = Math.min(72, Math.max(28, ((ev.clientX - rect.left) / rect.width) * 100));
        microSplit.style.gridTemplateColumns = `minmax(280px,${pct.toFixed(1)}%) 6px minmax(0,1fr)`;
        try { localStorage.setItem('tentamus_micro_split_w', pct.toFixed(1)); } catch (_) {}
      };
      hDiv.onpointerup = () => { hDiv.classList.remove('dragging'); hDiv.onpointermove = null; };
    };
    hDiv.ondblclick = () => {
      try { localStorage.removeItem('tentamus_micro_split_w'); } catch (_) {}
      applySplitSizes();
    };
  }
  const vDiv = el('microVDivider'), microSidebar = el('microSidebar'), microEditorEl = el('microEditor');
  if (vDiv && microSidebar && microEditorEl) {
    vDiv.onpointerdown = e => {
      if (e.button !== 0) return;
      vDiv.setPointerCapture(e.pointerId);
      vDiv.classList.add('dragging');
      vDiv.onpointermove = ev => {
        const rect = microSidebar.getBoundingClientRect();
        const maxH = Math.max(150, rect.height - 140);
        const h = Math.round(Math.min(maxH, Math.max(120, rect.bottom - ev.clientY)));
        microEditorEl.style.flex = `0 0 ${h}px`;
        microEditorEl.style.maxHeight = 'none';
        try { localStorage.setItem('tentamus_micro_editor_h', String(h)); } catch (_) {}
      };
      vDiv.onpointerup = () => { vDiv.classList.remove('dragging'); vDiv.onpointermove = null; };
    };
    vDiv.ondblclick = () => {
      try { localStorage.removeItem('tentamus_micro_editor_h'); } catch (_) {}
      applySplitSizes();
    };
  }
  applySplitSizes();
  el('microOpenPdf').onclick = async () => {
    const path = pdfPath(current());
    if (path) try { await api('/api/open', { path }); } catch (e) { message(e.message, 'error'); }
  };

  const resize = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => { if (pdfPath(current())) preview(); }, 180);
  });
  resize.observe(el('microPreview'));

  async function undoState() {
    try {
      const d = await api('/api/pdf/rename/undo');
      canUndo = !!d.canUndo;
      controls();
    } catch (_) {}
  }
  new MutationObserver(() => {
    if (el('pdfsub-micro').style.display !== 'none') undoState();
  }).observe(el('pdfsub-micro'), { attributes: true, attributeFilter: ['style'] });

  el('microSave').onclick = () => work('save', async () => {
    const list = selected();
    if (!list.length) return;
    if (list.some(r => !validName(r.name))) throw Error('Nhập tên PDF hợp lệ cho các file đã chọn.');
    for (const r of list) {
      r.name = r.name.toLowerCase().endsWith('.pdf') ? r.name.replace(/\.pdf$/i, '.pdf') : r.name + '.pdf';
      r.error = null;
    }
    let count = 0;
    const errors = [];
    const d = await api('/api/pdf/rename/apply', {
      items: list.map(r => ({ path: r.path, newName: r.name }))
    }, 45000, true);
    window.TentamusExplorer?.renamed?.(d.results);
    for (const change of d.results || []) {
      const r = list.find(item => key(item.path) === key(change.path));
      if (r) {
        r.renameOriginalPath ??= r.path;
        r.path = change.newPath;
        r.savedPath = change.newPath;
        r.saved = true;
        r.checked = false;
        count++;
      }
    }
    for (const r of list.filter(item => !item.saved && base(item.path) === item.name)) {
      r.saved = true;
      r.checked = false;
      count++;
    }
    for (const error of d.errors || []) {
      const r = list.find(item => key(item.path) === key(error.path));
      if (r) r.error = error.error;
      errors.push(error.error);
    }
    if (!d.ok && !d.errors?.length) errors.push(d.error || 'Chưa đổi tên được PDF.');
    canUndo = !!d.canUndo;
    renderList();
    renderEditor();
    message('Đã đổi tên ' + count + ' PDF Vi sinh.' + (errors.length ? ' ' + errors.length + ' lỗi: ' + errors.join(' · ') : ''), errors.length ? 'error' : 'success');
    await preview();
  });

  el('microUndo').onclick = () => work('undo', async () => {
    const d = await api('/api/pdf/rename/undo', {}, 45000, true);
    window.TentamusExplorer?.renamed?.(d.results);
    for (const result of d.results || []) {
      const r = rows.find(item => key(item.path) === key(result.path));
      if (r) {
        r.path = result.newPath;
        r.oldName = base(r.path);
        delete r.renameOriginalPath;
        r.savedPath = null;
        r.saved = false;
        r.checked = true;
      }
    }
    canUndo = !!d.canUndo;
    renderList();
    renderEditor();
    await preview();
    if (!d.ok) throw Error(d.error || d.errors?.map(e => e.error).join(' · ') || 'Chưa hoàn tác được.');
    message('Đã hoàn tác ' + d.restored + ' PDF.', 'success');
  });

  el('microSendToSign').onclick = () => {
    const paths = rows.filter(r => r.savedPath).map(r => r.savedPath);
    if (paths.length) window.__esignAddFilesAndOpen?.(paths);
  };
  el('microSendToMerge').onclick = () => {
    const paths = rows.filter(r => r.savedPath).map(r => r.savedPath);
    if (paths.length >= 2) window.__mergeAddFilesAndOpen?.(paths);
  };
  el('microQuickLearn').onclick = () => globalThis.TentamusRecordTemplates?.openQuick(current()?.path || '');
  el('microTemplates').onclick = () => globalThis.TentamusRecordTemplates?.open();
  el('microLearnFromCurrent').onclick = () => globalThis.TentamusRecordTemplates?.openQuick(current()?.path || '');

  window.addEventListener('tentamus-record-templates-changed', e => {
    if (el('pdfsub-micro')?.style.display !== 'none' && e?.detail?.autoReanalyze && current() && !operation) {
      el('microAnalyze').click();
    }
  });

  async function openFile(path) {
    if (operation) { message('Đang xử lý phiếu Vi sinh. Vui lòng thử lại khi hoàn tất.'); return; }
    const find = () => rows.find(row => key(row.path) === key(path));
    if (!find()) await addPdf([path]);
    const row = find();
    if (row && row.uid !== activeId && !operation) await select(row.uid);
  }
  window.TentamusMicroRecords = { geminiEnabled, openFile, addPdf, scanFolder, current: () => current(), rows: () => rows };
  renderList();
  undoState();
})();
