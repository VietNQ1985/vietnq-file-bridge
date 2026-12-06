/* ISO/IEC 17025 Raw Observations Viewer ("Xem quan trắc gốc") */
(() => {
  const el = id => document.getElementById(id);
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NOTE_STORE_KEY = 'tentamus_raw_obs_qa_notes_v1';

  const CATEGORY_LABELS = {
    raw_record: 'Hồ sơ quan trắc gốc',
    instrument: 'Dữ liệu máy phân tích',
    calculation: 'Bảng tính / Excel xử lý KQ',
    photo: 'Ảnh chụp / Sắc ký đồ',
    report: 'Báo cáo KQ / CoA',
    request: 'Phiếu YC / ĐKKN',
    other: 'Tài liệu khác'
  };
  const SCAN_MODE_LABELS = {
    sample_folder: 'Theo thư mục mã mẫu',
    recursive: 'Đệ quy tất cả thư mục con',
    top_only: 'Chỉ thư mục cấp 1'
  };
  const EXT_LABELS = {
    pdf: 'PDF',
    excel: 'Excel / CSV',
    image: 'Hình ảnh',
    word: 'Word',
    data: 'Dữ liệu thô / XML / TXT',
    lnk: 'Shortcut (.lnk)',
    other: 'Khác'
  };
  const QA_FLAG_META = {
    broken_link: { label: 'Link .lnk hỏng', cls: 'flag-red' },
    empty_file: { label: 'File rỗng (0 KB)', cls: 'flag-red' },
    modified_after_create: { label: 'Sửa sau ngày tạo >24h', cls: 'flag-amber' },
    draft_suspect: { label: 'Nghi bản nháp/copy', cls: 'flag-amber' },
    duplicate_name: { label: 'Trùng tên giữa nguồn', cls: 'flag-info' }
  };

  let sources = [];
  let items = [];
  let summary = null;
  let lastQuery = '';
  let lastFilterMode = 'all';
  let filteredItems = [];
  let selectedPaths = new Set();
  let activePath = '';
  let hashes = new Map();
  let qaNotes = {};
  let previewObjectUrl = '';
  let previewToken = 0;
  let scanning = false;

  try {
    const savedNotes = JSON.parse(localStorage.getItem(NOTE_STORE_KEY) || '{}');
    if (savedNotes && typeof savedNotes === 'object') qaNotes = savedNotes;
  } catch (_) {}

  const client = typeof BridgeScanClient === 'function' ? new BridgeScanClient('/api/raw-obs', BRIDGE_URL) : null;

  function saveNotes() {
    try { localStorage.setItem(NOTE_STORE_KEY, JSON.stringify(qaNotes)); } catch (_) {}
  }

  function setStatus(msg, isErr = false) {
    const node = el('roStatusText');
    if (!node) return;
    node.textContent = msg || '';
    node.style.color = isErr ? '#b42318' : '#355645';
  }

  async function api(path, body) {
    const opts = body === undefined
      ? {}
      : { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) };
    const r = await fetch(BRIDGE_URL + path, opts);
    const data = await r.json();
    if (!r.ok || !data.ok) throw Error(data.error || 'Lỗi giao tiếp với Bridge.');
    return data;
  }

  function updateSourcesBadge() {
    const enabledCount = sources.filter(s => s.enabled).length;
    el('roSourcesBadge').textContent = `${enabledCount}/${sources.length} nguồn bật`;
  }

  function collectSourcesFromDom() {
    const rows = [...el('roSourcesList').querySelectorAll('tr[data-idx]')];
    return rows.map((tr, i) => {
      const old = sources[i] || {};
      return {
        id: old.id || '',
        enabled: tr.querySelector('.ro-src-en').checked,
        label: tr.querySelector('.ro-src-label').value.trim(),
        path: tr.querySelector('.ro-src-path').value.trim(),
        category: tr.querySelector('.ro-src-cat').value,
        scanMode: tr.querySelector('.ro-src-mode').value
      };
    });
  }

  function renderSources() {
    const tbody = el('roSourcesList');
    tbody.replaceChildren();
    if (!sources.length) {
      const tr = document.createElement('tr');
      tr.innerHTML = '<td colspan="6" style="text-align:center;color:#62786c;padding:12px">Chưa khai báo thư mục nào. Bấm <b>+ Chọn thêm thư mục…</b> để khai báo các kho quan trắc gốc.</td>';
      tbody.append(tr);
      updateSourcesBadge();
      return;
    }
    sources.forEach((src, idx) => {
      const tr = document.createElement('tr');
      tr.dataset.idx = String(idx);
      const catOpts = Object.entries(CATEGORY_LABELS).map(([k, v]) =>
        `<option value="${k}"${src.category === k ? ' selected' : ''}>${esc(v)}</option>`).join('');
      const modeOpts = Object.entries(SCAN_MODE_LABELS).map(([k, v]) =>
        `<option value="${k}"${src.scanMode === k ? ' selected' : ''}>${esc(v)}</option>`).join('');
      tr.innerHTML = `
        <td style="text-align:center"><input type="checkbox" class="ro-src-en"${src.enabled ? ' checked' : ''} title="Bật/tắt nguồn này khi quét"></td>
        <td><input type="text" class="ro-src-label" value="${esc(src.label)}" placeholder="Tên nguồn (vd: Dữ liệu ICP)"></td>
        <td><div class="ro-sources-path-cell"><input type="text" class="ro-src-path" value="${esc(src.path)}" placeholder="\\\\Server\\Share\\Folder"><button type="button" class="btn sm ro-src-browse" title="Chọn thư mục">…</button></div></td>
        <td><select class="ro-src-cat">${catOpts}</select></td>
        <td><select class="ro-src-mode">${modeOpts}</select></td>
        <td style="text-align:center"><button type="button" class="btn sm warn ro-src-del" title="Xóa nguồn">✕</button></td>
      `;
      tr.querySelector('.ro-src-browse').onclick = async () => {
        try {
          const data = await api('/api/browse-folder');
          if (data.path) {
            tr.querySelector('.ro-src-path').value = data.path;
            if (!tr.querySelector('.ro-src-label').value.trim()) {
              tr.querySelector('.ro-src-label').value = data.path.split(/[\\/]/).filter(Boolean).pop() || data.path;
            }
          }
        } catch (e) { setStatus(e.message, true); }
      };
      tr.querySelector('.ro-src-del').onclick = () => {
        sources = collectSourcesFromDom();
        sources.splice(idx, 1);
        renderSources();
        el('roSourcesStatus').textContent = 'Có thay đổi chưa lưu.';
      };
      tbody.append(tr);
    });
    updateSourcesBadge();
  }

  async function loadSources() {
    try {
      const data = await api('/api/raw-obs/sources');
      sources = Array.isArray(data.sources) ? data.sources : [];
      renderSources();
      el('roSourcesStatus').textContent = '';
    } catch (e) {
      el('roSourcesStatus').textContent = e.message;
    }
  }

  async function saveSources() {
    sources = collectSourcesFromDom();
    const data = await api('/api/raw-obs/sources', { sources });
    sources = data.sources || [];
    renderSources();
    el('roSourcesStatus').textContent = `Đã lưu ${sources.length} thư mục nguồn vào cấu hình.`;
    setStatus('Đã lưu danh sách thư mục nguồn quan trắc.');
  }

  function populateFilterDropdowns() {
    const srcSel = el('roFilterSource');
    const prevSrc = srcSel.value;
    srcSel.innerHTML = '<option value="">Tất cả thư mục nguồn</option>';
    const uniqSrc = [...new Map(items.map(i => [i.sourceId, i.sourceLabel])).entries()];
    for (const [id, label] of uniqSrc) srcSel.add(new Option(`${label}`, id));
    if ([...srcSel.options].some(o => o.value === prevSrc)) srcSel.value = prevSrc;

    const catSel = el('roFilterCategory');
    const prevCat = catSel.value;
    catSel.innerHTML = '<option value="">Tất cả loại hồ sơ</option>';
    for (const cat of new Set(items.map(i => i.isoCategory))) {
      catSel.add(new Option(CATEGORY_LABELS[cat] || cat, cat));
    }
    if ([...catSel.options].some(o => o.value === prevCat)) catSel.value = prevCat;

    const extSel = el('roFilterExt');
    const prevExt = extSel.value;
    extSel.innerHTML = '<option value="">Tất cả định dạng</option>';
    for (const ext of new Set(items.map(i => i.extGroup))) {
      extSel.add(new Option(EXT_LABELS[ext] || ext, ext));
    }
    if ([...extSel.options].some(o => o.value === prevExt)) extSel.value = prevExt;
  }

  function renderSummary() {
    const wrap = el('roSummaryWrap');
    const tBtn = el('roToggleSummaryBtn');
    if (!summary) {
      wrap.hidden = true;
      if (tBtn) tBtn.hidden = true;
      return;
    }
    wrap.hidden = false;
    if (tBtn) {
      tBtn.hidden = false;
      tBtn.textContent = '📊 Thu gọn tổng hợp';
    }
    const flags = summary.qaFlags || {};
    const totalWarnings = (flags.brokenLinks || 0) + (flags.emptyFiles || 0) + (flags.draftSuspects || 0) +
      (flags.duplicateNames || 0) + (flags.modifiedAfterCreate || 0);
    const qList = Array.isArray(summary.byQuery) ? summary.byQuery : [];
    const matchedQueries = qList.filter(q => q.count > 0).length;
    const totalKB = summary.totalSizeKB ?? summary.totalSizeKb ?? 0;

    el('roKpiFiles').textContent = String(summary.totalFiles ?? items.length);
    el('roKpiFilesSub').textContent = `Quét ${summary.scannedFiles ?? 0} file / ${summary.elapsedMs ?? 0} ms`;

    const mb = (totalKB / 1024).toFixed(2);
    el('roKpiSize').textContent = `${totalKB} KB`;
    el('roKpiSizeSub').textContent = `≈ ${mb} MB tổng dung lượng`;

    el('roKpiSources').textContent = `${summary.sourcesOnline ?? 0}/${summary.sourcesTotal ?? 0} Online`;
    el('roKpiSourcesCard').classList.toggle('danger', (summary.sourcesOffline || 0) > 0);
    el('roKpiSourcesSub').textContent = summary.sourcesOffline > 0
      ? `⚠ ${summary.sourcesOffline} nguồn lỗi / offline`
      : 'Tất cả nguồn sẵn sàng';

    el('roKpiFlags').textContent = String(totalWarnings);
    el('roKpiFlagsCard').classList.toggle('warn', totalWarnings > 0);
    el('roKpiFlagsSub').textContent = totalWarnings > 0
      ? `${flags.brokenLinks || 0} hỏng · ${flags.emptyFiles || 0} rỗng · ${flags.draftSuspects || 0} nháp · ${flags.duplicateNames || 0} trùng`
      : 'Đạt toàn vẹn cơ bản (ISO 17025)';

    el('roKpiCoverage').textContent = qList.length ? `${matchedQueries}/${qList.length} mã` : '—';
    el('roKpiCoverageCard').classList.toggle('warn', (flags.missingQueries || 0) > 0);
    el('roKpiCoverageSub').textContent = flags.missingQueries > 0
      ? `⚠ ${flags.missingQueries} mã chưa có hồ sơ`
      : '100% mã đã truy xuất có file';

    // Source breakdown chips
    const srcWrap = el('roSourceChips');
    srcWrap.innerHTML = '<span class="ro-chips-title">Theo thư mục:</span>';
    for (const s of (summary.bySource || [])) {
      const btn = document.createElement('button');
      btn.type = 'button';
      const isOff = s.status !== 'online';
      btn.className = 'ro-chip' + (isOff ? ' offline' : '') + (el('roFilterSource').value === s.sourceId ? ' active' : '');
      btn.title = isOff ? (s.error || 'Không truy cập được') : `${s.path} · ${s.scannedFiles} file đã quét`;
      const srcKB = s.totalSizeKB ?? s.totalSizeKb ?? 0;
      btn.textContent = isOff
        ? `⚠ ${s.label}: Offline`
        : `${s.label}: ${s.matchedCount} (${srcKB} KB)` + (s.truncated ? ' [Giới hạn]' : '');
      btn.onclick = () => {
        if (isOff) { setStatus(s.error || `Không mở được ${s.path}`, true); return; }
        el('roFilterSource').value = el('roFilterSource').value === s.sourceId ? '' : s.sourceId;
        applyFilters();
        renderSummary();
      };
      srcWrap.append(btn);
    }

    // Category breakdown chips
    const catWrap = el('roCategoryChips');
    catWrap.innerHTML = '<span class="ro-chips-title">Theo hồ sơ:</span>';
    for (const c of (summary.byCategory || [])) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'ro-chip' + (el('roFilterCategory').value === c.category ? ' active' : '');
      btn.textContent = `${CATEGORY_LABELS[c.category] || c.category}: ${c.count} (${c.totalSizeKB} KB)`;
      btn.onclick = () => {
        el('roFilterCategory').value = el('roFilterCategory').value === c.category ? '' : c.category;
        applyFilters();
        renderSummary();
      };
      catWrap.append(btn);
    }

    // Extension breakdown chips
    const extWrap = el('roExtChips');
    extWrap.innerHTML = '<span class="ro-chips-title">Theo định dạng:</span>';
    for (const e of (summary.byExtension || [])) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'ro-chip' + (el('roFilterExt').value === e.extGroup ? ' active' : '');
      btn.textContent = `${EXT_LABELS[e.extGroup] || e.extGroup}: ${e.count}`;
      btn.onclick = () => {
        el('roFilterExt').value = el('roFilterExt').value === e.extGroup ? '' : e.extGroup;
        applyFilters();
        renderSummary();
      };
      extWrap.append(btn);
    }

    // Per-query completeness matrix
    const matrixBody = el('roMatrixBody');
    matrixBody.replaceChildren();
    for (const q of qList) {
      const tr = document.createElement('tr');
      if (q.count === 0) tr.className = 'ro-row-miss';
      const cats = (q.categories || []).map(c => CATEGORY_LABELS[c] || c).join(', ') || '—';
      const stText = q.count === 0 ? '❌ Thiếu hồ sơ (0 file)' : (q.hasWarning ? '⚠ Có cảnh báo QA' : '✅ Đầy đủ');
      tr.innerHTML = `<td><b>${esc(q.query)}</b></td><td>${q.count}</td><td>${q.totalSizeKB} KB</td><td>${esc(cats)}</td><td>${stText}</td>`;
      matrixBody.append(tr);
    }
    el('roMatrixDetails').open = (flags.missingQueries || 0) > 0;
  }

  function applyFilters() {
    const srcF = el('roFilterSource').value;
    const catF = el('roFilterCategory').value;
    const extF = el('roFilterExt').value;
    const kw = el('roFilterText').value.trim().toLowerCase();
    const dFrom = el('roDateFrom').value ? Date.parse(el('roDateFrom').value + 'T00:00:00') : null;
    const dTo = el('roDateTo').value ? Date.parse(el('roDateTo').value + 'T23:59:59.999') : null;
    const onlyFlag = el('roOnlyFlagged').checked;

    filteredItems = items.filter(item => {
      if (srcF && item.sourceId !== srcF) return false;
      if (catF && item.isoCategory !== catF) return false;
      if (extF && item.extGroup !== extF) return false;
      if (onlyFlag && (!item.qaFlags || !item.qaFlags.length)) return false;
      if (dFrom && item.modifiedMs < dFrom) return false;
      if (dTo && item.modifiedMs > dTo) return false;
      if (kw) {
        const hay = `${item.name} ${item.relPath} ${item.sourceLabel} ${(item.matchedQueries || []).join(' ')}`.toLowerCase();
        if (!hay.includes(kw)) return false;
      }
      return true;
    });

    renderTable();
  }

  function updateSelectionUi() {
    const visibleSelected = filteredItems.filter(i => selectedPaths.has(i.path));
    el('roSelectAll').checked = filteredItems.length > 0 && visibleSelected.length === filteredItems.length;
    el('roSelectionInfo').textContent = `Đang hiển thị ${filteredItems.length}/${items.length} file · Đã chọn ${selectedPaths.size} file`;
    const activeItem = items.find(i => i.path === activePath);
    const hasTargets = selectedPaths.size > 0 || filteredItems.length > 0;
    el('roHashBtn').disabled = !hasTargets;
    el('roExportCsvBtn').disabled = filteredItems.length === 0;
    el('roPrintRegisterBtn').disabled = !summary;
    const targetPdfs = (selectedPaths.size > 0 ? filteredItems.filter(i => selectedPaths.has(i.path)) : filteredItems)
      .filter(i => i.ext === 'pdf' || (i.resolvedName || '').toLowerCase().endsWith('.pdf'));
    el('roSendToMergeBtn').disabled = targetPdfs.length === 0;
    el('roSendToGeminiBtn').disabled = !activeItem;
  }

  function renderTable() {
    const tbody = el('roTableBody');
    tbody.replaceChildren();
    el('roFilteredCount').textContent = `${filteredItems.length} / ${items.length} file`;
    if (!filteredItems.length) {
      const tr = document.createElement('tr');
      tr.innerHTML = '<td colspan="7" style="text-align:center;color:#62786c;padding:24px">Chưa có kết quả phù hợp. Nhập Sample Code / Sample ID ở trên rồi bấm <b>Tìm quan trắc gốc</b>.</td>';
      tbody.append(tr);
      updateSelectionUi();
      return;
    }

    const frag = document.createDocumentFragment();
    for (const item of filteredItems) {
      const tr = document.createElement('tr');
      if (item.path === activePath) tr.className = 'active';
      const flagsHtml = (item.qaFlags || []).map(f => {
        const m = QA_FLAG_META[f] || { label: f, cls: 'flag-info' };
        return `<span class="ro-pill ${m.cls}">${esc(m.label)}</span>`;
      }).join('') || '<span style="color:#145735;font-size:11px">✓ Hợp lệ</span>';
      const hashInfo = hashes.get(item.path);
      const hashHtml = hashInfo?.sha256
        ? `<span class="ro-hash-code" title="Bấm để copy SHA-256 đầy đủ: ${esc(hashInfo.sha256)}">${esc(hashInfo.sha256.slice(0, 12))}…</span>`
        : (hashInfo?.error ? `<span class="ro-pill flag-red" title="${esc(hashInfo.error)}">Lỗi</span>` : '<span style="color:#8a9c91">—</span>');
      const noteMark = qaNotes[item.path] ? ' <span title="Đã có ghi chú QA">📝</span>' : '';

      tr.innerHTML = `
        <td><input type="checkbox" class="ro-row-chk"${selectedPaths.has(item.path) ? ' checked' : ''}></td>
        <td>
          <div class="ro-file-name">${esc(item.name)}${noteMark}</div>
          <div class="ro-rel-path">${esc(item.sourceLabel)} › ${esc(item.relPath)}</div>
          <div style="margin-top:2px"><span class="ro-pill cat">${esc(CATEGORY_LABELS[item.isoCategory] || item.isoCategory)}</span><span class="ro-pill ext">${esc(item.ext ? item.ext.toUpperCase() : 'FILE')}</span>${item.isLnk ? '<span class="ro-pill flag-info">.lnk</span>' : ''}</div>
        </td>
        <td>${item.sizeKB ?? item.sizeKb ?? 0} KB</td>
        <td style="white-space:nowrap"><div>Sửa: ${esc(item.modified)}</div><div style="color:#62786c;font-size:11px">Tạo: ${esc(item.created)}</div></td>
        <td>${flagsHtml}</td>
        <td>${hashHtml}</td>
        <td style="white-space:nowrap"><button type="button" class="btn sm ro-row-open" title="Mở bằng ứng dụng mặc định">Mở</button> <button type="button" class="btn sm ro-row-exp" title="Mở vị trí trong Explorer">Thư mục</button></td>
      `;

      tr.querySelector('.ro-row-chk').onclick = ev => {
        ev.stopPropagation();
        if (ev.target.checked) selectedPaths.add(item.path);
        else selectedPaths.delete(item.path);
        updateSelectionUi();
      };
      const hashBadge = tr.querySelector('.ro-hash-code');
      if (hashBadge) {
        hashBadge.onclick = ev => {
          ev.stopPropagation();
          navigator.clipboard?.writeText(hashInfo.sha256).catch(() => {});
          setStatus(`Đã copy SHA-256 của ${item.name}: ${hashInfo.sha256}`);
        };
      }
      tr.querySelector('.ro-row-open').onclick = ev => {
        ev.stopPropagation();
        api('/api/open', { path: item.path }).catch(e => setStatus(e.message, true));
      };
      tr.querySelector('.ro-row-exp').onclick = ev => {
        ev.stopPropagation();
        api('/api/explorer', { path: item.path }).catch(e => setStatus(e.message, true));
      };
      tr.onclick = () => previewItem(item);
      frag.append(tr);
    }
    tbody.append(frag);
    updateSelectionUi();
  }

  function clearPreviewObject() {
    if (previewObjectUrl) {
      URL.revokeObjectURL(previewObjectUrl);
      previewObjectUrl = '';
    }
  }

  async function previewItem(item) {
    activePath = item.path;
    renderTable();
    const tok = ++previewToken;
    clearPreviewObject();

    el('roPreviewTitle').textContent = item.isLnk && item.resolvedName
      ? `${item.name} → ${item.resolvedName}`
      : item.name;
    el('roOpenNativeBtn').disabled = item.brokenLink;
    el('roExplorerBtn').disabled = false;

    const metaBox = el('roMetaBox');
    metaBox.hidden = false;
    const hInfo = hashes.get(item.path);
    el('roMetaGrid').innerHTML = `
      <div><b>Nguồn:</b> ${esc(item.sourceLabel)} (${esc(CATEGORY_LABELS[item.isoCategory] || item.isoCategory)})</div>
      <div><b>Khớp truy vấn:</b> ${esc((item.matchedQueries || []).join(', ') || '—')} (${esc(item.matchIn)})</div>
      <div><b>Tạo lúc:</b> ${esc(item.created)} · <b>Sửa lúc:</b> ${esc(item.modified)}</div>
      <div><b>Thuộc tính:</b> ${item.sizeKB ?? item.sizeKb ?? 0} KB · ${item.readonly ? 'Chỉ đọc (NTFS)' : 'Ghi chú chỉ đọc'} · <b>SHA-256:</b> ${hInfo?.sha256 ? esc(hInfo.sha256.slice(0, 16) + '…') : 'Chưa tính'}</div>
      <div style="grid-column:1/-1;word-break:break-all"><b>Đường dẫn gốc:</b> ${esc(item.isLnk && item.resolvedPath ? item.resolvedPath : item.path)}</div>
    `;
    el('roQaNoteInput').value = qaNotes[item.path] || '';
    el('roSaveNoteBtn').onclick = () => {
      const note = el('roQaNoteInput').value.trim();
      if (note) qaNotes[item.path] = note;
      else delete qaNotes[item.path];
      saveNotes();
      renderTable();
      setStatus(`Đã lưu ghi chú QA cho ${item.name}.`);
    };

    const body = el('roPreviewBody');
    if (item.brokenLink) {
      body.innerHTML = '<div class="ro-preview-empty" style="color:#b42318">⚠ Shortcut <code>.lnk</code> bị hỏng hoặc file đích trên mạng không tồn tại.</div>';
      return;
    }
    body.innerHTML = '<div class="ro-preview-empty"><span class="spinner"></span> Đang tải bản xem trước chỉ đọc…</div>';

    try {
      const res = await fetch(`${BRIDGE_URL}/api/file?path=${encodeURIComponent(item.path)}&resolveLnk=1`);
      if (tok !== previewToken) return;
      if (!res.ok) {
        let msg = 'Không đọc được nội dung file.';
        try { const j = await res.json(); if (j.error) msg = j.error; } catch (_) {}
        body.innerHTML = `<div class="ro-preview-empty" style="color:#b42318">${esc(msg)}</div>`;
        return;
      }
      const rName = decodeURIComponent(res.headers.get('X-Resolved-Name') || '') || item.resolvedName || item.name;
      const blob = await res.blob();
      if (tok !== previewToken) return;
      body.replaceChildren();

      if (/\.pdf$/i.test(rName)) {
        previewObjectUrl = URL.createObjectURL(blob.slice(0, blob.size, 'application/pdf'));
        const frame = document.createElement('iframe');
        frame.src = previewObjectUrl;
        frame.title = rName;
        body.append(frame);
        return;
      }
      if (/\.(png|jpe?g|gif|webp|bmp)$/i.test(rName)) {
        previewObjectUrl = URL.createObjectURL(blob);
        const img = document.createElement('img');
        img.src = previewObjectUrl;
        img.alt = rName;
        body.append(img);
        return;
      }
      if (/\.(txt|log|csv|tsv|json|xml|md|ini|yaml|yml|html|css|js|sql)$/i.test(rName)) {
        const text = await blob.slice(0, 512 * 1024).text();
        if (tok !== previewToken) return;
        const pre = document.createElement('pre');
        pre.textContent = text;
        body.append(pre);
        return;
      }
      if (/\.(xlsx|xls|xlsm|xlsb|ods)$/i.test(rName) && typeof ensureXlsxLoaded === 'function') {
        if (blob.size > 25 * 1024 * 1024) {
          body.innerHTML = '<div class="ro-preview-empty">File bảng tính lớn hơn 25 MB. Bấm <b>Mở ứng dụng</b> để xem bằng Excel.</div>';
          return;
        }
        await ensureXlsxLoaded();
        const book = XLSX.read(await blob.arrayBuffer(), { type: 'array', sheetRows: 250 });
        if (tok !== previewToken) return;
        const sheets = book.SheetNames.filter((n, i) => !book.Workbook?.Sheets?.[i]?.Hidden);
        if (!sheets.length) {
          body.innerHTML = '<div class="ro-preview-empty">Workbook không có sheet hiển thị.</div>';
          return;
        }
        const tabRow = document.createElement('div');
        tabRow.className = 'ro-excel-tabs';
        const tblWrap = document.createElement('div');
        tblWrap.className = 'ro-excel-table-wrap';
        const renderSheet = sName => {
          [...tabRow.children].forEach(b => b.classList.toggle('primary', b.dataset.sheet === sName));
          tblWrap.innerHTML = XLSX.utils.sheet_to_html(book.Sheets[sName] || {});
        };
        sheets.forEach(sName => {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.className = 'btn sm';
          btn.dataset.sheet = sName;
          btn.textContent = sName;
          btn.onclick = () => renderSheet(sName);
          tabRow.append(btn);
        });
        body.append(tabRow, tblWrap);
        renderSheet(sheets[0]);
        return;
      }
      body.innerHTML = `<div class="ro-preview-empty">Định dạng <b>.${esc(item.ext || 'file')}</b> không xem trực tiếp trên trình duyệt.<br>Bấm <b>Mở ứng dụng</b> ở góc trên để mở an toàn.</div>`;
    } catch (e) {
      if (tok === previewToken) {
        body.innerHTML = `<div class="ro-preview-empty" style="color:#b42318">Lỗi xem trước: ${esc(e.message)}</div>`;
      }
    }
  }

  async function runScan() {
    if (!client) return;
    const query = el('roQueryInput').value.trim();
    if (!query) {
      setStatus('Nhập ít nhất một Sample Code hoặc Sample ID trước khi tìm.', true);
      el('roQueryInput').focus();
      return;
    }
    lastQuery = query;
    lastFilterMode = el('roFilterMode').value;
    items = [];
    summary = null;
    filteredItems = [];
    selectedPaths.clear();
    hashes.clear();
    activePath = '';
    clearPreviewObject();
    el('roMetaBox').hidden = true;
    el('roPreviewTitle').textContent = 'Chưa chọn hồ sơ';
    el('roPreviewBody').innerHTML = '<div class="ro-preview-empty">Chọn một file ở danh sách bên trái để xem nội dung gốc (PDF, Excel, hình ảnh, log/CSV) ở chế độ <b>chỉ đọc</b>.</div>';
    renderSummary();
    renderTable();

    scanning = true;
    el('roScanBtn').disabled = true;
    el('roStopBtn').hidden = false;
    el('roProgressText').textContent = 'Đang khởi tạo quét đa thư mục…';
    setStatus('Đang quét các thư mục nguồn quan trắc…');

    try {
      const res = await client.run({
        query,
        filterMode: lastFilterMode,
        flexibleSeparators: el('roFlexSep').checked,
        includeTempFiles: el('roIncludeTemp').checked
      }, page => {
        if (page.progress?.label) el('roProgressText').textContent = page.progress.label;
        for (const ev of (page.events || [])) {
          if (ev.kind === 'append' && Array.isArray(ev.items)) {
            items.push(...ev.items);
          }
        }
        if (page.events?.length) {
          populateFilterDropdowns();
          applyFilters();
        }
      });
      if (res && res.ok) {
        items = Array.isArray(res.items) ? res.items : items;
        summary = res.summary || null;
        populateFilterDropdowns();
        applyFilters();
        renderSummary();
        el('roProgressText').textContent = `Hoàn tất: ${items.length} file trong ${summary?.elapsedMs ?? 0} ms`;
        setStatus(`Đã tổng hợp ${items.length} hồ sơ quan trắc từ ${summary?.sourcesOnline ?? 0}/${summary?.sourcesTotal ?? 0} nguồn.`);
      } else if (res && !res.cancelled) {
        el('roProgressText').textContent = res.error || 'Quét thất bại.';
        setStatus(res.error || 'Không quét được thư mục quan trắc.', true);
      }
    } catch (e) {
      el('roProgressText').textContent = e.message;
      setStatus(e.message, true);
    } finally {
      scanning = false;
      el('roScanBtn').disabled = false;
      el('roStopBtn').hidden = true;
    }
  }

  async function computeHashes() {
    const targets = selectedPaths.size > 0
      ? filteredItems.filter(i => selectedPaths.has(i.path))
      : filteredItems;
    if (!targets.length) return;
    el('roHashBtn').disabled = true;
    setStatus(`Đang tính SHA-256 cho ${targets.length} file…`);
    try {
      const data = await api('/api/raw-obs/hash', { paths: targets.map(t => t.path) });
      for (const r of (data.results || [])) hashes.set(r.path, r);
      renderTable();
      const activeItem = items.find(i => i.path === activePath);
      if (activeItem) {
        const hInfo = hashes.get(activeItem.path);
        const grid = el('roMetaGrid');
        if (grid && hInfo?.sha256) {
          grid.innerHTML = grid.innerHTML.replace(/Chưa tính/, esc(hInfo.sha256.slice(0, 16) + '…'));
        }
      }
      setStatus(`Đã tính xong SHA-256 lúc ${data.hashedAt || ''} cho ${targets.length} file.`);
    } catch (e) {
      setStatus(e.message, true);
    } finally {
      updateSelectionUi();
    }
  }

  function exportCsv() {
    if (!filteredItems.length) return;
    const cols = [
      'SampleMatch', 'FileName', 'SourceLabel', 'IsoCategory', 'Ext',
      'SizeKB', 'CreatedAt', 'ModifiedAt', 'QaFlags', 'Sha256', 'QaNote', 'Path', 'ResolvedPath'
    ];
    const safeCell = v => {
      let s = String(v ?? '');
      if (/^[=+\-@\t\r]/.test(s)) s = "'" + s;
      return '"' + s.replace(/"/g, '""') + '"';
    };
    const rows = filteredItems.map(i => [
      (i.matchedQueries || []).join('; '),
      i.name,
      i.sourceLabel,
      CATEGORY_LABELS[i.isoCategory] || i.isoCategory,
      i.ext,
      i.sizeKB ?? i.sizeKb ?? 0,
      i.created,
      i.modified,
      (i.qaFlags || []).map(f => QA_FLAG_META[f]?.label || f).join('; '),
      hashes.get(i.path)?.sha256 || '',
      qaNotes[i.path] || '',
      i.path,
      i.resolvedPath || ''
    ]);
    const csv = '\uFEFF' + [cols, ...rows].map(r => r.map(safeCell).join(',')).join('\r\n');
    const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `RawObs_ISO17025_${new Date().toISOString().slice(0, 10)}.csv`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    setStatus(`Đã xuất CSV kiểm kê (${filteredItems.length} dòng).`);
  }

  let lastPrintHtml = '';

  function printRegister() {
    if (!summary) return;
    const srcRows = (summary.bySource || []).map(s => `
      <tr>
        <td>${esc(s.label)}</td><td>${esc(CATEGORY_LABELS[s.category] || s.category)}</td>
        <td><code>${esc(s.path)}</code></td><td>${s.status === 'online' ? 'Online' : 'OFFLINE'}</td>
        <td>${s.matchedCount}</td><td>${s.totalSizeKB ?? s.totalSizeKb ?? 0} KB</td>
      </tr>`).join('');
    const fileRows = filteredItems.map((i, idx) => `
      <tr>
        <td>${idx + 1}</td>
        <td><b>${esc(i.name)}</b><br><small>${esc(i.relPath)}</small></td>
        <td>${esc(i.sourceLabel)}</td>
        <td>${esc((i.matchedQueries || []).join(', '))}</td>
        <td>${i.sizeKB ?? i.sizeKb ?? 0} KB</td>
        <td>${esc(i.modified)}</td>
        <td>${esc((i.qaFlags || []).map(f => QA_FLAG_META[f]?.label || f).join('; ') || 'Hợp lệ')}</td>
        <td><code>${esc(hashes.get(i.path)?.sha256 || 'Chưa tính')}</code></td>
        <td>${esc(qaNotes[i.path] || '')}</td>
      </tr>`).join('');
    const docHtml = `<!doctype html><html lang="vi"><head><meta charset="utf-8"><title>Biên bản Kiểm kê Hồ sơ Quan trắc Gốc (ISO/IEC 17025 §7.5)</title>
      <style>
        body{font:12px/1.45 'Segoe UI',sans-serif;color:#111;margin:20px}
        h1{font-size:17px;margin:0 0 4px;color:#145735} h2{font-size:13px;margin:14px 0 6px;color:#145735}
        .meta{background:#f5f8f6;border:1px solid #cbd9d1;padding:10px;border-radius:6px;margin-bottom:12px}
        table{width:100%;border-collapse:collapse;font-size:11px;margin-bottom:12px}
        th,td{border:1px solid #bbb;padding:4px 6px;text-align:left;vertical-align:top;word-break:break-word}
        th{background:#eef4f0}
        .sign-grid{display:grid;grid-template-columns:1fr 1fr;gap:40px;margin-top:26px;text-align:center}
        @media print{body{margin:8mm}}
      </style></head><body>
      <div>
        <h1>BIÊN BẢN TRUY XUẤT &amp; KIỂM KÊ HỒ SƠ QUAN TRẮC GỐC (ISO/IEC 17025 §7.5)</h1>
        <div>Tentamus Vietnam · Tentamus Lab Assistant</div>
      </div>
      <div class="meta">
        <b>Truy vấn:</b> ${esc(lastQuery)} (Chế độ: ${esc(lastFilterMode)}) ·
        <b>Thời điểm truy xuất:</b> ${esc(summary.checkedAt || '')} ·
        <b>Tổng file hiển thị / tìm thấy:</b> ${filteredItems.length} / ${summary.totalFiles} (${summary.totalSizeKB ?? 0} KB) ·
        <b>Nguồn Online:</b> ${summary.sourcesOnline}/${summary.sourcesTotal}
      </div>
      <h2>1. Tình trạng các thư mục nguồn</h2>
      <table><thead><tr><th>Nguồn</th><th>Phân loại ISO</th><th>Đường dẫn</th><th>Trạng thái</th><th>Số file</th><th>Dung lượng</th></tr></thead><tbody>${srcRows}</tbody></table>
      <h2>2. Bảng kê chi tiết hồ sơ kỹ thuật</h2>
      <table><thead><tr><th>#</th><th>Tên file &amp; đường dẫn</th><th>Nguồn</th><th>Mã mẫu khớp</th><th>Cỡ</th><th>Sửa đổi</th><th>Cảnh báo QA</th><th>SHA-256</th><th>Ghi chú QA</th></tr></thead><tbody>${fileRows}</tbody></table>
      <div class="sign-grid">
        <div><b>Người lập bảng / Nhân viên CS–Lab</b><br><i>(Ký, ghi rõ họ tên &amp; ngày)</i><br><br><br></div>
        <div><b>Kiểm soát Chất lượng (QA)</b><br><i>(Ký xác nhận toàn vẹn hồ sơ)</i><br><br><br></div>
      </div>
      </body></html>`;
    lastPrintHtml = docHtml;
    const dlg = el('roPrintDialog');
    const frame = el('roPrintFrame');
    if (dlg && frame) {
      frame.srcdoc = docHtml;
      dlg.showModal();
      setStatus('Đã mở bản xem trước Biên bản kiểm kê ISO 17025.');
    }
  }

  function wire() {
    if (!el('tab-rawobs')) return;

    el('roToggleSources').onclick = () => {
      const p = el('roSourcesPanel');
      p.hidden = !p.hidden;
    };
    const toggleSumBtn = el('roToggleSummaryBtn');
    if (toggleSumBtn) {
      toggleSumBtn.onclick = () => {
        const w = el('roSummaryWrap');
        if (!w || !summary) return;
        w.hidden = !w.hidden;
        toggleSumBtn.textContent = w.hidden ? '📊 Hiện tổng hợp' : '📊 Thu gọn tổng hợp';
      };
    }
    const wideBtn = el('roWidePreviewBtn');
    if (wideBtn) {
      wideBtn.onclick = () => {
        const wide = el('tab-rawobs')?.classList.toggle('ro-wide-preview');
        wideBtn.textContent = wide ? '⤡ Hiện danh sách' : '⤢ Phóng rộng';
      };
    }
    const printNowBtn = el('roPrintNowBtn');
    if (printNowBtn) {
      printNowBtn.onclick = () => {
        const frame = el('roPrintFrame');
        try {
          frame?.contentWindow?.focus();
          frame?.contentWindow?.print();
        } catch (e) { setStatus('Không mở được hộp thoại in: ' + e.message, true); }
      };
    }
    const dlHtmlBtn = el('roDownloadHtmlBtn');
    if (dlHtmlBtn) {
      dlHtmlBtn.onclick = () => {
        if (!lastPrintHtml) return;
        const url = URL.createObjectURL(new Blob([lastPrintHtml], { type: 'text/html;charset=utf-8' }));
        const a = document.createElement('a');
        a.href = url;
        a.download = `BienBan_QuanTracGoc_ISO17025_${new Date().toISOString().slice(0, 10)}.html`;
        a.click();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
      };
    }
    const printCloseBtn = el('roPrintCloseBtn');
    if (printCloseBtn) {
      printCloseBtn.onclick = () => el('roPrintDialog')?.close();
    }
    el('roAddSourceBtn').onclick = () => {
      sources = collectSourcesFromDom();
      sources.push({ id: '', label: '', path: '', category: 'raw_record', scanMode: 'recursive', enabled: true });
      renderSources();
      el('roSourcesStatus').textContent = 'Đã thêm dòng mới. Chọn đường dẫn rồi bấm Lưu thư mục nguồn.';
    };
    el('roBrowseAddBtn').onclick = async () => {
      try {
        const data = await api('/api/browse-folder');
        if (!data.path) return;
        sources = collectSourcesFromDom();
        const label = data.path.split(/[\\/]/).filter(Boolean).pop() || data.path;
        sources.push({ id: '', label, path: data.path, category: 'raw_record', scanMode: 'recursive', enabled: true });
        renderSources();
        el('roSourcesStatus').textContent = 'Đã thêm thư mục. Bấm Lưu thư mục nguồn để ghi nhớ.';
      } catch (e) { setStatus(e.message, true); }
    };
    el('roSaveSourcesBtn').onclick = () => saveSources().catch(e => {
      el('roSourcesStatus').textContent = e.message;
      setStatus(e.message, true);
    });

    el('roFromAritoBtn').onclick = () => {
      const active = typeof window.__getActiveSampleCode === 'function' ? window.__getActiveSampleCode() : '';
      if (!active) { setStatus('Chưa có mã mẫu nào đang chọn từ tab Hồ sơ hoặc Arito.', true); return; }
      el('roQueryInput').value = active;
      runScan();
    };
    el('roQueryInput').onkeydown = e => { if (e.key === 'Enter') runScan(); };
    el('roScanBtn').onclick = runScan;
    el('roStopBtn').onclick = () => { client?.cancel(); setStatus('Đã dừng lượt quét quan trắc gốc.'); };

    for (const id of ['roFilterSource', 'roFilterCategory', 'roFilterExt', 'roDateFrom', 'roDateTo', 'roOnlyFlagged']) {
      el(id).onchange = () => { applyFilters(); renderSummary(); };
    }
    el('roFilterText').oninput = applyFilters;
    el('roClearFilterBtn').onclick = () => {
      el('roFilterSource').value = '';
      el('roFilterCategory').value = '';
      el('roFilterExt').value = '';
      el('roFilterText').value = '';
      el('roDateFrom').value = '';
      el('roDateTo').value = '';
      el('roOnlyFlagged').checked = false;
      applyFilters();
      renderSummary();
    };

    el('roSelectAll').onchange = e => {
      if (e.target.checked) filteredItems.forEach(i => selectedPaths.add(i.path));
      else filteredItems.forEach(i => selectedPaths.delete(i.path));
      renderTable();
    };

    el('roOpenNativeBtn').onclick = () => {
      if (activePath) api('/api/open', { path: activePath }).catch(e => setStatus(e.message, true));
    };
    el('roExplorerBtn').onclick = () => {
      if (activePath) api('/api/explorer', { path: activePath }).catch(e => setStatus(e.message, true));
    };

    el('roHashBtn').onclick = computeHashes;
    el('roExportCsvBtn').onclick = exportCsv;
    el('roPrintRegisterBtn').onclick = printRegister;
    el('roSendToMergeBtn').onclick = () => {
      const pdfs = (selectedPaths.size > 0 ? filteredItems.filter(i => selectedPaths.has(i.path)) : filteredItems)
        .filter(i => i.ext === 'pdf' || (i.resolvedName || '').toLowerCase().endsWith('.pdf'))
        .map(i => (i.isLnk && i.resolvedPath ? i.resolvedPath : i.path));
      if (!pdfs.length) { setStatus('Không có file PDF nào được chọn.', true); return; }
      if (typeof window.__mergeAddFilesAndOpen === 'function') window.__mergeAddFilesAndOpen(pdfs);
    };
    el('roSendToGeminiBtn').onclick = () => {
      const activeItem = items.find(i => i.path === activePath);
      if (!activeItem) return;
      const target = activeItem.isLnk && activeItem.resolvedPath ? activeItem.resolvedPath : activeItem.path;
      if (typeof window.__sendFileToGemini === 'function') {
        window.__sendFileToGemini(target, activeItem.resolvedName || activeItem.name);
      }
    };

    loadSources();
    window.addEventListener('tentamus-config-changed', loadSources);
    window.TentamusRawObs = {
      reloadSources: loadSources,
      openWithQuery: q => {
        if (q) el('roQueryInput').value = q;
        document.querySelector('.tab-btn[data-tab="rawobs"]')?.click();
        if (q) runScan();
      }
    };
  }

  wire();
})();
