# Kiểm tra hồ sơ · 4.20.52

Mở lưới Arito, chọn mẫu rồi bấm **Kiểm tra hồ sơ** bên cạnh **Tóm tắt file** trong khung Gemini hoặc trên thanh xem trước. Kết quả hiện trong khung Gemini. Bấm vào tệp để xem bằng chứng hoặc chọn Xuất Excel.

Trong **Cấu hình & Cập nhật → Kiểm tra hồ sơ**, chọn mẫu đang mở hoặc cả lưới, tùy chọn đọc thêm Excel và Gemini. Bấm **Lưu cấu hình**. Folder mẫu lấy từ Cài đặt chung. Thư viện Excel nằm trong mục Nâng cao và có các nút lưu riêng.

Trang ít chữ được đọc bằng OCR cục bộ. Với bản viết tay hoặc bảng khó đọc, có thể bật Gemini và xác nhận gửi toàn bộ từng PDF còn dòng chưa xác minh cùng các thông tin mẫu, chỉ tiêu liên quan. Cần có API key và PDF dưới 14 MiB. Kết quả Gemini và OCR cần được kiểm tra tại trang gốc. Bấm đường dẫn, xem bằng chứng và xác nhận nếu phù hợp. Xác nhận chỉ có hiệu lực trong báo cáo hiện tại. Xuất Excel trước khi quét lại.

## Thiết lập thư viện Excel tùy chọn

1. Dùng tài khoản Windows của anh Việt trên máy quản trị. Mở **Cấu hình & Cập nhật → Kiểm tra hồ sơ → Nâng cao**, nhập đường dẫn thư mục cha, ví dụ `\\fileserver\LabQA`, rồi chọn **Kết nối**. Phần mềm tạo Tentamus_RecordLibrary khi thư mục con này chưa tồn tại. Các máy khác kết nối cùng đường dẫn cha. Không đặt thư viện trong thư mục mã mẫu.
2. Trong **Quản trị giám sát**, mỗi dòng nhập một mã bộ phận và tài khoản Windows, ví dụ HL | DOMAIN\supervisor. Lưu sẽ thay toàn bộ danh sách. Ghi đúng mã bộ phận trên lưới. Quản trị viên duyệt được mọi bộ phận. Giám sát chỉ duyệt và ngưng quy tắc thuộc bộ phận của mình trong ứng dụng.
3. Trước khi chia sẻ thật, nhờ quản trị máy chủ đặt quyền SMB và NTFS. Phân quyền trong ứng dụng không ngăn sửa trực tiếp tệp mạng. Chỉ quản trị viên được sửa thư mục gốc và roles.json. Cho nhân viên đọc thư viện và tạo đề xuất mới trong pending, không sửa hoặc xóa đề xuất đã gửi. Cho phép đổi tên tệp tạm do chính người gửi tạo. Cấp quyền sửa riêng thư mục con trong approved cho đúng giám sát. Quản trị viên duyệt quy tắc đầu tiên để tạo thư mục bộ phận trước khi cấp quyền. Tên thư mục là SHA-256 của mã bộ phận viết thường dạng UTF-8, dạng hex chữ thường. Sao lưu thư viện định kỳ.
4. Đề xuất mỗi quy tắc cho một cột chỉ tiêu. Ví dụ mẫu ở cột A, chỉ tiêu Ca ở cột B với tiêu đề Calcium tại B1. Các dòng dữ liệu nằm bên dưới. Kiểm tra cấu trúc bằng hồ sơ thực tế rồi bấm **Duyệt**. Khi thay mẫu, ngưng quy tắc cũ và gửi đề xuất mới. Có thể duyệt lại quy tắc trước đó. Lịch sử quyết định nằm trong JSON ở approved. Tránh duyệt đồng thời cùng một quy tắc trên hai máy.
5. Đồng bộ khi mở công cụ, khi kiểm tra, theo yêu cầu và mỗi 15 phút khi đóng bảng kiểm tra. Khi mất mạng, chỉ dùng bản lưu để tham khảo. Không thể xác nhận Đủ từ quy tắc ngoại tuyến. Chỉ lưu thông tin quy tắc, người dùng và quyết định trong thư viện. Không nhập kết quả hay dữ liệu khách hàng vào trường quy tắc.

## Phạm vi quét và quy tắc Excel

Khi mở bảng, ứng dụng lấy Folder mẫu đã khai báo trong cấu hình, thay phần mã mẫu theo từng dòng và giữ phạm vi của Hồ sơ & Kết quả. Ví dụ với Z:\Samples\S0\HL, dòng S1 sẽ kiểm tra Z:\Samples\S1\HL, hoặc toàn bộ Z:\Samples\S1 khi bật xem tất cả.  Mỗi thư mục phải có bản sao hoặc shortcut tới Record tương ứng. Các bản sao có cùng SHA-256 được phân tích một lần. Khi trùng file, đường dẫn bằng chứng có thể trỏ tới bản sao đầu tiên.

- **Đủ** khi quy tắc đã duyệt khớp bộ phận, phương pháp nếu có cấu hình, sheet, tiêu đề và mã mẫu, ô kết quả có giá trị hợp lệ theo kiểm tra cơ bản. Số 0 vẫn tính. Không đối chiếu giá trị với Arito. Dùng quy tắc cho bảng kết quả đã hoàn tất, tránh các bảng có giá trị mặc định hoặc công thức chưa tính lại.
- **Cần kiểm tra** khi có dấu hiệu mã mẫu nhưng thiếu kết quả, bố cục chưa rõ hoặc chỉ có PDF có lớp chữ.
- **Chưa tìm thấy** khi đã đọc được thư mục nhưng không tìm thấy mã mẫu.
- **Không xác minh được** khi không có bằng chứng tốt hơn và gặp lỗi đọc, shortcut hỏng, PDF ảnh hoặc định dạng chưa hỗ trợ.

Bản thử hỗ trợ bảng Excel theo cột, tối đa 200 cột cho vị trí cấu hình, tệp dưới 100 MiB, tối đa 5.000 dòng yêu cầu. Không dùng tên file để kết luận. Bật Quét thêm Excel khi cần áp dụng quy tắc Excel. Bấm đường dẫn để mở bằng chứng và **Xuất Excel** để lưu báo cáo.
