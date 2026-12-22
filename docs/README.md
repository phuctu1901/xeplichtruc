# XepLichTruc

Ứng dụng xếp lịch trực cho một phòng. Mỗi ngày có một người trực chính và một hoặc hai người
trực phụ; gánh nặng được chia đều theo điểm cộng dồn (ngày thường 1, cuối tuần 1,5, ngày lễ 2).

Viết bằng Tauri 2: lõi Rust trong `src-tauri/`, giao diện HTML/CSS/JS thuần trong `ui/`, không
cần npm.

## Chạy và kiểm thử

Cần Rust và Tauri CLI 2 (`cargo install tauri-cli`).

```bash
cd src-tauri
cargo tauri dev      # chạy thử
cargo tauri build    # đóng gói
cargo test           # kiểm thử thuật toán và xuất Excel
```

Bản dòng lệnh Python đầu tiên (`xeplich.py`) vẫn nằm trong kho mã và có bộ kiểm thử riêng:
`python3 -m unittest test_xeplich -v`.

## Dữ liệu trong kho mã là dữ liệu mẫu

Tên người, lịch cũ, xếp loại năng lực và mức giảm định mức trong `cau-hinh.json`,
`lich-su.json` và `du-lieu-mac-dinh.json` đều là giả định, không phải người thật hay lịch trực
thật. Dữ liệu thật đặt trong `du-lieu-rieng/` (đã có trong `.gitignore`); cách làm ở mục
"Dữ liệu mẫu và dữ liệu riêng" của [thuat-toan.md](thuat-toan.md).

## Tài liệu

- [thuat-toan.md](thuat-toan.md): luật xếp lịch, lõi thuật toán, số đo chất lượng, cách đóng
  gói bản Windows.
- [giai-thich-thuat-toan.html](giai-thich-thuat-toan.html): bản giải thích dễ đọc, có sơ đồ và
  bảng ví dụ. Tải về rồi mở bằng trình duyệt.
