# VietNQ File Bridge (Rust Edition)

Công cụ hỗ trợ xem file mẫu (kể cả `.lnk` khác ổ map VPN `Z:\` ↔ `Y:\`), xem trước nhanh với Local SSD Cache, tích hợp **Gemini AI** (tự nhận model mới, đối chiếu từng chỉ tiêu, đối chiếu tất cả file của mã mẫu, soát lỗi hàng loạt cả lưới, tự điền kết quả an toàn), đồng bộ **2 màn hình hai chiều** với Arito ERP (không cần sửa XML trên server) và **tự động cập nhật qua GitHub Releases**.

## Cài đặt nhanh cho người dùng cuối
1. Tải file `VietNQ_FileTool_v*_Setup.zip` mới nhất tại mục **Releases**.
2. Giải nén và chạy **`1_Chay_Cai_Dat.bat`** (không cần quyền Admin).
3. Cài Extension `VietNQ_Arito_Extension` theo hướng dẫn 3 bước tự mở sẵn.
4. Nhấp đúp biểu tượng chữ **V xanh** dưới khay hệ thống để cấu hình Folder mẫu & Gemini API Key.

## Build từ mã nguồn
```bash
cargo build --release
```
Binary đầu ra: `target/release/VietNQFileBridge.exe`
