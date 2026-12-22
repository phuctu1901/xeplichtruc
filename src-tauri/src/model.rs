//! Dữ liệu của ứng dụng và việc đọc/ghi xuống đĩa.
use crate::scheduler::{apply_staff, parse_date};
use chrono::Duration;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

const LICH_SU_CU: &str = include_str!("../../lich-su.json");
const CAU_HINH_CU: &str = include_str!("../../cau-hinh.json");
/// Dữ liệu đi kèm bản cài (lịch đã xếp, cán bộ, cài đặt), để máy mới mở ứng dụng lần đầu là
/// có sẵn. Trong kho mã đây là dữ liệu mẫu. Nếu có tệp `du-lieu-rieng/du-lieu-mac-dinh.json`
/// (thư mục này không đưa lên kho mã) thì `build.rs` bật `du_lieu_rieng` và bản build nhúng tệp
/// đó thay cho dữ liệu mẫu: chép `data.json` đang dùng vào đấy để bản gửi đi có sẵn lịch thật.
/// Kiểm thử luôn chạy trên dữ liệu mẫu.
#[cfg(all(du_lieu_rieng, not(test)))]
const DU_LIEU_MAC_DINH: &str = include_str!("../../du-lieu-rieng/du-lieu-mac-dinh.json");
#[cfg(not(all(du_lieu_rieng, not(test))))]
const DU_LIEU_MAC_DINH: &str = include_str!("../../du-lieu-mac-dinh.json");

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Absence {
    // Tệp cấu hình của bản dòng lệnh ghi ba trường này là `ten`, `tu`, `den`.
    #[serde(alias = "ten")]
    pub name: String,
    #[serde(alias = "tu")]
    pub from: String,
    #[serde(alias = "den")]
    pub to: String,
    #[serde(default)]
    pub note: String,
    /// "leave": nghỉ phép, việc riêng (về sẽ trực bù). "study": đi học, biệt phái dài
    /// ngày. "mission": công tác do chỉ huy điều động. Hai loại sau được tính công:
    /// mỗi ngày vắng được ghi phần điểm bằng một người có mặt, nên không phải trực bù.
    #[serde(default)]
    pub kind: String,
}

/// Một mức giảm định mức có hiệu lực từ tuần bắt đầu ngày `from` (Thứ 2) cho tới bước kế tiếp.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ReliefStep {
    pub from: String,
    pub percent: f64,
}

/// Thời gian một cán bộ tham gia trực ở đơn vị. Người đã chuyển đi không bị xoá khỏi
/// danh sách, chỉ ghi ngày kết thúc.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Service {
    /// Ngày bắt đầu trực (trống: đã trực từ trước).
    #[serde(default)]
    pub start: Option<String>,
    /// Ngày cuối cùng còn trực (trống: đang trực).
    #[serde(default)]
    pub end: Option<String>,
    /// Tuần người này được đưa vào danh sách; từ đó đến ngày bắt đầu được tính công.
    #[serde(default)]
    pub listed: Option<String>,
}

/// Giai đoạn quy định số người trực phụ mỗi ngày (1 hoặc 2). Ngoài các giai đoạn đã
/// khai, mỗi ngày có 2 người trực phụ.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SubPeriod {
    pub from: String,
    /// Ngày kết thúc; để trống là áp dụng cho đến khi có quy định mới.
    #[serde(default)]
    pub to: String,
    pub count: u32,
    #[serde(default)]
    pub note: String,
}

/// Đợt trực tăng cường: mỗi ngày trong đợt có nhiều người trực hơn bình thường, khai
/// theo tỷ lệ quân số có mặt (`percent`) hoặc theo số người mỗi ngày (`count`).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Boost {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub percent: f64,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Week {
    pub monday: String,
    pub main: Vec<String>,
    /// Người giữ lượt trực chính từng ngày theo vòng xoay. Khác `main` ở những ô có người
    /// trực thay hoặc đã đổi ca. Trống ở dữ liệu cũ: khi đó coi như trùng `main`.
    #[serde(default)]
    pub turn: Vec<String>,
    pub sub: Vec<Vec<String>>,
    /// Tuần kế thừa từ lịch cũ (xếp tay, trước khi dùng thuật toán chấm điểm).
    #[serde(default)]
    pub legacy: bool,
    /// Số lần đã "xếp lại" — đổi hạt giống để ra phương án khác.
    #[serde(default)]
    pub attempt: u32,
    #[serde(default)]
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CellRef {
    pub monday: String,
    pub day: usize,
    /// "main" (lịch phòng) hoặc "sub" (phụ).
    pub role: String,
    #[serde(default)]
    pub idx: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Change {
    pub id: u64,
    pub at: String,
    pub desc: String,
    pub note: String,
    pub cells: Vec<CellRef>,
}

/// Một ca "nợ": `creditor` đã trực thay `debtor`, và `debtor` cần trực trả.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Debt {
    pub id: u64,
    pub debtor: String,
    pub creditor: String,
    /// Ca đã được trực thay.
    pub cell: CellRef,
    pub at: String,
    /// Ca mà người nợ đã nhận lại để trả (nếu trả bằng một ca trong lịch).
    #[serde(default)]
    pub paid_cell: Option<CellRef>,
    /// Mô tả cách đã trả; `None` là chưa trả.
    #[serde(default)]
    pub paid: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Data {
    pub version: u32,
    /// Thứ 2 của tuần mà người đầu vòng trực chính Thứ 2.
    pub anchor: String,
    pub ring: Vec<String>,
    #[serde(default)]
    pub sub_only: Vec<String>,
    /// Ngày bắt đầu, ngày kết thúc của từng cán bộ (ai không có ở đây là đang trực bình thường).
    #[serde(default)]
    pub service: BTreeMap<String, Service>,
    /// Giảm định mức trực do chỉ huy quyết định (tên → phần trăm), cho người làm việc
    /// nặng nhọc: người được giảm 20% thì trực khoảng 80% số điểm của người khác.
    #[serde(default)]
    pub relief: BTreeMap<String, f64>,
    /// Mốc áp dụng của các mức giảm định mức: tên → các bước (từ tuần nào, bao nhiêu phần
    /// trăm), xếp theo ngày. Tính theo tuần nên xoá hay xếp lại một tuần không làm lệch sổ.
    /// Người có `relief` mà không có bước nào ở đây (dữ liệu cũ) được tính giảm ở mọi tuần
    /// do ứng dụng xếp.
    #[serde(default)]
    pub relief_steps: BTreeMap<String, Vec<ReliefStep>>,
    /// Các giai đoạn quy định số người trực phụ.
    #[serde(default)]
    pub sub_periods: Vec<SubPeriod>,
    /// Các đợt trực tăng cường.
    #[serde(default)]
    pub boosts: Vec<Boost>,
    /// Cán bộ xếp loại "Cần hỗ trợ"; những người còn lại là "Tự chủ tốt".
    #[serde(default)]
    pub needs_support: Vec<String>,
    /// Điểm một ca Thứ 7/Chủ nhật (ngày thường = 1).
    #[serde(default = "default_weekend_weight")]
    pub weekend_weight: f64,
    /// Điểm một ca ngày lễ.
    #[serde(default = "default_holiday_weight")]
    pub holiday_weight: f64,
    /// Thứ tự các thứ một người lần lượt trực chính: "classic" (mỗi tuần lùi một ngày)
    /// hoặc "spread" (giãn để không trực chính cuối tuần hai tuần liền).
    #[serde(default = "default_main_order")]
    pub main_order: String,
    /// Phần trăm chênh lệch điểm của lịch cũ được mang sang (0–100).
    pub inherit_pct: f64,
    #[serde(default)]
    pub holidays: Vec<String>,
    /// Tên của từng ngày lễ (ngày → tên), để theo dõi riêng từng dịp như Tết.
    #[serde(default)]
    pub holiday_names: BTreeMap<String, String>,
    /// Các ngày thuộc dịp lễ dài (ví dụ Tết); ngày lễ còn lại là lễ ngắn.
    /// Lễ ngắn chỉ tính hệ số lễ; lễ dài còn có sổ riêng để chia đều theo đầu người.
    #[serde(default)]
    pub holiday_long: Vec<String>,
    /// Số ca lễ dài khởi đầu của người mới vào, để không phải trực bù các dịp trước đó.
    #[serde(default)]
    pub holiday_long_bonus: BTreeMap<String, f64>,
    #[serde(default)]
    pub absences: Vec<Absence>,
    #[serde(default)]
    pub bonus: BTreeMap<String, f64>,
    #[serde(default)]
    pub weeks: Vec<Week>,
    #[serde(default)]
    pub changes: Vec<Change>,
    #[serde(default)]
    pub debts: Vec<Debt>,
}

fn default_weekend_weight() -> f64 {
    1.5
}

fn default_main_order() -> String {
    "classic".to_string()
}

fn default_holiday_weight() -> f64 {
    2.0
}

#[derive(Deserialize)]
pub struct LegacyWeek {
    pub thu2: String,
    pub chinh: Vec<String>,
    pub phu: Vec<Vec<String>>,
}

#[derive(Deserialize)]
struct LegacyConfig {
    moc_thu2: String,
    vong_truc_chinh: Vec<String>,
    #[serde(default)]
    chi_truc_phu: Vec<String>,
    #[serde(default)]
    ngay_le: Vec<String>,
    #[serde(default)]
    ten_ngay_le: BTreeMap<String, String>,
    /// Tên các dịp lễ dài.
    #[serde(default)]
    le_dai: Vec<String>,
    /// Các đợt vắng mặt đã biết trước.
    #[serde(default)]
    nghi: Vec<Absence>,
    /// Kiểu xoay vòng trực chính áp dụng từ khi dùng ứng dụng ("classic" hoặc "spread").
    #[serde(default)]
    thu_tu_truc_chinh: Option<String>,
    /// Danh sách cán bộ hiện tại, nếu đã khác với vòng trực của lịch cũ.
    #[serde(default)]
    can_bo_hien_tai: Vec<String>,
}

impl From<LegacyWeek> for Week {
    fn from(w: LegacyWeek) -> Self {
        Week { monday: w.thu2, main: w.chinh, sub: w.phu, legacy: true, ..Default::default() }
    }
}

impl Data {
    /// Dữ liệu khởi đầu: lịch cũ, rồi chuyển sang danh sách cán bộ hiện tại từ tuần kế tiếp.
    pub fn seed() -> Data {
        let cfg: LegacyConfig = serde_json::from_str(CAU_HINH_CU).expect("cau-hinh.json hỏng");
        let mut data = Data::legacy_seed();
        data.absences = cfg.nghi;
        if let Some(order) = cfg.thu_tu_truc_chinh {
            data.main_order = order;
        }
        if !cfg.can_bo_hien_tai.is_empty() {
            let next = data.weeks.last().and_then(|w| parse_date(&w.monday).ok()).map(|d| d + Duration::days(7));
            if let Some(monday) = next {
                apply_staff(&mut data, cfg.can_bo_hien_tai, vec![], monday).expect("can_bo_hien_tai không hợp lệ");
            }
        }
        data
    }

    /// Cấu hình và 12 tuần lịch của bản Python, đúng như khi lịch còn xếp tay.
    pub fn legacy_seed() -> Data {
        let cfg: LegacyConfig = serde_json::from_str(CAU_HINH_CU).expect("cau-hinh.json hỏng");
        let weeks: Vec<LegacyWeek> = serde_json::from_str(LICH_SU_CU).expect("lich-su.json hỏng");
        let (vong, moc) = (cfg.vong_truc_chinh.clone(), cfg.moc_thu2.clone());
        Data {
            version: 1,
            anchor: cfg.moc_thu2,
            ring: cfg.vong_truc_chinh,
            sub_only: cfg.chi_truc_phu,
            needs_support: Vec::new(),
            boosts: Vec::new(),
            sub_periods: Vec::new(),
            relief: BTreeMap::new(),
            relief_steps: BTreeMap::new(),
            service: BTreeMap::new(),
            weekend_weight: default_weekend_weight(),
            holiday_weight: default_holiday_weight(),
            main_order: default_main_order(),
            inherit_pct: 50.0,
            holidays: cfg.ngay_le,
            holiday_long: cfg.ten_ngay_le.iter().filter(|(_, n)| cfg.le_dai.contains(n)).map(|(d, _)| d.clone()).collect(),
            holiday_names: cfg.ten_ngay_le,
            holiday_long_bonus: BTreeMap::new(),
            absences: vec![],
            bonus: BTreeMap::new(),
            weeks: weeks
                .into_iter()
                .map(|w| {
                    // Lượt gốc của lịch cũ: vòng tịnh tiến tính từ mốc, để những ô đổi tay
                    // không làm lệch lượt của tuần kế tiếp.
                    let turn = chrono::NaiveDate::parse_from_str(&w.thu2, "%Y-%m-%d")
                        .ok()
                        .zip(chrono::NaiveDate::parse_from_str(&moc, "%Y-%m-%d").ok())
                        .map(|(m, a)| {
                            let (week, n) = ((m - a).num_days().div_euclid(7), vong.len() as i64);
                            (0..7).map(|d| vong[(week - d).rem_euclid(n) as usize].clone()).collect()
                        })
                        .unwrap_or_default();
                    Week { turn, ..Week::from(w) }
                })
                .collect(),
            changes: vec![],
            debts: vec![],
        }
    }
}

impl Data {
    /// Dữ liệu cho lần mở đầu tiên: bản đi kèm; nếu bản đó không đọc được thì dựng lại từ lịch cũ.
    pub fn bundled() -> Data {
        serde_json::from_str::<Data>(DU_LIEU_MAC_DINH).ok().filter(|d| !d.weeks.is_empty() && d.ring.len() >= 7).unwrap_or_else(Data::seed)
    }
}

pub struct Store {
    pub path: PathBuf,
    pub data: Mutex<Data>,
}

impl Store {
    pub fn open(path: PathBuf) -> Result<Store, String> {
        let data = if path.exists() {
            let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| format!("Tệp dữ liệu hỏng ({}): {e}", path.display()))?
        } else {
            Data::bundled()
        };
        Ok(Store { path, data: Mutex::new(data) })
    }

    /// Ghi an toàn: giữ bản trước đó ở `data.bak.json`, ghi tệp tạm rồi đổi tên.
    pub fn save(&self, data: &Data) -> Result<(), String> {
        let err = |e: std::io::Error| format!("Không ghi được dữ liệu: {e}");
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(err)?;
        }
        if self.path.exists() {
            fs::copy(&self.path, self.path.with_extension("bak.json")).map_err(err)?;
        }
        let tmp = self.path.with_extension("tmp");
        let text = serde_json::to_string_pretty(data).map_err(|e| e.to_string())?;
        fs::write(&tmp, text).map_err(err)?;
        fs::rename(&tmp, &self.path).map_err(err)
    }
}
