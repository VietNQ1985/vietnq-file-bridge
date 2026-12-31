(function () {
  if (window.__vietnqAritoHookLoaded) return;
  window.__vietnqAritoHookLoaded = true;

  const BRIDGE_ORIGIN = 'http://127.0.0.1:47892';
  let activeDir = null;
  let dialog = null;
  let iframeEl = null;
  let iframeReady = false;
  let pendingPayload = null;

  function findActiveSampleDir() {
    const $ = window.jQuery || window.$;
    if (!$ || !$.fn || !$.fn.fdir) return null;

    // Arito gắn fdir trên các container <div id="DIR_..._Grid" class="dir"> và bảng <table id="TABLE_...">
    const candidates = document.querySelectorAll('div.dir[id^="DIR_"], .dir, [id^="TABLE_"], .quick-toolbar');
    const seen = new Set();
    let best = null;

    for (let i = 0; i < candidates.length; i++) {
      const el = candidates[i];
      if (el.offsetParent === null) continue;
      let p = null;
      try {
        p = $(el).fdir();
      } catch (_) {}
      if (!p || seen.has(p)) continue;
      seen.add(p);

      try {
        const g = p.grid && p.grid(0);
        const cols = g && g.data && g.data.obj && g.data.obj.ColumnNames;
        if (Array.isArray(cols) && cols.indexOf('sample_code') !== -1) {
          best = p;
          const ctrl = String((p.options && p.options.controller) || '').toLowerCase();
          if (ctrl.indexOf('zcnkqkn') !== -1) return p;
        }
      } catch (_) {}
    }
    return best;
  }

  function collectGridPayload(p) {
    const g = p.grid(0);
    const dt = g.data;
    const cols = (dt && dt.obj && dt.obj.ColumnNames) || [];
    const r = (typeof g._currRow === 'number' && g._currRow >= 0) ? g._currRow : 0;

    let code = '';
    try { code = String(p.valGrid(r, 'sample_code', 0) || '').trim(); } catch (_) {}

    let rowInfo = null;
    if (r >= 0) {
      rowInfo = {};
      const flds = ['sample_code', 'ten_mau', 'ma_param', 'ten_param', 'ket_qua', 'bd_ket_qua', 'kq_ghi_nhan', 'kq_text', 'ten_unit', 'don_vi', 'lod', 'loq', 'giao_thuc', 'ten_phuong_phap', 'ten_std', 'ghi_chu_lab', 'ghi_chu'];
      for (let k = 0; k < flds.length; k++) {
        try {
          const fv = p.valGrid(r, flds[k], 0);
          if (fv !== undefined && fv !== null && String(fv).trim() !== '') rowInfo[flds[k]] = String(fv).trim();
        } catch (_) {}
      }
    }

    const canAutoFill = cols.indexOf('kq_ghi_nhan') !== -1 &&
      cols.indexOf('xid') !== -1 &&
      !!(p.options && Array.isArray(p.options.inputFields));

    const gridCodes = [];
    const seen = {};
    const gridRows = [];
    const totalRows = dt && dt.count ? dt.count() : 0;
    for (let i = 0; i < totalRows; i++) {
      let sc = '';
      try { sc = String(p.valGrid(i, 'sample_code', 0) || '').trim(); } catch (_) {}
      if (sc && !seen[sc]) { seen[sc] = true; gridCodes.push(sc); }
      try {
        const st = Number(p.valGrid(i, 'status', 0) || 0);
        const optional = keys => {
          for (const key of keys) if (cols.includes(key)) {
            try { const value = String(p.valGrid(i,key,0) || '').trim(); if(value) return value; } catch (_) {}
          }
          return '';
        };
        gridRows.push({
          department: optional(['ma_bp','ma_bo_phan','ma_lab','ma_bophan','ten_bp','ten_bo_phan','department']),
          method_code: optional(['ma_phuong_phap','ma_pp','ma_method','method_code']),
          xid: canAutoFill ? p.valGrid(i, 'xid', 0) : i,
          sample_code: sc,
          ten_param: String(p.valGrid(i, 'ten_param', 0) || '').trim(),
          ma_param: String(p.valGrid(i, 'ma_param', 0) || '').trim(),
          kq_ghi_nhan: String((p.valGrid(i, 'kq_ghi_nhan', 0) != null ? p.valGrid(i, 'kq_ghi_nhan', 0) : p.valGrid(i, 'ket_qua', 0)) || '').trim(),
          kq_text: String(p.valGrid(i, 'kq_text', 0) || '').trim(),
          bd_ket_qua: String(p.valGrid(i, 'bd_ket_qua', 0) || '').trim(),
          ten_unit: String((p.valGrid(i, 'ten_unit', 0) != null ? p.valGrid(i, 'ten_unit', 0) : p.valGrid(i, 'don_vi', 0)) || '').trim(),
          giao_thuc: String((p.valGrid(i, 'giao_thuc', 0) != null ? p.valGrid(i, 'giao_thuc', 0) : p.valGrid(i, 'ten_phuong_phap', 0)) || '').trim(),
          lod: String(p.valGrid(i, 'lod', 0) || '').trim(),
          loq: String(p.valGrid(i, 'loq', 0) || '').trim(),
          status: st,
          editable: canAutoFill && [0, 1, 8, 9].indexOf(st) !== -1
        });
      } catch (_) {}
    }

    return {
      type: 'vietnq_select_sample',
      code,
      gridCodes,
      rowInfo,
      gridRows,
      canAutoFill
    };
  }

  function applyResultsToArito(p, updates) {
    return new Promise((resolve, reject) => {
      try {
        const g = p.grid(0);
        const dt = g.data;
        const inputFields = p.options.inputFields;
        const changedXids = [];

        for (let i = 0; i < updates.length; i++) {
          const u = updates[i];
          const matched = dt.findRow("[xid] == '" + u.xid + "'");
          if (!matched || !matched.length) continue;
          const rIdx = matched[0];
          const st = Number(p.valGrid(rIdx, 'status', 0) || 0);
          if ([0, 1, 8, 9].indexOf(st) === -1) continue;

          let didEdit = false;
          if (u.kq_ghi_nhan !== undefined && u.kq_ghi_nhan !== '') {
            const rawVal = String(u.kq_ghi_nhan).trim();
            const numVal = (rawVal !== '' && !isNaN(rawVal)) ? rawVal : 0;
            p.valGrid(rIdx, ['kq_ghi_nhan', 'kq_lab', 'ket_qua'], 0, [rawVal, numVal, numVal]);
            didEdit = true;
          }
          if (u.kq_text !== undefined && u.kq_text !== '') {
            p.valGrid(rIdx, 'kq_text', 0, String(u.kq_text).trim());
            didEdit = true;
          }
          if (didEdit) changedXids.push(u.xid);
        }

        if (!changedXids.length) {
          resolve({ updated: 0, message: 'Không có dòng hợp lệ (hoặc dòng đã duyệt/khóa).' });
          return;
        }

        const cond = changedXids.map(id => '[xid] == ' + id).join(' || ');
        const tdt = dt.clone(inputFields, cond);
        p.request('Save', 'GetTable', [
          ['#tbl', 'T', tdt.sqlval()],
          ['send_yn', 'I', 0],
          ['gui_duyet_yn', 'I', 0]
        ], function (pp, d) {
          try {
            const DataTableCtor = window.DataTable;
            if (DataTableCtor) {
              const resDt = new DataTableCtor(d);
              resDt.removeRow('[xid] == 0');
              for (let j = 0; j < resDt.count(); j++) {
                const mr = dt.findRow("[xid] == '" + resDt.val(j, 'xid') + "'");
                if (mr && mr.length) {
                  p.valGrid(mr[0], ['gui_duyet_yn', 'bd_ket_qua', 'ket_qua'], 0, [
                    resDt.val(j, 'gui_duyet_yn'),
                    resDt.val(j, 'bd_ket_qua'),
                    resDt.val(j, 'ket_qua')
                  ]);
                }
              }
            }
          } catch (_) {}
          resolve({ updated: changedXids.length, message: 'Đã điền & lưu thành công ' + changedXids.length + ' dòng lên Arito!' });
        });
      } catch (err) {
        reject(err);
      }
    });
  }

  function ensureDialog() {
    if (dialog && dialog.isConnected) return dialog;
    dialog = document.createElement('dialog');
    dialog.id = 'vietnqExtDialog';
    dialog.style.cssText = 'box-sizing:border-box;position:fixed;inset:1vh auto auto 1vw;margin:0;width:98vw;height:98vh;max-width:100vw;max-height:100vh;padding:0;border:1px solid #aabcca;border-radius:8px;background:#174a75;resize:both;overflow:hidden;z-index:999999';

    const bar = document.createElement('div');
    bar.style.cssText = 'height:30px;display:flex;justify-content:space-between;align-items:center;padding:0 8px;cursor:move;touch-action:none;color:#fff;font:600 12.5px Segoe UI,sans-serif';
    const title = document.createElement('span');
    title.textContent = 'Tentamus Lab Assistant (Extension · 127.0.0.1:47892)';

    const btnWrap = document.createElement('div');
    btnWrap.style.cssText = 'display:flex;gap:6px;align-items:center';
    const btnCss = 'padding:2px 10px;font-size:12px;color:#fff;background:transparent;border:1px solid #adcadf;border-radius:4px;cursor:pointer';
    const maximize = document.createElement('button');
    maximize.type = 'button';
    maximize.textContent = 'Phóng to';
    maximize.style.cssText = btnCss;
    const close = document.createElement('button');
    close.type = 'button';
    close.textContent = 'Đóng';
    close.style.cssText = btnCss;
    close.onclick = () => dialog.close();

    let normal = null;
    maximize.onclick = () => {
      if (!normal) {
        normal = dialog.style.cssText;
        Object.assign(dialog.style, { left: '0', top: '0', width: '100vw', height: '100vh', resize: 'none' });
      } else {
        dialog.style.cssText = normal;
        normal = null;
      }
      maximize.textContent = normal ? 'Khôi phục' : 'Phóng to';
    };

    bar.onpointerdown = e => {
      if (normal || e.target !== bar || e.button !== 0) return;
      const box = dialog.getBoundingClientRect(), dx = e.clientX - box.left, dy = e.clientY - box.top;
      bar.setPointerCapture(e.pointerId);
      bar.onpointermove = ev => {
        dialog.style.left = Math.max(0, Math.min(innerWidth - 100, ev.clientX - dx)) + 'px';
        dialog.style.top = Math.max(0, Math.min(innerHeight - 40, ev.clientY - dy)) + 'px';
      };
      bar.onlostpointercapture = () => { bar.onpointermove = null; };
    };

    iframeEl = document.createElement('iframe');
    iframeEl.title = 'Tentamus Lab Assistant';
    iframeEl.style.cssText = 'display:block;width:100%;height:calc(100% - 30px);border:0;background:#f3f6fa';
    iframeEl.src = BRIDGE_ORIGIN + '/';

    btnWrap.append(maximize, close);
    bar.append(title, btnWrap);
    dialog.append(bar, iframeEl);
    document.body.appendChild(dialog);
    return dialog;
  }

  function openTool() {
    activeDir = findActiveSampleDir();
    const dlg = ensureDialog();
    const payload = activeDir ? collectGridPayload(activeDir) : {
      type: 'vietnq_select_sample',
      code: '',
      gridCodes: [],
      rowInfo: null,
      gridRows: [],
      canAutoFill: false
    };
    pendingPayload = payload;
    if (!dlg.open) dlg.showModal();
    if (iframeReady && iframeEl && iframeEl.contentWindow) {
      iframeEl.contentWindow.postMessage(payload, BRIDGE_ORIGIN);
    } else if (iframeEl) {
      iframeReady = false;
      iframeEl.src = BRIDGE_ORIGIN + '/?v=' + Date.now();
    }
  }

  window.addEventListener('message', ev => {
    if (ev.origin !== BRIDGE_ORIGIN) return;
    const msg = ev.data;
    if (!msg || typeof msg !== 'object') return;
    if (msg.type === 'vietnq_ready') {
      iframeReady = true;
      if (pendingPayload && iframeEl && iframeEl.contentWindow) {
        iframeEl.contentWindow.postMessage(pendingPayload, BRIDGE_ORIGIN);
      }
    } else if (msg.type === 'vietnq_apply_results' && msg.reqId) {
      if (!activeDir) {
        ev.source.postMessage({ type: 'vietnq_apply_results_done', reqId: msg.reqId, ok: false, error: 'Không tìm thấy lưới Arito đang mở.' }, BRIDGE_ORIGIN);
        return;
      }
      applyResultsToArito(activeDir, msg.updates || []).then(res => {
        ev.source.postMessage({ type: 'vietnq_apply_results_done', reqId: msg.reqId, ok: true, updated: res.updated, message: res.message }, BRIDGE_ORIGIN);
      }).catch(err => {
        ev.source.postMessage({ type: 'vietnq_apply_results_done', reqId: msg.reqId, ok: false, error: err && err.message ? err.message : String(err) }, BRIDGE_ORIGIN);
      });
    }
  });

  // Thanh nút nổi gọn gàng ở góc dưới phải (chỉ hiện khi đang ở màn hình Arito có cột sample_code)
  const fabWrap = document.createElement('div');
  fabWrap.id = 'vietnqFloatingBtn';
  fabWrap.style.cssText = 'position:fixed;right:16px;bottom:16px;z-index:99990;display:none;align-items:center;gap:6px';

  const fab = document.createElement('button');
  fab.type = 'button';
  fab.textContent = '🌿 Tentamus Lab AI';
  fab.title = 'Mở Popup Tentamus Lab Assistant (© VietNQ · Phím tắt: Alt+Q)';
  fab.style.cssText = 'padding:8px 13px;border-radius:20px;border:1px solid #0d5c3f;background:linear-gradient(135deg,#0f6343,#174a75);color:#fff;font:600 12.5px Segoe UI,sans-serif;cursor:pointer;box-shadow:0 4px 14px rgba(0,0,0,.25)';
  fab.onmouseenter = () => { fab.style.filter = 'brightness(1.1)'; };
  fab.onmouseleave = () => { fab.style.filter = ''; };
  fab.onclick = openTool;

  const isM1aOrDkknOpen = () => {
    const u = (location.href || '').toLowerCase();
    if (u.includes('id=m1a') || u.includes('id=m7k')) return true;
    return Boolean(document.querySelector('[id^="DIR_"][id*="m1a" i], [id^="DIR_"][id*="m7k" i]'));
  };

  let desktopAvailable = false;
  const openMonitor2 = () => {
    pushSyncState(true);
    const url = isM1aOrDkknOpen() ? (BRIDGE_ORIGIN + '/?tab=m1a&sync=1') : (BRIDGE_ORIGIN + '/?sync=1');
    if (desktopAvailable) {
      fetch(BRIDGE_ORIGIN + '/api/desktop/open', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ view: isM1aOrDkknOpen() ? 'm1a' : 'search' })
      }).then(r => r.json()).then(d => {
        if (!d?.ok) { desktopAvailable = false; window.open(url, 'VietNQFileToolMonitor2', 'width=1360,height=860,resizable=yes,scrollbars=yes'); }
      }).catch(() => { desktopAvailable = false; });
      return;
    }
    window.open(url, 'VietNQFileToolMonitor2', 'width=1360,height=860,menubar=no,toolbar=no,location=yes,resizable=yes,scrollbars=yes');
  };

  const win2Btn = document.createElement('button');
  win2Btn.type = 'button';
  win2Btn.textContent = '🖥 Màn hình 2';
  win2Btn.title = 'Mở cửa sổ riêng (127.0.0.1:47892) để kéo sang màn hình 2 — click dòng nào trên Arito sẽ tự nhảy theo!';
  win2Btn.style.cssText = 'padding:8px 12px;border-radius:20px;border:1px solid #0f6343;background:#fff;color:#0f6343;font:600 12.5px Segoe UI,sans-serif;cursor:pointer;box-shadow:0 4px 14px rgba(0,0,0,.2)';
  win2Btn.onmouseenter = () => { win2Btn.style.background = '#ecfdf5'; };
  win2Btn.onmouseleave = () => { win2Btn.style.background = '#fff'; };
  win2Btn.onclick = openMonitor2;

  fabWrap.append(fab, win2Btn);
  document.body.appendChild(fabWrap);

  let configuredOpenMode = 'both';
  function applyOpenMode(mode) {
    configuredOpenMode = mode || 'both';
    if (configuredOpenMode === 'popup') {
      fab.style.display = 'inline-block';
      win2Btn.style.display = 'none';
    } else if (configuredOpenMode === 'monitor2') {
      fab.style.display = 'none';
      win2Btn.style.display = 'inline-block';
      win2Btn.textContent = '🌿 Tentamus Màn hình 2';
    } else {
      fab.style.display = 'inline-block';
      win2Btn.style.display = 'inline-block';
      win2Btn.textContent = '🖥 Màn hình 2';
    }
  }
  fetch(BRIDGE_ORIGIN + '/api/ping').then(r => r.json()).then(d => {
    desktopAvailable = Boolean(d?.ok && d.desktop);
    if (d && d.ok && d.openMode) applyOpenMode(d.openMode);
  }).catch(() => {});

  // Đồng bộ thời gian thực Arito (Màn hình 1) -> 127.0.0.1:47892 (Màn hình 2)
  let lastSyncSig = '';
  let syncRequest = null;
  let applyPollInFlight = false;
  let lastHandledReqId = '';

  function pushSyncState(force) {
    if (document.hidden && !force) return;
    const dir = findActiveSampleDir();
    fabWrap.style.display = (dir || isM1aOrDkknOpen()) ? 'inline-flex' : 'none';
    if (!dir || syncRequest) return;
    activeDir = dir;

    const payload = collectGridPayload(dir);
    if (!payload.code) return;
    const ri = payload.rowInfo || {};
    const sig = [
      payload.code,
      ri.ten_param || '',
      ri.kq_ghi_nhan || ri.ket_qua || '',
      ri.kq_text || ri.bd_ket_qua || '',
      payload.gridRows.length,
      payload.canAutoFill ? '1' : '0'
    ].join('|');

    if (!force && sig === lastSyncSig) return;
    const request = { controller: new AbortController(), timer: null };
    syncRequest = request;
    request.timer = setTimeout(() => {
      if (syncRequest !== request) return;
      syncRequest = null;
      lastSyncSig = '';
      request.controller.abort();
    }, 3000);
    fetch(BRIDGE_ORIGIN + '/api/sync/state', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload),
      signal: request.controller.signal
    }).then(async response => {
      if (!response.ok) throw new Error('Sync request failed');
      const ack = await response.json();
      if (!ack || ack.ok !== true) throw new Error('Sync was not acknowledged');
      if (syncRequest !== request || request.controller.signal.aborted) return;
      lastSyncSig = sig;
    }).catch(() => {
      if (syncRequest === request) lastSyncSig = '';
    }).finally(() => {
      clearTimeout(request.timer);
      if (syncRequest === request) syncRequest = null;
    });
  }

  function pollPendingApplyFromMonitor2() {
    if (applyPollInFlight) return;
    const dir = findActiveSampleDir();
    if (!dir) return;
    applyPollInFlight = true;
    const controller = new AbortController();
    let timer;
    Promise.race([
      fetch(BRIDGE_ORIGIN + '/api/sync/pending-apply', { cache: 'no-store', signal: controller.signal })
        .then(r => { if (!r.ok) throw new Error('Sync poll failed'); return r.json(); }),
      new Promise((_, reject) => { timer = setTimeout(() => { controller.abort(); reject(new Error('Sync poll timeout')); }, 3000); })
    ]).finally(() => clearTimeout(timer))
      .then(data => {
        // The native app lost its in-memory selection after an update/restart.
        // Use the existing poll to restore it without periodic full-grid posts
        // or allowing a background browser tab to overwrite the current sample.
        if (data && data.ok && data.needsSync && !document.hidden) pushSyncState(true);
        if (!data || !data.ok || !data.hasPending || !data.reqId || data.reqId === lastHandledReqId) return;
        lastHandledReqId = data.reqId;
        return applyResultsToArito(dir, data.updates || []).then(res => {
          return fetch(BRIDGE_ORIGIN + '/api/sync/apply-result', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ reqId: data.reqId, ok: true, updated: res.updated, message: res.message })
          }).then(() => setTimeout(() => pushSyncState(true), 400));
        }).catch(err => {
          return fetch(BRIDGE_ORIGIN + '/api/sync/apply-result', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ reqId: data.reqId, ok: false, error: err && err.message ? err.message : String(err) })
          });
        });
      })
      .catch(() => {})
      .finally(() => { applyPollInFlight = false; });
  }

  // Bắt sự kiện click / phím mũi tên trên lưới Arito để đẩy sang màn hình 2 tức thì (~60ms)
  document.addEventListener('click', () => setTimeout(() => pushSyncState(false), 60), true);
  document.addEventListener('keyup', e => {
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown' || e.key === 'Enter' || e.key === 'Tab') {
      setTimeout(() => pushSyncState(false), 60);
    }
  }, true);

  let lastBgPollAt = 0;
  setInterval(() => {
    if (document.hidden) {
      const now = Date.now();
      if (now - lastBgPollAt < 3000) return;
      lastBgPollAt = now;
    }
    pushSyncState(false);
    pollPendingApplyFromMonitor2();
  }, 600);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) pushSyncState(true); });
  setTimeout(() => pushSyncState(false), 500);

  // Phím tắt Alt+Q mở theo đúng chế độ đã cấu hình (Popup hoặc Màn hình 2)
  window.addEventListener('keydown', e => {
    if (e.altKey && (e.key === 'q' || e.key === 'Q')) {
      e.preventDefault();
      if (configuredOpenMode === 'monitor2') {
        openMonitor2();
      } else if (dialog && dialog.open) {
        dialog.close();
      } else {
        openTool();
      }
    }
  });

  window.__vietnqOpenTool = openTool;
})();
