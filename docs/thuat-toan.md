# Thuật toán xếp lịch trực

Mỗi ngày có 1 người trực chính (hàng "Lịch phòng") và 2 người trực phụ.
Quy luật được rút ra từ một bảng lịch xếp tay dài 12 tuần của một phòng.

**Dữ liệu trong kho mã là dữ liệu mẫu.** Tên người, 12 tuần lịch cũ (05.10 – 27.12.2026, trong
`lich-su.json`), xếp loại năng lực và mức giảm định mức đều là giả định, không phải người thật
hay lịch trực thật. Xem mục "Dữ liệu mẫu và dữ liệu riêng".

Bản giải thích dễ đọc cho chỉ huy và cán bộ (luật, thuật toán, 33 bài kiểm thử, số đo, có sơ đồ và bảng ví dụ từ dữ liệu mẫu):
[`giai-thich-thuat-toan.html`](giai-thich-thuat-toan.html). Mở bằng trình duyệt, không cần mạng, in được A4.
Đó là một tệp tĩnh: khi luật, trọng số hoặc bài kiểm thử thay đổi thì phải sửa tệp đó cho khớp.

## Ứng dụng có giao diện (Tauri + Rust)

Bản chính thức là app trong `src-tauri/` (lõi Rust) và `ui/` (HTML/JS thuần, không cần npm).

```bash
cd src-tauri
cargo tauri dev      # chạy thử
cargo tauri build    # tạo target/release/bundle/macos/XepLichTruc.app
cargo test           # kiểm thử thuật toán và xuất Excel
```

### Luật xếp lịch của app

- **Điểm ca trực:** ngày thường 1 điểm, Thứ 7 và Chủ nhật 1,5 điểm, ngày lễ 2 điểm (lễ rơi
  vào cuối tuần vẫn tính 2). Chỉnh ở mục Cài đặt (`weekend_weight`, `holiday_weight`).
- **Trực chính** tịnh tiến theo vòng như mô tả ở phần dưới. Vòng có nhiều hơn 7 người thì
  mỗi tuần có người đến lượt nghỉ trực chính (9 người thì mỗi tuần 2 người nghỉ, mỗi người
  nghỉ 2 tuần trong một vòng 9 tuần). Ca chính vẫn tính điểm như ca phụ, nên người nghỉ
  trực chính được xếp trực phụ nhiều hơn để cuối tháng điểm ngang mọi người. Bảng tuần ghi
  rõ ai đang nghỉ trực chính.
- **Trực phụ xếp liền cả tháng** trong một lần tối ưu, sao cho điểm (chính + phụ) của mọi
  người đều nhau khi hết tháng. Không ép đều trong từng tuần: một tuần có người 3 ca, người
  1 ca là bình thường. Phần lệch lẻ cuối tháng chuyển sang tháng sau ("số dư chia ca").
- **Tháng** gồm các tuần có ngày Thứ 2 nằm trong tháng (tuần 28.12–03.01 thuộc tháng 12),
  vì lịch được lập và in theo tuần.
- **Thứ tự xoay vòng trực chính** (`main_order`, mục Cài đặt): `classic` là mỗi tuần lùi một
  ngày như lịch cũ, nên ai trực chính Thứ 7 thì tuần sau trực chính Chủ nhật; `spread` đi
  theo thứ tự Thứ 7 → Thứ 2 → Thứ 3 → Thứ 4 → CN → Thứ 5 → Thứ 6, hai ca chính cuối tuần của
  một người cách nhau ít nhất 4 tuần. Đổi kiểu chỉ áp dụng cho các tuần chưa xếp.
- **Căn vòng khi đổi danh sách hoặc đổi kiểu xoay:** ưu tiên không ai trực chính trùng thứ
  với tuần liền trước, rồi mới khớp vòng cũ nhiều nhất.
- Ràng buộc cứng: không trực phụ trùng ngày trực chính, không xếp người đang vắng, hai
  người trực phụ trong ngày khác nhau.
- Tiêu chí mềm và cách tìm lời giải: xem mục "Lõi xếp trực phụ" ở cuối tài liệu.

### Dữ liệu và các chức năng khác

- **Dữ liệu** nằm ở `~/Library/Application Support/vn.xeplichtruc.app/data.json` (macOS) hoặc
  `%APPDATA%\vn.xeplichtruc.app\data.json` (Windows); mỗi lần ghi giữ lại bản trước đó ở
  `data.bak.json`. Lần chạy đầu, khi chưa có `data.json`, app nạp tệp dữ liệu đi kèm bản build
  (xem "Dữ liệu mẫu và dữ liệu riêng").
- **Kế thừa lịch cũ:** các tuần cũ được đánh dấu `legacy`. Lịch cũ xếp tay theo luật khác,
  nên chỉ một phần độ lệch điểm của mỗi người so với trung bình tập thể được mang sang
  (`inherit_pct`, mặc định 50%). 0% là mọi người bắt đầu ngang nhau, 100% là tính đủ.
- **Đổi ca:** nút "Đổi ca trực" mở trình hướng dẫn từng bước bằng lời thường (ai đổi, ca
  nào, đổi với ai, đổi thế nào, kiểm tra lại). Có hai cách: hai người đổi ca cho nhau, hoặc
  một người trực thay. App chỉ đưa ra những lựa chọn không làm ai bị hai ca trong một ngày.
  Điểm được tính cho người thực sự trực.
- **Ngày lễ theo dịp, sổ ngày lễ:** mỗi ngày lễ có tên dịp (`holiday_names`), khai theo
  khoảng ngày trong Cài đặt. Ca lễ vẫn tính hệ số lễ trong sổ điểm chung, và còn được đếm
  trong sổ ngày lễ: thuật toán cân riêng số ca lễ cộng dồn của từng người (`P_HOLIDAY`), nên
  ca Tết được chia đều theo đầu người chứ không đổi lấy ca ngày thường. Mỗi dịp được
  khai là lễ dài (như Tết, `holiday_long`) hoặc lễ ngắn. Lễ ngắn chỉ tính hệ số lễ; chỉ lễ dài mới có sổ cân riêng, và
  ca lễ dài vẫn cộng vào điểm chung. Lễ dài cũng có thể sửa tay bằng Đổi ca. Người mới vào bắt
  đầu ở mức trung bình của sổ này (`holiday_bonus`). Thống kê có bảng theo từng dịp.
- **Năng lực cán bộ:** mỗi người xếp loại "Tự chủ tốt" hoặc "Cần hỗ trợ" (`needs_support`).
  Bắt buộc mỗi ngày có ít nhất một người tự chủ tốt trong ba người trực (`mix_ok`, áp dụng
  cả khi xếp tự động lẫn đổi ca tay); số người cần hỗ trợ mỗi ngày được giữ sát tỷ lệ chung
  của phòng (`P_MIX`).
- **Vắng mặt có loại** (`Absence.kind`): `leave` (nghỉ phép, về sẽ được xếp bù dần),
  `mission` (công tác do chỉ huy điều động) và `study` (đi học, biệt phái). Hai loại sau
  được tính công: mỗi ngày vắng ghi phần điểm bằng một người có mặt (`away_credit`), kể cả
  trong sổ lễ dài, nên khi về không phải trực bù. Người vắng dài ngày rời vòng trực chính,
  người phía sau dồn lên; người chỉ lỡ một ngày trực chính thì giữ lượt và có người trực thay
  hôm đó (xem "Trực chính tịnh tiến").
- **Thời gian tham gia trực** (`service`): cán bộ không bị xoá khỏi danh sách; ghi ngày bắt
  đầu hoặc ngày kết thúc. Ngoài khoảng đó họ không bị xếp và được tính công như trên. Chỉ
  người chưa từng được xếp lịch mới xoá hẳn được.
- **Trực tăng cường** (`boosts`): khai theo % quân số có mặt hoặc theo số người mỗi ngày.
  Những người thêm được lưu nối sau hai người trực phụ trong `sub` (vị trí từ 2 trở đi) và
  tính điểm như ca thường. Sổ phụ (`side_ledger`) ghi số ca tăng cường, ngày công tác, ngày
  đi học và điểm ghi công của từng người.
- **Giảm định mức** (`relief`, tên → %): chỉ huy cho người làm việc nặng nhọc giảm 0–50%.
  Điểm thực trực của họ được nhân hệ số 1/(1−%) trong sổ chia ca, nên họ đạt mức chung với
  ít điểm hơn chừng đó. Mức giảm có mốc theo tuần (`relief_steps`: tên → các bước "từ tuần
  nào, bao nhiêu %"; `relief_at`, `apply_relief`): lưu với "Áp dụng từ tuần X" thì các tuần
  trước X giữ mức cũ, từ X dùng mức mới. Vì tính theo tuần, xoá đợt hay xếp lại một tuần
  không làm lệch sổ. Cách cũ (bù trừ phần điểm đã trực vào `bonus` lúc lưu) đã bỏ: khi các
  tuần đó bị xoá rồi xếp lại, khoản bù trừ vẫn nằm lại và triệt tiêu luôn mức giảm. Dữ liệu
  cũ chỉ có `relief` được hiểu là giảm ở mọi tuần do ứng dụng xếp.
- **Số người trực phụ theo giai đoạn** (`sub_periods`): mặc định 2; giai đoạn đã khai có thể
  là 1. `base_subs` cho số trực phụ quy định của một ngày; người đứng sau vị trí đó trong
  `sub` là người trực tăng cường.
- **Cân điểm:** lịch xếp mỗi lần một tháng nhưng cái được cân là điểm cộng dồn, không xoá
  về 0 mỗi tháng; trong một tháng riêng lẻ vẫn có thể lệch 1,5–4 điểm.
- **Thiết lập sẵn:** `cau-hinh.json` mang danh sách cán bộ, người vắng, ngày lễ 2027 có tên và
  kiểu xoay vòng (`thu_tu_truc_chinh`). Cùng với `lich-su.json`, nó dựng nên dữ liệu khởi đầu
  (`Data::seed`) mà kiểm thử dùng và app lùi về khi tệp dữ liệu đi kèm không đọc được. Giao
  diện không còn ô "chỉ trực phụ" (trường `sub_only` vẫn đọc được từ dữ liệu cũ).
- **Hỗ trợ:** mục giải thích thuật toán bằng lời thường, ví dụ lấy từ danh sách và cài đặt
  hiện tại.
- **Nhắc trực trả:** khi chọn "trực thay, sẽ trực trả sau", app ghi một khoản nợ ca (`debts`)
  và hiện khung "Cần trực trả" ở đầu màn hình Lịch trực cùng số đếm trên thanh bên, cho đến
  khi người nợ nhận lại một ca của người đã trực thay (app gợi ý ca cùng loại ngày) hoặc hai
  người báo đã tự thu xếp. Xếp lại tuần chứa ca trả thì khoản nợ mở lại; xếp lại tuần chứa
  ca được trực thay thì khoản nợ bị xoá.
- **Xuất Excel:** một tuần hoặc tất cả; tệp gồm Lịch trực (đúng mẫu bảng đang dùng, kèm
  ghi chú), Thống kê, Điểm theo tháng và Nhật ký đổi ca.
- **Xếp lại từ tuần này:** giữ nguyên các tuần trước, xếp lại tuần đang xem và các tuần sau
  (dùng khi có người nghỉ, chuyển đi, về thêm giữa tháng). Đổi ca trong các tuần xếp lại bị bỏ.
- **Đổi quân số giữa tháng:** ở mục Cán bộ, chọn "Áp dụng từ tuần" là một tuần đã xếp; danh
  sách mới có hiệu lực từ tuần đó và các tuần từ đó trở đi được xếp lại.
- **Giải thích:** bấm vào tên một người để xem vì sao họ được xếp ca đó (điểm ca, vòng xoay,
  điểm tháng, số dư trước khi xếp, ca liền trước và liền sau).
- **Xoá** áp dụng cho cả tháng cuối cùng do app xếp; tuần kế thừa không bị đụng tới.

Phần dưới mô tả bản dòng lệnh Python `xeplich.py` — bản đầu tiên, xếp theo từng tuần với
một hệ số chung cho ngày nghỉ, dùng tệp dữ liệu riêng và không còn được cập nhật theo app.

## Cách dùng bản dòng lệnh

```bash
python3 xeplich.py                 # xem trước tuần kế tiếp
python3 xeplich.py --tuan 4        # xem trước 4 tuần
python3 xeplich.py --luu           # xếp và ghi vào lich-su.json
python3 xeplich.py --tsv           # in dạng tab để dán vào Excel
python3 xeplich.py --thong-ke      # số ca, số ca ngày nghỉ, điểm của từng người
python3 xeplich.py --tu 2027-01-04 # xếp (lại) tuần bắt đầu từ Thứ 2 chỉ định
```

Nhập danh sách cán bộ (thứ tự nhập là thứ tự xoay vòng trực chính; tên có dấu `*` chỉ trực phụ):

```bash
python3 xeplich.py --can-bo "Khoa, Sơn, Minh, Giang, Yến*"    # gõ thẳng
python3 xeplich.py --can-bo danh-sach.txt                      # tệp, mỗi dòng một tên
python3 xeplich.py --can-bo -                                  # gõ từng người
```

Danh sách mới áp dụng từ tuần sắp xếp và được ghi vào `cau-hinh.json`.

## Cấu hình (`cau-hinh.json`)

| Khoá | Ý nghĩa |
|---|---|
| `vong_truc_chinh` | Danh sách cán bộ theo thứ tự xoay vòng trực chính |
| `chi_truc_phu` | Người chỉ trực phụ, không trực chính |
| `moc_thu2` | Thứ 2 của tuần mà người đầu vòng trực chính Thứ 2 |
| `he_so_ngay_nghi` | Điểm của một ca vào Thứ 7, CN, ngày lễ (ngày thường = 1; mặc định 2) |
| `ngay_le` | Các ngày lễ rơi vào ngày thường, tính như ngày nghỉ (`YYYY-MM-DD`) |
| `nghi` | Người vắng: `{"ten": "Tâm", "tu": "2026-12-25", "den": "2026-12-25"}` |
| `diem_bu` | Điểm khởi đầu của người mới vào (chương trình tự ghi) |

App đọc thêm từ tệp này: `can_bo_hien_tai` (danh sách cán bộ áp dụng từ tuần kế tiếp lịch cũ),
`ten_ngay_le` (tên dịp của từng ngày lễ), `le_dai` (những dịp là lễ dài), `thu_tu_truc_chinh`
(`classic` hoặc `spread`), và hai trường `note`, `kind` của mỗi mục `nghi`.

## Trực chính: xoay vòng

Tuần thứ `w` (tính từ `moc_thu2`), ngày thứ `d` (Thứ 2 = 0): người trực là
`vong[(w − d) mod N]`. Hệ quả: mỗi tuần mỗi người lùi sang ngày kế tiếp, và sau
`N` tuần ai cũng trực đúng một lần ở mỗi thứ — nên Thứ 7, CN của trực chính tự chia đều.

Người vắng đúng ngày trực chính được thay bằng người không có ca chính trong
tuần đó và đang có điểm tích luỹ thấp nhất.

## Trực phụ: tối ưu theo điểm

Mỗi ca được chấm điểm: ngày thường 1, ngày nghỉ (Thứ 7, CN, ngày lễ) `he_so_ngay_nghi`.
Điểm tích luỹ của mỗi người tính trên toàn bộ lịch sử, gồm cả ca chính và ca phụ.

Ràng buộc cứng:
- không trực phụ trùng ngày mình trực chính, không xếp người đang vắng;
- hai người trực phụ trong ngày khác nhau.

Tiêu chí tối ưu (theo thứ tự ưu tiên giảm dần):
1. Mỗi người tối đa 2 ca/tuần (tự nới khi không đủ người), ai cũng có ca.
2. Không ai dính 2 ca ngày nghỉ trong cùng một tuần.
3. Điểm tích luỹ đều nhau: người đang nhiều điểm được xếp ngày thường hoặc ít ca,
   người ít điểm nhận ca ngày nghỉ.
4. Tránh trực hai ngày liền nhau (xét cả cuối tuần trước và đầu tuần sau), hạn chế
   hai ca chỉ cách nhau một ngày.
5. Giữ nhịp quen thuộc của lịch cũ: ca phụ lùi một ngày so với tuần trước khi không
   vi phạm các tiêu chí trên.

Lời giải được tìm bằng tôi luyện mô phỏng (simulated annealing) trên 14 ô trực phụ,
hạt giống ngẫu nhiên lấy theo ngày Thứ 2 nên chạy lại luôn ra cùng một lịch.
Trọng số nằm ở đầu `xeplich.py`.

## Đổi danh sách cán bộ

Khi nhập danh sách mới, vòng được xoay sao cho hàng trực chính tuần sắp tới khớp
nhiều nhất với hàng mà vòng cũ lẽ ra cho ra, nên người cũ hầu như giữ nguyên ngày.
Người mới nhận `diem_bu` bằng điểm trung bình của tập thể để không phải trực bù
những tuần chưa tham gia.

## Kiểm thử

```bash
python3 -m unittest test_xeplich -v
```

## Đóng gói bản Windows (.exe)

Build trên một máy Windows có Rust:

1. Chép `cau-hinh.json`, `lich-su.json`, `du-lieu-mac-dinh.json`, `ui/` và `src-tauri/` (bỏ
   `src-tauri/target`) sang máy đó, giữ nguyên cấu trúc thư mục. Muốn bản build mang dữ liệu
   riêng thì chép thêm `du-lieu-rieng/du-lieu-mac-dinh.json` (xem "Dữ liệu mẫu và dữ liệu riêng").
2. Trong `src-tauri`:
   `cargo build --release --features tauri/custom-protocol`
   (cờ này nhúng giao diện vào tệp exe; không cần cài `cargo tauri`).
3. Với bộ công cụ GNU, kết quả là **hai tệp** trong `target\release\`: `xeplichtruc.exe` và
   `WebView2Loader.dll`. Phải giao cả hai trong cùng một thư mục; máy chạy cần WebView2
   (Windows 11 có sẵn).

Cách này đã được dùng với bộ công cụ Rust `x86_64-pc-windows-gnu` và MinGW-w64. Bộ `msvc` cần
trình liên kết và thư viện của Visual Studio; máy không có thì không build được bằng bộ đó.

**Vì sao không phải một tệp.** Với bộ GNU, thư viện `webview2-com-sys` liên kết động tới
`WebView2Loader.dll` (chỉ bộ MSVC mới liên kết tĩnh được), và `tauri-build` chép DLL này vào
`target\release\`. Thiếu DLL cạnh exe thì Windows không cho chạy (mã lỗi `0xC0000135`,
`schtasks` báo Last Result `-1073741515`). Muốn giao đúng một tệp thì phải làm bộ cài (NSIS)
hoặc build bằng MSVC.

**Chạy thử** phải chạy đúng thư mục sẽ giao, không chạy trong `target\release\` (ở đó luôn
có sẵn DLL nên không phát hiện được thiếu tệp):

1. Chép hai tệp vào thư mục sẽ giao.
2. Nếu thao tác qua SSH, tạo và chạy một tác vụ có cửa sổ trong phiên của người đang đăng nhập:
   `schtasks /Create /TN XepLichTrucSmoke /TR <đường dẫn exe> /SC ONCE /ST 23:59 /RU <tài khoản> /IT /F`
   rồi `schtasks /Run /TN XepLichTrucSmoke` (chạy thẳng qua SSH thì app thoát ngay do không có
   màn hình).
3. Sau khoảng 10 giây: `tasklist` phải còn `XepLichTruc.exe`, và tiến trình đó phải có tiến
   trình con `msedgewebview2.exe` (bằng chứng WebView2 đã nạp).
4. Tắt app, xoá tác vụ.

Trình liên kết GNU in cảnh báo "multiple non-default manifests"; tệp exe vẫn có manifest và
khởi động được.

`Cargo.toml`: mục `[profile.release.package.xeplichtruc]` (tối ưu tốc độ cho lõi xếp lịch) phải
nhắc lại `strip = true`; thiếu dòng đó thì exe giữ bảng ký hiệu và phình từ khoảng 15 MB lên
28 MB.

**Bản portable** là một thư mục gồm `XepLichTruc.exe`, `WebView2Loader.dll` và một tệp hướng
dẫn cho người nhận (giải nén cả thư mục rồi mới chạy), kèm tệp nén của thư mục đó. Dữ liệu vẫn
lưu ở `%APPDATA%\vn.xeplichtruc.app\data.json`, không nằm trong thư mục portable.

Các gói đã build để ở `dist-win/`. Thư mục này không đưa lên kho mã, vì bản build có thể mang
dữ liệu riêng.

Build bằng bộ MSVC (máy có Visual Studio Build Tools) sẽ liên kết tĩnh được bộ nạp WebView2 và
ra đúng một tệp exe; cách này chưa được thử.

## Trực chính và ngày nghỉ liền tuần

- Khi căn vòng (đổi danh sách, nối từ lịch cũ) ở kiểu "giãn cuối tuần": ưu tiên cách căn mà
  không ai trực chính ngày nghỉ (Thứ 7, CN, **ngày lễ**) hai tuần liền.
- Người trực thay người vắng vào ngày nghỉ được chọn theo thứ tự: tuần liền trước không
  trực chính ngày nghỉ và tuần liền sau không đến lượt ngày nghỉ; ít ca chính ngày nghỉ nhất
  trong 4 tuần gần nhất; ít điểm nhất.
- Lời giải thích chỉ ghi "tuần trước lượt của … tuần này lùi sang …" khi hai tuần đúng là hai
  bước liền nhau của chuỗi; trường hợp dồn hàng, tuần nối từ lịch cũ và ca trực thay được
  ghi riêng, có nêu tên người rời vòng hoặc người vắng.
- Nút "In tháng …" ở Tổng quan 3 tháng in lịch một tháng dương lịch trên A4 ngang.

## Đợt xếp lịch, thống kê, sao lưu

- Một "tháng" xếp lịch là một **đợt** gồm các tuần trọn vẹn có Thứ 2 nằm trong tháng
  (`period_of`), ví dụ đợt tháng 12/2026 là 07.12.2026 – 03.01.2027, nên ca 01.01.2027 tính vào
  đợt này. Thống kê, nút xếp và lời giải thích đều ghi khoảng ngày thay vì chỉ ghi tên tháng.
- Thống kê: bấm vào một người ở "Điểm theo đợt" để xem từng ca (ngày, loại ngày, điểm, tổng);
  bấm ở bảng cộng dồn để xem điểm theo từng đợt.
- Cài đặt có "Sao lưu ra tệp…" và "Khôi phục từ tệp…" (`backup_data`, `restore_data`). Khôi
  phục thay toàn bộ dữ liệu; bản ngay trước đó vẫn nằm ở `data.bak.json`.

## Dữ liệu mẫu và dữ liệu riêng

Kho mã chỉ chứa dữ liệu mẫu. `cau-hinh.json`, `lich-su.json` và `du-lieu-mac-dinh.json` dùng
tên người, lịch cũ, xếp loại năng lực và mức giảm định mức giả định. `du-lieu-mac-dinh.json` do
chính thuật toán tạo ra: khởi đầu từ hai tệp kia (`Data::seed`), đặt 3 người cần hỗ trợ và một
người giảm định mức 15%, rồi xếp hai đợt 28.12.2026 – 31.01.2027.

App nhúng một tệp dữ liệu mặc định và dùng nó khi máy chưa có `data.json` (`Data::bundled`);
tệp đó không đọc được thì lùi về `Data::seed`.

- Mặc định, tệp được nhúng là `du-lieu-mac-dinh.json` ở gốc dự án, tức dữ liệu mẫu.
- Nếu có `du-lieu-rieng/du-lieu-mac-dinh.json` thì bản build nhúng tệp đó thay thế:
  `src-tauri/build.rs` bật `cfg(du_lieu_rieng)` và `model.rs` đổi tệp được nhúng. Thư mục
  `du-lieu-rieng/` nằm trong `.gitignore`; dữ liệu thật của đơn vị đặt ở đó để không lên kho mã.
- Tệp riêng có cùng định dạng với `data.json`: chép `data.json` của app, hoặc dùng Cài đặt →
  "Sao lưu ra tệp…", rồi lưu thành `du-lieu-rieng/du-lieu-mac-dinh.json`.
- Kịch bản build chỉ theo dõi tệp riêng khi tệp đã tồn tại. Lần đầu thêm tệp vào một thư mục đã
  build thì chạy `touch src-tauri/build.rs` để Cargo dựng lại.
- Kiểm thử luôn chạy trên dữ liệu mẫu, kể cả khi máy có tệp riêng.

Tệp được nhúng là ảnh chụp lúc build: muốn bản gửi đi có lịch mới nhất thì cập nhật tệp rồi
build lại.

## Trực chính tịnh tiến (mặc định)

`main_order = "classic"` là mặc định theo yêu cầu của đơn vị. Mỗi tuần lưu `turn` (người giữ
lượt từng ngày) cạnh `main` (người thực trực). Lượt tuần sau = lượt tuần trước lùi một ngày;
người trực Chủ nhật được nghỉ; người vào Thứ 2 là người kế tiếp trong danh sách sau người vừa
trực Thứ 2, bỏ qua người vắng cả tuần (`turn_for`). Kiểu "giãn cuối tuần" vẫn còn trong Cài
đặt và dùng công thức vòng.

**Người giữ lượt vắng** (`leaves_turn`):

- **Vắng dài ngày** — lỡ hết các ngày trực chính còn lại của lượt, và còn từ 2 ngày trở lên
  (ví dụ đi học 3 tháng): người đó rời vòng. Những người phía sau dồn lên một ngày, thêm một
  người kế tiếp vào đầu tuần. Không ai đang nghỉ lượt phải quay lại trực chính thay, nên ai
  vừa trực Chủ nhật vẫn nghỉ đủ số tuần (9 người có mặt thì nghỉ 2 tuần).
- **Vắng ngắn** — chỉ lỡ 1 ngày trực chính: giữ lượt; hôm đó người đang nghỉ lượt và ít điểm
  nhất trực thay, `main` khác `turn` ở đúng ô đó. Người chỉ còn ngày Chủ nhật của lượt cũng
  thuộc trường hợp này.

Lý do không cho trực thay khi vắng dài ngày: người thay là người đang nghỉ lượt, nên họ vừa
trực Chủ nhật xong lại bị kéo về trực chính giữa tuần (ở bản trước, một người trực Chủ nhật
27.12 rồi bị gọi lại trực chính Thứ 5 31.12 và Thứ 6 08.01 để thay lượt của người đi học). Đơn
vị coi đó là sai kiểu tịnh tiến.

## Lõi xếp trực phụ

Trực chính đã cố định theo vòng; lõi chỉ chọn người trực phụ (và tăng cường) cho từng ngày
của một đợt. Mã nằm ở `Problem`, `Search` và `schedule_month` trong
`src-tauri/src/scheduler.rs`; trọng số ở đầu tệp.

**Hàm chi phí** (càng thấp càng tốt), theo thứ bậc:

| Bậc | Tiêu chí | Trọng số |
|---|---|---|
| Bắt buộc | Ngày nào cũng có ít nhất một người tự chủ tốt | `P_ALL_WEAK` 1000 |
| Rất mạnh | Một người trực hai ngày liền (ba ngày liền tính gấp ba) | `P_ADJACENT` 60 |
| Rất mạnh | Từ 2 ca ngày nghỉ trong một tuần (bình phương phần vượt) | `P_TWO_REST` 50 |
| Rất mạnh | Số người cần hỗ trợ mỗi ngày lệch khỏi tỷ lệ người có mặt hôm đó (bình phương) | `P_MIX` 20 |
| Ưu tiên | Thưởng mỗi lượt một người nghỉ trọn Thứ 6, Thứ 7, Chủ nhật | `P_LONG_WEEKEND` 20 |
| Công bằng | Độ lệch điểm cộng dồn so với trung bình (bình phương) | `P_BALANCE` 10 |
| Công bằng | Độ lệch số ca lễ dài so với trung bình (bình phương) | `P_HOLIDAY` 8 |
| Công bằng | Quá 3 tuần liền không được nghỉ trọn: mỗi tuần thêm phạt nặng dần, tối đa 3 bậc | `P_DROUGHT` 6 |
| Giữ sức | Hai ca chỉ cách nhau một ngày | `P_GAP_ONE` 6 |
| Giữ sức | Ba ca trong năm ngày (cách nhật hai lần liền), cộng thêm | `P_DENSE` 6 |
| Giữ sức | Quá 2 ca trong một tuần (bình phương phần vượt) | `P_WEEK_OVER` 6 |

**Nghỉ trọn Thứ 6 – Chủ nhật.** Người trực Thứ 7 không trực được Thứ 6 hay Chủ nhật (liền
ngày). Muốn nhiều người nghỉ trọn nhất thì một nhóm gánh cả Thứ 6 lẫn Chủ nhật, nhóm khác trực
Thứ 7: với 9 người có mặt và 3 người mỗi ngày là 6 người bận, 3 người nghỉ trọn mỗi tuần
(chia đều mỗi người một ca thì cả 9 người đều dính cuối tuần). Cặp Thứ 6 + Chủ nhật vì thế là
chủ ý, dù nó là một lần "cách một ngày". Tuần có lễ rơi vào Thứ 6 thì cả ba ngày là ngày nghỉ,
không gộp được nên không ai nghỉ trọn; tuần Tết đằng nào cũng có người 2 ca ngày nghỉ thì gộp
được. Mức phạt chuỗi (`P_DROUGHT`) chia đều lượt nghỉ trọn: trực chính tịnh tiến qua Thứ 6,
Thứ 7, Chủ nhật là 3 tuần bận không tránh được, nên chỉ phạt từ tuần thứ 4.

Mức phạt "có ca ngày nghỉ hai, ba tuần liền" của bản trước đã bỏ: nó trùng mục tiêu với hai
tiêu chí trên nhưng lại cản việc gộp Thứ 6 + Chủ nhật (giữ nó thì phải đẩy mức thưởng lên 30,
kéo theo nhiều kiểu trực cách nhật và 2 ca ngày nghỉ trong tuần lễ).

Ba điều phải giữ khi chỉnh trọng số:

- `P_LONG_WEEKEND` cộng ba bậc `P_DROUGHT` (20 + 18) phải nhỏ hơn `P_TWO_REST` và
  `P_ADJACENT`: không bao giờ đổi một kỳ nghỉ trọn lấy việc ai đó trực hai ngày liền hay gánh
  2 ca ngày nghỉ trong một tuần thường.
- `P_ADJACENT` phải lớn hơn hẳn tổng mức phạt của kiểu trực cách nhật, nếu không tuần tăng
  cường sẽ đổi cách nhật lấy hai ngày liền. Vì lý do này `P_DENSE` giữ ở 6: thử 10–12 thì số
  lần trực hai ngày liền ở tuần tăng cường tăng (số đo lúc thiết kế: 6,0 lên 8,0 ở tình huống F).
- `P_BALANCE` giữ ở 10: lúc thiết kế, thử 20 thì cấu hình có xếp loại năng lực xuất hiện trực
  hai ngày liền.

Khoảng cách giữa các ca xét cả bốn ngày cuối tuần liền trước và lượt chính bốn ngày đầu tuần
liền sau. Chuỗi không được nghỉ trọn xét tối đa 8 tuần liền trước, và ba tuần liền sau: ai sắp
vào lượt chính Thứ 6, Thứ 7, Chủ nhật thì được ưu tiên nghỉ trọn ở tuần cuối đợt (`ahead`).
Ca phụ không còn được thưởng khi lùi một ngày so với tuần trước (luật cũ của bản dòng lệnh),
vì nó kéo ca phụ lại sát ca chính.

**Tìm kiếm:** tôi luyện mô phỏng, `RESTARTS` lượt × `STEPS_PER_WEEK` bước mỗi tuần, mỗi lượt
kết thúc bằng leo đồi. Mỗi nước đi (thay một người, hoặc hai người đổi ngày) chỉ tính lại
phần chi phí của hai người và hai ngày bị đụng tới (`Search::apply`/`undo`), nên chạy được
khoảng 240 nghìn bước mỗi tuần trong chừng 0,15 giây một đợt. Hạt giống lấy theo ngày và số
lần xếp lại, nên cùng dữ liệu luôn ra cùng một lịch.

**Giới hạn không vượt được.** Với 9 người có mặt và 3 người trực mỗi ngày: mỗi tuần thường
tối đa 3 người nghỉ trọn Thứ 6 – Chủ nhật (41 lượt trong 14 tuần thử, tính cả tuần lễ); mỗi
tuần có 3 cặp Thứ 6 + Chủ nhật, tức khoảng 36 lần "cách một ngày" là chủ ý. Trực chính tịnh
tiến đặt hai ca chính của một người cách nhau 8 ngày, nên ngoài các cặp đó vẫn còn những lần
cách một ngày không tránh được.

**Bảng đo** (trung bình 3 hạt giống; chạy lại bằng
`cargo test quality_report -- --nocapture --ignored`). Cột "Dữ liệu mẫu" là lõi hiện nay đo trên
dữ liệu trong kho mã. Hai cột "lúc thiết kế" là số đo khi thay lõi, trên bộ dữ liệu của đơn vị
(cùng quân số và cùng vòng trực chính, không kèm kho mã): "lõi cũ" là lõi trước khi có mục tiêu
nghỉ trọn cuối tuần, "lõi mới" là lõi hiện nay. Lõi cũ đã bị thay nên hai cột đó không đo lại
được.

| Tình huống | Chỉ số | Lõi cũ, lúc thiết kế | Lõi mới, lúc thiết kế | Dữ liệu mẫu |
|---|---|---|---|---|
| A. 9 người có mặt, 14 tuần | lượt nghỉ trọn Thứ 6 – CN (tối đa 41) | 4,7 | 40,3 | 41,0 |
| | người được ít nhất – nhiều nhất | 0 – 1,3 | 3,3 – 5,0 | 3,7 – 5,0 |
| | chuỗi tuần dài nhất không được nghỉ trọn | 14 | 4,0 | 4,0 |
| | trực hai ngày liền | 0 | 0 | 0 |
| | hai ca cách một ngày | 60,3 | 70,0 | 70,0 |
| | ba ca trong năm ngày | 0 | 0 | 1,0 |
| | lệch số dư cộng dồn | 1,1 | 1,4 | 1,2 |
| B. 11 người có mặt, 18 tuần | lượt nghỉ trọn (tối đa 79) | 36,0 | 78,7 | 78,3 |
| | chuỗi tuần dài nhất không được nghỉ trọn | 14,7 | 3,0 | 4,0 |
| | hai ca cách một ngày | 21,7 | 55,3 | 56,3 |
| | lệch số dư cộng dồn | 0,7 | 1,0 | 1,2 |
| C. Như A, thêm 3 người cần hỗ trợ và một người giảm 15% | lượt nghỉ trọn (tối đa 41) | 6,0 | 36,7 | 38,0 |
| | người được ít nhất – nhiều nhất | 0 – 1,0 | 3,0 – 5,0 | 2,7 – 6,0 |
| | chuỗi tuần dài nhất không được nghỉ trọn | 14 | 5,0 | 5,3 |
| | trực hai ngày liền | 0 | 0 | 0 |
| | hai ca cách một ngày | 71,0 | 84,7 | 82,3 |
| | ba ca trong năm ngày | 0 | 7,7 | 6,0 |
| | ngày lệch tỷ lệ năng lực (trên 98 ngày) | 1,0 | 1,0 | 1,0 |
| | lệch số dư cộng dồn | 1,0 | 1,6 | 1,6 |
| D. Như A, trực phụ 1 người | lượt nghỉ trọn (tối đa 65) | 41,0 | 64,7 | 63,7 |
| | lệch số dư cộng dồn | 1,0 | 1,0 | 1,0 |
| E. Như A, tăng cường 50% hai tuần | lượt nghỉ trọn (tối đa 35) | 3,0 | 35,0 | 35,0 |
| | trực hai ngày liền | 13,3 | 14,0 | 14,0 |
| | lệch số dư cộng dồn | 1,0 | 1,3 | 1,5 |
| F. Như A, tăng cường ngay tháng đầu, 5 tuần | lượt nghỉ trọn (tối đa 9) | 1,0 | 8,0 | 8,3 |
| | trực hai ngày liền | 6,0 | 6,0 | 7,0 |
| | ba ca trong năm ngày | 23,0 | 31,7 | 27,3 |
| | lệch số dư cộng dồn | 1,8 | 1,6 | 1,7 |

Cái giá của mục tiêu mới, theo hai cột lúc thiết kế: nhiều lần "cách một ngày" hơn (do các cặp
Thứ 6 + Chủ nhật), điểm cộng dồn lệch thêm 0,3–0,6, và ở cấu hình có xếp loại năng lực xuất hiện
kiểu ba ca trong năm ngày (7,7 lần trong 14 tuần), vì tỷ lệ năng lực mỗi ngày bó hẹp lựa chọn
người gánh cặp. Tình huống có tăng cường thì trực hai ngày liền vẫn không tránh hết được, như
trước. Trên dữ liệu mẫu, kiểu ba ca trong năm ngày còn xuất hiện lác đác cả khi không có xếp
loại năng lực (1,0 lần ở A, 0,3 lần ở B).

**Độ nhạy với cách xếp loại năng lực.** Tình huống C và bài
`shifts_of_one_person_are_spaced_out` chỉ thử một cách chọn người cần hỗ trợ. Bài đo
`rank_choices_report` (`cargo test rank_choices_report -- --nocapture --ignored`, khoảng 1 phút)
thử cả 84 cách chọn 3 người cần hỗ trợ trong 9 người có mặt của dữ liệu mẫu, giữ nguyên người
được giảm 15%, mỗi cách xếp 14 tuần với một hạt giống:

| Chỉ số trong 14 tuần | Nhỏ nhất | Trung vị | Lớn nhất |
|---|---|---|---|
| trực hai ngày liền | 0 | 0 | 1 |
| ba ca trong năm ngày | 1 | 8 | 20 |
| ngày lệch tỷ lệ năng lực (trên 98 ngày) | 0 | 1 | 6 |
| hai ca cách một ngày | 72 | 85 | 94 |
| lượt nghỉ trọn (tối đa 41) | 35 | 39 | 41 |
| lệch số dư cộng dồn | 0,75 | 1,5 | 2,0 |

80 cách không có lần nào trực hai ngày liền; 4 cách có đúng 1 lần trong 14 tuần. Không cách nào
để ai gánh 2 ca ngày nghỉ trong một tuần thường, và cách nào cũng đạt ít nhất 85% số lượt nghỉ
trọn tối đa. Nhưng chỉ 26 cách đạt mọi ngưỡng mà bài kiểm thử áp cho cấu hình có xếp loại. Trong
58 cách còn lại (một cách có thể vượt nhiều ngưỡng): 25 cách có hơn 10 lần ba ca trong năm ngày,
21 cách có hơn 2 ngày lệch tỷ lệ năng lực, 19 cách chia lượt nghỉ trọn chênh nhau quá 3 lượt,
10 cách có hơn 90 lần cách một ngày, 7 cách có người dưới 3 lượt nghỉ trọn, 4 cách có người quá
6 tuần liền không được nghỉ trọn.

Nghĩa là chất lượng lịch phụ thuộc vào việc ai được xếp loại cần hỗ trợ, và bài kiểm thử chỉ
canh đúng một cấu hình. Khi đổi xếp loại năng lực, nên xem lại lịch vừa xếp.
