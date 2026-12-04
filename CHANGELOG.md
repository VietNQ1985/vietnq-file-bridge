# Changelog — Tentamus Lab Assistant

Tất cả thay đổi quan trọng của **Tentamus Lab Assistant** (`© 2026 Nguyễn Quốc Việt (VietNQ) · Tentamus Vietnam LLC`).

Kho mã nguồn & phát hành: https://github.com/VietNQ1985/vietnq-file-bridge

---

## [v4.4.0] — 2026-12-04 (Bộ Công cụ PDF: Nối file PDF & Đổi tên PDF tự động)
### Tính năng mới
- **Hợp nhất thành phân hệ `📑 Công cụ PDF` (`Alt+4`) với 3 công cụ chạy 100% cục bộ bằng Rust (`src/pdf_tools.rs`):**
  1. **✍ Ký điện tử PDF:** Chứng thư số Windows / USB Token chuẩn PAdES.
  2. **🔗 Nối / Gộp file PDF (từ `pdf-merger`):** thêm nhiều file PDF (hoặc thêm ngay PDF đang xem), sắp xếp thứ tự `↑ / ↓`, nối siêu tốc bằng `lopdf` (không cần Python), kèm nút **`✍ Chuyển sang Ký điện tử`** ngay sau khi nối!
  3. **🏷 Đổi tên PDF tự động (từ `LocalPDFRenamer v13`):**
     - Đầy đủ 3 Profile: **Báo cáo thường** (`AR_SốBC_KH_FINAL`), **Báo cáo có số xe** (`AR_SốBC_KH_SốXe_FINAL`), **Mã mẫu khách hàng TFR** (`AR_SốBC_KH_TFR_FINAL`).
     - Tự rút gọn tên công ty (bỏ `CONG TY TNHH`, `CO PHAN`, `XUAT NHAP KHAU`..., bỏ dấu tiếng Việt, cắt phần sau `/` nếu song ngữ), quét song song bằng `rayon`, cho phép sửa tay trực tiếp trên bảng xem trước và hỗ trợ **`↩ Hoàn tác (Undo Last)`** an toàn!

---

## [v4.3.0] — 2026-12-04 (Ký điện tử PDF từ LinguaHub & Cài đặt Sidepanel)
### Tính năng mới
- **Tích hợp trọn bộ Ký điện tử PDF chuẩn PAdES từ LinguaHub (`src/pdf_sign.rs`, Tab `✍ Ký điện tử PDF` · `Alt+4`):**
  - Tự động nhận diện chứng thư số Windows (`CurrentUser\My`) bao gồm **USB Token (Viettel-CA, VNPT-CA, BKAV-CA, FPT-CA...)** và hỗ trợ tạo nhanh chứng thư tự ký nội bộ.
  - Hỗ trợ 2 kiểu khung chữ ký (**Gọn bên phải** / **Chi tiết đầy đủ**) và 4 vị trí đóng dấu trên trang PDF (`Góc dưới phải / trái`, `Góc trên phải / trái`).
  - Ký 1 file hoặc ký hàng loạt nhiều file PDF, kèm nút nhanh **`✍ Ký PDF`** ngay trên thanh xem trước PDF ở mục Hồ sơ & Kết quả.
- **Đưa phần Cấu hình về Sidepanel (`⚙ Cấu hình & Cập nhật` · `Alt+5`):**
  - Mở ngay trong không gian làm việc chính (không còn mở dạng popup `<dialog>` nữa).
  - Nhấp đúp biểu tượng khay hệ thống (System Tray) giờ mở thẳng ứng dụng chính `http://127.0.0.1:47892/`, không tự bật màn hình Cấu hình nữa.

---

## [v4.2.0] — 2026-12-04 (Hybrid Turbo OCR & ISO 6346 Verify)
### Tính năng & Tối ưu mới
- **Hybrid OCR 2 tầng chuyên trị cả PDF điện tử lẫn file scan viết tay (`src/ocr_opt.rs`):**
  - **Tầng 1 — PDF điện tử (< 50ms, chính xác 100%, 0 token ảnh):** tự trích xuất trực tiếp lớp text gốc của PDF xuất từ máy HPLC/GC-MS/Excel bằng `lopdf`.
  - **Bộ lọc bảo vệ chữ viết tay (Scan Guard):** tự phát hiện trang có ảnh scan lớn (`>= 500×500px`) để **chuyển thẳng sang Gemini Vision** (không bao giờ dùng OCR truyền thống làm sai nét bút bi viết tay).
- **Tối ưu ảnh OCR tự động trong Rust (`image` crate):**
  - Ảnh scan phòng Lab: chuẩn hóa cạnh dài `1600px` + tăng tương phản nhẹ (`+10%`) cho chữ viết tay nổi rõ trên nền giấy scan.
  - Ảnh hiện trường M1A / ĐKKN: tự nén ảnh `4 MB` về `1280px` JPEG (~130 KB, upload nhanh gấp ~20 lần) ngay tại proxy `/api/gemini/raw`.
- **Xác thực toán học mã Container chuẩn ISO 6346:**
  - Tự tính Check Digit ký tự thứ 11 của mã Container (vd `YMLU5322600`). Nếu model `-lite` đọc sai Check Digit, hệ thống tự động gọi lại `gemini-2.5-flash` kiểm chứng đúng ảnh đó!
- Bổ sung file **`CHANGELOG.md`** chính thức trong repo và gói cài đặt.

---

## [v4.1.0] — 2026-12-04 (Turbo Cleanup — Nhẹ hơn 6 lần)
### Tối ưu & Dọn dẹp
- Tách thư viện Excel (`xlsx.js` ~720 KB) sang tải theo nhu cầu (`GET /assets/xlsx.js`, gzip + cache 24h) → dung lượng trang chính giảm từ **932 KB → 212 KB** (`66 KB` nén).
- Gỡ bỏ hoàn toàn các thành phần di sản Web Mode cũ: nút **Mở AHK**, hàng **Cấp quyền / Khôi phục quyền thư mục trình duyệt**, vùng kéo thả Web cũ và Shortcut `.url` giả. Mặc định chạy thẳng **Rust Local Native** đọc ổ map `Z:\` / `Y:\` và tạo Shortcut `.lnk` chuẩn Windows.

---

## [v4.0.0] — 2026-12-04 (Giao diện Enterprise Workspace)
### Giao diện mới
- Thiết kế lại toàn bộ giao diện theo phong cách **Enterprise Left-Sidebar** sáng hiện đại chuẩn nhận diện **Tentamus® — Labs for Life** (`#14532d` trên nền xám ngọc trai `#f8fafc`).
- Sidebar dọc bên trái có nút thu gọn `◀/▶` (nhớ trạng thái), 4 phân hệ tách bạch kèm phím tắt nhanh (`Alt+1` Hồ sơ & Kết quả, `Alt+2` M1A ↔ ĐKKN OCR, `Alt+3` Công cụ File, Cấu hình & Cập nhật) và chấm xanh live báo kết nối M1A/ĐKKN.

---

## [v3.4.2] — 2026-12-04
- Nhúng trọn bộ CSS gốc của M1A ↔ ĐKKN vào Màn hình 2 (thẻ 3 cột `Số xe | Cont | Mooc`, lưới ảnh gọn đẹp).
- Bỏ sạch các nút nổi thừa trên Arito — chỉ giữ 1 cụm gọn duy nhất.
- Đổi biểu tượng **khay hệ thống Windows (System Tray)** sang biểu tượng tròn xanh Tentamus thật và trả chuẩn `.ico` tại `/favicon.ico`.

## [v3.4.0 – v3.4.1] — 2026-12-04
- Hỗ trợ chạy **M1A ↔ ĐKKN trực tiếp trên Màn hình 2** (đồng bộ 2 chiều qua `/api/sync/m1a/*`), có trình xem ảnh phóng to / xoay 90° trên Màn hình 2 và dùng chung 100% `GeminiApiKey` từ `config.ini`.
- Nâng cấp Auto-Updater tự đồng bộ luôn thư mục `VietNQ_Arito_Extension`.

## [v3.3.0 – v3.3.1] — 2026-12-04
- Tích hợp trọn bộ công cụ **M1A ↔ ĐKKN OCR & Đối chiếu file** vào Extension (`m1a_dkkn.js`, chế độ chỉ đọc VIEW), gỡ sạch API Key cứng và chuyển sang proxy bảo mật `POST /api/gemini/raw`.
- Gắn logo chính thức **Tentamus® — Labs for Life** cho Web UI, Favicon và Extension.

## [v3.2.0] — 2026-12-04
- Thương hiệu nội bộ **Tentamus Lab Assistant (`© 2026 VietNQ`)**, tùy chọn chế độ mở (`Popup` / `Màn hình 2` / `Cả hai`), kiểm tra cập nhật tự động ngay trên thanh công cụ.

## [v3.1.0 – v3.1.2] — 2026-12-04
- Thêm chức năng **Đối chiếu tất cả các file của sample code** (kế thừa đầy đủ Prompt đối chiếu gồm `KQ ghi nhận ↔ Result` và `Biểu diễn kết quả ↔ Report result`).
- Thêm nút **Soát lỗi cả lưới (Batch QA Audit)** và **Xuất Excel (`.xlsx`)** bảng đối chiếu AI.

## [v3.0.0 – v3.0.1] — 2026-12-04
- Viết lại hoàn toàn lõi Windows Bridge bằng **Rust (`VietNQFileBridge.exe`)** kết hợp kỹ thuật quét Win32 `FindFirstFileExW` + giải `.lnk` song song `rayon` + **Local SSD File Cache (300 MB)** tăng tốc mạnh trên ổ map VPN.
- Tích hợp **GitHub Releases Auto-Update 1-click** (giữ nguyên `config.ini`), không sửa bất kỳ file XML nào trên máy chủ Arito ERP.
