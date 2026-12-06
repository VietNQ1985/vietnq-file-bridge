/* Per-feature user rating (1-5 stars) & in-app feedback submission + Admin dashboard */
(() => {
  const el = id => document.getElementById(id);
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const PROFILE_KEY = 'tentamus_feedback_profile_v1';

  const FEATURES = {
    search: '📂 Hồ sơ & Kết quả',
    rawobs: '🔬 Quan trắc gốc (ISO 17025)',
    m1a: '🚛 M1A ↔ ĐKKN OCR',
    tool: '🗂 Công cụ File hàng loạt',
    sign: '✍ Ký điện tử PDF',
    merge: '🔗 Nối / Gộp PDF',
    rename: '🏷 Đổi tên PDF BCKQ',
    records: '📋 Đổi tên Excel–PDF',
    settings: '⚙ Cấu hình & Bộ phận',
    general: '✨ Tổng quát ứng dụng'
  };
  const CATEGORIES = {
    improvement: 'Góp ý cải tiến',
    bug: 'Báo lỗi / Khó dùng',
    praise: 'Khen ngợi',
    support: 'Cần hỗ trợ / Đào tạo'
  };
  const STAR_TEXTS = {
    1: '1/5 sao — Chưa dùng được / Gặp lỗi nghiêm trọng',
    2: '2/5 sao — Còn chậm hoặc khó thao tác',
    3: '3/5 sao — Tạm ổn, cần cải thiện thêm',
    4: '4/5 sao — Tốt, hỗ trợ công việc hiệu quả',
    5: '5/5 sao — Rất hài lòng!'
  };

  let currentRating = 5;
  let lastSummaryItems = [];
  let cachedGithubRepo = 'VietNQ1985/vietnq-file-bridge';

  async function api(path, body) {
    const opts = body === undefined
      ? {}
      : { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) };
    const r = await fetch(BRIDGE_URL + path, opts);
    const data = await r.json();
    if (!r.ok || !data.ok) throw Error(data.error || 'Không kết nối được với Bridge.');
    return data;
  }

  function currentTopic() {
    const activeTab = document.querySelector('.tab-btn.active')?.dataset.tab || 'search';
    if (activeTab === 'esign') {
      return document.querySelector('.pdf-sub-btn.primary')?.dataset.pdfsub || 'sign';
    }
    return FEATURES[activeTab] ? activeTab : 'general';
  }

  function setStars(val) {
    currentRating = Math.max(1, Math.min(5, Number(val) || 5));
    const wrap = el('fbStars');
    if (wrap) {
      for (const b of wrap.querySelectorAll('button[data-star]')) {
        b.classList.toggle('lit', Number(b.dataset.star) <= currentRating);
      }
    }
    const lbl = el('fbStarLabel');
    if (lbl) lbl.textContent = STAR_TEXTS[currentRating] || '';
  }

  function loadProfile() {
    try {
      const p = JSON.parse(localStorage.getItem(PROFILE_KEY) || '{}');
      if (p.userName && el('fbUserName')) el('fbUserName').value = p.userName;
      if (p.department && el('fbDepartment')) el('fbDepartment').value = p.department;
    } catch (_) {}
  }

  function saveProfile() {
    try {
      localStorage.setItem(PROFILE_KEY, JSON.stringify({
        userName: el('fbUserName')?.value.trim() || '',
        department: el('fbDepartment')?.value || ''
      }));
    } catch (_) {}
  }

  function openDialog(featureId) {
    const dlg = el('feedbackDlg');
    if (!dlg) return;
    const resolved = featureId === 'pdf'
      ? (document.querySelector('.pdf-sub-btn.primary')?.dataset.pdfsub || 'sign')
      : (FEATURES[featureId] ? featureId : currentTopic());
    if (el('fbFeature')) el('fbFeature').value = resolved;
    if (el('fbCategory')) el('fbCategory').value = 'improvement';
    if (el('fbComment')) el('fbComment').value = '';
    if (el('fbStatus')) {
      el('fbStatus').textContent = '';
      el('fbStatus').style.color = '#355645';
    }
    loadProfile();
    setStars(5);
    if (!dlg.open) dlg.showModal();
  }

  async function submitFeedback() {
    const btn = el('fbSubmitBtn');
    const st = el('fbStatus');
    const payload = {
      feature: el('fbFeature')?.value || 'general',
      rating: currentRating,
      category: el('fbCategory')?.value || 'improvement',
      userName: el('fbUserName')?.value.trim() || '',
      department: el('fbDepartment')?.value || '',
      comment: el('fbComment')?.value.trim() || '',
      includeContext: el('fbIncludeCtx')?.checked !== false
    };
    saveProfile();
    btn.disabled = true;
    st.style.color = '#355645';
    st.textContent = 'Đang lưu và gửi đánh giá…';
    try {
      const res = await api('/api/feedback/submit', payload);
      const channels = ['✓ Lưu máy'];
      if (res.deliveredFolder) channels.push('✓ Thư mục chung LAN');
      if (res.deliveredWebhook) channels.push('✓ Webhook');
      const warnTxt = (res.warnings || []).length ? ` (Lưu ý: ${res.warnings.join('; ')})` : '';
      st.style.color = '#145735';
      st.textContent = `Cảm ơn bạn đã đánh giá! [${channels.join(' · ')}]${warnTxt}`;
      el('fbComment').value = '';
      if (el('sd-feedback')?.classList.contains('active')) {
        loadSummary().catch(() => {});
      }
    } catch (e) {
      st.style.color = '#b42318';
      st.textContent = e.message;
    } finally {
      btn.disabled = false;
    }
  }

  function openGithubIssueFallback() {
    const feat = FEATURES[el('fbFeature')?.value] || el('fbFeature')?.value || '';
    const cat = CATEGORIES[el('fbCategory')?.value] || 'Góp ý';
    const who = [el('fbUserName')?.value.trim(), el('fbDepartment')?.value].filter(Boolean).join(' - ') || 'Người dùng nội bộ';
    const comment = el('fbComment')?.value.trim() || '';
    const title = `[Feedback] ${feat} (${currentRating}/5★) - ${cat}`;
    const body = `**Chức năng:** ${feat}\n**Đánh giá:** ${currentRating}/5 sao\n**Loại:** ${cat}\n**Người gửi:** ${who}\n\n**Nội dung:**\n${comment}`;
    const url = `https://github.com/${cachedGithubRepo}/issues/new?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`;
    window.open(url, '_blank', 'noopener');
  }

  function renderFilteredList() {
    const tbody = el('fbListBody');
    if (!tbody) return;
    const fFeat = el('fbFilterFeat')?.value || '';
    const fStar = Number(el('fbFilterStar')?.value || 0);
    const list = lastSummaryItems.filter(it => {
      if (fFeat && it.feature !== fFeat) return false;
      if (fStar && Number(it.rating) !== fStar) return false;
      return true;
    });
    tbody.replaceChildren();
    if (!list.length) {
      const tr = document.createElement('tr');
      tr.innerHTML = '<td colspan="5" style="text-align:center;color:#64748b;padding:16px">Chưa có đánh giá nào phù hợp bộ lọc.</td>';
      tbody.append(tr);
      return;
    }
    for (const it of list) {
      const tr = document.createElement('tr');
      const stars = '★'.repeat(it.rating) + '☆'.repeat(5 - it.rating);
      const who = [it.userName || 'Ẩn danh', it.department, it.computerName].filter(Boolean).join(' · ');
      const ts = (it.createdAt || '').replace('T', ' ').slice(0, 16);
      tr.innerHTML = `
        <td style="white-space:nowrap">${esc(ts)}<br><small style="color:#64748b">v${esc(it.appVersion)}</small></td>
        <td><b>${esc(FEATURES[it.feature] || it.feature)}</b><br><small style="color:#475569">${esc(CATEGORIES[it.category] || it.category)}</small></td>
        <td style="white-space:nowrap;color:#d97706;font-weight:700">${stars} (${it.rating})</td>
        <td>${esc(who)}</td>
        <td style="white-space:pre-wrap;word-break:break-word">${esc(it.comment || '—')}</td>
      `;
      tbody.append(tr);
    }
  }

  async function loadSummary() {
    const [cfg, sum] = await Promise.all([
      api('/api/feedback/config'),
      api('/api/feedback/summary?limit=300')
    ]);
    if (el('fbCfgFolder')) el('fbCfgFolder').value = cfg.feedbackFolder || '';
    if (el('fbCfgWebhook')) el('fbCfgWebhook').value = cfg.feedbackWebhookUrl || '';

    const statsRow = el('fbStatsRow');
    if (statsRow) {
      const folderState = sum.sharedFolder
        ? (sum.sharedFolderOnline ? 'LAN: Đang kết nối' : 'LAN: Offline')
        : 'LAN: Chưa cài';
      statsRow.innerHTML = `
        <div class="fb-stat-box"><span>Tổng đánh giá</span><b>${sum.totalCount || 0}</b></div>
        <div class="fb-stat-box"><span>Điểm trung bình</span><b>${sum.avgRating ? sum.avgRating.toFixed(2) + ' / 5 ★' : '—'}</b></div>
        <div class="fb-stat-box"><span>5★ / 4★ / ≤3★</span><b>${sum.ratingCounts?.['5'] || 0} / ${sum.ratingCounts?.['4'] || 0} / ${(sum.ratingCounts?.['1'] || 0) + (sum.ratingCounts?.['2'] || 0) + (sum.ratingCounts?.['3'] || 0)}</b></div>
        <div class="fb-stat-box"><span>Kênh đồng bộ</span><b>${esc(folderState)}${sum.hasWebhook ? ' · Webhook ON' : ''}</b></div>
      `;
    }

    const byFeat = el('fbByFeatureBody');
    if (byFeat) {
      byFeat.replaceChildren();
      for (const row of (sum.byFeature || [])) {
        const tr = document.createElement('tr');
        tr.innerHTML = `<td>${esc(row.label || row.feature)}</td><td>${row.count}</td><td><b>${row.avgRating} ★</b></td>`;
        byFeat.append(tr);
      }
      if (!(sum.byFeature || []).length) {
        byFeat.innerHTML = '<tr><td colspan="3" style="text-align:center;color:#64748b">Chưa có dữ liệu.</td></tr>';
      }
    }

    lastSummaryItems = Array.isArray(sum.items) ? sum.items : [];
    renderFilteredList();
  }

  async function saveFeedbackConfig() {
    const st = el('fbCfgStatus');
    st.style.color = '#355645';
    st.textContent = 'Đang lưu cấu hình kênh phản hồi…';
    try {
      await api('/api/feedback/config', {
        feedbackFolder: el('fbCfgFolder')?.value.trim() || '',
        feedbackWebhookUrl: el('fbCfgWebhook')?.value.trim() || ''
      });
      st.style.color = '#145735';
      st.textContent = '✓ Đã lưu kênh thư mục chung / Webhook vào config.ini.';
      await loadSummary();
    } catch (e) {
      st.style.color = '#b42318';
      st.textContent = e.message;
    }
  }

  function exportSummaryCsv() {
    if (!lastSummaryItems.length) return;
    const cols = ['CreatedAt', 'Version', 'Feature', 'Rating', 'Category', 'UserName', 'Department', 'ComputerName', 'Comment'];
    const safeCell = v => {
      let s = String(v ?? '');
      if (/^[=+\-@\t\r]/.test(s)) s = "'" + s;
      return '"' + s.replace(/"/g, '""') + '"';
    };
    const rows = lastSummaryItems.map(i => [
      i.createdAt, i.appVersion, FEATURES[i.feature] || i.feature, i.rating,
      CATEGORIES[i.category] || i.category, i.userName, i.department, i.computerName, i.comment
    ]);
    const csv = '\uFEFF' + [cols, ...rows].map(r => r.map(safeCell).join(',')).join('\r\n');
    const url = URL.createObjectURL(new Blob([csv], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = `Tentamus_Feedback_Summary_${new Date().toISOString().slice(0, 10)}.csv`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function wire() {
    fetch(BRIDGE_URL + '/api/ping').then(r => r.json()).then(p => {
      if (p?.githubRepo) cachedGithubRepo = p.githubRepo;
    }).catch(() => {});

    document.querySelectorAll('[data-feedback]').forEach(btn => {
      btn.onclick = ev => {
        ev.stopPropagation();
        openDialog(btn.dataset.feedback);
      };
    });

    el('feedbackNavBtn')?.addEventListener('click', () => openDialog(currentTopic()));
    el('readmeFeedbackBtn')?.addEventListener('click', () => {
      el('readmeDlg')?.close();
      openDialog(currentTopic());
    });
    el('fbCloseBtn')?.addEventListener('click', () => el('feedbackDlg')?.close());

    if (el('fbStars')) {
      for (const b of el('fbStars').querySelectorAll('button[data-star]')) {
        b.onclick = () => setStars(Number(b.dataset.star));
      }
    }
    el('fbSubmitBtn')?.addEventListener('click', submitFeedback);
    el('fbGithubBtn')?.addEventListener('click', openGithubIssueFallback);

    // Admin Settings tab wiring
    document.querySelector('.sd-tab[data-sdtab="feedback"]')?.addEventListener('click', () => {
      loadSummary().catch(e => { if (el('fbCfgStatus')) el('fbCfgStatus').textContent = e.message; });
    });
    el('fbCfgBrowse')?.addEventListener('click', async () => {
      try {
        const res = await api('/api/browse-folder');
        if (res.path && el('fbCfgFolder')) el('fbCfgFolder').value = res.path;
      } catch (e) { if (el('fbCfgStatus')) el('fbCfgStatus').textContent = e.message; }
    });
    el('fbCfgSave')?.addEventListener('click', saveFeedbackConfig);
    el('fbRefreshBtn')?.addEventListener('click', () => loadSummary().catch(() => {}));
    el('fbExportCsvBtn')?.addEventListener('click', exportSummaryCsv);
    el('fbFilterFeat')?.addEventListener('change', renderFilteredList);
    el('fbFilterStar')?.addEventListener('change', renderFilteredList);

    window.TentamusFeedback = { open: openDialog, reloadSummary: loadSummary };
  }

  wire();
})();
