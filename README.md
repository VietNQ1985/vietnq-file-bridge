# Tentamus Lab Assistant

Công cụ hỗ trợ xem file mẫu (kể cả `.lnk` khác ổ map VPN `Z:\` ↔ `Y:\`), xem trước nhanh với Local SSD Cache, tích hợp **Gemini AI** (tự nhận model mới, đối chiếu từng chỉ tiêu, đối chiếu tất cả file của mã mẫu, soát lỗi hàng loạt cả lưới, tự điền kết quả an toàn), đồng bộ **2 màn hình hai chiều** với Arito ERP (không cần sửa XML trên server) và **tự động cập nhật qua GitHub Releases**.

## Cài đặt nhanh cho người dùng cuối
Máy đã cài v4.20.20 trở lên có thể dùng **Cấu hình & Cập nhật** hoặc chạy [Patch v4.20.37](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.37/Tentamus_Lab_Assistant_v4.20.37_Patch.exe).

1. Với máy mới, tải [Lite Setup v4.20.37](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.37/Tentamus_Lab_Assistant_v4.20.37_Lite_Setup.exe). Bộ cài chứa ứng dụng, PDF/OCR và extension. Bản Lite không gộp Runtime: máy đã có WebView2 thì dùng ngay; nếu thiếu, tự tải và cài từ Microsoft (cần Internet).
2. Chạy Setup bằng tài khoản Windows đang sử dụng và **chọn thư mục cài đặt** (mặc định `C:\Tentamus Lab Assistant`). Chạy bản vá ở trên sau khi cài xong.
3. Nạp Extension từ thư mục con `Tentamus_Lab_Assistant_Extension` trong nơi đã chọn một lần trên Chrome/Edge theo hướng dẫn trong ứng dụng.
4. Mở **`Tentamus Lab Assistant.exe` trên Desktop** hoặc nhấp đúp **logo Tentamus** dưới khay để mở cửa sổ EXE WebView. Vào **Cấu hình & Cập nhật** để sửa Folder mẫu & Gemini API Key.

## Đổi tên PDF Vi sinh (v4.20.29)

Vào **Công cụ PDF → Đổi tên PDF Vi sinh** để chọn file hoặc quét thư mục. Phần mềm đọc trên máy trước, hiển thị ảnh ngày và gợi ý mã mẫu viết tay để đối chiếu. Kiểm tra các dòng cần xác nhận trước khi đổi tên hàng loạt.

**Gemini hỗ trợ phần chưa rõ** mặc định tắt và lưu riêng theo tài khoản Windows. Khi bật và đã cấu hình khóa API, phần mềm chỉ gửi cho Gemini Flash Lite ảnh cắt vùng chưa rõ cần cho tên file. Nếu chưa xác định được vùng, mất kết nối hoặc hai nguồn đọc ngày khác nhau, phần mềm giữ kết quả trên máy và đánh dấu cần kiểm tra. Bấm **Đọc lại tất cả** để áp dụng lựa chọn mới cho các file đang chờ.

## Hồ sơ & Kết quả và Explorer (v4.20.31)

Trong **Hồ sơ & Kết quả**, kéo mép phải tiêu đề từng cột để chỉnh độ rộng. Nhấp đúp để đặt lại cả 7 cột. Ứng dụng lưu độ rộng theo tài khoản Windows, tách biệt với bố cục Explorer.

**Cây thư mục Explorer** · Thư mục được chọn vẫn ở đúng thứ tự trong khung trái. Khi quay lại thư mục lớn, Explorer có thể hiện danh sách lưu tạm ở chế độ chỉ đọc trong lúc cập nhật. Nhấn **F5** để đọc lại từ đầu.

**Gõ nhanh trong Explorer** · Chọn một trong ba khung rồi gõ phần đầu tên. Ví dụ, gõ `do` để đến “Đồ án”, hoặc gõ `26-099999` để đến thư mục mẫu. Gõ lặp một chữ cái để chuyển qua các mục cùng chữ đầu. Phím ↑ và ↓ di chuyển trong khung đang chọn, **Enter** mở mục, **Backspace** sửa chuỗi và **Esc** xóa chuỗi. Sau một giây ngừng gõ, Explorer bắt đầu lượt tìm mới. Tính năng này tìm trong danh sách đã tải và giữ nguyên bộ lọc ở ô tìm kiếm.

Trong **Explorer**, nhập đủ mã như `26-123456` vào ô tìm kiếm để kiểm tra ngay thư mục tương ứng khi danh sách Sample Code theo năm vẫn đang tải. Nếu chỉ nhập một phần tên, kết quả sẽ bổ sung dần trong lúc đọc. Chọn một thư mục ở khung giữa để xem file trong đó và các thư mục con liền kề. Explorer đọc tối đa 3 thư mục con cùng lúc.

Khung giữa và khung bên phải dùng chung danh sách thư mục nhỏ trong 8 giây. Explorer dùng lại danh sách lớn vừa đọc trong tối đa 2 phút. Nếu mất kết nối, Explorer có thể hiển thị danh sách cũ ở chế độ chỉ đọc kèm cảnh báo. Nhấn **F5** để lấy thay đổi mới từ ổ mạng.

Bấm **Đổi tên** ở danh sách file bên phải hoặc dưới bản xem trước để mở công cụ đổi tên PDF theo bộ phận. Kiểm tra ngày viết tay, chỉ tiêu và phương pháp trước khi lưu. Với shortcut, chỉ tên shortcut thay đổi.

Explorer nằm trong thanh chức năng của bản chính, cổng 47892. Để thử riêng trên
máy phát triển, build bằng `cargo build --release --bin tentamus-lab-assistant --features local-preview`.
Bản thử dùng cổng 47893 và thư mục cấu hình riêng.
Trong bản thử, `assets/explorer.js` và `assets/explorer.css` cạnh EXE có thể thay
riêng để thử giao diện; bản release bình thường luôn dùng tài nguyên nhúng.

Explorer dùng RustyFiles để đọc một cấp thư mục, icon loại file từ Windows,
chọn nhiều bằng Ctrl/Shift và kéo mép tiêu đề để đổi độ rộng cột. Chọn một thư mục ở khung giữa
để xem file trực tiếp và file trong các thư mục con liền kề ở khung bên phải.
Bấm tên file để xem nhanh hoặc **Mở** để dùng ứng dụng mặc định. Ngày tạo và dung lượng là của mục trong danh sách, kể cả khi đó là shortcut.
Mỗi lượt đọc tối đa 24 thư mục con, bấm **Xem thêm thư mục con** để đọc tiếp.
Tổng số file chỉ hiện ở khung bên phải. Khung giữa có Link, Tên, Ngày sửa và Kích thước.
F5 tải lại danh sách và xóa cache thư mục con.
Cây chỉ tự mở nhánh hiện tại; cache, lịch sử và dữ liệu tab không dùng đều có
giới hạn. Chuyển thư mục huỷ HTTP/I/O cũ; đọc danh sách, cây và bộ đếm dùng các
nhóm worker riêng có giới hạn. Xem trước không tải lại cùng một tài liệu khi
đổi bố cục và giải phóng iframe/blob khi đóng hoặc chuyển thư mục.
Các ổ giữ nguyên thứ tự theo ký tự ổ đĩa. Kéo thanh ngăn bên trái khung xem
trước để đổi độ rộng; nhấp đúp để về mặc định. Độ rộng, thư mục đang
mở và độ rộng cột tự lưu theo tài khoản Windows trong
`%LOCALAPPDATA%\Tentamus Lab Assistant\ui\explorer.json` (bản thử dùng
`explorer-local.json`), khôi phục khi mở lại. Cấu hình Explorer cũ được chuyển
sang file riêng trong lần đầu sử dụng; bản thử và bản chính không ghi đè nhau.

Test DOM hồi quy: `node tests/explorer-navigation.mjs <linkedom-worker.mjs> <results.json>`.
LinkeDOM chỉ dùng trên máy phát triển để test, không nằm trong bản cài.
Test kiểm tra 180 lượt điều hướng, giới hạn cây/cache/tab, huỷ request và dọn
xem trước. API `/api/explorer/health` chỉ nhận giao diện local, trả số tác vụ
đang giữ/chạy để kiểm tra tài nguyên; không trả nội dung tài liệu.
Test bố cục và lưu/khôi phục: `node tests/explorer-layout.mjs <linkedom-worker.mjs>`.

## Chức năng theo bộ phận

Vào Cấu hình → Chức năng hiển thị, chọn các chức năng cần sử dụng và bấm Lưu cấu hình. Lựa chọn, màn hình và tab con gần nhất được lưu trong config.ini. Lần mở sau quay lại màn hình đó. Cấu hình và Hướng dẫn luôn có sẵn để bật lại các mục đã ẩn. File xuất cấu hình bao gồm những lựa chọn này.

## Biên bản thử nghiệm và Excel → PDF

Trong Công cụ PDF → Đổi tên (Excel–PDF), bấm Thêm Excel. File mẫu đầu tiên tự tạo PDF xem trước; bấm một file ở danh sách bên trái để xem file đó. Kiểm tra sheet, vùng in và tên trong vùng thiết lập. Dùng Zoom, số trang hoặc Mở rộng để đọc PDF rõ hơn. Nếu thay sheet/vùng in, bấm Tạo lại PDF file này. Tạo PDF đã chọn chuẩn bị các file còn lại rồi chọn thư mục ở đáy cửa sổ và lưu. Hai mẫu tự nhận diện là 1.1_BB FOOD (ICP-MS) và Fat_print. Các sheet khác cho nhập vùng in và tên PDF thủ công. Chức năng xuất cần Microsoft Excel cài trên Windows và dùng dữ liệu đã lưu trong workbook. Đổi tên PDF BCKQ là một tab riêng.

Đổi tên PDF có sẵn lấy mã mẫu và chỉ tiêu từ nội dung, cho phép sửa tên trước khi áp dụng. PDF ảnh hoặc bố cục khác cần kiểm tra và nhập tên thủ công nếu không nhận diện đủ.

Trong Ký điện tử PDF và Nối / Gộp PDF, bấm Chọn nhiều PDF rồi dùng Ctrl / Shift để chọn nhiều file cùng lượt. Danh sách chỉ nạp đường dẫn, loại trùng và hiện thời gian nạp; nội dung file được đọc khi bắt đầu xử lý. Hộp chọn chờ đến khi người dùng chọn xong hoặc hủy. Chứng thư Windows/USB Token chỉ được tải khi mở mục ký.

## Quản lý phiên bản

Trong thanh bên, chọn **Xem thay đổi** để đọc changelog GitHub trước khi cập nhật. **Phiên bản đã lưu** cho phép lưu thủ công hoặc chọn bản để khôi phục. Setup lưu bản cài có danh sách file vào thư mục VersionHistory trước khi nâng cấp. Các phiên bản dùng chung file có cùng SHA-256. Cấu hình, API key, rules và tài liệu luôn nằm ngoài bản lưu. Khi quay về bản cũ chưa có mục quản lý phiên bản, chạy lại Setup mới để nâng cấp.

## Kiểm tra nguồn và thời gian thực hiện (v4.10.0)

- AI chỉ chạy khi có tài liệu đọc được hoặc cache đúng file còn hợp lệ. Không có
  file/cache, file rỗng hoặc lỗi định dạng thì dừng trước khi gọi Google; dữ liệu
  dòng Arito và lịch sử trò chuyện không thay thế nội dung file.
- Hỗ trợ PDF/ảnh, Word DOCX, Excel XLS/XLSX/XLSM/XLSB/ODS, PowerPoint PPTX, ODT
  và text UTF-8/UTF-16 (kể cả SQL/YAML hoặc đuôi tùy ý nếu nội dung là văn bản).
  Định dạng nhị phân chưa có bộ đọc sẽ báo rõ. Giới hạn đọc AI là 18 MB/file;
  Office không chạy macro/liên kết ngoài. Đọc text tối đa 120.000 ký tự.
- Khi file gốc offline, chỉ dùng bản text cache có receipt đúng đường dẫn và hash
  còn khớp, ghi rõ **Cache khi offline**. Không có cache hợp lệ thì dừng.
  Chọn đọc lại bắt buộc cần file gốc; không âm thầm dùng cache khi ép đọc lại.
- Thanh trạng thái chung ở đáy cửa sổ hiển thị tác vụ, tiến độ, nguồn, model và
  thời gian chạy cho tất cả tab. **Lịch sử thời gian** giữ tối đa 100 lượt trong
  phiên, so thời gian lần trước cùng tác vụ/tab, xuất JSON để phân tích. Lượt lỗi,
  bị chặn và hủy có trạng thái riêng; health/sync polling không làm nhiễu lịch sử.

## OCR độc lập

Trong thanh bên, mở **OCR độc lập** (Alt+8), chọn một hoặc nhiều file rồi bấm **Đọc thành chữ**. Có thể sửa kết quả, sao chép hoặc tải TXT UTF-8. Không cần mở hồ sơ. Mặc định xử lý trên máy; không đổi file gốc, không lưu nội dung vào lịch sử Gemini và không ghi Arito.

- **PDF:** ưu tiên chữ có sẵn, OCR trang không có chữ. Nếu trang có vài dòng chữ nhưng phần còn lại là ảnh scan, bật **Ép OCR mọi trang PDF**. Tối đa 100 trang mỗi file.
- **Ảnh:** PNG, JPEG và các ảnh đọc được bằng WebView (thường có BMP, WebP, GIF khung đầu, AVIF). Nếu Windows không đọc được TIFF/HEIC, đổi sang PNG/JPG hoặc PDF trước.
- **Tài liệu:** trích chữ từ DOCX, PPTX, ODT, XLS/XLSX/XLSM/XLSB, ODS, CSV và văn bản UTF-8/UTF-16 (UTF-16 phải có BOM). Không chạy macro hoặc trích ảnh nhúng trong tài liệu Office; có thể xuất tài liệu sang PDF để OCR. Định dạng nhị phân chưa hỗ trợ, file lỗi và file có mật khẩu báo riêng, không chặn các file khác.
- **Dùng Gemini đọc vùng khó** mặc định tắt. Khi bật, dùng API key và model đã lưu trong Cấu hình. Bộ OCR sẵn có đọc tại máy và khoanh vùng cần kiểm tra; vùng khó có thể gồm cả ảnh hoặc trang scan nếu không khoanh được nhỏ hơn. Chỉ ảnh vùng cần thiết được gửi, không gửi file PDF/Office gốc. Tối đa 12 trang scan mỗi file; nếu Gemini lỗi, giữ OCR tại máy. Kết quả còn vùng chưa chắc sẽ có cảnh báo.
- Mỗi lượt tối đa 30 file, mỗi file tối đa 32 MiB. Không cài thêm PaddleOCR-VL.

## OCR Gemini, dự phòng và cấu hình di động (v4.9.0)

- Trong PDF → Đổi tên, chọn **OCR trên máy**, **Tự động Gemini → OCR máy** hoặc
  **Ưu tiên Gemini → OCR máy**. Mặc định giữ OCR máy để không tự gửi tài liệu khi nâng cấp.
  Auto đọc chữ PDF trước; dùng Gemini cho trang scan, profile cần OCR hoặc thiếu trường đặt tên.
- Gemini dùng chung API key/model hiện có, gửi ảnh trang đã chọn theo cấu hình crop/DPI.
  Chỉ lấy JSON phiên âm (`text`, `uncertain`); rules v13 vẫn trích trường và tạo tên.
  Nội dung PDF được coi là dữ liệu, không phải lệnh. Kết quả AI đánh dấu chưa rõ cần kiểm tra.
- Mặc định chờ 25 giây/trang, tối đa 3 trang Gemini/PDF, tối đa 2 kết nối đồng thời.
  Có một lần thử lại ngắn khi lỗi mạng/429/5xx; API key sai, hết quota, timeout,
  phản hồi lỗi hoặc nội dung bị chặn sẽ dùng chữ PDF/Tesseract. Circuit breaker
  tạm ngừng gọi lại khi dịch vụ đang lỗi. Hủy quét bỏ kết quả HTTP cũ ngay, không chặn lượt mới.
- Cache ghi rõ nguồn/model, trạng thái dự phòng và mã log. Kết quả dự phòng do lỗi
  không được cache lâu dài; có thể bỏ chọn **Dùng cache OCR** để đọc lại.
- **Cấu hình → Sao lưu & Log** xuất/nhập JSON có phiên bản, gồm thư mục mẫu,
  model, prompt, rules và tùy chọn copy. Mặc định không xuất API key; có tùy chọn
  kèm key dạng rõ khi người dùng chủ động chọn. Máy nhận giữ key hiện tại trừ khi
  chọn thay key; có thể giữ đường dẫn máy hiện tại. Không chuyển quyền thư mục,
  cache, dữ liệu Arito hoặc thiết lập tự khởi động Windows.
- File nhập được kiểm tra trước khi ghi. Lưu config/rules theo file nguyên tử,
  có bản `.bak`; nếu ghi rules lỗi thì khôi phục config cũ. Lưu cài đặt chung chỉ
  cập nhật các trường OCR đã chọn, giữ custom template/regex/alias hiện tại.
- Log JSONL tại `%LOCALAPPDATA%\Tentamus Lab Assistant\logs`, tối đa 5 file × 2 MB.
  Ghi lỗi, fallback, thời gian, lượt quét, đổi tên/hoàn tác và ID đối chiếu trong CSV.
  Không ghi nội dung OCR, API key hay đường dẫn tài liệu đầy đủ. Có lọc/xem và
  xuất chẩn đoán JSON; chức năng chuyển cấu hình/log chỉ nhận origin của giao diện local.

Tài liệu giao thức: [Gemini generateContent](https://aistudio.google.com/api-reference/generate-content),
[ảnh đầu vào](https://aistudio.google.com/docs/image-understanding),
[cấu trúc JSON](https://aistudio.google.com/docs/structured-output).

## Cập nhật bản vá từ v4.20.20

Hồ sơ & Kết quả có 4 prompt riêng trong Cấu hình: Trích xuất KQ, Đối chiếu Arito,
Đối chiếu tất cả file mẫu và Tóm tắt file. Khi bấm nút, hướng dẫn được gửi ngầm;
hội thoại chỉ hiện tên thao tác. Các prompt tùy chỉnh cũ được giữ lại. Nút
**Ẩn xem file** giữ danh sách và Gemini; bấm **Hiện xem file** ở đầu khung Gemini
để khôi phục. App nhớ cách bố trí đã chọn.

- Máy đã có phần mềm: tải `Tentamus_Lab_Assistant_v4.20.37_Patch.exe` ở GitHub
  Release và chạy một lần để chuyển sang cơ chế cập nhật mới. Gói này dùng lại
  mô hình OCR trên máy, không mở trình cài Setup. Lưu công việc trước khi xác nhận;
  phần mềm sẽ tự mở lại.
- Từ v4.20.20: bấm **Xem thay đổi và cập nhật** trong phần mềm. App hiển thị
  dung lượng thực tế cần tải, số file thay và số file dùng lại; chỉ tải các gói
  chứa file bị thiếu/thay đổi. Bộ OCR/runtime giữ nguyên khi nội dung không đổi.
- App kiểm tra SHA-256, sao lưu bản hiện tại và phục hồi nếu cập nhật không
  hoàn tất. Cấu hình, API key và quy tắc đặt tên riêng được giữ lại.
- Giao diện hiện được nhúng trong EXE: bản sửa giao diện vẫn thay EXE và mở lại
  app, nhưng không tải lại cả bộ OCR hoặc chạy Setup.
- Máy mới dùng bộ `*_Lite_Setup.exe` gần nhất trong Releases rồi cập nhật từ app.
  Bản phát hành cũ chưa có danh mục bản vá vẫn dùng cơ chế Setup như trước.
- Khi phát hành: `installer/build_setup.ps1 -StageOnly` chuẩn bị payload;
  `python installer/build_patch.py --payload <payload> --output dist` tạo bản vá,
  danh mục cập nhật và các archive. Builder tái sử dụng archive không đổi từ bản
  phát hành trước. Python chỉ dùng trên máy build, không cài vào máy người dùng.
  Workflow mặc định phát hành patch; tùy chọn `include_full_setup` tạo thêm Setup
  cho máy mới, `include_webview2` tạo Setup kèm runtime offline.

## EXE Rust WebView (v4.7.0)

EXE mở giao diện v13 trong cửa sổ Windows riêng bằng Microsoft WebView2, mặc định
vào Đổi tên PDF. Giao diện HTML/CSS, các API localhost và bộ xử lý Rust được
dùng chung với bản web. Không có Python/PyInstaller.

Từ v4.7.1, CSV xuất trong EXE được lưu vào thư mục Downloads của Windows,
không bật bảng tải xuống che thanh công cụ. File trùng tên được thêm số thứ tự.

- Đóng cửa sổ sẽ ẩn vào khay, giữ Bridge chạy nền cho Arito/Chrome/Edge.
- Nhấp đúp EXE khi đã chạy sẽ hiện lại cửa sổ hiện có, giữ dữ liệu đang làm.
- `--background`: chỉ chạy nền, dùng cho Windows startup. `--tab=rename`,
  `--tab=settings`, `--tab=m1a` mở màn hình tương ứng.
- Tiện ích giữ popup/Alt+Q, M1A/ĐKKN và đồng bộ hai chiều như trước. Bản mới
  thêm nút mở EXE; nút Màn hình 2 ưu tiên EXE khi Bridge hỗ trợ. Bản tiện ích
  cũ vẫn kết nối các API 127.0.0.1:47892. Setup cập nhật thư mục đã nạp; lưu công việc
  rồi F5 Arito để dùng mã mới.
- WebView2 dùng profile riêng tại `WebView2Data` cạnh EXE; không dùng tài khoản,
  cookie hoặc tiện ích trong profile Chrome/Edge. Tiện ích Arito tiếp tục chạy trong trình duyệt.
- Trong giai đoạn kiểm thử, mặc định build **Lite** dùng WebView2 đã có trên máy.
  Nếu thiếu Runtime, Setup tải Evergreen Bootstrapper chính thức, kiểm tra chữ ký
  Microsoft, cài im lặng và xác nhận Runtime có thật trước khi thay đổi ứng dụng.
  Lỗi mạng/cài đặt dừng Setup, ghi log; không báo cài xong khi Runtime chưa có.
  Chỉ bản **Full** được build với `-IncludeWebView2` mới kèm bộ cài offline x64.
  Giữ extension Chrome/Edge để liên kết với Arito.
- Máy mới nạp `Tentamus_Lab_Assistant_Extension` một lần. Khi nâng cấp, Setup đọc
  đăng ký extension Chrome/Edge và cập nhật đúng thư mục đã nạp, kể cả đường dẫn
  cũ hoặc khi đổi nơi cài EXE. Không sửa Preferences, chính sách hay trạng thái
  bật/tắt extension. Đường dẫn và key hiện có được giữ để ID không thay đổi.
- Extension kiểm tra bản mới mỗi phút, tự tải lại sau khi Setup hoàn tất. Với bản
  cũ chưa có cơ chế này, mở popup extension hoặc mở lại trình duyệt một lần để
  kích hoạt. Trang Arito đang mở cần F5 sau khi lưu công việc; không tự tải lại
  trang có thể đang nhập dữ liệu. Các API đồng bộ giữ nguyên.

Build vẫn chỉ cần Rust/Cargo + PowerShell. Loader WebView2 được liên kết tĩnh
vào EXE MSVC. Bộ cài giữ PDFium, Tesseract và dữ liệu OCR để bảo toàn chức năng v13.

## Build từ mã nguồn
```bash
cargo build --release
./pdf-renamer/build.ps1
```
Binary đầu ra: `target/release/tentamus-lab-assistant.exe`

Lệnh `prepare_webview2.ps1` tải bộ cài offline trên máy build và kiểm tra SHA256,
kích thước, chữ ký Microsoft theo `installer/WebView2/runtime.json`. File Runtime
lớn không lưu trong Git; chỉ chạy lệnh này khi chủ động build Full.
Người dùng cài bằng Setup.exe; không cần chạy BAT hay PowerShell.

## Quét thư mục RustyFiles (v4.9.0)

Phần liệt kê, xử lý đường dẫn dài và kiểm tra máy chủ SMB được port từ RustyFiles
commit `a1743d787f0b54d3b5958ac93910b7233410dba9` theo giấy phép MIT;
xem `src/rustyfiles/PROVENANCE.md` và `LICENSE` trong cùng thư mục.
Folder mẫu/Arito và tìm PDF v13 dùng chung bộ liệt kê Win32 theo lô.
Danh sách xuất hiện dần; kết quả shortcut và OCR cập nhật từng dòng. Khi đổi
folder hoặc bấm Dừng quét, client hủy request, backend hủy công việc theo mã
trang/lượt và bỏ kết quả cũ. Mỗi cửa sổ có mã riêng nên không hủy lượt của cửa sổ khác.
Việc hủy có kiểm tra giữa các bước, ngắt I/O đồng bộ khi driver hỗ trợ và dừng
Tesseract của lượt cũ. Lệnh PDFium native đang thực thi kết thúc trước khi nhả
khóa; không cưỡng bức kết thúc luồng hoặc tiến trình ứng dụng.
Quét đệ quy không đi vào junction/symlink thư mục để tránh vòng lặp. Bộ xử lý
đặt tên, kiểm tra trùng và đổi tên/hoàn tác v13 được giữ lại; chỉ cho đổi tên sau
khi lượt quét hoàn tất và đã kiểm tra xung đột toàn bộ kết quả.

## Build bộ cài một file

Sau `cargo build --release --locked`, chuẩn bị native như trên rồi chạy:

```powershell
./installer/build_setup.ps1
```

Script tải compiler NSIS 3.13 đã ghim SHA256 trên máy build, tạo manifest kiểm tra
từng file và xuất `dist/Tentamus_Lab_Assistant_v4.12.0_Lite_Setup.exe`. Máy client không cần
Rust, NSIS hoặc Python. Build Full có Runtime offline bằng `./installer/build_setup.ps1 -IncludeWebView2`.
`-CompatibilityZip` tạo thêm ZIP dành cho bộ tự cập nhật phiên bản cũ.
Script cài đặt chỉ giải nén vào thư mục tạm và được NSIS dọn sau khi chạy. Thư mục
ứng dụng không chứa BAT, PS1 hay cấu hình mẫu. Helpers cũ trong danh sách file đã
cài được chuyển về thư mục log dự phòng; giữ nguyên config, rules và dữ liệu.
Gỡ ứng dụng qua Windows Installed Apps hoặc `Uninstall.exe`, giữ cấu hình/dữ liệu.
Setup kiểm tra quyền ghi, dừng đúng EXE đang cài và chờ thoát, kiểm tra file sau
khi chép và xác nhận API đúng phiên bản đã chạy. Lỗi file/quyền/chính sách dừng
cài đặt, ghi rõ bước và đường dẫn vào `%LOCALAPPDATA%\VietNQFileTool-SetupLogs`;
không báo thành công khi EXE chưa chép hoặc chưa chạy được. EXE trên Desktop được tạo và kiểm tra trước khi báo thành công. Registry startup
là bước tùy chọn: nếu bị chính sách chặn, log ghi cảnh báo riêng.
Bộ cài không thay đổi chính sách bảo vệ của Windows hay phần mềm bảo mật.


## Đổi tên PDF trên giao diện 127.0.0.1 (v4.6.0, Rust)

Vào **Công cụ PDF → Đổi tên PDF tự động** tại http://127.0.0.1:47892/.
Giao diện có bố cục 4 phần như LocalPDFRenamer v13:
1. Chọn thư mục hoặc nhiều file PDF, quét thư mục con và chọn nhóm báo cáo.
2. Mẫu tên, số trang, ngôn ngữ OCR, luồng xử lý; sửa rules và xuất CSV.
3. Bảng kết quả bên trái; PDF bên phải với chuyển trang, zoom và vạch kéo đổi độ rộng.
4. Sửa tên, ngày, số báo cáo, khách hàng, số xe, TFR, mã số thuế; tạo lại tên và áp dụng sửa.

Tiến độ và thời gian quét hiển thị trên trang. Đổi tên/hoàn tác cũng thực hiện
ngay tại đây. Quét, đọc text, quy tắc v13, cache, dựng ảnh xem trước và gọi OCR
được triển khai trong Rust. PDFium native đọc/dựng PDF, Tesseract native OCR
tiếng Việt/Anh trên máy; bộ cài không chứa Python, bytecode hoặc PyInstaller.

Rules nằm tại PDFRenamer/rules.json; nhật ký hoàn tác web là rename_undo.json.
Lần đầu nâng từ v4.4.1 phải dùng Setup đầy đủ để bổ sung PDFRenamer.
Để build: chạy ./pdf-renamer/build.ps1 và cargo build --release --locked.
Đóng gói target/native/PDFRenamer thành thư mục PDFRenamer cạnh exe.
Chạy cargo test --locked để kiểm tra dữ liệu đối chiếu v13 và PDF/OCR native.
Xem pdf-renamer/PROVENANCE.md về dữ liệu đối chiếu và thư viện native.

## Gemini cho Excel–PDF và đặt tên hồ sơ (v4.13.0)

Trong Đổi tên PDF BCKQ và Đổi tên (Excel–PDF), bật Gemini riêng cho từng loại tài liệu. Chỉnh prompt tại Cấu hình → Gemini / OCR. Bật một mục chỉ lưu lựa chọn; dùng Thêm file hoặc Đọc lại và gợi ý tên để áp dụng cho tài liệu. Nội dung đọc được gửi tới Google khi bật.

Excel ưu tiên Print Area đã lưu của sheet (hỗ trợ nhiều khung). Chưa đặt thì dùng mẫu ICP/Fat, hoặc gợi ý theo vùng dữ liệu. Vẫn sửa được sheet, vùng in và tên trước khi tạo/lưu. Xuất bằng Microsoft Excel trên máy từ bản sao chứa giá trị đã lưu; không tính lại hay sửa workbook nguồn.

Gemini cho Excel nhận giá trị ô đã lưu và thông tin sheet/vùng in; PDF hồ sơ nhận chữ và ảnh tối đa ba trang. BCKQ dùng Gemini để đọc rồi áp dụng rules và mẫu tên v13. Thiếu key, quota, lỗi mạng/timeout/JSON hoặc gợi ý không chắc chắn sẽ giữ kết quả trên máy, hiện lý do dự phòng và cho nhập tên thủ công nếu chưa nhận diện được. Prompt và lựa chọn từng chức năng được lưu trong config.ini và theo file xuất cấu hình.

Từ v4.13.1, mẫu ICP/Fat đã nhận diện đủ luôn được giữ theo bộ đọc mẫu, kể cả khi bật Gemini hoặc bấm Đọc lại. Gemini hỗ trợ hồ sơ chưa đủ thông tin; phần mềm hiện rõ nguồn tên và lý do không cần gọi AI.

## Mẫu hồ sơ bằng config (v4.14.0)

Trong Công cụ PDF → Đổi tên (Excel–PDF) → Quản lý mẫu, tạo/nhân bản mẫu rồi cấu hình sheet, vùng mã, danh sách chỉ tiêu, vùng nhãn và cột hoặc dòng kết quả. Có regex để nhận mã mới và kết quả định tính; tên hỗ trợ {codes}/{elements}. Vùng in Excel đã lưu được ưu tiên; vùng dự phòng có {last_row} nếu đã cấu hình dò dòng cuối.

Có thể chỉnh config trước rồi thêm prompt, hoặc chọn file mẫu, mô tả quy tắc và bấm Gemini tạo/sửa bản nháp. Bản nháp chưa thay đổi config đang sử dụng. Chạy thử để đối chiếu tên, mã mẫu, chỉ tiêu, sheet/vùng in; bấm Lưu config để dùng cho file mới hoặc Đọc lại. Lỗi Gemini vẫn chỉnh và chạy thử trên máy được. Mẫu đã xác định đủ không cần gọi Gemini lại.

Với PDF, chọn nguồn chữ theo bố cục bảng, chữ PDF gốc hoặc cả hai; xem phần Chữ PDF để kiểm tra quy tắc. Quy tắc PDF có dấu hiệu nhận dạng và hai nhóm regex (chỉ tiêu)(phần kết quả). Config được lưu trong RecordTemplateSettings của config.ini, có bản .bak, xuất/nhập JSON mẫu riêng và đi theo cấu hình toàn ứng dụng. Không cần nâng cấp phần mềm cho các biến thể nằm trong bộ chọn/quy tắc hiện có; nghiệp vụ xử lý ngoài các khả năng đó cần bổ sung lõi.

## Lingua (bản thử nghiệm v4.20.46)

Chọn **Lingua** ở thanh bên ứng dụng Windows hoặc nhấn **Alt+9** khi giao diện chính có tiêu điểm. WhatsApp mở trước. Chọn Microsoft Teams, Zalo Web hoặc Outlook để đổi dịch vụ. Đăng nhập trong khung trái. Phiên được giữ trong hồ sơ WebView2 của Tentamus theo chính sách của từng dịch vụ. Nếu dùng máy chung, đăng xuất sau khi làm việc.

Kéo thanh phân cách giữa cuộc trò chuyện và trợ lý để chỉnh độ rộng. Nhấp đúp để trở về mặc định. Có thể chọn thanh này bằng Tab rồi dùng phím mũi tên trái/phải hoặc Enter.

### Thông báo Lingua

Chọn **Lingua → Thông báo**. Mở và đăng nhập từng dịch vụ cần theo dõi ít nhất một lần. Sau đó Tentamus mở lại các dịch vụ đã dùng và còn bật thông báo, kể cả khi khởi động ở khay hệ thống. Nhấn **Gửi thử** để kiểm tra dịch vụ đang chọn. Nhấp vào thông báo trong lúc Tentamus chạy để trở về dịch vụ tương ứng. Nút X ẩn cửa sổ xuống khay, thoát hẳn ứng dụng sẽ dừng theo dõi.

- Mỗi 4 giây, Tentamus kiểm tra số chưa đọc mà dịch vụ hiển thị trên tiêu đề hoặc huy hiệu. Huy hiệu có thể đếm hội thoại thay vì từng tin. Thư đang xem, tin được đánh dấu đã đọc ngay, số đếm bị giới hạn hoặc không đổi có thể không tạo thông báo. Trong 10 giây đầu sau khi tải trang, ứng dụng ghi nhận số ban đầu. Các lần tăng liên tiếp trong 6 giây trên cùng dịch vụ chỉ báo một lần.
- Mặc định bật âm thanh và ẩn nội dung. Tắt thông báo của từng dịch vụ vẫn giữ huy hiệu cho trang đang mở. Nếu bật xem trước, Windows có thể hiện một đoạn ngắn từ danh sách chưa đọc, kể cả trên màn hình khóa. Việc kiểm tra số không dùng Gemini.
- Nếu không thấy thông báo thử, kiểm tra Windows Settings → System → Notifications, chế độ Không làm phiền và quyền của Tentamus Lab Assistant. Nếu một dịch vụ cũng đang bật thông báo riêng, có thể nhận thêm thông báo từ chính dịch vụ.

### Dịch trực tiếp

Trong Outlook, mở thư ở vùng đọc rồi chọn **Bật dịch**. Khi đổi thư, bản dịch tự cập nhật theo nội dung hiển thị. Chức năng này dịch văn bản thân thư, không mở tệp đính kèm. Thư dài trên 24.000 ký tự cần chọn từng phần trong Nâng cao.

Chọn **Bật dịch** và xác nhận để gửi văn bản hiển thị đến Gemini theo cấu hình của Tentamus. Trong khi bật, ứng dụng kiểm tra khoảng ba giây một lần và dịch những mục mới. Việc này tiếp tục khi đổi cuộc hội thoại trong cùng dịch vụ. Chỉ bật với nội dung được phép chia sẻ. Chọn **Tạm dừng** trước khi mở nội dung riêng tư. Yêu cầu đã gửi không thể thu hồi. Đổi dịch vụ hoặc rời tab sẽ tắt dịch và xóa khung trợ lý.

Bộ đọc tìm tối đa 15 mục hiển thị trên trang chính, có thể gồm cả trích dẫn hoặc toàn bộ email. Để dịch riêng một đoạn, mở **Nâng cao**, chọn văn bản, bấm **Lấy nội dung** hoặc dán vào ô văn bản rồi chọn **Dịch sang tiếng Việt**.

### Soạn & Trả lời

- Chọn giọng văn, nhập ý bằng tiếng Việt hoặc dùng một trong bốn câu mẫu. Nhấn **Ctrl+Enter** hoặc **Dịch** để tạo bản tiếng Anh. Nếu tính năng Nói không có trên máy, đặt con trỏ trong ô nhập rồi dùng Windows + H.
- Bấm **Gợi ý 3 câu** để nhận ba bản nháp. Mặc định các tác vụ soạn gửi cả ngữ cảnh đang hiển thị đến Gemini. Bỏ chọn **Dùng ngữ cảnh đang hiển thị** trong **Tùy chọn trả lời** để soạn chỉ từ ý đã nhập.
- Kiểm tra người nhận, số liệu và thời hạn. Mở một ô soạn trống rồi **Chèn bản nháp** hoặc **Sao chép**. Ứng dụng không tự gửi.

Tab Lingua dùng WebView2 và không yêu cầu tiện ích. Trên trình duyệt ngoài vẫn có thể dùng Ctrl+Shift+Y với tiện ích Tentamus.

Chạy `node tests/lingua-browser.cjs` và `node tests/translation-browser.cjs` với Playwright và Chrome để kiểm thử với trang mẫu và phản hồi Gemini mô phỏng. Cần thử riêng đăng nhập, nội dung thực và mô hình Gemini trước khi phát hành.
