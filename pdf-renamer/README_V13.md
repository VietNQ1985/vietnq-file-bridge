# Đổi tên PDF v13 trên localhost, bộ xử lý Rust

Mở http://127.0.0.1:47892/?tab=rename.
Chọn thư mục hoặc nhiều PDF, chọn nhóm báo cáo rồi bấm Quét.
Kiểm tra bảng kết quả và PDF bên phải; chỉnh các trường, tạo lại tên và áp dụng.
Đổi tên các dòng đã chọn/sẵn sàng; dùng Hoàn tác để khôi phục lần đổi tên cuối.

Ba nhóm báo cáo giữ quy tắc v13:
- Báo cáo thường: AR_{document_no}_{company}_FINAL.
- Báo cáo có số xe: OCR trang 1, thêm {vehicle_no}; thiếu số xe dùng mẫu thường.
- Mã mẫu khách hàng: OCR trang 1, thêm mã TFR đầy đủ {customer_sample_code}.
Thiếu số báo cáo, khách hàng hoặc TFR bắt buộc: chuyển Cần kiểm tra.

Sửa rules ngay trong trang: nhãn nhận diện, từ bỏ qua, bí danh và JSON.
Lưu cài đặt giữ profile, mẫu tên, số trang, ngôn ngữ OCR, DPI, số luồng, phạm vi đọc.
Xuất CSV giữ dữ liệu trích xuất và tên file. Bản nâng cấp giữ rules đã sửa.
Tên khách hàng rút gọn bằng cách bỏ cụm pháp lý; hỗ trợ công ty xuống dòng,
tên Việt/Anh và bí danh. Các biến: date, document_no, report_no, tax_code,
company, company_short, company_full, vehicle_no, customer_sample_code,
sample_code, customer_sample_code_full, old_name (đặt giữa { }).

Đọc text, OCR, cache và xem trước xử lý local; không gửi PDF lên dịch vụ ngoài.
PDFium và Tesseract là thư viện/chương trình native. Bộ cài không có Python.
Không cần chạy file .py hoặc mở cửa sổ đổi tên riêng.
