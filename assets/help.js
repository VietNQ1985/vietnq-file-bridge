/* Contextual menu help for all 9 functional topics in Tentamus Lab Assistant */
(() => {
  const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const TOPICS = [
    {
      id: 'search',
      nav: '📂 Hồ sơ & Kết quả',
      title: '📂 Hồ sơ & Kết quả (Alt+1)',
      purpose: 'Tìm nhanh thư mục mẫu trên máy chủ, xem trước nội dung PDF/Excel/Word/Ảnh và dùng Gemini AI đối chiếu kết quả trực tiếp với Arito.',
      steps: [
        'Bấm <b>Chọn…</b> (hoặc dán đường dẫn) để chọn <b>Folder mẫu</b> dạng <code>...\\Root\\MaMau\\SubFolder</code> rồi bấm <b>Áp dụng</b>.',
        'Nhập <b>Mã</b> mẫu (hoặc để tự đồng bộ từ dòng đang click bên Arito Màn hình 1) rồi bấm <b>Tải lại</b>.',
        'Tick <b>Quét hết</b> nếu muốn quét toàn bộ thư mục con bên trong mã mẫu; click 1 file để xem trước, nhấp đúp để mở bằng ứng dụng Windows.',
        'Bấm <b>🤖 Gemini AI</b> (góc phải khung xem trước) để tóm tắt, trích xuất KQ hoặc đối chiếu với dòng đang chọn trên lưới Arito.'
      ],
      tips: [
        '<b>Phím tắt:</b> <code>Alt+Q</code> trên trình duyệt Arito nhảy thẳng sang đúng mã mẫu đang chọn.',
        '<b>Tốc độ VPN:</b> Hệ thống tự tải đệm file về SSD cục bộ ở nền và giải mã file shortcut <code>.lnk</code> an toàn.'
      ]
    },
    {
      id: 'rawobs',
      nav: '🔬 Quan trắc gốc',
      title: '🔬 Xem quan trắc gốc · ISO/IEC 17025 (Alt+2)',
      purpose: 'Truy xuất dữ liệu thô & hồ sơ kỹ thuật chỉ đọc từ nhiều thư mục nguồn cùng lúc theo Sample Code hoặc Sample ID, đảm bảo kiểm soát toàn vẹn ISO/IEC 17025 §7.5 & §7.11.',
      steps: [
        'Bấm <b>⚙ Thư mục</b> để khai báo các kho cần quét (<i>Hồ sơ mẫu, Dữ liệu máy LC-MS/MS, Bảng tính Excel, CoA</i>). Khuyên chọn kiểu quét <b>Theo thư mục mã mẫu</b> cho kho lớn như <code>Z:\\Sample Code YYYY</code>.',
        'Nhập 1 hoặc nhiều <b>Sample Code / Sample ID</b> cách nhau dấu phẩy (hoặc bấm <b>🔗 Arito</b> lấy mã đang chọn) rồi bấm <b>🔍 Tìm</b>.',
        'Chọn chế độ <b>Sample ID chính xác</b> khi cần phân biệt chặt chẽ (vd: <code>26-000006-01</code> sẽ không khớp nhầm <code>26-000006-010</code>).',
        'Kiểm tra pill thống kê trên cùng, bấm <b>📊 Tổng hợp ▾</b> để xem độ phủ từng mã mẫu, bấm <b>ℹ Chi tiết &amp; QA</b> để ghi chú hoặc bấm <b>🔐 SHA-256</b> / <b>📥 CSV</b> / <b>🖨 Biên bản</b> để xuất hồ sơ kiểm kê QA.'
      ],
      tips: [
        '<b>5 cờ cảnh báo ISO 17025:</b> <i>Link .lnk hỏng</i>, <i>File rỗng (0 KB)</i>, <i>Sửa sau ngày tạo &gt;24h</i>, <i>Nghi bản nháp</i>, và <i>Trùng tên giữa nguồn</i>.',
        '<b>Chỉ đọc 100%:</b> Tab này tuyệt đối không sửa hay di chuyển file gốc trên mạng.'
      ]
    },
    {
      id: 'm1a',
      nav: '🚛 M1A ↔ ĐKKN OCR',
      title: '🚛 M1A ↔ ĐKKN OCR (Alt+3)',
      purpose: 'Vận hành quy trình kiểm tra đối chiếu M1A & ĐKKN trên Màn hình 2 (chỉ đọc) kết hợp ảnh thực tế từ Arito ở Màn hình 1.',
      steps: [
        'Mở phiếu <b>M1A</b> hoặc danh sách <b>ĐKKN (m7k)</b> trên trình duyệt Arito ở Màn hình 1 (cần bật Extension đi kèm).',
        'Khi đèn trạng thái trên thanh công cụ chuyển xanh, bấm <b>⚡ OCR tổng hợp</b> (đọc 4 ảnh đầu xe), <b>🔒 Kiểm tra 2 Seal</b> hoặc <b>📄 Đối chiếu file</b>.',
        'Hoặc nhập số ĐKKN cần quét hàng loạt rồi bấm <b>📋 Quét ĐKKN</b>.',
        'Click vào từng ảnh kết quả để mở khung phóng to / xoay 90° kiểm tra bằng mắt thường.'
      ],
      tips: [
        '<b>API Key dùng chung:</b> Sử dụng chung Gemini API Key và Model đã lưu trong tab <b>⚙ Cấu hình &amp; Cập nhật</b>.',
        '<b>An toàn Arito:</b> Chế độ VIEW chỉ đọc dữ liệu hiển thị, không tự động ghi sửa vào hệ thống ERP.'
      ]
    },
    {
      id: 'tool',
      nav: '🗂 Công cụ File',
      title: '🗂 Công cụ File hàng loạt (Alt+4)',
      purpose: 'Copy 1 file/thư mục nguồn hoặc tạo Shortcut <code>.lnk</code> hàng loạt vào đúng thư mục con của nhiều mã mẫu cùng lúc.',
      steps: [
        'Kiểm tra mục <b>Cấu trúc thư mục đích</b> (dùng chung <i>Folder mẫu</i> để xác định cấp thư mục con).',
        'Chọn hoặc kéo thả <b>File nguồn / Folder nguồn</b> (có thể dùng <code>Ctrl+V</code> hoặc chọn bằng đường dẫn Windows).',
        'Nhập danh sách <b>Mã mẫu</b> mỗi mã một dòng (hoặc bấm nút lấy từ lưới Arito), chọn chế độ <b>Copy file</b> hoặc <b>Tạo Shortcut (.lnk)</b>.',
        'Bấm <b>Thực hiện</b> và theo dõi nhật ký thành công / bỏ qua / lỗi ở khung log bên dưới.'
      ],
      tips: [
        '<b>Dùng Shortcut .lnk</b> khi file gốc nặng (video, raw data) để tránh nhân bản tốn dung lượng ổ mạng.',
        '<b>Không ghi đè nhầm:</b> Giữ tắt tùy chọn <i>Ghi đè nếu đã có</i> khi bổ sung hồ sơ mới cho nhiều mẫu.'
      ]
    },
    {
      id: 'sign',
      nav: '✍ Ký điện tử PDF',
      title: '✍ Ký điện tử PDF chuẩn PAdES (Alt+5 → Ký số)',
      purpose: 'Ký số hàng loạt file PDF bằng Chứng thư số Windows hoặc USB Token theo chuẩn PAdES, chọn linh hoạt vị trí và trang đặt khung chữ ký.',
      steps: [
        'Bấm <b>↻ Quét chứng thư</b> để chọn chứng thư số Windows / USB Token cần dùng.',
        'Thêm các file PDF cần ký (chọn file trên máy, dùng PDF đang xem ở tab Hồ sơ, hoặc nhận chuyển tiếp từ <i>Nối PDF</i> / <i>Excel–PDF</i>).',
        'Chọn <b>Kiểu chữ ký</b>, <b>Vị trí góc</b>, <b>Trang ký</b> (<i>Trang đầu</i>, <i>Trang cuối</i> hoặc <i>Trang chỉ định</i>) và hậu tố tên file.',
        'Bấm <b>✍ Ký các file đã chọn</b>; USB Token sẽ yêu cầu nhập PIN nếu có.'
      ],
      tips: [
        '<b>Test nhanh:</b> Nút <b>+ Tạo chứng thư tự ký</b> giúp tạo chứng thư cục bộ trên Windows để ký thử nghiệm hoặc lưu hành nội bộ.',
        '<b>Ký hàng loạt Báo cáo:</b> Chọn <b>Trang cuối</b> khi cần đặt chữ ký xác nhận ở trang cuối cùng của mọi CoA.'
      ]
    },
    {
      id: 'merge',
      nav: '🔗 Nối / Gộp PDF',
      title: '🔗 Nối / Gộp nhiều file PDF (Alt+5 → Nối PDF)',
      purpose: 'Ghép nhiều file PDF riêng lẻ (từ BCKQ, quan trắc gốc, phiếu thử nghiệm…) thành một file PDF thống nhất theo đúng thứ tự mong muốn.',
      steps: [
        'Bấm <b>+ Thêm file PDF…</b> (hoặc gửi thẳng từ tab <i>Quan trắc gốc</i> / <i>Excel–PDF</i>).',
        'Dùng nút mũi tên để sắp xếp đúng thứ tự trang trước sau trong danh sách.',
        'Nhập <b>Tên file kết quả</b> và chọn thư mục lưu (mặc định lưu cạnh file đầu tiên).',
        'Bấm <b>🔗 Nối thành 1 file PDF</b>, sau đó có thể bấm chuyển thẳng file kết quả sang <b>✍ Ký điện tử</b>.'
      ],
      tips: [
        '<b>Giữ chất lượng gốc:</b> Hệ thống ghép ở mức cấu trúc trang PDF, không nén làm mờ chữ hay bảng số liệu.'
      ]
    },
    {
      id: 'rename',
      nav: '🏷 Đổi tên PDF BCKQ',
      title: '🏷 Đổi tên PDF BCKQ tự động · v13 (Alt+5 → Đổi tên)',
      purpose: 'Quét thư mục PDF Báo cáo kết quả, trích xuất số chứng từ / mã số thuế / tên công ty / số xe / mã mẫu khách hàng bằng OCR hoặc Gemini và đổi tên chuẩn hàng loạt.',
      steps: [
        'Chọn <b>Thư mục chứa PDF</b> cần đổi tên (hỗ trợ đệ quy thư mục con).',
        'Bấm <b>🔍 Quét &amp; Gợi ý tên</b> để chạy trích xuất; chọn chế độ đọc (<i>OCR máy</i>, <i>Tự động</i> hoặc <i>Ưu tiên Gemini</i>) tùy chất lượng file scan.',
        'Kiểm tra các dòng màu vàng/đỏ, sửa tay các trường trích xuất nếu cần hoặc bấm xem trước từng trang ảnh PDF bên phải.',
        'Bấm <b>✅ Áp dụng đổi tên</b>; nếu cần hoàn tác ngay lượt vừa chạy, bấm <b>↩ Hoàn tác</b>.'
      ],
      tips: [
        '<b>Không bao giờ ghi đè:</b> Tên trùng sẽ tự báo an toàn thay vì xóa file cũ.',
        '<b>Xuất log audit:</b> Bấm <b>Xuất CSV</b> để lưu lại bảng đối chiếu tên cũ ↔ tên mới và mã chẩn đoán.'
      ]
    },
    {
      id: 'records',
      nav: '📋 Excel–PDF Hồ sơ',
      title: '📋 Đổi tên &amp; Xuất Hồ sơ thử nghiệm Excel–PDF (Alt+5 → Excel–PDF)',
      purpose: 'Xuất file Excel hồ sơ thử nghiệm sang PDF chuẩn vùng in (Print Area) và đổi tên tự động theo mã mẫu + chỉ tiêu (ICP, Fat, Độ ẩm…).',
      steps: [
        'Thêm file <b>Excel</b> cần xuất PDF (hoặc thêm file <b>PDF hồ sơ</b> có sẵn để đổi tên theo mẫu).',
        'Hệ thống tự nhận diện mẫu biểu, sheet và vùng in; khi chọn từ <b>2 file Excel trở lên</b>, hệ thống xuất gộp trong <b>1 phiên Excel COM</b> cho tốc độ nhanh nhất.',
        'Bấm vào từng file để xem trước trang PDF bên phải và tinh chỉnh tên file / vùng in nếu cần.',
        'Bấm <b>💾 Lưu PDF đã chọn</b>; ngay sau khi lưu xuất hiện nút chuyển 1 chạm <b>✍ Ký tất cả PDF vừa lưu</b> và <b>🔗 Nối tất cả PDF vừa lưu</b>.'
      ],
      tips: [
        '<b>Kiểm tra chéo 2 tầng:</b> Khi dùng Gemini model <code>-lite</code>, kết quả có độ tin cậy thấp được tự động kiểm tra lại bằng <code>gemini-3.8-flash</code>.',
        '<b>Học mẫu mới trong 30 giây:</b> Gặp biểu mẫu Excel mới, bấm <b>✨ Học mẫu mới</b> (hoặc nút trên cảnh báo vàng khi chưa nhận diện được mẫu), chọn 1 file mẫu + ví dụ tên PDF muốn lưu → bấm <b>Tự học &amp; Kiểm tra</b> → <b>Lưu mẫu</b>. Từ lần sau chạy ngay trên máy!'
      ]
    },
    {
      id: 'settings',
      nav: '⚙ Cấu hình & Bộ phận',
      title: '⚙ Cấu hình, Phân quyền Bộ phận & Cập nhật (Alt+6)',
      purpose: 'Thiết lập Folder mẫu mặc định, Gemini API Key, chọn preset giao diện theo bộ phận, sao lưu cấu hình JSON, dọn cache và cập nhật phiên bản từ GitHub.',
      steps: [
        'Tại <b>Cài đặt chung</b>: cấu hình <b>Folder mẫu</b>, <b>Gemini API Key</b> (lưu cục bộ <code>config.ini</code>) và chọn model mặc định.',
        'Tại <b>Chức năng hiển thị</b>: chọn nhanh 1 chạm theo bộ phận (<b>Lab</b>, <b>Reporting</b>, <b>Nhận mẫu</b>, <b>CS</b>, <b>QA</b> hoặc <b>Toàn bộ</b>) để ẩn bớt các tab không dùng cho gọn màn hình.',
        'Tại <b>Sao lưu &amp; Log</b>: xuất/nhập cấu hình JSON mang sang máy khác (mặc định không kèm API Key để bảo mật).',
        'Ở thẻ <b>Phiên bản ứng dụng</b> góc dưới bên trái: bấm <b>↻</b> để kiểm tra bản mới từ GitHub và xem changelog trước khi cài.'
      ],
      tips: [
        '<b>Dọn bộ nhớ đệm:</b> Có thể xóa riêng <i>Cache VPN</i>, <i>Cache AI</i> và <i>Cache Excel–PDF</i> khi cần giải phóng ổ cứng.',
        '<b>Phím tắt toàn cục:</b> Nhấn <code>F1</code> ở bất kỳ màn hình nào để mở đúng hướng dẫn của mục đang làm việc.'
      ]
    }
  ];

  function currentTopic() {
    const activeTab = document.querySelector('.tab-btn.active')?.dataset.tab || 'search';
    if (activeTab === 'esign') {
      return document.querySelector('.pdf-sub-btn.primary')?.dataset.pdfsub || 'sign';
    }
    return TOPICS.some(t => t.id === activeTab) ? activeTab : 'search';
  }

  function renderNav(selectedId) {
    const nav = document.getElementById('readmeNav');
    if (!nav) return;
    nav.replaceChildren();
    for (const t of TOPICS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'readme-nav-btn' + (t.id === selectedId ? ' active' : '');
      btn.textContent = t.nav;
      btn.onclick = () => selectTopic(t.id);
      nav.append(btn);
    }
  }

  function selectTopic(topicId) {
    const topic = TOPICS.find(t => t.id === topicId) || TOPICS[0];
    renderNav(topic.id);
    const body = document.getElementById('readmeBody');
    if (!body) return;
    const stepsHtml = topic.steps.map(s => `<li>${s}</li>`).join('');
    const tipsHtml = topic.tips.map(s => `<li>${s}</li>`).join('');
    body.innerHTML = `
      <h4>${esc(topic.title)}</h4>
      <p class="readme-purpose">${esc(topic.purpose)}</p>
      <div class="readme-sec-title">Các bước thực hiện</div>
      <ol class="readme-steps">${stepsHtml}</ol>
      <div class="readme-sec-title">Mẹo &amp; Lưu ý quan trọng</div>
      <ul class="readme-tips">${tipsHtml}</ul>
    `;
  }

  function openHelp(topicId) {
    const dlg = document.getElementById('readmeDlg');
    if (!dlg) return;
    const resolved = topicId === 'pdf'
      ? (document.querySelector('.pdf-sub-btn.primary')?.dataset.pdfsub || 'sign')
      : (topicId || currentTopic());
    selectTopic(resolved);
    if (!dlg.open) dlg.showModal();
  }

  function wire() {
    document.querySelectorAll('[data-help]').forEach(btn => {
      btn.onclick = ev => {
        ev.stopPropagation();
        openHelp(btn.dataset.help);
      };
    });

    const sidebarHelp = document.getElementById('readmeBtn');
    if (sidebarHelp) {
      sidebarHelp.onclick = () => openHelp(currentTopic());
    }
    const closeBtn = document.getElementById('closeReadme');
    if (closeBtn) {
      closeBtn.onclick = () => document.getElementById('readmeDlg')?.close();
    }

    document.addEventListener('keydown', ev => {
      if (ev.key === 'F1') {
        ev.preventDefault();
        openHelp(currentTopic());
      }
    });

    window.TentamusHelp = { open: openHelp, currentTopic };
  }

  wire();
})();
