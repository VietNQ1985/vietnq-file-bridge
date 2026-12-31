# Changelog — Tentamus Lab Assistant

Tất cả thay đổi quan trọng của **Tentamus Lab Assistant** (`© 2026 Nguyễn Quốc Việt (VietNQ) · Tentamus Vietnam LLC`).

Kho mã nguồn & phát hành: https://github.com/VietNQ1985/vietnq-file-bridge

---

## [v4.20.53] — 2026-12-31

### Cấp quyền thông báo WhatsApp ngay trong Tentamus

Mở **Tin nhắn → WhatsApp → 🔔 Thông báo**. Trong mục **Thông báo gốc WhatsApp**, chọn **Cấp quyền** hoặc **Chặn**, sau đó bấm **Tải lại**.

- Xem trạng thái quyền của web.whatsapp.com ngay trong ứng dụng.
- Quyền này độc lập với cảnh báo số tin chưa đọc của Tentamus. Bản cập nhật không tự cấp quyền.

Máy đã cài có thể cập nhật trong **Cấu hình & Cập nhật** hoặc chạy **Patch.exe**. Máy mới dùng **Lite_Setup.exe**.

## [v4.20.52] — 2026-12-31

### Lingua và Kiểm tra hồ sơ

- Sửa lỗi dịch trực tiếp trên WhatsApp đọc lại câu trích dẫn và bỏ sót nội dung trả lời.
- Thêm Kiểm tra hồ sơ theo mã mẫu và chỉ tiêu từ lưới Arito. Hỗ trợ PDF, OCR trên máy, Excel, xem trang bằng chứng và xuất kết quả kiểm tra.
- Vào **Cấu hình & Cập nhật → Kiểm tra hồ sơ** để chọn phạm vi và quản lý thư viện. Gemini là tùy chọn. Khi xác nhận gửi, toàn bộ PDF liên quan và thông tin mẫu, chỉ tiêu sẽ được gửi cho Gemini.

Máy đã cài có thể cập nhật trong **Cấu hình & Cập nhật** hoặc chạy **Patch.exe**. Máy mới dùng **Lite_Setup.exe**.

## 4.20.51 · Bản thử nghiệm

- Nút Kiểm tra hồ sơ quét ngay và hiển thị kết quả trong khung Gemini, có xuất Excel và mở trang bằng chứng.
- Chọn phạm vi, bật Gemini hoặc Excel và quản lý thư viện tại Cấu hình & Cập nhật → Kiểm tra hồ sơ.

## 4.20.50 · Bản thử nghiệm

- Thêm nút Kiểm tra hồ sơ cạnh Tóm tắt file trong khung Gemini, dùng chung màn hình kiểm tra với thanh xem trước.

## 4.20.49 · Bản thử nghiệm

- Kiểm tra PDF mặc định theo mã mẫu và chỉ tiêu. Đọc lớp chữ, OCR trên máy cho trang scan và tùy chọn Gemini cho chữ viết tay.
- Mở trang bằng chứng, xác nhận cho báo cáo hiện tại. Có thể quét thêm Excel.

## 4.20.48 · Bản thử nghiệm

- Kiểm tra hồ sơ tự dùng Folder mẫu đã khai báo, thay mã mẫu theo từng dòng và giữ phạm vi bộ phận hoặc tất cả. Nút Mặc định khôi phục đường dẫn sau khi chọn tạm.

## 4.20.47 · Bản thử nghiệm

- Kiểm tra theo mã mẫu và chỉ tiêu từ lưới Arito. Đọc Excel, shortcut, PDF có lớp chữ và xuất bảng kiểm tra.
- Đồng bộ quy tắc từ thư mục nội bộ, phân quyền duyệt theo bộ phận và hỗ trợ ngưng, duyệt lại. Xem RECORD_LIBRARY.md.

## [v4.20.46] — 2026-12-30

- Lingua hiện số chưa đọc và thông báo Windows cho Outlook, WhatsApp, Microsoft Teams và Zalo Web. Nhấn thông báo để mở dịch vụ tương ứng khi ứng dụng đang chạy.
- Bật/tắt theo dịch vụ, tùy chọn âm thanh và đoạn xem trước. Mặc định giữ kín nội dung. Chọn Gửi thử để kiểm tra.
- Duy trì các dịch vụ đã mở khi thu nhỏ xuống khay hệ thống. Không gọi Gemini để kiểm tra thông báo.

## [v4.20.45]

- Bổ sung bộ đọc thân thư Outlook cho vùng đọc không gắn nhãn, khung thư cùng nguồn và Outlook Cloud. Chia thư dài thành các đoạn và hiển thị từ đầu thư.
- Kiểm thử đổi email, loại bỏ bản nháp và mục xem trước trong danh sách thư.

## [v4.20.44]

- Kéo thanh phân cách để đổi độ rộng trợ lý Lingua. Nhớ kích thước và cho phép nhấp đúp để đặt lại.
- Giữ vị trí cuộn khi người dùng đang đọc các tin phía trên.

## [v4.20.43] — 2026-12-29

- Dùng trường tiếng Việt của Gemini khi hiển thị, lưu tạm và sao chép bản dịch. Giữ tiếng Anh cho bản nháp trả lời. Không lặp hai dòng khi nội dung đã giống nhau.

## [v4.20.42] — 2026-12-29

- Đọc tin đang hiển thị trong Teams theo vùng chat, mã tin nhắn và các đoạn nội dung. Loại bỏ danh sách bên trái và các dòng ẩn.
- Dùng cùng bộ đọc cho dịch trực tiếp và gợi ý trả lời. Khi không đọc được hội thoại, có thể gợi ý dựa trên ý đã nhập.
- Nhận diện thêm vùng tin nhắn Zalo Web.

## [v4.20.41] — 2026-12-29

- Đặt xác nhận bật dịch ngay trong thẻ Dịch trực tiếp để cửa sổ chat không che nút. Có thể chọn Hủy hoặc nhấn Esc.

## [v4.20.40] — 2026-12-29

- Sửa vùng web trắng trong Lingua bằng cửa sổ con riêng cho từng dịch vụ WebView2.
- Mở WhatsApp mặc định, thêm Zalo Web bên cạnh Teams và Outlook.
- Dịch từng tin theo yêu cầu bật dịch. Thêm thẻ Soạn & Trả lời với câu mẫu, giọng văn, Ctrl+Enter và ba gợi ý.

## [v4.20.39] — 2026-12-29

- Thêm tab Lingua trong ứng dụng Windows với Outlook, WhatsApp và Teams trên WebView2. Khung trợ lý bên phải hỗ trợ dịch, soạn và chèn bản nháp theo yêu cầu.
- Giữ phiên khi chuyển dịch vụ, xóa văn bản trợ lý khi đổi dịch vụ và bảo vệ ô soạn đã có nội dung.

## [v4.20.38] — 2026-12-29

- Thêm Dịch & trả lời bằng Gemini, gồm dịch Anh–Việt, ba gợi ý theo ngữ cảnh, soạn theo ý muốn và sửa tiếng Anh.
- Tiện ích Chrome/Edge hỗ trợ Ctrl+Shift+Y để lấy đoạn đã chọn, đọc nội dung hiển thị theo yêu cầu trên Outlook Web, Teams Web và WhatsApp Web, sao chép hoặc chèn bản nháp. Người dùng tự kiểm tra và gửi.

## [v4.20.37] — 2026-12-15

- Gỡ chức năng tạo, xem trước và lưu PDF giữ bố cục khỏi **OCR độc lập**. Không thay đổi đọc thành chữ, lưu TXT, tùy chọn Gemini hoặc các công cụ PDF khác.

## [v4.20.36] — 2026-12-15

- **OCR độc lập: Xem trước và lưu PDF giữ bố cục.** Xem từng trang PDF kết quả trong app trước khi lưu. Nút **Lưu PDF…** mở hộp lưu của Windows, báo rõ đường dẫn khi thành công hoặc lý do khi không lưu được. Hủy lưu không làm mất PDF đã tạo.
- Không cần làm lại OCR để xem hoặc lưu. Tạo, xem và lưu PDF đều xử lý trên máy, không dùng Gemini.

## [v4.20.35] — 2026-12-15

- **OCR độc lập: Xuất PDF giữ bố cục.** Chọn một ảnh hoặc PDF tối đa 25 trang. Bản scan giữ hình trang và thêm lớp chữ để tìm kiếm, sao chép. Không ghi đè bản gốc và không tạo Word chỉnh sửa.
- Chế độ PDF chạy trên máy, không gửi Gemini. Nút **Đọc thành chữ** vẫn có tùy chọn Gemini như trước.
- Máy mới dùng **Lite Setup**; máy đã cài từ v4.20.20 có thể dùng **Cấu hình & Cập nhật** hoặc **Patch.exe**.

## [v4.20.34] — 2026-12-15

- **OCR độc lập có tùy chọn Gemini.** Mặc định đọc trên máy; bật **Dùng Gemini đọc vùng khó** để dùng cấu hình Gemini hiện có của Hồ sơ & Kết quả.
- Chỉ gửi vùng ảnh cần đọc lại hoặc cả trang scan khi không khoanh được vùng. Không gửi PDF hoặc tài liệu Office gốc; nếu Gemini lỗi, vẫn giữ kết quả trên máy.
- Máy đã cài từ v4.20.20 có thể cập nhật qua **Cấu hình & Cập nhật** hoặc dùng gói Patch.

## [v4.20.33] — 2026-12-14

- **Sửa bố cục OCR độc lập.** Chọn file và tùy chọn ở trên, vùng kết quả rộng ở dưới. Nút thao tác không bị kéo dãn; danh sách hiện tên file ngay khi chọn.
- Không thay đổi cách OCR trên máy hoặc dữ liệu Arito.

## [v4.20.32] — 2026-12-14

- **OCR độc lập (Alt+8).** Chọn nhiều file không lọc đuôi, OCR ảnh và PDF scan ngay trên máy. Với PDF có chữ, Office và file văn bản, ứng dụng trích chữ có sẵn; có tùy chọn ép OCR mọi trang PDF.
- **Kết quả dạng chữ.** Có thể sửa, sao chép hoặc tải TXT. File chưa hỗ trợ báo riêng, không chặn các file còn lại. Không gửi file tới Gemini và không ghi vào Arito.
- Máy đã cài v4.20.20 trở lên dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.32_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi cập nhật.

## [v4.20.31] — 2026-12-14

- **Explorer mở thư mục nhanh hơn.** Danh sách Sample Code được gửi theo từng nhóm lớn sau khi hiện các dòng đầu. Khi mở một nhánh ở khung trái, Explorer chỉ đọc đủ số mục cần hiển thị.
- **Giữ thứ tự thư mục.** Chọn thư mục ở khung trái sẽ tô sáng ngay tại vị trí cũ, kể cả khi chọn bằng bàn phím. Thứ tự ổ đĩa được giữ nguyên.
- **Quay lại thư mục lớn.** Khi danh sách đã lưu hết hạn, Explorer hiển thị tạm ở chế độ chỉ đọc trong lúc cập nhật. Nhấn **F5** để đọc lại từ đầu. Lần mở đầu tiên vẫn phụ thuộc vào tốc độ ổ mạng.
- Máy đã cài v4.20.20 trở lên có thể dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.31_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.30] — 2026-12-14

- **Explorer · Gõ tìm nhanh ở cả ba khung** Bấm vào cây thư mục, danh sách giữa hoặc danh sách file bên phải rồi gõ phần đầu tên. Explorer tô sáng và cuộn đến mục khớp. Gõ `bao` để tìm “Báo cáo”, hoặc nhập liền mã mẫu như `26-099999`.
- **Dùng bàn phím** Bấm lặp một chữ cái để chuyển qua các mục cùng chữ đầu. Dùng ↑ hoặc ↓ để di chuyển trong khung đang chọn, **Enter** để mở, **Backspace** để sửa và **Esc** để xóa chuỗi đang gõ. Sau một giây ngừng gõ, lần tìm tiếp theo bắt đầu từ đầu.
- **Thư mục lớn** Gõ tìm trên danh sách đã tải, kể cả các dòng đang nằm ngoài màn hình và file nằm sau nút **Xem thêm file**. Ô tìm kiếm vẫn giữ nguyên bộ lọc.
- Máy đã cài v4.20.20 trở lên có thể dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.30_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.29] — 2026-12-14

- **Đổi tên PDF Vi sinh** Cải thiện nhận diện ngày viết tay trên bản quét màu và đen trắng. Có thể xem lại ảnh và gợi ý mã mẫu viết tay trước khi đổi tên.
- **Gemini hỗ trợ phần chưa rõ** OCR luôn chạy trên máy trước. Tùy chọn này mặc định tắt và lưu riêng theo tài khoản Windows. Khi bật, phần mềm chỉ gửi ảnh cắt vùng chưa rõ cần cho tên file. Nếu không khoanh được vùng hoặc ngày Gemini khác ngày trên máy, phần mềm giữ kết quả trên máy để người dùng kiểm tra.
- **Explorer** Cải thiện việc mở lại thư mục và chuyển tab. Khi mất kết nối, danh sách đã lưu tạm được hiển thị ở chế độ chỉ đọc và có cảnh báo. Nhấn **F5** để tải lại.
- **Bộ OCR** Thay gói Tesseract bằng bản gọn hơn, loại bỏ phụ thuộc JBIG và bổ sung thông báo giấy phép thư viện.
- Máy đã cài v4.20.20 trở lên dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.29_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.28] — 2026-12-12

- **Explorer · Tìm mã mẫu** Khi thư mục Sample Code theo năm đang tải, nhập đủ mã dạng `26-123456` vào ô tìm kiếm. Explorer kiểm tra trực tiếp thư mục đó để anh chị có thể mở mẫu sớm. Tìm một phần tên vẫn sử dụng các mục đã tải.
- **Danh sách thư mục** Giảm dữ liệu truyền từ ứng dụng sang giao diện khi đọc thư mục năm. Nếu chuyển tab giữa lúc tải, Explorer đọc lại danh sách bị gián đoạn khi quay về.
- **File trong thư mục con** Khi chọn mẫu ở khung giữa, Explorer đọc song song tối đa 3 thư mục con và giữ thứ tự tên. Mở thư mục vừa xem sẽ dùng lại danh sách trong 8 giây. Nhấn **F5** để lấy thay đổi mới từ ổ mạng.
- Máy đã cài v4.20.20 trở lên dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.28_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.27] — 2026-12-12

- **Explorer** cho phép cuộn và tìm trong các mục đã tải ở panel 2 ngay khi ổ mạng còn trả dữ liệu. Khi mở thư mục con rồi quay lại thư mục **Sample Code 2026**, phần mềm tiếp tục lượt đọc đang chạy. Danh sách lớn đã đọc xong được lưu tạm trong bộ nhớ tối đa 2 phút. Nhấn **F5** để cập nhật ngay nếu có thay đổi từ máy khác.
- **Đổi tên PDF từ Explorer** mở file đã chọn trong công cụ Vi sinh, Hồ sơ thử nghiệm hoặc BCKQ theo quy tắc bộ phận. Kiểm tra tên đề xuất trước khi lưu.
- **OCR Vi sinh trên máy** ưu tiên đọc phần đầu phiếu khi dùng mẫu mặc định, cải thiện nhận dạng chỉ tiêu và phương pháp. Phần mềm kiểm tra chéo ngày viết tay và đánh dấu trường hợp chưa chắc chắn để người dùng xem lại.
- Máy đã cài v4.20.20 trở lên dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.27_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.26] — 2026-12-12

- **Hồ sơ & Kết quả** cho phép kéo mép phải của cả 7 cột. Tên file dài tự xuống dòng. Độ rộng được lưu riêng cho từng tài khoản Windows, độc lập với Explorer. Nhấp đúp mép cột để khôi phục mặc định.
- **Explorer** có nút **Đổi tên** ở từng dòng file bên phải và trong khung xem trước. Bấm **Gợi ý tên** để đọc PDF trên máy theo quy tắc Hồ sơ thử nghiệm, Vi sinh hoặc BCKQ. Kiểm tra tên rồi bấm **Lưu tên**. Phần mềm nhớ quy tắc đã dùng cho bộ phận hoặc thư mục.
- Đổi tên ngay trong khung xem trước giữ nguyên trang PDF đang xem. Đổi tên shortcut chỉ tác động tới shortcut. Có thể hoàn tác thao tác đổi tên gần nhất.
- Máy đã cài v4.20.20 trở lên dùng **Cấu hình & Cập nhật** hoặc chạy **Tentamus_Lab_Assistant_v4.20.26_Patch.exe**. Máy mới cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.25] — 2026-12-12

- Explorer giữ bốn cột ở khung giữa gồm Link, Tên, Ngày sửa và Kích thước. Đã bỏ cột File trong sub và nút Số file. Tổng số file nằm ở khung bên phải.
- Bấm một thư mục để xem file trong đó và các thư mục con liền kề. Khung bên phải có dung lượng, ngày tạo và nút **Mở** từng dòng. Bấm tên để xem nhanh. Với shortcut, dung lượng và ngày tạo thuộc về shortcut.
- Không tự đọc các thư mục chưa chọn. Hủy yêu cầu cũ khi chuyển thư mục, tái dùng danh sách vừa đọc tối đa 8 giây, F5 tải lại. Bấm **Xem thêm thư mục con** để đọc tiếp từng nhóm 24 thư mục.
- Máy có v4.20.20 trở lên dùng **Cấu hình & Cập nhật** hoặc tải **Tentamus_Lab_Assistant_v4.20.25_Patch.exe**. Máy mới có thể cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.24] — 2026-12-12

- Chọn một thư mục ở giữa để xem file trong đó và các thư mục con liền kề. Panel bên phải hiển thị dung lượng, ngày tạo và nút **Mở** cho từng file. Với shortcut, thông tin thuộc về chính shortcut, không cần truy cập file đích khi tải danh sách.
- Bỏ nút Xem trước ở thanh công cụ. Bấm tên file để xem nhanh, kể cả PDF qua shortcut. Bấm **Mở** để dùng ứng dụng mặc định của Windows.
- Đồng bộ số file với panel bên phải. Dấu **+** báo tổng chưa đầy đủ. Với nhiều thư mục con, bấm **Xem thêm thư mục con** để đọc tiếp từng nhóm 24 thư mục.
- Giảm thao tác trên danh sách lớn, tái dùng kết quả đọc trong 8 giây. F5 xóa cache và tải lại.
- Máy có v4.20.20 trở lên cập nhật trong **Cấu hình & Cập nhật** hoặc tải **Tentamus_Lab_Assistant_v4.20.24_Patch.exe**. Máy mới có thể cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.23] — 2026-12-12

- Chọn một thư mục ở khung giữa để xem file trong thư mục đó và các thư mục con liền kề. Khi danh sách đã đọc xong, cột **File trong sub** hiển thị cùng tổng với khung bên phải. Dấu **+** cho biết còn thư mục chưa đọc hết. Bấm **Xem thêm thư mục con** để đọc tiếp từng nhóm 24 thư mục.
- Xem trước PDF và ảnh qua shortcut Windows khi bấm tên file. Đóng xem trước để quay lại danh sách.
- Explorer bỏ bước dò toàn bộ danh sách khi chọn một dòng và không sắp xếp lại khi bật/tắt xem trước. Dùng lại danh sách vừa đọc tối đa 8 giây, thử lại các thư mục lỗi và xóa bộ nhớ đệm khi bấm F5.
- Từ v4.20.20 trở lên, dùng **Cấu hình & Cập nhật** hoặc tải **Tentamus_Lab_Assistant_v4.20.23_Patch.exe**. Máy mới có thể cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.22] — 2026-12-12

- Explorer mặc định hiện **File trong sub** ở khung bên phải. Bấm một thư mục ở khung giữa để xem file trong thư mục đó và các thư mục con liền kề, nhóm theo nơi chứa. Không tự quét các thư mục chưa chọn.
- Đọc lần lượt tối đa 24 thư mục con mỗi lượt. Bấm **Xem thêm thư mục con** để đọc tiếp. Khi đổi lựa chọn, Explorer hủy lượt cũ và bỏ qua kết quả về muộn. Cột số file ở khung giữa tính file trực tiếp của thư mục đã chọn.
- Bấm tên file để xem trước, dùng nút bên cạnh để copy link hoặc mở bằng ứng dụng mặc định. Khung bên phải kéo được và nhớ độ rộng.
- Từ v4.20.20 trở lên, vào **Cấu hình & Cập nhật** hoặc tải **Tentamus_Lab_Assistant_v4.20.22_Patch.exe**. Máy mới có thể cài [Lite Setup v4.20.20](https://github.com/VietNQ1985/vietnq-file-bridge/releases/download/v4.20.20/Tentamus_Lab_Assistant_v4.20.20_Lite_Setup.exe) rồi chạy bản vá này.

## [v4.20.21] — 2026-12-11

- Tích hợp Explorer vào phần mềm, dùng RustyFiles đọc thư mục và icon loại file của Windows. Có thanh địa chỉ, cây thư mục, nhiều tab, tìm trong thư mục, chế độ chi tiết/biểu tượng và xem trước file.
- Chọn nhiều bằng Ctrl/Shift, copy/cắt/dán cùng Windows Explorer, tạo thư mục, đổi tên, copy link và chuyển vào Thùng rác qua Windows Shell. Thư mục mạng/ổ tháo rời không dùng nút Thùng rác. Hoàn tác lần đổi tên/tạo thư mục gần nhất trong phiên.
- Kéo đổi độ rộng cột và khung xem trước; bố cục, trạng thái ẩn/hiện và thư mục đang mở tự lưu riêng theo tài khoản Windows, khôi phục lần sau. Thứ tự ổ đĩa cố định theo ký tự ổ.
- Hiển thị số file trực tiếp trong thư mục con ở nền, không quét đệ quy. F5 đọc và đếm lại; có nút bật/tắt đếm.
- Giới hạn cây, cache, lịch sử và dữ liệu tab để tránh tích lũy sau nhiều lượt chuyển thư mục. Hủy yêu cầu cũ, giới hạn số worker; không tải lại PDF khi kéo bố cục và giải phóng xem trước khi đóng/chuyển thư mục.
- Phát hành gói Patch.exe và manifest cập nhật. Tái dùng tài nguyên OCR/runtime không đổi từ bản trước; giữ cấu hình, API key, rules và extension đã cài.
- Kiểm thử lưu/khôi phục bố cục và tách tài khoản; 180 lượt điều hướng, thứ tự ổ, giới hạn cache/tab, hủy request và giải phóng xem trước.

## [v4.20.20] — 2026-12-11

- Bổ sung đủ 4 prompt có cấu hình riêng: Trích xuất KQ, Đối chiếu Arito, Đối chiếu tất cả file mẫu và Tóm tắt file. Giữ prompt tùy chỉnh cũ; prompt đối chiếu nhiều file mới dùng lại hướng dẫn đối chiếu cũ cho đến khi được lưu riêng.
- Nút prompt gọi hướng dẫn ngầm; hội thoại chỉ hiện tên thao tác ngắn, câu hỏi tự nhập vẫn hiện bình thường.
- Thêm Ẩn/Hiện xem file ở thanh xem file và đầu khung Gemini. Khi ẩn chỉ còn danh sách file và Gemini, nhớ lựa chọn; đóng Gemini sẽ khôi phục khung xem file.
- Thêm cập nhật bằng bản vá trong app: so sánh SHA-256 từng file, hiển thị dung lượng cần tải và dùng lại các file OCR/runtime còn đúng. Chỉ tải các archive chứa file bị thiếu/thay đổi, không chạy Setup khi đã có bản vá tương thích.
- Có gói Patch.exe chuyển tiếp cho bản cài hiện có: dùng bộ cập nhật Rust gốc Windows, không yêu cầu PowerShell/Python và không cần tải lại bộ OCR nếu tài nguyên trên máy còn đúng.
- Sao lưu cả bộ cập nhật và mô hình OCR; kiểm tra gói trước khi đóng app, kiểm tra phiên bản sau khi mở lại và phục hồi bản trước nếu thất bại. Giữ cấu hình, API key, rules riêng và danh tính extension Chrome/Edge.
- Không ghi lại các file runtime/model không đổi. Bản phát hành cũ chưa có manifest patch vẫn có đường cập nhật bằng Setup.
- Builder và GitHub Actions tạo archive cập nhật có kiểm tra hash, dùng lại archive cũ; mặc định tạo patch, bộ Setup đầy đủ là lựa chọn riêng cho máy mới.
- Kiểm thử giao dịch ở thư mục cô lập: chỉ tải App khi OCR không đổi, phục hồi bộ cập nhật/model, file khóa, dữ liệu tải hỏng, file thay đổi trong lúc tải, đường dẫn sai và hiển thị bản vá trong app.

## [v4.20.19] — 2026-12-11

- Sửa bảng Gemini hiện nguyên chữ `<br>` thay vì xuống dòng. Nhận các dạng `<br>`, `<br/>`, `<br />` và dạng đã mã hóa; áp dụng cả tiêu đề và nội dung ô, giữ nguyên ranh giới hàng/cột.
- Giữ nguyên số liệu, dấu so sánh và màu trạng thái đối chiếu; các thẻ HTML khác vẫn được hiển thị dưới dạng chữ. Áp dụng khi hiển thị cả phản hồi mới và phản hồi từ cache, không cần gọi Gemini lại để sửa định dạng.
- Bổ sung kiểm thử định dạng bảng, dấu < / > / ≤ / ≥, trạng thái KHỚP / SAI LỆCH và việc giữ nguyên xử lý escape HTML.

## [v4.20.18] — 2026-12-11

- Thu gọn thông báo sau khi copy: chỉ hiện “Đã copy link file.” / “Đã copy đường dẫn file.” / “Đã copy đường dẫn thư mục.”, không nối thêm đường dẫn hay nội dung clipboard. Áp dụng cả khi dùng Clipboard API và cách copy dự phòng.
- Giữ nguyên nội dung được copy và cách chọn/xem file.

## [v4.20.17] — 2026-12-10

- Ngừng gọi API lệnh M1A/ĐKKN trên trang Nhập kết quả và các tab không liên quan; vẫn kiểm tra lệnh Dừng khi tác vụ OCR còn chạy.
- Mỗi vòng kiểm tra lệnh chỉ giữ một request đang chờ, hủy sau 3 giây kể cả khi đọc JSON bị treo; bỏ phản hồi muộn và giãn nhịp thử lại tới 30 giây khi mất kết nối. Khi rảnh kiểm tra lệnh tối đa khoảng 1 lần/1,5 giây thay vì tạo request mới mỗi 650 ms.
- Gửi trạng thái M1A và đọc cấu hình mô hình cũng có giới hạn chờ; trạng thái chỉ được đánh dấu đã gửi sau xác nhận thành công, cho phép gửi lại sau lỗi.
- Giữ nguyên đường đọc và đồng bộ Sample Code của v4.20.16. Kiểm thử bằng mã extension thực tế trong môi trường mô phỏng: request treo, JSON treo, phản hồi muộn, giãn nhịp, gửi lại trạng thái, trang không liên quan và nhận lệnh Dừng trong khi OCR chạy. Kiểm thử không ghi dữ liệu ERP; chưa xác nhận bản sửa trong phiên Chrome đang mở của người dùng.

## [v4.20.16] — 2026-12-10

- Sửa lỗi Sample Code không tự nhảy từ Arito sang Hồ sơ & Kết quả sau khi cài cập nhật, khởi động lại app hoặc mất kết nối. Chỉ ghi nhận đã gửi sau khi Bridge xác nhận thành công; lần gửi lỗi được thử lại dù vẫn ở cùng mã mẫu.
- Tự gửi lại mã đang chọn khi Bridge báo chưa có trạng thái; dùng lượt kiểm tra sẵn có, không gửi lại cả lưới theo chu kỳ khi không cần.
- Hủy yêu cầu đồng bộ treo sau 3 giây, bỏ xác nhận về muộn và cho phép gửi mã của dòng hiện tại. Không đẩy dòng chưa có mã hoặc tự đồng bộ từ tab Arito đang ẩn.
- Khôi phục đồng bộ khi cửa sổ màn hình 2 còn giữ số thứ tự từ phiên Bridge trước; bấm bật lại Theo Arito sẽ đọc ngay trạng thái hiện tại.
- Kiểm thử trực tiếp mã extension với các tình huống mất kết nối, HTTP 503, xác nhận lỗi, Bridge khởi động lại, đổi dòng, tab ẩn, dòng trống và phản hồi muộn. Kiểm thử không ghi dữ liệu ERP.

## [v4.20.15] — 2026-12-10

- Thêm nút copy link ở trước cột STT trong danh sách file. Copy đường dẫn đích của shortcut khi đã phân giải; thao tác copy giữ nguyên file đang xem. Giữ lại độ rộng các cột đã lưu khi thêm cột Link.
- Sửa lỗi ký PDF ảnh lớn báo `invalid DocMDP/FieldMDP policy` / `Could not find 'endstream' within 10485760 bytes`: đọc đúng độ dài luồng tham chiếu, giữ nguyên dữ liệu nhị phân và các bản ký trước. Vẫn kiểm tra quyền DocMDP/FieldMDP; không chuyển PDF thành ảnh để ký.
- Kết quả ký lỗi hiển thị thêm tên file để dễ kiểm tra từng tài liệu.
- Khi đối chiếu tất cả file mẫu hoặc soát lỗi cả lưới, chỉ đọc các file có chữ `record` trong tên (không phân biệt hoa/thường). Áp dụng bộ lọc trước khi đọc file/cache và trước giới hạn số file; không tự đọc các file khác khi không tìm thấy file có chữ `record`.
- Củng cố nút Dừng Gemini khi I/O Windows đang chờ: hủy là kết thúc, không tự đọc/ghi lại; vẫn giữ thời gian chờ của yêu cầu thường.
- Bổ sung kiểm thử PDF ảnh lớn, dữ liệu nhị phân chứa chữ `endstream`, tham chiếu độ dài lỗi, quyền ký hiện có, ký hai lần và xác minh cả hai chữ ký bằng Windows với chứng thư thử nghiệm tạm trong bộ nhớ.

## [v4.20.14] — 2026-12-10

- Thêm nút Dừng trong khung Gemini và thanh trạng thái, dùng cho hỏi tài liệu, trích xuất/điền KQ, đối chiếu tất cả file mẫu và soát lỗi cả lưới.
- Nút Dừng hủy đúng lượt xử lý: ngừng các bước đọc/OCR tiếp theo, ngắt kết nối Gemini đang chờ và bỏ phản hồi về muộn. Có thể bắt đầu lượt mới mà lượt cũ không ghi đè kết quả hoặc mở lại nút sai trạng thái.
- Hủy cả giai đoạn kiểm tra file/cache; tác vụ đã dừng không được khởi động lại nếu yêu cầu hủy đến trước yêu cầu xử lý.
- Bảo vệ cache khỏi kết quả OCR về sau khi hủy; tệp cache tạm có tên riêng cho từng lần sao chép để việc dừng/chạy lại không đụng nhau.
- Kiểm tra ngắt socket TLS thực tế, hủy sớm, dừng/chạy lại, phản hồi cũ và tình huống hết thời gian chờ.

## [v4.20.13] — 2026-12-10

- Thu gọn tab Hồ sơ & Kết quả: ẩn dòng tên file, dung lượng, ngày sửa và đường dẫn đích của shortcut bên dưới dòng Thư mục khi xem file thành công.
- Thu gọn dòng trạng thái khi trống; vẫn hiển thị thông báo đang xử lý hoặc lỗi khi cần.

## [v4.20.12] — 2026-12-08 (bản thử nghiệm OCR STA)

- Đọc lại các dòng thông tin phụ ở độ phân giải gốc bằng RapidOCR trước khi dùng Gemini; dùng lại mô hình đã đóng gói, không thêm mô hình mới.
- Bổ sung lề ảnh đủ bao toàn bộ dòng chữ và ảnh chi tiết cho mã chủng viết tay; Gemini chỉ bổ sung phần chưa chắc, không chép lại vùng đã hoàn tất.
- Đọc khung và mực trong ô tick ngay trên máy, gắn với mã thiết bị đã được OCR ở hai tỷ lệ. Giữ trạng thái tick đã kiểm chứng khi nhận bản chép từ Gemini; thử trên STA có 008/043/040 được chọn, 009/069/067 để trống.
- Không giữ vĩnh viễn cache “chưa rõ” của vùng phụ; cho đọc lại sau thời gian chờ ngắn và giữ phần đã đọc được nếu mạng lỗi. Bản chép còn vùng chưa rõ không được lưu thành cache hoàn chỉnh.
- Hai vùng thông tin phụ của STA đã đọc lại bằng OCR tại máy rồi Gemini; kiểm tra không còn dấu chưa rõ, giữ nguyên kết quả mẫu.

## [v4.20.11] — 2026-12-08 (bản thử nghiệm OCR)

- Nhúng RapidOCR và mô hình đọc chữ số ngày viết tay vào phần mềm; không cần Python hoặc Ollama trên máy người dùng. Tab Vi sinh ưu tiên đọc tại máy và chỉ nhờ Gemini bổ sung trường còn thiếu/chưa chắc khi bật tùy chọn.
- Tab Hồ sơ & Kết quả đọc PDF có chữ trực tiếp; với bản scan/ảnh, OCR chữ in tại máy rồi gửi vùng chưa rõ, số liệu cần kiểm chứng và nét bút sang Gemini. Giữ đường dự phòng đọc cả tài liệu nếu bộ đọc tại máy không xử lý được.
- Lưu đệm từng trang/vùng theo nội dung; tái dùng vùng hoàn tất và đánh dấu phần chưa đọc rõ, giữ phần chép được thay vì suy đoán.
- Giữ dấu <, >, ≤, ≥, số thập phân và ND/KPH. Đề xuất Arito thiếu chứng cứ/số trang/mã mẫu, mất dấu so sánh hoặc có vùng kết quả chưa rõ không được tự chọn.
- Đã thử bốn PDF được cung cấp, giữ kết quả <10 ở ô chữ và kiểm tra lại tên/ngày Vi sinh. STA còn hai vùng thông tin phụ chưa chắc; bản thử chưa bảo đảm chép đúng toàn bộ chữ viết tay.

## [v4.20.10] — 2026-12-07

- Đổi tên PDF Vi sinh ưu tiên đọc chữ có sẵn và OCR trên máy. Khi thiếu trường, ứng dụng có thể dùng Gemini nếu đã bật.
- Khi đặt tên, bỏ ngày chuẩn bị môi trường và ngày không hợp lệ. Nhận diện thêm mã biểu mẫu có ba chữ số như TM/MB/01.138/F01.
- Sửa bước xử lý ảnh có nền trong suốt, ảnh điện thoại bị xoay và PDF có trang trích được quá ít chữ.

## [v4.20.9] — 2026-12-07

### 🔑 Hướng dẫn tạo Gemini API Key, nút đổi tên hàng loạt & tăng độ chính xác phiếu Vi sinh
- **Hướng dẫn & link tạo Gemini API Key (`assets/viewer_v2.html`):** Thêm hướng dẫn từng bước và link mở thẳng [Google AI Studio (`aistudio.google.com/apikey`)](https://aistudio.google.com/apikey) ngay tại cả ô nhập API Key trong **Cấu hình** lẫn bảng **Gemini AI**.
- **Đổi tên hàng loạt & đọc lại tất cả (`assets/viewer_v2.html`, `assets/micro_records.js`):** Bổ sung nút **`✔ Đổi tên hàng loạt`** nổi bật ngay thanh công cụ trên (song song với nút dưới cùng), nút **`↻ Đọc lại tất cả`** ngay cạnh ô bật/tắt Gemini để quét lại toàn bộ danh sách chỉ với 1 bấm, và tự động đánh số `-2`, `-3` nếu nhiều file trong cùng thư mục trùng tên.
- **Tăng độ chính xác đọc phiếu scan (`src/ocr_opt.rs`, `src/record_intelligence.rs`, `src/record_templates.rs`):** Cắt thêm ảnh zoom độ phân giải cao vùng 34% đầu trang (tăng tương phản mực xanh chữ viết tay cho `Ngày:` / `Ngày kiểm:` + đối chiếu năm từ mã mẫu `26-`), kết hợp ảnh toàn trang để đọc đúng cột **`Đơn vị`** (`CFU/g`, `MPN/g`) trên các phiếu như `Clostridium perfringens` (`ISO 15213-2:2023`) hay `Bacillus cereus` (`AOAC 980.31`).

---

## [v4.20.8] — 2026-12-07

### ↔️ Mở rộng khung danh sách file Vi sinh & kéo giãn tự do cho thao tác nhiều file
- **Mở rộng khung danh sách file (`assets/records.css`, `assets/viewer_v2.html`):** Tăng chiều rộng mặc định cột trái lên `46%`, bỏ giới hạn `max-height: 38%` ở khung danh sách file và thu gọn mỗi dòng file hiển thị 1 dòng tên gốc + 1 dòng tên mới để xem được nhiều file cùng lúc hơn gấp đôi (rê chuột vẫn hiện đầy đủ đường dẫn & tên).
- **Kéo thanh chia ngang/dọc & nút `Thu gọn ô sửa` (`assets/micro_records.js`):** Kéo trực tiếp vách ngăn dọc để nới rộng cột danh sách file sang phải (`28%–72%`), kéo vách ngăn ngang phía trên ô chỉnh sửa để điều chỉnh chiều cao danh sách/ô sửa (nhấp đúp để đặt lại mặc định), hoặc bấm **`Thu gọn ô sửa`** để dành toàn bộ chiều cao cột trái cho danh sách file khi load hàng chục phiếu cùng lúc; tự nhớ kích thước đã chỉnh trong `localStorage`.

---

## [v4.20.7] — 2026-12-07

### ⚡ Tăng tốc đọc PDF Vi sinh lên 5–10 lần & hiển thị tức thì từng file
- **Tắt thinking delay trên trích xuất JSON Vi sinh (`structured_fast`, `src/ocr_provider.rs`, `src/record_intelligence.rs`):** Đặt `thinkingBudget: 0` và `maxOutputTokens: 512` cho yêu cầu tách 6 trường Vi sinh (tự động thử lại nếu model không hỗ trợ tham số này) và chỉ render **trang 1** thay vì tối đa 3 trang; giúp mỗi phiếu giảm từ ~15–30s xuống còn **1–3s**.
- **Nhớ model đang chạy ổn theo API key (`LAST_GOOD_MODELS` + 10s fallback timeout, `src/ocr_provider.rs`):** Khi đã tìm ra model Gemini khỏe, các file kế tiếp ưu tiên dùng ngay model đó thay vì lặp lại chuỗi thử `503`/timeout trên từng file; đồng thời tăng đồng thời tối đa lên 3 luồng.
- **Bỏ bước OCR Tesseract thừa trước khi gọi Gemini (`src/testing_records.rs`):** Với phiếu scan Vi sinh đang bật Gemini, app gửi thẳng ảnh trang 1 lên Gemini Vision mà không ép chạy OCR Tesseract 3 trang trước đó (chỉ chạy OCR trang 1 làm dự phòng khi offline hoặc Gemini lỗi).
- **Xử lý song song 3 luồng & cache theo SHA-256 (`src/testing_records.rs`, `src/record_intelligence.rs`):** Quét nhiều file/thư mục Vi sinh chạy song song tối đa 3 luồng, lưu cache kết quả Vision trong phiên (bấm *Đọc lại file này* sẽ bỏ qua cache).
- **Hiển thị cuốn chiếu từng file (`assets/micro_records.js`):** Đọc xong phiếu nào hiện lên danh sách và xem trước ngay phiếu đó trong lúc các phiếu sau vẫn đang xử lý.

---

## [v4.20.6] — 2026-12-07

### 🔧 Sửa lỗi Gemini Vision fallback & hoàn thiện nhận diện `FDA/BAM`, `Ngày kiểm` Vi sinh
- **Sửa xếp hạng model Gemini (`src/gemini.rs`):** Chặn các model codename thử nghiệm như `gemini-4-neon`, `gemini-4-argon`, `gemini-4-carbon`, `gemini-4-hydrogen` (đang trả `429`/`404`/timeout) đứng trước nhóm model Flash/Pro ổn định (`gemini-3.8-flash`, `gemini-3.6-flash`, `gemini-3.5-flash`, `gemini-2.5-flash`) khi auto fallback.
- **Tối ưu timeout fallback Gemini OCR (`src/ocr_provider.rs`, `src/record_intelligence.rs`):** Tăng số lượt fallback từ 4 lên 6, giới hạn mỗi lượt tối đa `15s` khi còn model dự phòng để một model nghẽn không nuốt trọn tổng thời gian chờ `45s`, và hiển thị nguyên nhân lỗi thực thay vì thông báo chung `"Gemini OCR chưa hoạt động."`.
- **Củng cố nhận diện `FDA/BAM` và `Ngày kiểm:` offline (`src/record_templates.rs`):** Bắt đủ các biến thể `FDA/BAM`, `FDA.BAM`, `FDA|BAM`, `FDA-BAM` để không bị rơi về `BAM Chapter 12-2016`; chấp nhận dấu phân cách OCR `|` hoặc thiếu `:` sau `Ngày kiểm`.
- **Hiển thị rõ ô thiếu dữ liệu (`assets/viewer_v2.html`, `assets/records.css`, `assets/micro_records.js`):** Bỏ placeholder giả giá trị mẫu (`01122026`, `DL-Coliforms-...`) và tô viền cam nhạt (`.micro-missing`) cho các ô `Chỉ tiêu` / `Phương pháp` / `Ngày` chưa đọc được để tránh nhầm lẫn.

---

## [v4.20.5] — 2026-12-07

### 🧫 Tab riêng Đổi tên PDF Vi sinh & Học mẫu PDF nâng cao
- **Tách tab riêng `🧫 Đổi tên PDF Vi sinh` trong Công cụ PDF (`#pdfsub-micro`, `assets/micro_records.js`):** Giao diện tối giản dành riêng cho phòng Vi sinh (bỏ toàn bộ phần Excel), hỗ trợ `+ Chọn PDF Vi sinh…`, `📂 Quét thư mục…`, mặc định bật `Gemini đọc chữ viết tay (phiếu scan)` (tự nhớ lựa chọn theo máy), 5 ô chỉnh nhanh `Loại (DL/DT)`, `ĐVT (MPN/CFU)`, `Chỉ tiêu chuẩn`, `Phương pháp`, `Ngày (ddMMyyyy)` và nút gửi nhanh sang Ký điện tử / Nối PDF. Hỗ trợ ẩn/hiện theo bộ phận (`micro` trong *Cấu hình → Chức năng hiển thị*).
- **Chuẩn hóa đổi tên Vi sinh `{mode}-{analyte}-{unit}-{method}-{date}.pdf` (`src/record_templates.rs`, `assets/record_templates.default.json`):** Cài sẵn mẫu `micro_iso` hỗ trợ cả phiếu Định lượng (`DL`, kèm `MPN`/`CFU` — vd `DL-Coliforms-MPN-ISO 4831-2006-01122026.pdf`, `DL-S.aureus-MPN-FDA-BAM Chapter 12-2016-28112026.pdf`) lẫn Định tính (`DT` — tự rút gọn dấu `-` thừa thành `DT-Salmonella-ISO 6579-1-2017-01122026.pdf`). Tự nhận dạng chuẩn `ISO`, `FDA/BAM Chapter`, `TCVN`, `AOAC`, `SMEWW` (đổi `:` và `/` thành `-`), lấy ngày góc trên trái (`Ngày:` / `Ngày kiểm:`, bỏ qua `Ngày chuẩn bị môi trường` nếu có góc trái, bỏ qua hoàn toàn `Ngày thẩm tra`, `Thời gian đọc kết quả`, `Ngày:` cạnh `Người thẩm tra` và `Ngày ban hành`), tự thêm hậu tố `-2` khi trùng tên trong cùng thư mục.
- **Nâng cấp Học mẫu mới (3 bước) & Quản lý mẫu (`src/record_intelligence.rs`, `assets/record_templates.js`):** Hỗ trợ học trực tiếp từ file `.pdf` mẫu (kèm Gemini Vision đọc chữ viết tay có cấu trúc) với 6 biến mới `{mode}`, `{analyte}`, `{unit}`, `{method}`, `{date}`, `{form_code}` (không còn ép buộc `{codes}`).

---

## [v4.20.4] — 2026-12-07

### ↔️ Kéo giãn trực tiếp từng cột trong Danh sách file & mở rộng cột Tên
- **Kéo viền cột trong bảng (`#fileTable` + `.col-resizer` trong `assets/viewer_v2.html`):** Cho phép kéo trực tiếp ranh giới giữa các cột (`STT`, `Tên`, `Đường dẫn`, `Loại`, `Ngày sửa`, `Size KB`) để nới rộng hoặc thu gọn theo ý muốn (nhấp đúp vào viền cột để đặt lại mặc định); app tự nhớ kích thước các cột đã chỉnh.
- **Khắc phục cột `Tên` bị ép hẹp (`table-layout: fixed` + `.name-clamp`):** Đặt độ rộng mặc định cột `Tên` lên `220px` (rộng gấp đôi) và hiển thị tối đa 3 dòng rõ chữ, không còn bị bẻ vụn từng cụm số thành cột dọc 20–30 dòng.

---

## [v4.20.3] — 2026-12-07

### 🎨 Thu gọn cột Đường dẫn trong bảng Danh sách file
- **Hiển thị gọn 1 dòng thư mục chứa file (`compactFolderCell` + `td.path-col` trong `assets/viewer_v2.html`):** Cột `Đường dẫn` chỉ hiển thị tên thư mục tương đối/thư mục cha thay vì lặp lại toàn bộ tên file dài nhiều dòng; tự động cắt gọn bằng dấu `...` (`text-overflow: ellipsis`) để không làm giãn chiều cao dòng hay kéo hẹp cột khác.
- **Giữ nguyên đường dẫn đầy đủ:** Rê chuột vào ô `Đường dẫn` vẫn xem được toàn bộ đường dẫn gốc; các nút *Copy đường dẫn*, *Mở app*, *Xem trước* và *Gemini AI* vẫn dùng chính xác đường dẫn đầy đủ.

---

## [v4.20.2] — 2026-12-07

### 🛡 Khắc phục lỗi `mã 1` khi khởi chạy thử trên máy client doanh nghiệp
- **Chuẩn hóa đường dẫn 8.3 & so sánh đường dẫn dài (`canonical_or_normalized` trong `src/installer_core.rs`):** Khắc phục tình trạng Windows truyền đường dẫn rút gọn (như `NGUYEN~1`) khiến bước kiểm tra `port 47892` hoặc đối chiếu thư mục cài báo lệch.
- **Đóng mọi bản cũ ở mọi thư mục trước khi cài (`stop_processes_by_names`):** Dừng cả các bản đang chạy lẻ từ `Downloads`/`Desktop` đang giữ cổng `47892` hoặc mutex đơn tiến trình.
- **Không rollback bản cài đã xác thực SHA-256 nếu antivirus/chính sách giữ lúc mở nền (`run_install`):** Sau khi toàn bộ file đã copy & kiểm tra khớp SHA-256, nếu máy client quét antivirus lần đầu khiến tiến trình chạy nền chưa mở kịp cổng `47892` (hoặc bị chặn ghi `.exe` ra Desktop bởi OneDrive/GPO), bộ cài sẽ ghi cảnh báo chi tiết vào log và hoàn tất cài đặt thay vì xóa mất phần mềm vừa cài.
- **Kiểm tra quyền ghi ngay cả khi nâng cấp từ thư mục cũ (`installer/setup.nsi`):** Nếu thư mục cũ lưu trong Registry không còn quyền ghi, `.onInit` tự chuyển về `%LOCALAPPDATA%\Tentamus Lab Assistant`.

---

## [v4.20.1] — 2026-12-07

### 🛠 Bộ cài & Gỡ cài đặt Rust thuần (0% PowerShell) + Tự đổi thư mục khi `C:\` bị khóa
- **Loại bỏ hoàn toàn PowerShell lúc cài/gỡ/khôi phục (`tentamus-lab-assistant-setup.exe`, `src/installer_core.rs`, `src/setup_worker.rs`, `src/update_worker.rs`):** Khắc phục triệt để lỗi `Cài đặt chưa hoàn tất (mã 1)` trên các máy nhân viên bị IT khóa chạy `.ps1` / `powershell.exe`. Toàn bộ kiểm tra SHA-256, xác thực chữ ký Authenticode Microsoft cho WebView2 (`WinVerifyTrust`), dừng tiến trình cũ, cập nhật atomic Extension Chrome/Edge (giữ nguyên ID), tạo Desktop EXE và gỡ cài đặt đều chạy bằng Win32 API thuần.
- **Tự chuyển thư mục mặc định sang `%LOCALAPPDATA%\Tentamus Lab Assistant` khi `C:\` bị khóa quyền ghi (`installer/setup.nsi`):** Tránh lỗi không có quyền tạo thư mục ngoài ổ `C:\` trên máy client không phải Administrator, đồng thời vẫn giữ nguyên thư mục cũ khi nâng cấp.
- **Phát hành đồng thời bản Full (Offline) và Lite trên GitHub Releases:** Tự động đính kèm cả `Tentamus_Lab_Assistant_v4.20.1_Full_Setup.exe` (có sẵn Microsoft WebView2 Runtime) và `Tentamus_Lab_Assistant_v4.20.1_Lite_Setup.exe` theo từng tag phát hành.

---

## [v4.20.0] — 2026-12-06

### ✨ Hộp thoại "Học mẫu mới" 3 bước siêu gọn cho Excel → PDF
- **Nút ✨ Học mẫu mới & gợi ý tự động ngay khi gặp file Excel lạ:** Nếu file Excel mới thêm vào chưa có mẫu chuẩn nhận diện, app tự động hiện thẻ gợi ý **✨ Học mẫu từ file này** ngay trong cột thiết lập.
- **Quy trình 3 bước không cần hiểu Regex hay tọa độ ô (`#quickTemplateDlg`, `assets/record_templates.js`):**
  1. Chọn 1 file Excel mẫu đại diện (hoặc lấy luôn file đang xem).
  2. Đặt tên mẫu + nhập ví dụ tên PDF muốn xuất (hoặc bấm nhanh 3 mẫu gợi ý sẵn).
  3. Bấm **✨ Tự học & Kiểm tra trên file mẫu**: AI tự phân tích Excel → tự chạy thử ngay và hiển thị rõ ràng *Tên PDF sẽ lưu*, *Sheet / Vùng in*, *Mã mẫu* và *Chỉ tiêu*.
- **Tự ưu tiên & tự áp dụng ngay sau khi lưu:** Bấm **💾 Lưu mẫu này & Áp dụng**, mẫu mới tự động lên đầu danh sách ưu tiên và chạy phân tích lại ngay cho file đang mở; các lần sau chạy 100% trên máy không cần AI. Vẫn giữ nguyên mục **⚙ Chỉnh nâng cao (IT/QA)** cho quản trị viên.

---

## [v4.19.2] — 2026-12-06

### 🪟 Thanh tiêu đề Custom Titlebar (Cấu hình & Hướng dẫn cạnh nút Minimize)
- **Đưa nhóm Hệ thống lên thanh tiêu đề cửa sổ (`#appTitlebar` + `WM_NCCALCSIZE`):** Di chuyển 2 nút **⚙ Cấu hình & Cập nhật** (`Alt+6`) và **❓ Hướng dẫn** (`F1`) ra khỏi thanh bên trái, đặt gọn ở góc trên-phải ngay bên trái cụm nút cửa sổ Windows (**`—` Minimize / `❐` Maximize / `✕` Đóng**).
- **Thanh bên trái thoáng rộng hơn:** Giữ lại trọn vẹn 5 nhóm chức năng làm việc + thẻ cập nhật GitHub ở thanh bên, dễ nhìn trên cả màn hình laptop lẫn màn hình phụ.
- **Hỗ trợ kéo di chuyển, nhấp đúp phóng to/thu nhỏ & giữ nguyên hoạt động trên trình duyệt:** Trên trình duyệt Chrome/Edge, 2 nút Cấu hình và Hướng dẫn tự động hiển thị gọn ở thanh trên mà không hiện cụm nút cửa sổ WebView2.

---

## [v4.19.1] — 2026-12-06

### ⚡ Chuẩn hóa Model Gemini 3.x & Thứ tự Fallback mới → cũ
- **Model mặc định:** Chỉnh `DEFAULT_GEMINI_MODEL` về lại **`gemini-3.5-flash-lite`** (khớp model mặc định nhanh – tiết kiệm cho phòng Lab, vẫn hỗ trợ chọn `auto`).
- **Kiểm chứng chéo 2 tầng (`STRONG_VERIFY_MODEL` / `PRO_VERIFY_MODEL`):** Khi model `-lite` đánh dấu `low confidence` hoặc sai Check Digit **ISO 6346**, hệ thống tự xác minh lại bằng **`gemini-3.8-flash`** (hoặc **`gemini-3.1-pro`** nếu lượt đầu đã chạy Flash) thay vì `gemini-2.5-*`.
- **Thứ tự Fallback ngược từ mới → cũ:** `gemini-3.8-flash` → `gemini-3.6-flash` → `gemini-3.5-flash` → `gemini-3.5-flash-lite` → `gemini-3.1-flash-lite` → `gemini-2.5-flash` → `gemini-2.5-flash-lite` → `gemini-3.1-pro` → `gemini-2.5-pro`; đồng thời loại trừ các model tạo ảnh (`-image`) khỏi danh sách OCR/văn bản.
- Đồng bộ danh sách model 3.x ở Cấu hình UI ([viewer_v2.html](assets/viewer_v2.html)), Hướng dẫn ([help.js](assets/help.js)), và Extension ([m1a_dkkn.js](extension/m1a_dkkn.js)).

---

## [v4.19.0] — 2026-12-06

### 🛡 Tự động Fallback Model Gemini & Gia cố Độ chính xác OCR
- **Chuỗi Auto-Fallback Model thống nhất cho toàn bộ ứng dụng (`src/gemini.rs`, `src/ocr_provider.rs`):**
  - Tự động chuyển sang model dự phòng (`gemini-2.5-flash` → `gemini-2.5-flash-lite` → `gemini-2.0-flash` → `gemini-2.5-pro` và danh sách model khả dụng từ API key) khi gặp **HTTP `429` (hết quota)**, **`503`/`502`/`504` (quá tải)**, **`404` (model ngừng hỗ trợ)** hoặc **timeout** ở cả 3 luồng: Chat/Trích xuất Arito, M1A ↔ ĐKKN (`handle_raw_generate`), và Đổi tên PDF BCKQ / Excel–PDF.
  - **Cô lập Cooldown theo từng model:** Khi 1 model chạm giới hạn 429/503, chỉ model đó tạm nghỉ 30–60 giây; lượt gọi tiếp theo tự động bỏ qua model đang nghỉ để chạy thẳng model dự phòng còn quota (không khóa cả dịch vụ Gemini).
  - Đổi mặc định `DEFAULT_GEMINI_MODEL` sang **`auto`** ([config.rs](src/config.rs), [viewer_v2.html](assets/viewer_v2.html)) để mọi máy trạm tự chọn model khả dụng tốt nhất ngay lần đầu.
- **Gia cố độ chính xác OCR trên cả 3 luồng:**
  - **M1A ↔ ĐKKN:** Kiểm tra Check Digit **ISO 6346** cho mã Container trên **tất cả mọi model** (không chỉ `-lite`), tự động kiểm chứng lại bằng model mạnh hơn khi sai Check Digit hoặc trả về cảnh báo `iso6346Warning`.
  - **PDF BCKQ & Excel–PDF:** Tối ưu ảnh trang PDF (tăng tương phản + JPEG nén chuẩn 1600px) trước khi gửi Gemini Vision giúp đọc sắc nét và giảm timeout; bổ sung **quét cứu toàn trang (`ocr_top_ratio = 1.0`)** khi cắt đầu trang bị thiếu trường bắt buộc; hiển thị tên model thực tế đã dùng trong bảng kết quả Đổi tên PDF.

---

## [v4.18.1] — 2026-12-06

### 🧹 Tinh gọn giao diện (Bỏ mục Đánh giá & Góp ý trong app)
- Gỡ bỏ tính năng đánh giá/góp ý tích hợp (nút `★`, hộp thoại đánh giá và tab cấu hình feedback) để giữ giao diện làm việc gọn nhẹ, tập trung cho Lab / CS / QA; người dùng trao đổi góp ý trực tiếp khi cần.
- Khôi phục toàn bộ thanh công cụ và menu về trạng thái sạch của bản `v4.16.3` (vẫn giữ nguyên nút hướng dẫn `?` / `F1` và các tính năng nghiệp vụ).

---

## [v4.18.0] — 2026-12-06

### 🐙 Gửi Feedback trực tiếp về GitHub gom theo Tên máy / IP LAN
- **Nhận diện tự động IP nội bộ (LAN IPv4) & Tên máy:** Mỗi phản hồi gửi từ app tự động ghi nhận thêm địa chỉ IP LAN (`localIp`) bên cạnh tên máy (`computerName`) qua bảng định tuyến nội bộ (không gửi gói tin ra ngoài).
- **Đẩy thẳng góp ý về GitHub theo từng máy trạm (`FeedbackGitHubRepo`, `FeedbackGitHubToken`):**
  - Hỗ trợ gom nhóm theo **Tên máy (`machine`)**, **IP nội bộ (`ip`)**, hoặc **cả Tên máy + IP (`machine_ip`)**.
  - 2 hình thức lưu trên GitHub: **1 Issue cho mỗi máy** (góp ý mới tự nối vào bình luận của Issue máy đó) hoặc **lưu file JSON vào thư mục theo từng máy** (`feedback/<group>/...json`).
- **Kiểm tra & Đồng bộ hàng loạt trong `Cấu hình → ⭐ Đánh giá & Góp ý`:** Thêm nút **🔍 Kiểm tra kết nối GitHub** (cảnh báo ngay nếu repo đang để Public), **☁ Đồng bộ lên GitHub** cho các góp ý cũ lưu cục bộ/LAN, bảng **Tổng hợp theo Máy trạm (Tên máy / IP)** và cột `LocalIP` khi xuất CSV.
- **Bảo vệ Token & Portable Config:** Che token hiển thị trên UI (`abcd••••wxyz`), tự động lọc bỏ PAT (`ghp_...` / `github_pat_...`) khỏi log/nội dung góp ý, và chỉ xuất/nhập token trong file cấu hình khi người dùng tick chọn rõ ràng.

---

## [v4.17.0] — 2026-12-06

### ⭐ Đánh giá & Góp ý Người dùng Theo Từng Chức năng (In-App Feedback System)
- **Đánh giá ngay tại mọi màn hình (Nút `★`):** Gắn nút `★` bên cạnh nút `?` ở tất cả các menu (*Hồ sơ & Kết quả*, *Quan trắc gốc*, *M1A ↔ ĐKKN*, *Công cụ File*, *Công cụ PDF*, *Cấu hình*) cùng lối tắt **⭐ Đánh giá & Góp ý** ở thanh bên và trong hộp thoại Hướng dẫn.
- **Chấm điểm 1–5 sao & Góp ý chi tiết (`src/feedback.rs` & `assets/feedback.js`):** Chọn đúng chức năng đang dùng, chấm 1–5 sao, phân loại (*Cải tiến / Báo lỗi / Khen ngợi / Hỗ trợ*), tự ghi nhớ họ tên & bộ phận của nhân viên và tự động lọc bỏ API key trước khi lưu.
- **Gửi đồng thời qua 3 kênh linh hoạt:** Luôn lưu an toàn trên máy trạm (`%LOCALAPPDATA%\Tentamus Lab Assistant\feedback`), tự động gửi sang **Thư mục mạng chung LAN (`FeedbackFolder`)** và/hoặc **Webhook URL (`FeedbackWebhookUrl`)** (Teams / Google Chat / API nội bộ), kèm tùy chọn mở **GitHub Issue** khi không có LAN/Webhook.
- **Dashboard Tổng hợp cho Quản trị & BGĐ (`Cấu hình → ⭐ Đánh giá & Góp ý`):** Xem tổng số lượt đánh giá, điểm trung bình 1–5 sao theo từng chức năng, lọc theo sao/menu, và xuất **CSV UTF-8 BOM**.

---

## [v4.16.3] — 2026-12-06

### ❓ Hướng dẫn nhanh theo từng menu (`?` & `F1`)
- **Nút `?` ngay tại từng chức năng:** Thêm nút `?` nhỏ gọn trên thanh công cụ của mọi menu (`Hồ sơ & Kết quả`, `Quan trắc gốc ISO 17025`, `M1A ↔ ĐKKN`, `Công cụ File`, `Công cụ PDF`, `Cấu hình`).
- **Tự động mở đúng ngữ cảnh đang đứng:** Bấm `?` (hoặc nhấn phím `F1`, hoặc bấm `❓ Hướng dẫn` ở thanh bên) sẽ mở đúng hướng dẫn của màn hình hoặc tab con PDF đang thao tác (*Ký số*, *Nối PDF*, *Đổi tên BCKQ*, *Excel–PDF*).
- **Hộp thoại hướng dẫn 2 cột (`#readmeDlg` & `assets/help.js`):** Mỗi mục có 3 phần rõ ràng (*Mục đích · Các bước thực hiện · Mẹo & Lưu ý*) kèm mục lục bên trái để chuyển nhanh sang hướng dẫn của các bộ phận khác.

---

## [v4.16.2] — 2026-12-06

### ✨ Tái thiết kế giao diện Xem quan trắc gốc gọn gàng & thoáng rộng
- **Bố cục 3 vùng hiện đại:** Gom toàn bộ tiêu đề & tìm kiếm vào 1 thanh lệnh trên cùng (`.ro-topbar`), 1 dải pill thống kê & lọc nhanh (`.ro-strip`), nhường hơn 80% chiều cao cửa sổ cho bảng danh sách và khung xem trước.
- **Đưa cấu hình thư mục nguồn & thống kê chi tiết vào hộp thoại / ngăn thu gọn:** Danh sách khai báo nhiều thư mục mở bằng hộp thoại modal `#roSourcesDialog`; bảng phân bổ theo nguồn/loại hồ sơ/độ phủ mã mẫu nằm trong ngăn `#roSummaryDrawer` (bật/tắt khi cần); chi tiết QA & ghi chú `#roMetaBox` gập gọn giúp PDF/Excel/Ảnh hiển thị trọn khung ngay khi bấm chọn.
- **Loại bỏ cuộn ngang bảng danh sách:** Rút gọn thành 4 cột cố định (`Chọn` · `Hồ sơ & Nguồn` · `Cỡ / Sửa` · `Mở`), huy hiệu QA và SHA-256 gọn ngay dưới tên file.

---

## [v4.16.1] — 2026-12-06

### 🛠 Sửa lỗi & Tối ưu tab Xem quan trắc gốc (ISO/IEC 17025)
- **Sửa hiển thị dung lượng `undefined KB`:** Đồng bộ tên trường JSON `sizeKB` và `totalSizeKB` giữa [src/raw_observations.rs](src/raw_observations.rs) và [assets/raw_obs.js](assets/raw_obs.js) trong bảng danh sách, chip thư mục nguồn, khung metadata và file CSV/In biên bản.
- **Sửa lỗi chặn cửa sổ In biên bản trong WebView2:** Thay `window.open()` (bị WebView2 chặn popup) bằng hộp thoại xem trước nội bộ `#roPrintDialog` kèm nút **🖨 In / Lưu PDF**, **💾 Tải HTML**, và đóng hộp thoại an toàn.
- **Tối ưu bố cục & không gian xem trước trên màn hình nhỏ:** Chuyển `#tab-rawobs` sang cuộn dọc thông minh với chiều cao tối thiểu vùng bảng/xem trước `>= 440px`, bổ sung nút **📊 Thu gọn tổng hợp** và **⤢ Phóng rộng** khung xem trước.
- **Tăng tốc xử lý `.lnk` trỏ ổ mạng offline:** Bổ sung `fast_path_exists`/`fast_path_is_file` kết hợp `netprobe` và cờ `SLR_NOSEARCH | SLR_NOTRACK` trong [src/win_fs.rs](src/win_fs.rs), tránh chờ Windows tìm kiếm ~24 giây khi gặp shortcut hỏng.

---

## [v4.16.0] — 2026-12-06

### 🎧 Nhóm chức năng CS & 🛡 Nhóm QA (Phân quyền giao diện theo bộ phận)
- **Bổ sung 2 preset bộ phận mới trong Cài đặt → Tính năng:**
  - **🎧 CS / Chăm sóc KH** (`search`, `rawobs`, `m1a`, `merge`, `rename`, `gemini`): tập trung tra cứu hồ sơ, xem quan trắc gốc, kiểm tra M1A–ĐKKN và xử lý/gửi báo cáo PDF cho khách hàng.
  - **🛡 QA / Đảm bảo chất lượng** (`search`, `rawobs`, `records`, `rename`, `sign`, `merge`, `gemini`): tập trung đánh giá dữ liệu thô, kiểm tra hồ sơ thử nghiệm Excel–PDF, ký/nối và rà soát toàn vẹn ISO 17025.
- **Nâng cấp các preset Lab & Reporting:** tích hợp thêm quyền truy cập tab **Quan trắc gốc (`rawobs`)** và xuất Excel–PDF (`records`) cho phòng Lab.

### 🔬 Xem quan trắc gốc (Chuẩn ISO/IEC 17025 §7.5 & §7.11 — Chỉ đọc)
- **Khai báo nhiều thư mục nguồn (`RawObservationSources`):** `src/raw_observations.rs` hỗ trợ cấu hình đồng thời nhiều thư mục Local/UNC, phân loại hồ sơ ISO 17025 (`Hồ sơ quan trắc gốc`, `Dữ liệu máy phân tích`, `Bảng tính xử lý KQ`, `Ảnh chụp / Sắc ký đồ`, `Báo cáo KQ / CoA`, `Phiếu YC / ĐKKN`) và chọn kiểu quét (`Theo thư mục mã mẫu`, `Đệ quy`, `Chỉ cấp 1`).
- **Lọc theo Sample Code hoặc Sample ID chính xác:** hỗ trợ nhập nhiều mã cùng lúc, nút lấy mã đang chọn từ Arito (`🔗 Lấy mã Arito`), chế độ **Chính xác Sample ID** giữ biên token ký tự chữ-số (tránh `26-000006-01` khớp nhầm `26-000006-010`) và tùy chọn khớp linh hoạt bỏ dấu `-`/`_`.
- **Bảng tổng hợp số lượng & kiểm tra toàn vẹn ISO 17025:** thống kê tổng số file, tổng dung lượng (KB/MB), tình trạng Online/Offline từng thư mục, phân bổ theo nguồn/loại hồ sơ/định dạng, bảng độ phủ từng mã mẫu (báo đỏ mã chưa có hồ sơ) và gắn cờ tự động (`Link .lnk hỏng`, `File rỗng 0 KB`, `Sửa sau ngày tạo >24h`, `Nghi bản nháp/copy`, `Trùng tên giữa nguồn`).
- **Xem trước chỉ đọc, SHA-256 & Biên bản kiểm kê QA:** xem trực tiếp PDF/Ảnh/Excel/CSV/TXT ở chế độ chỉ đọc, ghi chú QA theo từng file, tính mã băm **SHA-256** theo lô (`/api/raw-obs/hash`), xuất CSV UTF-8 BOM, in **Biên bản Truy xuất & Kiểm kê Hồ sơ Quan trắc Gốc (ISO/IEC 17025 §7.5)** và gửi thẳng sang **Nối PDF** hoặc **Gemini AI**.

---

## [v4.15.0] — 2026-12-06

### 🚀 Tối ưu Tốc độ & Độ ổn định (Gói 1)
- **Xuất PDF Excel theo lô (Single Excel COM instance):** `src/excel_export.rs` & `src/testing_records.rs` thêm chế độ `export-batch` xuất nhiều file Excel trong một phiên `Excel.Application` duy nhất (tắt alert/event/update links, tính thủ công), `assets/records.js` tự động gom lô từ 2 file trở lên, giảm thời gian chờ đáng kể.
- **HTTP Keep-Alive & Song song 3 luồng cho Gemini AI:** `src/gemini.rs` tái sử dụng connection pool qua `HTTP_AGENT` và xử lý song song có kiểm soát (`rayon` 3 worker) cho `handle_batch_audit` và `handle_compare_sample`.
- **HTTP Server Worker Pool:** `src/main.rs` thay thế `std::thread::spawn` không giới hạn bằng hàng đợi có giới hạn và pool 24 worker cố định.
- **Adaptive Background Polling (Extension):** `extension/arito_hook.js` và `extension/m1a_dkkn.js` tự giãn chu kỳ polling lên tối thiểu `3000ms` khi tab ẩn (`document.hidden === true`).
- **Tự dọn Cache Hồ sơ & Thống kê Cache:** Tự động xóa cache hồ sơ thử nghiệm quá 7 ngày khi khởi động, bổ sung `recordCacheCount`/`recordCacheMB` trên `/api/ping` và nút dọn cache hồ sơ trong Cấu hình (`clearRecordCache`).

### 🎯 Chính xác Dữ liệu & Luồng Báo cáo End-User (Gói 2)
- **Kiểm tra chéo 2 tầng cho Gemini `-lite`:** Khi chạy bằng model `-lite`, các bảng hoặc dòng trả về `confidence == "low"` hoặc có trạng thái `"SAI"` được tự động đối chiếu lại bằng `gemini-2.5-flash`.
- **Chuyển 1 chạm từ Hồ sơ thử nghiệm sang Ký số / Nối PDF:** `assets/records.js` & `assets/viewer_v2.html` thêm nút **Ký tất cả PDF vừa lưu** (`#recordSendToSign`) và **Nối tất cả PDF vừa lưu** (`#recordSendToMerge`).
- **Chọn trang đặt chữ ký số:** `src/pdf_sign.rs`, `/api/esign/sign`, và UI Ký số hỗ trợ chọn đặt khung chữ ký tại **Trang cuối**, **Trang đầu**, hoặc **Trang chỉ định**.
- **Preset vai trò theo phòng ban:** Tab **Tính năng** thêm 4 nút preset nhanh (`Phòng Lab`, `Trả kết quả`, `Nhận mẫu`, `Bật tất cả`) lưu tức thì.

---

## [v4.14.2] — 2026-12-06

- Đồng bộ đầy đủ nhánh `main` trên GitHub theo bản `v4.14.1` và nâng cấp tiếp tối ưu AI/OCR cho `v4.14.2`.
- Tối ưu ảnh trang PDF gửi lên Gemini trong Excel–PDF / `template_draft`: tự nén JPEG (`1400px`, tăng nhẹ tương phản) giúp dung lượng nhẹ hơn 5–8 lần và phản hồi nhanh hơn.
- Cải thiện kiểm chứng mã mẫu cho PDF scan thuần (không có text gốc): hỗ trợ đối chiếu các ký tự OCR dễ nhầm (`O/0`, `I/L/1`, `S/5`, `B/8`, sai khác tối đa 1 ký tự với mã >= 6 ký tự) để tránh từ chối nhầm kết quả đọc đúng từ Gemini Vision trong khi vẫn chặn mã bịa.
- Tự động dùng `gemini-2.5-flash` (có fallback về model đang cấu hình) khi tạo bản nháp JSON cấu hình mẫu (`template_draft`) để suy luận bảng phức tạp chính xác hơn.

## [v4.14.1] — 2026-12-06

- Sửa hướng dẫn Công cụ File theo trạng thái thực tế: EXE/Bridge đang kết nối tạo .lnk thật; web độc lập dùng .url và quyền ghi của trình duyệt.
- Báo rõ phải chọn file nguồn khi dùng chế độ tạo shortcut; Source Folder dùng cho copy.
- Kiểm tra tạo/đọc lại shortcut Windows, đường dẫn tiếng Việt và bỏ qua file đã tồn tại khi chưa bật ghi đè.

## [v4.14.0] — 2026-12-06

- Thêm Quản lý mẫu trong Excel–PDF/PDF hồ sơ: tạo, nhân bản, bật/tắt, sắp xếp ưu tiên và sửa quy tắc bằng các ô cấu hình hoặc JSON. Thêm mẫu trong phạm vi bộ đọc được hỗ trợ không cần sửa code/cập nhật EXE.
- Đưa ICP/Fat sang cùng định dạng config với mẫu mới. Cấu hình sheet, vùng mã mẫu, biểu thức mã, chỉ tiêu nằm dọc/ngang, cột/dòng kết quả số hoặc định tính, vùng in dự phòng và mẫu tên PDF.
- PDF có sẵn dùng dấu hiệu nhận diện, regex dòng kết quả và nguồn chữ (bố cục bảng/chữ PDF gốc/cả hai). Hiện chữ trích xuất để kiểm tra quy tắc.
- Gemini đọc file mẫu và prompt để tạo/sửa bản nháp config. Chạy thử xem tên/mã/chỉ tiêu/vùng in rồi lưu; không tự ghi đè config đang dùng. Hủy hoặc lỗi key/quota vẫn giữ bản nháp và cho chỉnh thủ công.
- Mẫu đã lưu được ưu tiên và tự dùng lại khi mở EXE. Config/prompt được lưu trong config.ini, có xuất/nhập JSON riêng và đi theo file xuất/nhập cấu hình toàn ứng dụng. Chặn ghi đè khi một cửa sổ khác đã sửa config.
- Giữ bộ cài Lite, EXE Desktop, OCR v13 và extension Chrome/Edge/Arito; không thêm Python.

## [v4.13.1] — 2026-12-06

- Sửa thứ tự ưu tiên trong Excel–PDF/PDF hồ sơ: khi mẫu ICP/Fat đã nhận diện đủ, giữ tên, mã mẫu, chỉ tiêu, sheet và vùng in theo bộ đọc mẫu; không gọi Gemini để viết lại kết quả đã có.
- Gemini tiếp tục hỗ trợ hồ sơ chưa nhận diện đủ. Gợi ý bổ sung phải giữ chỉ tiêu và quy cách tên của mẫu đã nhận diện; lỗi vẫn quay về kết quả trên máy.
- Hiện rõ “Tên: mẫu ICP/Fat” và lý do không cần gọi Gemini khi đã có kết quả chuẩn. Nút Đọc lại áp dụng cùng thứ tự ưu tiên.
- Đối chiếu lại cả hai Excel và hai PDF tham chiếu khi bật Gemini; giữ lựa chọn Gemini/prompt của người dùng, cơ chế xuất Excel, extension Arito và bộ cài Lite.

## [v4.13.0] — 2026-12-06

- Thêm lựa chọn Gemini độc lập cho BCKQ, Excel → PDF và PDF hồ sơ. Prompt riêng trong Cấu hình → Gemini / OCR; giữ API key/model chung và nhớ thiết lập sau khi mở lại.
- Tự đọc Print Area của từng sheet, kể cả nhiều khung in. Chưa đặt vùng in thì dùng mẫu ICP/Fat hoặc gợi ý theo vùng dữ liệu; vẫn sửa được sheet, vùng in và tên trước khi lưu.
- Gemini gợi ý sheet/tên từ giá trị đã lưu trong Excel hoặc nội dung/ảnh PDF. Vùng in đã lưu của Excel được giữ ưu tiên. Thêm nút Đọc lại và gợi ý tên cho file đang xem.
- Thiếu key, hết quota, timeout, lỗi mạng, JSON sai hoặc gợi ý không chắc chắn thì tự giữ kết quả đọc trên máy. Hiện rõ nguồn vùng in, nguồn tên và lý do dự phòng. Hủy xử lý không nhận kết quả muộn.
- Không chấp nhận mã mẫu AI tự bịa hoặc bỏ sót mã đã nhận diện. Tên và PDF luôn được xem trước trước khi anh lưu; giữ nguyên workbook/PDF nguồn đến bước lưu đã chọn.
- Cấu hình xuất/nhập có cả prompt và lựa chọn Gemini. Cache BCKQ tách theo prompt; đổi prompt sẽ không lấy nhầm kết quả cũ. Bộ cài Lite tiếp tục dùng Rust, không có Python; thiếu WebView2 thì tự tải cài.

## [v4.12.1] — 2026-12-05

- Thiết kế lại Excel–PDF: danh sách file gọn bên trái, thiết lập riêng cho file đang xem, khung PDF rộng bên phải. Thư mục đích và nút lưu luôn hiện ở cỡ cửa sổ máy tính thông dụng.
- Tự tạo bản xem trước cho Excel mẫu đầu tiên; bấm file khác để xem. Thêm zoom 100–300%, vừa trang/vừa chiều ngang, nhập số trang, mở rộng và mở PDF bằng ứng dụng Windows.
- Bỏ kết quả xem cũ khi sửa vùng in hoặc chuyển file. Dừng xuất/đọc Excel không tự khởi chạy lại sau khi đã hủy.
- Báo từng lỗi khi lưu/đổi tên một phần, cho sửa và thử lại. Không ghi đè file đã có. Hoàn tác chỉ cập nhật các PDF thực sự được khôi phục trong lượt gần nhất.
- Cho xuất sheet/vùng in tự chọn, nhận đuôi PDF viết hoa và lưu tiếp bản sao vào thư mục khác.

## [v4.12.0] — 2026-12-05

- Ký điện tử và nối PDF dùng hộp chọn nhiều file. Nạp danh sách một lần, loại trùng và giữ thứ tự, báo thời gian nạp. Chặn mở chồng hộp chọn và không tự hết thời gian chờ khi người dùng còn chọn file.
- Chỉ tải chứng thư khi mở mục ký, dùng lại kết quả trong một phút và cho phép làm mới thủ công.

- Tách Đổi tên PDF BCKQ và Đổi tên (Excel–PDF) thành hai mục riêng trong Công cụ PDF.
- Thêm cài đặt ẩn/hiện tám chức năng theo nhu cầu bộ phận. Cấu hình và Hướng dẫn luôn truy cập được.
- Lưu lựa chọn, màn hình, tab con và trạng thái thanh bên vào config.ini. EXE và trình duyệt khôi phục màn hình cuối khi mở lại.
- Sao lưu và nhập cấu hình kèm lựa chọn chức năng hiển thị. Điều hướng bằng phím tắt tuân theo lựa chọn đã lưu.

## [v4.11.0] — 2026-12-05

- Tách Báo cáo kết quả và Biên bản thử nghiệm. Thu gọn cài đặt OCR và trường nhận diện, mở rộng bảng tên và khung PDF.
- Thêm xuất workbook XLSX thành PDF bằng Microsoft Excel trên máy. Chọn sheet, vùng in, sửa tên, xem trước và chọn thư mục lưu.
- Nhận diện hai mẫu hồ sơ ICP-MS FOOD và Fat_print. Đặt tên theo mã mẫu và các chỉ tiêu có kết quả.
- Đọc biên bản PDF theo vị trí bảng để gợi ý tên. Đổi tên nhiều PDF và hoàn tác cùng một lượt.
- Bản sao dùng để in giữ giá trị đã lưu trong Excel, định dạng và hình ảnh. Hiện cảnh báo ô lỗi trong dữ liệu nguồn. Chặn ghi đè file đã có.

## [v4.10.0] — 2026-12-05

- Xem bản phát hành GitHub và changelog trong thanh bên. Người dùng chọn thời điểm cập nhật.
- Lưu chương trình, PDF/OCR và extension trước khi đổi phiên bản. Khôi phục bản đã lưu ngay trên máy và giữ cấu hình, rules hiện tại.
- Bao gồm kiểm tra nguồn tài liệu và thanh trạng thái chung của v4.9.1.

## [v4.9.1] — 2026-12-05 (Kiểm tra nguồn AI và thanh trạng thái chung)
- Chặn hỏi/trích xuất khi không có tài liệu đọc được hoặc cache hợp lệ; dòng Arito, lịch sử chat và text cũ của file mất không thay thế tài liệu. Kiểm tra ở UI và Rust trước khi gọi Gemini, kể cả file rỗng/định dạng lỗi/cache rỗng.
- Đọc Word DOCX, Excel XLS/XLSX/XLSM/XLSB/ODS, PowerPoint PPTX, ODT và văn bản UTF-8/UTF-16 bằng Rust; giữ PDF/ảnh. File nhị phân chưa có bộ đọc báo lỗi rõ, không gửi câu hỏi thiếu nội dung.
- Cache gắn với đúng đường dẫn, kích thước và thời gian sửa có độ chính xác nano giây; bản cache offline có receipt/hash kiểm tra, báo rõ nguồn. Đổi file bỏ lịch sử chat của file trước; phản hồi cũ không được dùng cho tài liệu mới.
- Thanh trạng thái dưới cùng hiện ở mọi tab: tác vụ, nguồn file/cache, tiến độ, model và đồng hồ chạy. Hủy/lỗi dừng đồng hồ, polling nền không tạo lịch sử; theo dõi cả tác vụ M1A/ĐKKN do Arito báo busy.
- Lịch sử tối đa 100 lượt trong phiên, đối chiếu thời gian lần trước, xuất JSON không có nội dung/đường dẫn tài liệu. API Gemini trả elapsedMs và ghi thời gian vào log; soát lỗi không còn báo thành công khi không đọc/đối chiếu được file nào.

## [v4.9.0] — 2026-12-05 (Gemini OCR, chẩn đoán và cấu hình di động)
- Thêm 3 chế độ đọc PDF để đặt tên: local, auto và Gemini ưu tiên; giữ rules/giao diện v13 và mặc định local. Gemini trả JSON phiên âm, hỗ trợ cache, kiểm tra dữ liệu chưa rõ, timeout và giới hạn trang.
- Fallback chữ PDF/Tesseract khi thiếu key, quota, mạng, JSON lỗi hoặc nội dung bị chặn; retry có giới hạn, cooldown, tối đa 2 kết nối. Hủy quét bỏ kết quả HTTP cũ ngay; không cache cố định kết quả dự phòng do lỗi.
- Log JSONL xoay vòng 5 × 2 MB, mã đối chiếu mỗi PDF, xem/lọc/xuất chẩn đoán trong ứng dụng; che credentials, đường dẫn và không ghi nội dung OCR.
- Xuất/nhập cấu hình JSON có schema, kiểm tra trước khi ghi, lựa chọn giữ key/đường dẫn máy nhận. Mặc định không xuất key; không chuyển cache/dữ liệu Arito/quyền thư mục/Windows startup.
- Lưu file nguyên tử, có `.bak`, phục hồi config khi ghi rules lỗi, báo lỗi thật khi lưu; giới hạn origin cho API chuyển cấu hình/log. Cập nhật OCR từ Cài đặt chung không ghi đè custom rules.

## [v4.8.4] — 2026-12-05 (Extension cập nhật tại chỗ)
- Setup đọc đường dẫn extension đã nạp trong Chrome/Edge và cập nhật tại chỗ, giữ ID/key, không sửa thiết lập hoặc policy trình duyệt. Giữ tương thích đường dẫn cũ và nơi cài EXE đã thay đổi.
- Thêm MV3 worker kiểm tra bản mới mỗi phút và tự reload sau khi Setup cập nhật xong; popup cũng nhận cập nhật. Bản cũ mở popup hoặc khởi động lại trình duyệt một lần, không chọn lại thư mục.
- Ghi file nguyên tử, công bố bản cập nhật sau cùng và khôi phục khi file bị khóa/lỗi; kiểm tra profile riêng và không sửa dữ liệu Arito đang nhập.

## [v4.8.3] — 2026-12-05 (Lite tự cài WebView2, đổi tên extension)
- Bản Lite dùng Runtime sẵn có; nếu thiếu, tự tải Evergreen Bootstrapper từ Microsoft, kiểm tra chữ ký, cài im lặng và đọc lại Runtime. Lỗi mạng, chữ ký hoặc cài đặt không làm mất bản ứng dụng cũ.
- Đổi thư mục extension thành Tentamus_Lab_Assistant_Extension trong EXE, Setup, API và hướng dẫn; lưu dự phòng file extension cũ theo receipt. Chrome/Edge cần nạp lại đường dẫn mới một lần, giữ nguyên giao thức Arito.
- Giữ bộ cài nhẹ, không gộp Runtime offline, không chép BAT/PS1 ra thư mục chạy; giữ giao diện PDF v13, RustyFiles, logo và EXE Desktop.

## [v4.8.2] — 2026-12-05 (Tên, logo và EXE Desktop)
- Bản Lite mặc định không kèm/tải WebView2 Runtime; Full chỉ build khi chọn `-IncludeWebView2`. Setup kiểm tra Runtime sẵn có trước khi thay đổi ứng dụng.
- Tách file hỗ trợ cài khỏi file ứng dụng: không chép BAT, PS1 hay config mẫu vào thư mục chạy; lưu dự phòng helpers cũ theo receipt và giữ dữ liệu người dùng. Thêm Uninstall.exe/Windows Installed Apps thay BAT gỡ cài.
- Thống nhất tên ứng dụng, EXE, Setup và tiện ích thành Tentamus Lab Assistant; giữ tương thích kết nối Arito và bản cài cũ.
- Nhúng logo Tentamus nhiều kích thước và thông tin sản phẩm vào EXE chính, EXE Desktop và Setup; biểu tượng cửa sổ/khay dùng cùng logo.
- Tạo và kiểm tra EXE trên đúng Desktop Windows, kể cả Desktop chuyển sang OneDrive; sửa trường hợp file cũ bị ẩn/chỉ đọc. Đường dẫn mở ứng dụng theo thư mục đã chọn.
- Mặc định cài vào C:\Tentamus Lab Assistant; chuyển cấu hình/rules từ bản cũ và giữ WebView2 offline, giao diện PDF v13 cùng RustyFiles.

## [v4.8.1] — 2026-12-05 (Setup tiếng Việt, chọn thư mục)
- Mặc định cài vào C:\VietNQFileTool, tạo EXE mở ứng dụng trên Desktop và tự nhận đúng bản Bridge đang giữ cổng 47892 dù nằm ở thư mục khác.
- OCR dùng đường dẫn tessdata tương đối để chạy được khi thư mục cài có dấu; thêm kiểm tra hồi quy với đường dẫn tiếng Việt.
- Biên dịch NSIS với đầu vào UTF-8 để chữ tiếng Việt trong Setup không bị lỗi; thêm bước chọn thư mục và nhớ nơi cài cho lần nâng cấp sau.
- Giữ cấu hình/rules khi đổi nơi cài, kiểm tra đúng thư mục EXE đang chạy; cập nhật giữ nguyên thư mục đã chọn. Gỡ cài đặt theo danh sách file, giữ dữ liệu người dùng.
- Đổi folder PDF xóa ngay kết quả cũ sau khi hủy lượt quét. Giữ extension Arito, giao diện v13 và bộ cài WebView2 offline.

## [v4.8.0] — 2026-12-05 (RustyFiles và bộ cài tập trung)
- Tích hợp bộ liệt kê thư mục theo lô, đường dẫn dài và kiểm tra SMB từ RustyFiles (MIT), dùng chung cho folder Arito và tìm PDF v13.
- Hiện file dần, cập nhật shortcut/OCR từng dòng; hủy lượt cũ theo client/generation khi đổi folder, ngắt I/O khi hỗ trợ và dừng Tesseract cũ. Giữ giao diện và API extension cũ.
- Giữ kiểm tra tên trùng toàn danh sách trước khi cho phép đổi tên; giữ rules, cache và nhật ký hoàn tác.
- Một Setup.exe chứa đầy đủ ứng dụng, PDF/OCR, extension và WebView2 offline. Xác minh manifest, kiểm tra quyền ghi và khởi động; lỗi chép file dừng cài đặt và có log, không báo thành công sai.
- Bộ tự cập nhật mới nhận diện đúng Setup.exe; giữ ZIP tương thích cho bản cũ, không chọn nhầm ZIP mã nguồn.

## [v4.7.1] — 2026-12-05 (Tải CSV không che giao diện)
- Giữ extension Chrome/Edge và liên kết Arito; Setup kèm WebView2 Runtime offline x64, tự cài khi thiếu và bỏ qua khi đã có, không cần mạng để cài Runtime.
- Xác minh bộ cài Runtime bằng SHA256, kích thước và chữ ký Microsoft; CI tải file đã ghim thay vì lưu binary lớn trong Git.
- Ẩn bảng Downloads mặc định khi xuất file từ EXE; file vẫn tải về thư mục Downloads và tránh ghi đè tên có sẵn.
- Đóng bảng tải xuống khi ẩn/mở lại cửa sổ để không còn panel nổi hoặc panel trắng che thanh công cụ v13.

## [v4.7.0] — 2026-12-05 (Cửa sổ EXE Rust WebView)
- Nhúng nguyên giao diện v13/HTML hiện tại trong cửa sổ WebView2, có resize, DPI, hộp chọn file/thư mục, tải CSV và xem PDF/blob.
- EXE mở mặc định Đổi tên PDF; chạy lại hiện cửa sổ đang có. Đóng cửa sổ ẩn vào khay; `--background` giữ API/Arito hoạt động khi Windows khởi động.
- Giữ toàn bộ API localhost, popup/Alt+Q, M1A/ĐKKN và sync hai chiều của tiện ích cũ. Tiện ích mới thêm nút mở EXE và Màn hình 2 ưu tiên WebView khi được hỗ trợ.
- Setup kiểm tra/cài Microsoft WebView2 Runtime bằng bootstrapper có chữ ký Microsoft; không thêm Python.

## [v4.6.0] — 2026-12-05 (Đổi tên PDF bằng Rust, bỏ Python)
- Chuyển bộ xử lý v13 sang Rust: đọc PDF, OCR, trích trường, mẫu tên, rules/bí danh/từ bỏ qua, cache, quét nhiều luồng, tiến độ, chỉnh tên và xem trước.
- Giữ giao diện localhost 4 phần và hộp chọn file/thư mục hiện trước trình duyệt; giữ cơ chế đổi tên không ghi đè và hoàn tác lưu trên đĩa.
- Thay PyInstaller bằng PDFium/Tesseract native, bỏ Python, marshal và worker khỏi mã nguồn/bộ cài; build bằng Cargo + PowerShell.
- Cài đặt/cập nhật dọn runtime cũ và giữ rules người dùng. Đối chiếu quy tắc bằng fixtures từ v13 gốc, kiểm tra PDF text/scan và các profile.

## [v4.5.2] — 2026-12-05 (Hộp chọn hiện trước trình duyệt)
- Gắn cửa sổ đang thao tác làm chủ hộp chọn thư mục/file/PDF, kích hoạt hộp chọn đúng một lần khi tạo.
- Khôi phục hộp chọn nếu bị thu nhỏ; không ghim topmost và không giành lại focus khi người dùng chuyển cửa sổ.
- Ngăn bấm chọn lặp trong lúc hộp chọn đang mở và dùng chung xử lý cho tất cả hộp chọn.

---

## [v4.5.1] — 2026-12-04 (Giao diện v13 ngay trên localhost)
- Thiết kế lại tab Đổi tên PDF theo bố cục 4 phần của UI v13: chọn đầu vào, rules/OCR, bảng kết quả cạnh PDF, chỉnh dữ liệu.
- Chọn nhiều PDF một lần, xem trang/zoom ngay cạnh bảng, chỉnh từng dòng, tạo lại tên, sửa rules theo tab và xuất CSV trên web.
- Quét nền với tiến độ số file và thời gian chạy; giữ thao tác đổi tên và hoàn tác trên localhost.
- Bỏ nút, route và script mở giao diện desktop v13 riêng. OCR chạy ngầm qua PDFRenameEngine.exe, không yêu cầu người dùng chạy file Python.

---

## [v4.5.0] — 2026-12-04 (LocalPDFRenamer UI v13 đầy đủ)
- Dùng lại bộ xử lý gốc UI v13: PyMuPDF, OCR Tesseract vie+eng, cache local, 3 profile, số báo cáo nhiều mã, công ty xuống dòng, số xe và TFR.
- Mở nguyên giao diện v13 từ Công cụ PDF → Đổi tên PDF: chọn nhiều file, xem trang/zoom, sửa trường dữ liệu, tạo lại tên, sửa nhãn/regex, lưu rules, xuất CSV và Undo.
- Giao diện web bổ sung quét thư mục con, chọn file riêng, tùy chỉnh OCR, sửa từ bỏ qua/bí danh/JSON, xem PDF, sửa trường và xuất CSV.
- Đổi tên trên web không ghi đè file có sẵn; lưu nhật ký hoàn tác qua lần khởi động; báo lỗi và giữ lại những mục hoàn tác chưa thành công.
- Bộ cài và cập nhật tự động kèm PDFRenamer và OCR; giữ rules.json người dùng đã sửa. Người dùng không cần cài Python.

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
