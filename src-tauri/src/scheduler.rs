//! Thuật toán xếp lịch.
//!
//! Trực chính xoay vòng cố định; trực phụ được xếp cho cả tháng một lần bằng tôi
//! luyện mô phỏng, sao cho điểm trực (cuối tuần và ngày lễ nặng hơn ngày thường)
//! của mọi người đều nhau khi hết tháng — không ép phải đều trong từng tuần.
use crate::model::{Data, ReliefStep, Week};
use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

// Trọng số hàm chi phí (càng lớn càng bị tránh), xếp theo thứ bậc từ trên xuống.
const P_ALL_WEAK: f64 = 1000.0; // bắt buộc: ngày nào cũng có ít nhất một người tự chủ tốt
const P_ADJACENT: f64 = 60.0; // rất mạnh: hai ca ở hai ngày liền nhau (ba ngày liền tính gấp ba)
const P_TWO_REST: f64 = 50.0; // rất mạnh: từ 2 ca ngày nghỉ trong cùng một tuần (bình phương phần vượt)
const P_MIX: f64 = 20.0; // rất mạnh: số người cần hỗ trợ mỗi ngày sát tỷ lệ của những người có mặt hôm đó
// Ưu tiên: thưởng mỗi lượt một người nghỉ trọn Thứ 6, Thứ 7, Chủ nhật. Cộng với mức phạt
// chuỗi cao nhất vẫn nhỏ hơn P_TWO_REST và P_ADJACENT: không bao giờ đổi một kỳ nghỉ trọn
// lấy việc ai đó trực hai ngày liền hay gánh 2 ca ngày nghỉ trong một tuần thường.
const P_LONG_WEEKEND: f64 = 20.0;
const P_BALANCE: f64 = 10.0; // công bằng: điểm cộng dồn (bình phương độ lệch so với trung bình)
const P_HOLIDAY: f64 = 8.0; // công bằng: số ca lễ dài (sổ lễ dài)
// Công bằng: quá `DROUGHT_FREE` tuần liền không được nghỉ trọn Thứ 6 – Chủ nhật thì mỗi tuần
// thêm bị phạt nặng dần (tối đa 3 bậc), để các kỳ nghỉ trọn được chia đều chứ không dồn vào vài người.
const P_DROUGHT: f64 = 6.0;
const P_GAP_ONE: f64 = 6.0; // giữ sức: hai ca chỉ cách nhau một ngày
const P_DENSE: f64 = 6.0; // giữ sức: cộng thêm khi ba ca nằm trong năm ngày (cách nhật hai lần liền)
const P_WEEK_OVER: f64 = 6.0; // giữ sức: quá 2 ca trong một tuần (bình phương phần vượt)

/// Số tuần liền không được nghỉ trọn mà chưa bị phạt: trực chính tịnh tiến qua Thứ 6, Thứ 7,
/// Chủ nhật là ba tuần liền không thể tránh.
const DROUGHT_FREE: u32 = 3;

// Tìm kiếm: tôi luyện mô phỏng nhiều lượt, mỗi lượt kết thúc bằng leo đồi đến khi không còn
// nước đi nào tốt hơn; lấy lượt có chi phí thấp nhất.
const RESTARTS: usize = 4;
const STEPS_PER_WEEK: usize = 60_000;
const T_START: f64 = 12.0;
const T_END: f64 = 0.05;

/// Thứ 6 trong tuần (Thứ 2 là 0): từ ngày này đến Chủ nhật là kỳ nghỉ cuối tuần ba ngày.
const FRIDAY: usize = 4;

/// Số ngày đệm trước và sau tháng trong hàng chiếm chỗ: đủ để thấy ba ca trong năm ngày
/// vắt qua đầu hoặc cuối tháng.
const PAD: usize = 4;

pub fn parse_date(s: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| format!("Ngày không hợp lệ: {s}"))
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn parse_monday(s: &str) -> Result<NaiveDate, String> {
    let d = parse_date(s)?;
    if d.weekday().num_days_from_monday() != 0 {
        return Err(format!("{s} không phải Thứ 2."));
    }
    Ok(d)
}

pub fn people(data: &Data) -> Vec<String> {
    data.ring.iter().chain(&data.sub_only).cloned().collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DayKind {
    Normal,
    Weekend,
    Holiday,
}

/// Ngày lễ đã khai được ưu tiên hơn cuối tuần (lễ rơi vào Thứ 7/CN vẫn tính là lễ).
pub fn day_kind(data: &Data, d: NaiveDate) -> DayKind {
    if data.holidays.contains(&iso(d)) {
        DayKind::Holiday
    } else if d.weekday().num_days_from_monday() >= 5 {
        DayKind::Weekend
    } else {
        DayKind::Normal
    }
}

pub fn is_rest(data: &Data, d: NaiveDate) -> bool {
    day_kind(data, d) != DayKind::Normal
}

/// Điểm của một ca theo từng ngày trong tuần.
pub fn week_weights(data: &Data, monday: NaiveDate) -> [f64; 7] {
    std::array::from_fn(|d| match day_kind(data, monday + Duration::days(d as i64)) {
        DayKind::Normal => 1.0,
        DayKind::Weekend => data.weekend_weight,
        DayKind::Holiday => data.holiday_weight,
    })
}

/// Tháng lịch của một tuần: tháng chứa ngày Thứ 2 của tuần đó.
pub fn month_of(monday: &str) -> &str {
    monday.get(..7).unwrap_or(monday)
}

/// Khoảng ngày của đợt xếp lịch chứa tuần `monday`: từ Thứ 2 đầu tiên của tháng đến Chủ nhật
/// của tuần cuối cùng bắt đầu trong tháng (có thể lấn sang tháng sau).
pub fn period_of(monday: NaiveDate) -> (NaiveDate, NaiveDate) {
    let same_month = |d: NaiveDate| (d.year(), d.month()) == (monday.year(), monday.month());
    let (mut from, mut last) = (monday, monday);
    while same_month(from - Duration::days(7)) {
        from -= Duration::days(7);
    }
    while same_month(last + Duration::days(7)) {
        last += Duration::days(7);
    }
    (from, last + Duration::days(6))
}

/// Các tuần cần xếp cho tháng kế tiếp: từ `first` đến hết những tuần bắt đầu trong cùng tháng.
pub fn month_batch(first: NaiveDate) -> Vec<NaiveDate> {
    (0..6).map(|i| first + Duration::days(7 * i)).take_while(|d| d.month() == first.month()).collect()
}

/// Ngoài thời gian tham gia trực: chưa đến ngày bắt đầu, hoặc đã qua ngày kết thúc.
pub fn out_of_service(data: &Data, name: &str, d: NaiveDate) -> bool {
    data.service.get(name).is_some_and(|s| {
        s.start.as_deref().and_then(|x| parse_date(x).ok()).is_some_and(|start| d < start)
            || s.end.as_deref().and_then(|x| parse_date(x).ok()).is_some_and(|end| d > end)
    })
}

pub fn absent(data: &Data, name: &str, d: NaiveDate) -> bool {
    out_of_service(data, name, d) || data.absences.iter().any(|a| {
        a.name == name
            && matches!((parse_date(&a.from), parse_date(&a.to)), (Ok(f), Ok(t)) if f <= d && d <= t)
    })
}

/// Thứ tự các thứ (0 = Thứ 2) mà một người lần lượt trực chính qua từng tuần.
///
/// "classic": Thứ 2 → Thứ 3 → … → CN, nên ai trực Thứ 7 thì tuần sau trực CN.
/// "spread":  Thứ 7 → Thứ 2 → Thứ 3 → Thứ 4 → CN → Thứ 5 → Thứ 6, hai ca cuối tuần
/// của một người cách nhau ít nhất 4 tuần.
pub fn day_order(data: &Data) -> [usize; 7] {
    if data.main_order == "spread" { [5, 0, 1, 2, 6, 3, 4] } else { [0, 1, 2, 3, 4, 5, 6] }
}

/// Hàng trực chính khi người đầu `ring` đang ở bước `week` của vòng.
fn row_at(ring: &[String], order: [usize; 7], week: i64) -> Vec<String> {
    let n = ring.len() as i64;
    let mut row = vec![String::new(); 7];
    for (step, &day) in order.iter().enumerate() {
        row[day] = ring[(week - step as i64).rem_euclid(n) as usize].clone();
    }
    row
}

/// Hàng trực chính thuần theo vòng xoay (chưa xét người vắng).
pub fn ring_row(data: &Data, monday: NaiveDate) -> Vec<String> {
    let anchor = parse_date(&data.anchor).unwrap_or(monday);
    row_at(&data.ring, day_order(data), (monday - anchor).num_days().div_euclid(7))
}

fn week_people(w: &Week) -> impl Iterator<Item = (usize, bool, &String)> {
    (0..7).flat_map(move |d| {
        std::iter::once((d, true, &w.main[d])).chain(w.sub[d].iter().map(move |p| (d, false, p)))
    })
}

/// Điểm thô của từng người, tách phần lịch cũ (kế thừa) và phần lịch mới.
pub fn raw_points(data: &Data, before: Option<NaiveDate>) -> (HashMap<String, f64>, HashMap<String, f64>) {
    points_by(data, before, |_, _| 1.0)
}

/// Như `raw_points`, nhưng mỗi điểm của lịch mới được nhân `scale(người, Thứ 2 của tuần)`.
fn points_by(data: &Data, before: Option<NaiveDate>, scale: impl Fn(&str, NaiveDate) -> f64) -> (HashMap<String, f64>, HashMap<String, f64>) {
    let (mut legacy, mut fresh) = (HashMap::new(), HashMap::new());
    for w in &data.weeks {
        let Ok(monday) = parse_date(&w.monday) else { continue };
        if before.is_some_and(|b| monday >= b) {
            continue;
        }
        let hs = week_weights(data, monday);
        for (d, _, p) in week_people(w) {
            if w.legacy {
                *legacy.entry(p.clone()).or_insert(0.0) += hs[d];
            } else {
                *fresh.entry(p.clone()).or_insert(0.0) += hs[d] * scale(p, monday);
            }
        }
    }
    (legacy, fresh)
}

/// Số dư điểm dùng để chia ca.
///
/// Lịch cũ được xếp tay theo luật khác, nên chỉ `inherit_pct` phần trăm độ lệch
/// của mỗi người so với trung bình tập thể được mang sang — không ai phải trả đủ
/// một khoản "nợ" phát sinh do đổi cách tính.
pub fn balances(data: &Data, who: &[String], before: Option<NaiveDate>) -> HashMap<String, f64> {
    // Điểm của người được giảm định mức đã quy đổi theo mức giảm của từng tuần.
    let (legacy, fresh) = points_by(data, before, |p, monday| relief_factor(data, p, monday));
    let in_legacy: Vec<f64> = who.iter().filter_map(|p| legacy.get(p).copied()).collect();
    let mean = if in_legacy.is_empty() { 0.0 } else { in_legacy.iter().sum::<f64>() / in_legacy.len() as f64 };
    let credit = away_credit(data, who, scheduled_days(data, before)).0;
    who.iter()
        .map(|p| {
            let carried = legacy.get(p).map_or(0.0, |v| (v - mean) * data.inherit_pct / 100.0);
            let b = data.bonus.get(p).copied().unwrap_or(0.0)
                + fresh.get(p).copied().unwrap_or(0.0)
                + credit.get(p).copied().unwrap_or(0.0)
                + carried;
            (p.clone(), b)
        })
        .collect()
}

/// Sổ lễ dài: số ca lễ dài (ví dụ Tết) mỗi người đã trực, cộng phần bù của người mới vào.
///
/// Ca lễ dài vẫn tính điểm trong sổ chung; sổ này cân thêm số ca theo đầu người, để ca
/// Tết không bị "đổi" lấy ca lễ ngắn hay vài ca ngày thường. Lễ ngắn không có sổ riêng.
pub fn holiday_counts(data: &Data, who: &[String], before: Option<NaiveDate>) -> HashMap<String, f64> {
    let mut out: HashMap<String, f64> = who.iter().map(|p| (p.clone(), data.holiday_long_bonus.get(p).copied().unwrap_or(0.0))).collect();
    for w in &data.weeks {
        let Ok(monday) = parse_date(&w.monday) else { continue };
        if before.is_some_and(|b| monday >= b) {
            continue;
        }
        for (d, _, p) in week_people(w) {
            let day = monday + Duration::days(d as i64);
            if day_kind(data, day) == DayKind::Holiday && data.holiday_long.contains(&iso(day)) {
                if let Some(v) = out.get_mut(p) {
                    *v += 1.0;
                }
            }
        }
    }
    for (p, v) in away_credit(data, who, scheduled_days(data, before)).1 {
        *out.entry(p).or_default() += v;
    }
    out
}

/// Mức giảm định mức (phần trăm) của một người ở tuần bắt đầu ngày `monday`.
pub fn relief_at(data: &Data, name: &str, monday: NaiveDate) -> f64 {
    let at = iso(monday);
    match data.relief_steps.get(name) {
        Some(steps) => steps.iter().rev().find(|s| s.from <= at).map_or(0.0, |s| s.percent),
        None => data.relief.get(name).copied().unwrap_or(0.0),
    }
}

/// Hệ số quy đổi điểm của người được giảm định mức ở một tuần: mỗi điểm thực trực được tính
/// thành nhiều hơn trong sổ chia ca, nên họ đạt mức chung với ít ca hơn.
pub fn relief_factor(data: &Data, name: &str, monday: NaiveDate) -> f64 {
    1.0 / (1.0 - relief_at(data, name, monday).clamp(0.0, 50.0) / 100.0)
}

/// Đặt mức giảm định mức (tên → phần trăm) có hiệu lực từ tuần `monday`; các tuần trước đó
/// giữ mức cũ. Ai không có trong `wanted` thì từ tuần đó trực đủ định mức.
pub fn apply_relief(data: &mut Data, wanted: &BTreeMap<String, f64>, monday: NaiveDate) {
    let from = iso(monday);
    let first_fresh = data.weeks.iter().find(|w| !w.legacy).map(|w| w.monday.clone());
    let staff = people(data);
    for p in &staff {
        let now = wanted.get(p).copied().unwrap_or(0.0);
        // Dữ liệu cũ chưa có mốc: mức đang ghi vốn áp dụng cho mọi tuần do ứng dụng xếp.
        let mut steps = data.relief_steps.remove(p).unwrap_or_else(|| match (data.relief.get(p), &first_fresh) {
            (Some(old), Some(first)) if *first < from => vec![ReliefStep { from: first.clone(), percent: *old }],
            _ => Vec::new(),
        });
        steps.retain(|s| s.from < from);
        if steps.last().map_or(0.0, |s| s.percent) != now {
            steps.push(ReliefStep { from: from.clone(), percent: now });
        }
        if steps.iter().any(|s| s.percent > 0.0) {
            data.relief_steps.insert(p.clone(), steps);
        }
        if now > 0.0 {
            data.relief.insert(p.clone(), now);
        } else {
            data.relief.remove(p);
        }
    }
    data.relief.retain(|p, _| staff.contains(p));
    data.relief_steps.retain(|p, _| staff.contains(p));
}

fn covers(from: &str, to: &str, d: NaiveDate) -> bool {
    matches!((parse_date(from), parse_date(to)), (Ok(f), Ok(t)) if f <= d && d <= t)
}

/// Vắng mặt được tính công (đi học, công tác do chỉ huy điều động) ngày `d`.
pub fn credited_away(data: &Data, name: &str, d: NaiveDate) -> bool {
    // Ngoài thời gian tham gia trực cũng được tính công (từ tuần vào danh sách), để người
    // sắp về không phải trực bù và người đã đi không kéo lệch mức trung bình.
    let outside = out_of_service(data, name, d)
        && data.service[name].listed.as_deref().and_then(|x| parse_date(x).ok()).is_none_or(|listed| d >= listed);
    outside || data.absences.iter().any(|a| a.name == name && (a.kind == "study" || a.kind == "mission") && covers(&a.from, &a.to, d))
}

/// Số người có mặt (không vắng vì bất kỳ lý do gì) ngày `d`.
fn present(data: &Data, d: NaiveDate) -> usize {
    people(data).iter().filter(|p| !absent(data, p, d)).count()
}

/// Số người trực phụ theo quy định ngày `d` (chưa kể tăng cường): 2, hoặc 1 trong giai
/// đoạn đã khai. Nhiều giai đoạn trùng ngày thì lấy giai đoạn khai sau cùng.
pub fn base_subs(data: &Data, d: NaiveDate) -> usize {
    data.sub_periods
        .iter()
        .rev()
        .find(|p| if p.to.trim().is_empty() { parse_date(&p.from).is_ok_and(|f| f <= d) } else { covers(&p.from, &p.to, d) })
        .map_or(2, |p| (p.count as usize).clamp(1, 2))
}

/// Số người trực ngày `d`, tính cả trực chính: bình thường 1 chính và số trực phụ quy định; trong đợt trực tăng
/// cường là số người đã khai, hoặc tỷ lệ phần trăm của quân số có mặt (làm tròn lên).
pub fn headcount(data: &Data, d: NaiveDate) -> usize {
    let here = present(data, d);
    let wanted = data
        .boosts
        .iter()
        .filter(|b| covers(&b.from, &b.to, d))
        .map(|b| (b.count as usize).max((b.percent * here as f64 / 100.0).ceil() as usize))
        .max()
        .unwrap_or(0);
    let base = 1 + base_subs(data, d);
    wanted.max(base).min(here.max(base))
}

fn weight_of(data: &Data, d: NaiveDate) -> f64 {
    match day_kind(data, d) {
        DayKind::Normal => 1.0,
        DayKind::Weekend => data.weekend_weight,
        DayKind::Holiday => data.holiday_weight,
    }
}

/// Phần công ghi cho người vắng được tính công, cộng qua các ngày `days`: mỗi ngày
/// bằng phần chia đều của một người có mặt (điểm, và số ca lễ dài).
pub fn away_credit(data: &Data, who: &[String], days: impl Iterator<Item = NaiveDate>) -> (HashMap<String, f64>, HashMap<String, f64>) {
    let mut points: HashMap<String, f64> = HashMap::new();
    let mut long_holiday: HashMap<String, f64> = HashMap::new();
    for d in days {
        let away: Vec<&String> = who.iter().filter(|p| credited_away(data, p, d)).collect();
        if away.is_empty() {
            continue;
        }
        let share = headcount(data, d) as f64 / present(data, d).max(1) as f64;
        let is_long = day_kind(data, d) == DayKind::Holiday && data.holiday_long.contains(&iso(d));
        for p in away {
            *points.entry(p.clone()).or_default() += share * weight_of(data, d);
            if is_long {
                *long_holiday.entry(p.clone()).or_default() += share;
            }
        }
    }
    (points, long_holiday)
}

/// Các ngày thuộc những tuần đã xếp bằng ứng dụng, trước `before`.
fn scheduled_days(data: &Data, before: Option<NaiveDate>) -> impl Iterator<Item = NaiveDate> + '_ {
    data.weeks
        .iter()
        .filter(|w| !w.legacy)
        .filter_map(|w| parse_date(&w.monday).ok())
        .filter(move |m| before.is_none_or(|b| *m < b))
        .flat_map(|m| (0..7).map(move |d| m + Duration::days(d)))
}

/// Những người trực một ngày có hợp lệ về năng lực không: phải có ít nhất một người
/// "Tự chủ tốt" (bỏ qua nếu cả phòng đều "Cần hỗ trợ").
pub fn mix_ok(data: &Data, trio: &[&String]) -> bool {
    let has_strong = people(data).iter().any(|p| !data.needs_support.contains(p));
    !has_strong || trio.iter().any(|p| !data.needs_support.contains(p))
}

/// Bộ sinh số ngẫu nhiên nhỏ (splitmix64) để lịch tái lập được theo hạt giống.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Bài toán xếp trực phụ của một tháng (trực chính đã cố định).
struct Problem {
    n: usize,
    weeks: usize,
    /// Người trực chính từng ngày của cả tháng (chỉ số ngày = tuần * 7 + thứ).
    main: Vec<usize>,
    /// Điểm của một ca từng ngày.
    weights: Vec<f64>,
    /// Ngày thuộc dịp lễ dài.
    holiday: Vec<bool>,
    /// Những người có thể trực phụ từng ngày (có mặt, không trực chính hôm đó).
    allowed: Vec<Vec<usize>>,
    /// can[t * n + p]: p có trong allowed[t].
    can: Vec<bool>,
    /// factor[p * weeks + w]: hệ số quy đổi điểm của người được giảm định mức ở tuần w.
    factor: Vec<f64>,
    /// weak[p]: p xếp loại "Cần hỗ trợ".
    weak: Vec<bool>,
    /// Tỷ lệ người cần hỗ trợ trong số người có mặt từng ngày; tổ trực giữ sát tỷ lệ này.
    weak_ratio: Vec<f64>,
    /// Số dư điểm trước tháng, đã cộng phần ghi công của những ngày vắng trong tháng.
    base: Vec<f64>,
    /// Số ca lễ dài đã trực trước tháng.
    holiday_base: Vec<f64>,
    /// Ca đã cố định sát tháng: `PAD` ngày cuối của tuần liền trước, rồi lượt chính của `PAD`
    /// ngày đầu tuần liền sau.
    edge: Vec<[bool; 2 * PAD]>,
    /// Số tuần liền ngay trước tháng mà người đó không được nghỉ trọn Thứ 6 – Chủ nhật.
    drought: Vec<u32>,
    /// Số tuần liền ngay sau tháng mà lượt trực chính của người đó rơi vào Thứ 6 – Chủ nhật.
    ahead: Vec<u32>,
    /// Người có thể nhận ca trong tháng; chỉ họ được đưa vào phép cân điểm.
    active: Vec<bool>,
}

/// Phần của một người trong hàm chi phí.
#[derive(Clone, Copy, Default)]
struct Term {
    /// Chi phí riêng: giãn ca, số ca trong tuần, ca ngày nghỉ.
    cost: f64,
    /// Số dư điểm sau tháng.
    points: f64,
    /// Số ca lễ dài sau tháng.
    long: f64,
}

/// Các tổng của phương án đang xét. `local` là tổng chi phí riêng của từng người và từng
/// ngày; phần còn lại để tính độ lệch điểm và độ lệch số ca lễ dài so với trung bình.
#[derive(Clone, Copy, Default)]
struct Sums {
    local: f64,
    x: f64,
    xx: f64,
    h: f64,
    hh: f64,
}

impl Problem {
    fn row(&self) -> usize {
        self.weeks * 7 + 2 * PAD
    }

    /// Phần chi phí của một người, tính từ hàng chiếm chỗ (`row[PAD + t]`: có ca ngày t).
    fn person(&self, p: usize, row: &[bool]) -> Term {
        let mut cost = 0.0;
        let (mut points, mut long) = (0.0, 0.0);
        let mut dry = self.drought[p];
        for w in 0..self.weeks {
            let (mut shifts, mut rest, mut late) = (0u32, 0u32, false);
            for t in w * 7..w * 7 + 7 {
                if row[PAD + t] {
                    shifts += 1;
                    points += self.weights[t] * self.factor[p * self.weeks + w];
                    rest += (self.weights[t] > 1.0) as u32;
                    long += self.holiday[t] as u32 as f64;
                    late |= t % 7 >= FRIDAY;
                }
            }
            if late {
                dry += 1;
                cost += drought_cost(dry);
            } else {
                dry = 0;
                cost -= P_LONG_WEEKEND;
            }
            cost += P_WEEK_OVER * (shifts.saturating_sub(2) as f64).powi(2);
            cost += P_TWO_REST * (rest.saturating_sub(1) as f64).powi(2);
        }
        // Những cuối tuần sắp tới đã chắc chắn bận vì lượt trực chính: ai sắp vào ba tuần đó
        // thì nên được nghỉ trọn ở tuần cuối tháng này.
        for k in 1..=self.ahead[p] {
            cost += drought_cost(dry + k);
        }
        let on = |i: usize| row.get(i).copied().unwrap_or(false);
        for i in 0..row.len() - 1 {
            if row[i] {
                if row[i + 1] {
                    // Ba ngày liền tính nặng gấp ba chứ không chỉ gấp đôi hai ngày liền.
                    cost += if on(i + 2) { 2.0 * P_ADJACENT } else { P_ADJACENT };
                } else if on(i + 2) {
                    cost += P_GAP_ONE;
                    if on(i + 4) && !on(i + 3) {
                        cost += P_DENSE;
                    }
                }
            }
        }
        Term { cost, points: self.base[p] + points, long: self.holiday_base[p] + long }
    }

    /// Phần chi phí của một ngày: tỷ lệ người cần hỗ trợ trong tổ trực.
    fn day(&self, t: usize, sub: &[usize]) -> f64 {
        let crew = sub.len() as f64 + 1.0;
        let weak = sub.iter().chain([&self.main[t]]).filter(|&&p| self.weak[p]).count() as f64;
        let all_weak = if weak == crew && self.weak_ratio[t] < 1.0 { P_ALL_WEAK } else { 0.0 };
        P_MIX * (weak - crew * self.weak_ratio[t]).powi(2) + all_weak
    }
}

/// Mức phạt của tuần thứ `run` liền nhau mà một người không được nghỉ trọn Thứ 6 – Chủ nhật.
fn drought_cost(run: u32) -> f64 {
    P_DROUGHT * run.saturating_sub(DROUGHT_FREE).min(3) as f64
}

/// Một phương án đang xét. Các tổng được giữ sẵn nên mỗi nước đi chỉ phải tính lại phần
/// của hai người và hai ngày bị đụng tới, thay vì tính lại cả tháng.
struct Search<'a> {
    problem: &'a Problem,
    sub: Vec<Vec<usize>>,
    /// occ[p * row + PAD + t]: người p có ca (chính hoặc phụ) ngày t.
    occ: Vec<bool>,
    term: Vec<Term>,
    day: Vec<f64>,
    sums: Sums,
    /// Số người được đưa vào phép cân điểm.
    active: f64,
}

/// Đủ thông tin để trả phương án về trước một nước đi.
struct Undo {
    t: usize,
    k: usize,
    was: usize,
    other: Option<(usize, usize)>,
    sums: Sums,
    terms: [(usize, Term); 2],
    days: [(usize, f64); 2],
}

impl<'a> Search<'a> {
    fn new(problem: &'a Problem, sub: Vec<Vec<usize>>) -> Search<'a> {
        let (n, total, row) = (problem.n, problem.weeks * 7, problem.row());
        let mut occ = vec![false; n * row];
        for p in 0..n {
            for i in 0..PAD {
                occ[p * row + i] = problem.edge[p][i];
                occ[p * row + PAD + total + i] = problem.edge[p][PAD + i];
            }
        }
        for t in 0..total {
            occ[problem.main[t] * row + PAD + t] = true;
            for &p in &sub[t] {
                occ[p * row + PAD + t] = true;
            }
        }
        let active = problem.active.iter().filter(|a| **a).count().max(1) as f64;
        let mut search = Search { problem, sub, occ, term: vec![Term::default(); n], day: vec![0.0; total], sums: Sums::default(), active };
        for p in 0..n {
            search.refresh_person(p);
        }
        for t in 0..total {
            search.refresh_day(t);
        }
        search
    }

    fn cost(&self) -> f64 {
        let s = &self.sums;
        s.local + P_BALANCE * (s.xx - s.x * s.x / self.active) + P_HOLIDAY * (s.hh - s.h * s.h / self.active)
    }

    fn refresh_person(&mut self, p: usize) {
        let row = self.problem.row();
        let new = self.problem.person(p, &self.occ[p * row..(p + 1) * row]);
        let old = std::mem::replace(&mut self.term[p], new);
        self.sums.local += new.cost - old.cost;
        if self.problem.active[p] {
            self.sums.x += new.points - old.points;
            self.sums.xx += new.points * new.points - old.points * old.points;
            self.sums.h += new.long - old.long;
            self.sums.hh += new.long * new.long - old.long * old.long;
        }
    }

    fn refresh_day(&mut self, t: usize) {
        let new = self.problem.day(t, &self.sub[t]);
        self.sums.local += new - self.day[t];
        self.day[t] = new;
    }

    /// Đặt `who` vào chỗ thứ `k` của ngày `t`, thay người đang ở đó.
    fn place(&mut self, t: usize, k: usize, who: usize) {
        let row = self.problem.row();
        let old = std::mem::replace(&mut self.sub[t][k], who);
        self.occ[old * row + PAD + t] = false;
        self.occ[who * row + PAD + t] = true;
    }

    /// Nước đi có hợp lệ không. Không có `other`: thay người ở (t, k) bằng `b`. Có `other`
    /// = (t2, k2), nơi `b` đang trực: hai người đổi ngày cho nhau.
    fn valid(&self, t: usize, k: usize, b: usize, other: Option<(usize, usize)>) -> bool {
        let (problem, a) = (self.problem, self.sub[t][k]);
        if a == b || !problem.can[t * problem.n + b] || self.sub[t].contains(&b) {
            return false;
        }
        other.is_none_or(|(t2, _)| t2 != t && problem.can[t2 * problem.n + a] && !self.sub[t2].contains(&a))
    }

    fn apply(&mut self, t: usize, k: usize, b: usize, other: Option<(usize, usize)>) -> Undo {
        let a = self.sub[t][k];
        let t2 = other.map_or(t, |(t2, _)| t2);
        let undo = Undo { t, k, was: a, other, sums: self.sums, terms: [(a, self.term[a]), (b, self.term[b])], days: [(t, self.day[t]), (t2, self.day[t2])] };
        self.place(t, k, b);
        if let Some((t2, k2)) = other {
            self.place(t2, k2, a);
        }
        self.refresh_person(a);
        self.refresh_person(b);
        self.refresh_day(t);
        if t2 != t {
            self.refresh_day(t2);
        }
        undo
    }

    fn undo(&mut self, undo: Undo) {
        let b = self.sub[undo.t][undo.k];
        self.place(undo.t, undo.k, undo.was);
        if let Some((t2, k2)) = undo.other {
            self.place(t2, k2, b);
        }
        self.sums = undo.sums;
        for (p, term) in undo.terms {
            self.term[p] = term;
        }
        for (t, cost) in undo.days {
            self.day[t] = cost;
        }
    }

    /// Tôi luyện mô phỏng: nhận cả nước đi xấu với xác suất giảm dần theo nhiệt độ.
    fn anneal(&mut self, rng: &mut Rng, steps: usize) {
        let total = self.sub.len();
        let cooling = (T_END / T_START).powf(1.0 / steps as f64);
        let (mut temp, mut cost) = (T_START, self.cost());
        for _ in 0..steps {
            temp *= cooling;
            let t = rng.below(total);
            let k = rng.below(self.sub[t].len());
            let (b, other) = if rng.unit() < 0.5 {
                let ok = &self.problem.allowed[t];
                (ok[rng.below(ok.len())], None)
            } else {
                let t2 = rng.below(total);
                let k2 = rng.below(self.sub[t2].len());
                (self.sub[t2][k2], Some((t2, k2)))
            };
            if !self.valid(t, k, b, other) {
                continue;
            }
            let undo = self.apply(t, k, b, other);
            let new_cost = self.cost();
            if new_cost <= cost || rng.unit() < ((cost - new_cost) / temp).exp() {
                cost = new_cost;
            } else {
                self.undo(undo);
            }
        }
    }

    /// Leo đồi: nhận mọi nước thay người hoặc đổi ngày làm giảm chi phí, đến khi không còn.
    fn polish(&mut self) {
        let total = self.sub.len();
        let mut cost = self.cost();
        for _ in 0..40 {
            let mut improved = false;
            for t in 0..total {
                for k in 0..self.sub[t].len() {
                    for i in 0..self.problem.allowed[t].len() {
                        improved |= self.improve(t, k, self.problem.allowed[t][i], None, &mut cost);
                    }
                    for t2 in t + 1..total {
                        for k2 in 0..self.sub[t2].len() {
                            improved |= self.improve(t, k, self.sub[t2][k2], Some((t2, k2)), &mut cost);
                        }
                    }
                }
            }
            if !improved {
                break;
            }
        }
    }

    fn improve(&mut self, t: usize, k: usize, b: usize, other: Option<(usize, usize)>, cost: &mut f64) -> bool {
        if !self.valid(t, k, b, other) {
            return false;
        }
        let undo = self.apply(t, k, b, other);
        let new_cost = self.cost();
        if new_cost < *cost - 1e-9 {
            *cost = new_cost;
            true
        } else {
            self.undo(undo);
            false
        }
    }
}

/// Trực chính theo vòng; ai vắng thì người không có ca chính tuần này, số dư thấp nhất, trực thay.
/// `prev`: hàng trực chính của tuần liền trước, để người trực thay không dính cuối tuần
/// hai tuần liền. `balance` được cộng dần để các lượt trực thay rải ra nhiều người.
/// Người giữ lượt trực chính từng ngày của một tuần đã xếp.
pub fn turn_row(w: &Week) -> &Vec<String> {
    if w.turn.len() == 7 { &w.turn } else { &w.main }
}

/// Người đang giữ lượt rời vòng trực chính: nếu ở lại thì tuần `monday` trực ngày `day`, nhưng
/// vắng hết những ngày trực chính còn lại của lượt (từ hai ngày trở lên, ví dụ đi học dài
/// ngày). Chỉ lỡ một ngày thì vẫn giữ lượt, hôm đó có người trực thay.
pub fn leaves_turn(data: &Data, name: &str, monday: NaiveDate, day: usize) -> bool {
    let gone = |k: usize| !data.ring.iter().any(|p| p == name) || absent(data, name, monday + Duration::days((8 * k + day) as i64));
    day < 6 && (0..7 - day).all(gone)
}

/// Lượt trực chính của tuần `monday`. Kiểu tịnh tiến: ai cũng lùi một ngày so với tuần trước,
/// người trực Chủ nhật tuần trước được nghỉ, và người vào Thứ 2 là người kế tiếp trong danh
/// sách (sau người vừa trực Thứ 2), bỏ qua người vắng cả tuần.
///
/// Ai rời vòng (`leaves_turn`) thì những người phía sau dồn lên một ngày và thêm một người kế
/// tiếp vào đầu tuần, nên không ai đang nghỉ lượt phải quay lại trực chính thay.
///
/// Kiểu giãn cuối tuần, hoặc khi không có tuần liền trước, thì dùng công thức vòng.
fn turn_for(data: &Data, monday: NaiveDate, prev_turn: Option<&[String]>) -> Vec<String> {
    let Some(prev) = prev_turn.filter(|p| p.len() == 7 && data.main_order != "spread") else {
        return ring_row(data, monday);
    };
    // Xếp ngược từ Chủ nhật về đầu tuần: người ở lại nhận chỗ trống gần cuối tuần nhất.
    let mut row: Vec<String> = Vec::with_capacity(7);
    for p in prev[..6].iter().rev() {
        if !leaves_turn(data, p, monday, 6 - row.len()) {
            row.push(p.clone());
        }
    }
    let away_all_week = |p: &String| (0..7).all(|d| absent(data, p, monday + Duration::days(d)));
    let n = data.ring.len();
    let mut start = data.ring.iter().position(|p| p == &prev[0]).map_or(0, |i| i + 1);
    while row.len() < 7 {
        let mut order = (0..n).map(|k| (start + k) % n).filter(|&i| !row.contains(&data.ring[i]));
        let Some(i) = order.clone().find(|&i| !away_all_week(&data.ring[i])).or_else(|| order.next()) else {
            row.push(String::new());
            continue;
        };
        row.push(data.ring[i].clone());
        start = i + 1;
    }
    row.reverse();
    row
}

/// Những người trực chính vào ngày nghỉ (cuối tuần, lễ) của tuần bắt đầu từ `monday`.
fn rest_people(data: &Data, monday: NaiveDate, main: &[String]) -> Vec<String> {
    (0..7).filter(|&d| is_rest(data, monday + Duration::days(d as i64))).map(|d| main[d].clone()).collect()
}

/// Hàng trực chính của một tuần: theo vòng xoay, người vắng thì người đang nghỉ lượt trực thay.
/// Với ngày nghỉ, người thay được chọn theo thứ tự: tuần liền trước không trực chính ngày
/// nghỉ và tuần liền sau không đến lượt trực chính ngày nghỉ, rồi ít ca chính ngày nghỉ nhất trong `recent` (4 tuần gần nhất), rồi ít điểm nhất.
/// Trả về (lượt gốc, người thực trực).
fn assign_main(
    data: &Data,
    monday: NaiveDate,
    balance: &mut HashMap<String, f64>,
    recent: &[(NaiveDate, Vec<String>)],
    prev_turn: Option<&[String]>,
) -> Result<(Vec<String>, Vec<String>), String> {
    let turn = turn_for(data, monday, prev_turn);
    let mut main = turn.clone();
    let rested: Vec<Vec<String>> = recent.iter().map(|(m, row)| rest_people(data, *m, row)).collect();
    let last_week = recent.last().filter(|(m, _)| *m == monday - Duration::days(7)).and(rested.last());
    let next_monday = monday + Duration::days(7);
    let next_week = rest_people(data, next_monday, &turn_for(data, next_monday, Some(&turn)));
    for d in 0..7 {
        let day = monday + Duration::days(d as i64);
        // Người giữ lượt vắng, hoặc không còn trong danh sách, thì cần người trực thay.
        if data.ring.contains(&main[d]) && !absent(data, &main[d], day) {
            continue;
        }
        let substitute = data
            .ring
            .iter()
            .filter(|p| !main.contains(p) && !absent(data, p, day))
            .min_by(|a, b| {
                let rest_again = |p: &String| is_rest(data, day) && (last_week.is_some_and(|r| r.contains(p)) || next_week.contains(p));
                let rest_load = |p: &String| if is_rest(data, day) { rested.iter().filter(|r| r.contains(p)).count() } else { 0 };
                rest_again(a).cmp(&rest_again(b)).then(rest_load(a).cmp(&rest_load(b))).then(balance[*a].total_cmp(&balance[*b]))
            })
            .cloned();
        match substitute {
            Some(p) => {
                *balance.get_mut(&p).unwrap() += weight_of(data, day);
                main[d] = p;
            }
            None => return Err(format!("Không còn ai trực chính thay {} ngày {}.", main[d], day.format("%d.%m"))),
        }
    }
    Ok((turn, main))
}

/// Xếp liền một tháng: các tuần liên tiếp bắt đầu từ `first`, dựa trên lịch trước đó.
///
/// Điểm được cân trên cả tháng, nên một tuần có thể lệch (người trực 3 ca, người 1 ca)
/// miễn là hết tháng mọi người ngang nhau.
pub fn schedule_month(data: &Data, first: NaiveDate, weeks: usize, attempt: u32) -> Result<Vec<Week>, String> {
    if data.ring.len() < 7 {
        return Err("Vòng trực chính cần ít nhất 7 người.".into());
    }
    if weeks == 0 {
        return Err("Không có tuần nào để xếp.".into());
    }
    let names = people(data);
    let n = names.len();
    let index: HashMap<&str, usize> = names.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();
    let mut balance = balances(data, &names, Some(first));
    let total = weeks * 7;
    // Người vắng được tính công trong tháng này được ghi sẵn phần công của các ngày vắng.
    let (credit, credit_long) = away_credit(data, &names, (0..total as i64).map(|t| first + Duration::days(t)));
    let base_balance = balance.clone();
    let floor = balance.values().copied().fold(f64::INFINITY, f64::min);
    // Hàng trực chính của 4 tuần gần nhất (cũ trước, mới sau), để người trực thay không
    // bị dồn ngày nghỉ.
    let mut recent: Vec<(NaiveDate, Vec<String>)> = (1..=4)
        .rev()
        .filter_map(|k| {
            let m = first - Duration::days(7 * k);
            data.weeks.iter().find(|w| w.monday == iso(m)).map(|w| (m, w.main.clone()))
        })
        .collect();

    let mut main_names: Vec<Vec<String>> = Vec::with_capacity(weeks);
    let mut turn_names: Vec<Vec<String>> = Vec::with_capacity(weeks);
    let mut prev_turn: Option<Vec<String>> = data.weeks.iter().find(|w| w.monday == iso(first - Duration::days(7))).map(|w| turn_row(w).clone());
    let mut main = Vec::with_capacity(total);
    let mut weights = Vec::with_capacity(total);
    let mut holiday = Vec::with_capacity(total);
    let mut allowed: Vec<Vec<usize>> = Vec::with_capacity(total);
    // Số người trực phụ từng ngày: 2, cộng thêm người trực tăng cường nếu có.
    let mut size: Vec<usize> = Vec::with_capacity(total);
    for w in 0..weeks {
        let monday = first + Duration::days(7 * w as i64);
        let (turn, row) = assign_main(data, monday, &mut balance, &recent, prev_turn.as_deref())?;
        prev_turn = Some(turn.clone());
        turn_names.push(turn);
        recent.push((monday, row.clone()));
        if recent.len() > 4 {
            recent.remove(0);
        }
        weights.extend(week_weights(data, monday));
        for d in 0..7 {
            let day = monday + Duration::days(d as i64);
            holiday.push(day_kind(data, day) == DayKind::Holiday && data.holiday_long.contains(&iso(day)));
            let m = index[row[d].as_str()];
            // Ai có thể trực phụ ngày này.
            let ok: Vec<usize> = (0..n).filter(|&p| p != m && !absent(data, &names[p], day)).collect();
            if ok.len() < base_subs(data, day) {
                return Err(format!("Ngày {} không đủ {} người trực phụ.", day.format("%d.%m"), base_subs(data, day)));
            }
            size.push((headcount(data, day) - 1).min(ok.len()));
            main.push(m);
            allowed.push(ok);
        }
        main_names.push(row);
    }

    // Ca đã cố định sát tháng, và số tuần liền ngay trước tháng không được nghỉ trọn.
    let mut edge = vec![[false; 2 * PAD]; n];
    let week_before = |k: i64| {
        let monday = first - Duration::days(7 * k);
        data.weeks.iter().find(|w| w.monday == iso(monday)).map(|w| (monday, w))
    };
    let busy_weekend = |k: i64, p: &String| week_before(k).is_some_and(|(_, week)| week_people(week).any(|(d, _, x)| d >= FRIDAY && x == p));
    let drought: Vec<u32> = names.iter().map(|p| (1..=8).take_while(|&k| busy_weekend(k, p)).count() as u32).collect();
    if let Some((_, week)) = week_before(1) {
        for (d, _, p) in week_people(week) {
            if let Some(&i) = index.get(p.as_str()).filter(|_| d + PAD >= 7) {
                edge[i][d + PAD - 7] = true;
            }
        }
    }
    // Ba tuần liền sau tháng: lượt chính đã biết trước. Tuần đầu cho biết ca sát cuối tháng;
    // cả ba cho biết ai sắp bận liền mấy cuối tuần vì lượt trực chính.
    let after = first + Duration::days(total as i64);
    let mut ahead = vec![0u32; n];
    let mut next = turn_for(data, after, prev_turn.as_deref());
    for k in 0..DROUGHT_FREE {
        let monday = after + Duration::days(7 * k as i64);
        for d in 0..7 {
            if let Some(&i) = index.get(next[d].as_str()).filter(|_| !absent(data, &next[d], monday + Duration::days(d as i64))) {
                if k == 0 && d < PAD {
                    edge[i][PAD + d] = true;
                }
                if d >= FRIDAY && ahead[i] == k {
                    ahead[i] = k + 1;
                }
            }
        }
        next = turn_for(data, monday + Duration::days(7), Some(&next));
    }

    let holiday_count = holiday_counts(data, &names, Some(first));
    let holiday_floor = holiday_count.values().copied().fold(f64::INFINITY, f64::min);
    let can: Vec<bool> = allowed.iter().flat_map(|ok| (0..n).map(move |p| ok.contains(&p))).collect();
    let weak: Vec<bool> = names.iter().map(|p| data.needs_support.contains(p)).collect();
    let weak_ratio: Vec<f64> = (0..total)
        .map(|t| {
            let present = allowed[t].iter().chain([&main[t]]);
            present.clone().filter(|&&p| weak[p]).count() as f64 / present.count() as f64
        })
        .collect();
    let problem = Problem {
        n,
        weeks,
        active: (0..n).map(|p| (0..total).any(|t| main[t] == p || can[t * n + p])).collect(),
        main,
        weights,
        holiday,
        can,
        factor: names.iter().flat_map(|p| (0..weeks).map(move |w| relief_factor(data, p, first + Duration::days(7 * w as i64)))).collect(),
        weak_ratio,
        weak,
        base: names.iter().map(|p| base_balance[p] - floor + credit.get(p).copied().unwrap_or(0.0)).collect(),
        holiday_base: names.iter().map(|p| holiday_count[p] - holiday_floor + credit_long.get(p).copied().unwrap_or(0.0)).collect(),
        edge,
        drought,
        ahead,
        allowed,
    };

    // Hạt giống theo ngày nên chạy lại ra đúng lịch cũ; `attempt` cho phương án khác.
    let mut rng = Rng(first.num_days_from_ce() as u64 ^ ((attempt as u64) << 32));
    let mut best: Option<(Vec<Vec<usize>>, f64)> = None;
    for _ in 0..RESTARTS {
        let start: Vec<Vec<usize>> = problem
            .allowed
            .iter()
            .zip(&size)
            .map(|(ok, &k)| {
                let offset = rng.below(ok.len());
                (0..k).map(|i| ok[(offset + i) % ok.len()]).collect()
            })
            .collect();
        let mut search = Search::new(&problem, start);
        search.anneal(&mut rng, STEPS_PER_WEEK * weeks);
        // Dựng lại từ đầu để bỏ sai số cộng dồn của các tổng; hai cách tính phải khớp nhau.
        let annealed = search.cost();
        let mut search = Search::new(&problem, search.sub);
        debug_assert!((search.cost() - annealed).abs() < 1e-6, "chi phí tính dồn {annealed} lệch so với tính lại {}", search.cost());
        search.polish();
        if best.as_ref().is_none_or(|(_, cost)| search.cost() < *cost) {
            best = Some((search.sub.clone(), search.cost()));
        }
    }
    let (sub, _) = best.ok_or("Không tìm được phương án xếp lịch.")?;
    for (t, pair) in sub.iter().enumerate() {
        let day = first + Duration::days(t as i64);
        let crew: Vec<&String> = std::iter::once(&main_names[t / 7][t % 7]).chain(pair.iter().map(|&p| &names[p])).collect();
        if !mix_ok(data, &crew) {
            return Err(format!("Không xếp được ngày {} có ít nhất một cán bộ tự chủ tốt. Hãy xem lại xếp loại năng lực hoặc ngày nghỉ phép.", day.format("%d.%m.%Y")));
        }
    }
    Ok(main_names
        .into_iter()
        .zip(turn_names)
        .enumerate()
        .map(|(w, (row, turn))| Week {
            monday: iso(first + Duration::days(7 * w as i64)),
            main: row,
            turn,
            sub: sub[w * 7..w * 7 + 7].iter().map(|pair| pair.iter().map(|&p| names[p].clone()).collect()).collect(),
            legacy: false,
            attempt,
            note: String::new(),
        })
        .collect())
}

/// Thay danh sách cán bộ kể từ tuần `monday`, giữ nhịp xoay vòng đang chạy.
///
/// Vòng mới được xoay sao cho không ai trực chính trùng thứ với tuần liền trước,
/// rồi mới đến khớp nhiều nhất với hàng mà vòng cũ lẽ ra cho ra. Người mới được đặt số dư bằng trung bình tập thể
/// để không phải trực bù những tuần chưa tham gia.
pub fn apply_staff(data: &mut Data, ring: Vec<String>, sub_only: Vec<String>, monday: NaiveDate) -> Result<(), String> {
    let all: Vec<String> = ring.iter().chain(&sub_only).cloned().collect();
    if all.iter().any(|p| p.trim().is_empty()) {
        return Err("Tên cán bộ không được để trống.".into());
    }
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    if unique.len() != all.len() {
        return Err("Danh sách có tên bị trùng.".into());
    }
    if ring.len() < 7 {
        return Err("Cần ít nhất 7 người trực chính.".into());
    }

    let old = people(data);
    let n = ring.len();
    let rotated = if data.ring.is_empty() {
        ring.clone()
    } else {
        let old_row = ring_row(data, monday);
        let prev_monday = iso(monday - Duration::days(7));
        let prev_main = data.weeks.iter().find(|w| w.monday == prev_monday).map(|w| w.main.clone());
        let order = day_order(data);
        let spread = data.main_order == "spread";
        // Ưu tiên 1: không ai trực chính trùng thứ với tuần liền trước; ở chế độ giãn cuối
        // tuần thì cũng không ai trực chính ngày nghỉ (cuối tuần, lễ) hai tuần liền.
        // Ưu tiên 2: khớp vòng cũ nhiều nhất.
        let rested = prev_main.as_ref().map(|prev| rest_people(data, monday - Duration::days(7), prev)).unwrap_or_default();
        let score = |k: usize| {
            let row = row_at(&ring, order, k as i64);
            let repeats = prev_main.as_ref().map_or(0, |prev| {
                let same_day = (0..7).filter(|&d| row[d] == prev[d]).count();
                let rest_again = (0..7)
                    .filter(|&d| {
                        let day = monday + Duration::days(d as i64);
                        spread && is_rest(data, day) && !absent(data, &row[d], day) && rested.contains(&row[d])
                    })
                    .count();
                same_day + rest_again
            });
            let matches = (0..7).filter(|&d| row[d] == old_row[d]).count();
            (std::cmp::Reverse(repeats), matches)
        };
        // Bằng điểm thì giữ thứ tự người dùng nhập (k nhỏ nhất).
        let k = (0..n).rev().max_by_key(|&k| score(k)).unwrap_or(0);
        ring[k..].iter().chain(&ring[..k]).cloned().collect()
    };

    let kept: Vec<String> = all.iter().filter(|p| old.contains(p)).cloned().collect();
    data.anchor = iso(monday);
    data.ring = rotated;
    data.sub_only = sub_only;
    data.bonus.retain(|p, _| kept.contains(p));
    data.holiday_long_bonus.retain(|p, _| kept.contains(p));
    // Tính trên danh sách mới để người cũ và người mới dùng chung một mốc trung bình.
    let balance = balances(data, &all, Some(monday));
    if !kept.is_empty() {
        let mean = kept.iter().map(|p| balance[p]).sum::<f64>() / kept.len() as f64;
        for p in all.iter().filter(|p| !kept.contains(p)) {
            let gap = ((mean - balance[p]) * 10.0).round() / 10.0;
            if gap != 0.0 {
                data.bonus.insert(p.clone(), gap);
            }
        }
        // Sổ ngày lễ cũng vậy: người mới bắt đầu ở mức trung bình.
        let count = holiday_counts(data, &all, Some(monday));
        let mean = kept.iter().map(|p| count[p]).sum::<f64>() / kept.len() as f64;
        for p in all.iter().filter(|p| !kept.contains(p)) {
            let gap = ((mean - count[p]) * 10.0).round() / 10.0;
            if gap != 0.0 {
                data.holiday_long_bonus.insert(p.clone(), gap);
            }
        }
    }
    data.absences.retain(|a| all.contains(&a.name));
    Ok(())
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Tally {
    pub name: String,
    pub main: u32,
    pub sub: u32,
    pub weekend: u32,
    pub holiday: u32,
    pub points: f64,
    /// Số tuần người đó có mặt mà được nghỉ trọn Thứ 6, Thứ 7, Chủ nhật.
    pub free_weekends: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Stat {
    #[serde(flatten)]
    pub tally: Tally,
    /// Điểm thô của riêng phần lịch cũ.
    pub legacy_points: f64,
    /// Số dư dùng để chia ca, so với người thấp nhất.
    pub balance: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct MonthStat {
    /// "YYYY-MM": gồm các tuần có ngày Thứ 2 nằm trong tháng.
    pub month: String,
    pub rows: Vec<Tally>,
}

fn tally<'a>(data: &Data, names: &[String], weeks: impl Iterator<Item = &'a Week>) -> Vec<Tally> {
    let mut rows: Vec<Tally> = names.iter().map(|p| Tally { name: p.clone(), ..Default::default() }).collect();
    for w in weeks {
        let Ok(monday) = parse_date(&w.monday) else { continue };
        let hs = week_weights(data, monday);
        for (d, is_main, p) in week_people(w) {
            let Some(row) = rows.iter_mut().find(|r| &r.name == p) else { continue };
            if is_main { row.main += 1 } else { row.sub += 1 }
            match day_kind(data, monday + Duration::days(d as i64)) {
                DayKind::Weekend => row.weekend += 1,
                DayKind::Holiday => row.holiday += 1,
                DayKind::Normal => {}
            }
            row.points += hs[d];
        }
        for p in free_weekend(data, w) {
            if let Some(row) = rows.iter_mut().find(|r| r.name == p) {
                row.free_weekends += 1;
            }
        }
    }
    rows
}

/// Những người có mặt cả Thứ 6, Thứ 7, Chủ nhật của một tuần mà không có ca nào trong ba ngày đó.
pub fn free_weekend(data: &Data, w: &Week) -> Vec<String> {
    let Ok(monday) = parse_date(&w.monday) else { return Vec::new() };
    let busy: Vec<&String> = week_people(w).filter(|(d, _, _)| *d >= FRIDAY).map(|(_, _, p)| p).collect();
    people(data).into_iter().filter(|p| !busy.contains(&p) && (FRIDAY..7).all(|d| !absent(data, p, monday + Duration::days(d as i64)))).collect()
}

pub fn stats(data: &Data) -> Vec<Stat> {
    let names = people(data);
    let (legacy, _) = raw_points(data, None);
    let balance = balances(data, &names, None);
    let floor = balance.values().copied().fold(f64::INFINITY, f64::min);
    tally(data, &names, data.weeks.iter())
        .into_iter()
        .map(|t| Stat {
            legacy_points: *legacy.get(&t.name).unwrap_or(&0.0),
            balance: ((balance[&t.name] - floor) * 10.0).round() / 10.0,
            tally: t,
        })
        .collect()
}

#[derive(Serialize, Clone, Debug)]
pub struct HolidayLedger {
    /// Tên các dịp lễ, theo thứ tự thời gian.
    pub occasions: Vec<String>,
    /// Dịp lễ tương ứng có phải lễ dài không.
    pub long: Vec<bool>,
    pub rows: Vec<HolidayRow>,
}

#[derive(Serialize, Clone, Debug)]
pub struct HolidayRow {
    pub name: String,
    /// Số ca đã trực trong từng dịp lễ, cùng thứ tự với `occasions`.
    pub counts: Vec<u32>,
    /// Tổng số ca lễ dài (sổ lễ dài).
    pub total_long: u32,
}

/// Sổ ngày lễ: ai đã trực bao nhiêu ca trong từng dịp lễ.
pub fn holiday_ledger(data: &Data) -> HolidayLedger {
    let occasion = |date: &str| data.holiday_names.get(date).cloned().unwrap_or_else(|| "Ngày lễ khác".to_string());
    let mut days = data.holidays.clone();
    days.sort();
    let mut occasions: Vec<String> = Vec::new();
    for d in &days {
        let o = occasion(d);
        if !occasions.contains(&o) {
            occasions.push(o);
        }
    }
    let long: Vec<bool> = occasions.iter().map(|o| days.iter().any(|d| &occasion(d) == o && data.holiday_long.contains(d))).collect();
    let mut rows: Vec<HolidayRow> =
        people(data).into_iter().map(|name| HolidayRow { name, counts: vec![0; occasions.len()], total_long: 0 }).collect();
    for w in &data.weeks {
        let Ok(monday) = parse_date(&w.monday) else { continue };
        for (d, _, p) in week_people(w) {
            let date = iso(monday + Duration::days(d as i64));
            if !data.holidays.contains(&date) {
                continue;
            }
            let Some(i) = occasions.iter().position(|o| *o == occasion(&date)) else { continue };
            if let Some(row) = rows.iter_mut().find(|r| &r.name == p) {
                row.counts[i] += 1;
                row.total_long += data.holiday_long.contains(&date) as u32;
            }
        }
    }
    HolidayLedger { occasions, long, rows }
}

#[derive(Serialize, Clone, Debug)]
pub struct SideRow {
    pub name: String,
    /// Số ca trực tăng cường đã trực.
    pub boost_shifts: u32,
    /// Số ngày công tác do chỉ huy điều động, và số ngày đi học, trong các tuần đã xếp.
    pub mission_days: u32,
    pub study_days: u32,
    /// Điểm được ghi công cho những ngày vắng đó.
    pub credit: f64,
    /// Phần trăm giảm định mức trực đang áp dụng.
    pub relief: f64,
}

/// Sổ phụ: trực tăng cường và những ngày vắng được tính công.
pub fn side_ledger(data: &Data) -> Vec<SideRow> {
    let names = people(data);
    let credit = away_credit(data, &names, scheduled_days(data, None)).0;
    let days_of = |name: &str, kind: &str| {
        scheduled_days(data, None).filter(|d| data.absences.iter().any(|a| a.name == name && a.kind == kind && covers(&a.from, &a.to, *d))).count() as u32
    };
    names
        .iter()
        .map(|name| SideRow {
            name: name.clone(),
            boost_shifts: data
                .weeks
                .iter()
                .filter_map(|w| parse_date(&w.monday).ok().map(|m| (m, w)))
                .flat_map(|(m, w)| w.sub.iter().enumerate().map(move |(d, day)| (m + Duration::days(d as i64), day)))
                .map(|(date, day)| day.iter().skip(base_subs(data, date)).filter(|p| *p == name).count() as u32)
                .sum(),
            mission_days: days_of(name, "mission"),
            study_days: days_of(name, "study"),
            credit: (credit.get(name).copied().unwrap_or(0.0) * 10.0).round() / 10.0,
            relief: data.relief.get(name).copied().unwrap_or(0.0),
        })
        .collect()
}

/// Bảng điểm từng tháng, tháng mới nhất trước.
pub fn monthly_stats(data: &Data) -> Vec<MonthStat> {
    let names = people(data);
    let mut months: Vec<&str> = data.weeks.iter().map(|w| month_of(&w.monday)).collect();
    months.dedup();
    months
        .into_iter()
        .rev()
        .map(|m| MonthStat { month: m.to_string(), rows: tally(data, &names, data.weeks.iter().filter(|w| month_of(&w.monday) == m)) })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Absence;

    fn next_monday(data: &Data) -> NaiveDate {
        parse_date(&data.weeks.last().unwrap().monday).unwrap() + Duration::days(7)
    }

    fn simulate_months(data: &mut Data, months: usize) {
        for _ in 0..months {
            let batch = month_batch(next_monday(data));
            let weeks = schedule_month(data, batch[0], batch.len(), 0).unwrap();
            data.weeks.extend(weeks);
        }
    }

    #[test]
    fn ring_matches_legacy_schedule() {
        let data = Data::legacy_seed();
        for w in &data.weeks {
            let row = ring_row(&data, parse_date(&w.monday).unwrap());
            let diff: Vec<usize> = (0..7).filter(|&d| row[d] != w.main[d]).collect();
            // Tuần 21.12 có một ca đổi tay (Lâm trực thay Tâm ngày Thứ 6).
            let expected: Vec<usize> = if w.monday == "2026-12-21" { vec![4] } else { vec![] };
            assert_eq!(diff, expected, "tuần {}", w.monday);
        }
    }

    #[test]
    fn weights_distinguish_weekend_and_holiday() {
        let data = Data::legacy_seed();
        // 28.12.2026 – 03.01.2027: Thứ 6 là 01.01 (lễ), sau đó là Thứ 7, CN.
        let hs = week_weights(&data, parse_date("2026-12-28").unwrap());
        assert_eq!(hs, [1.0, 1.0, 1.0, 1.0, 2.0, 1.5, 1.5]);
    }

    #[test]
    fn month_batch_covers_weeks_starting_in_month() {
        let jan: Vec<String> = month_batch(parse_date("2027-01-04").unwrap()).into_iter().map(iso).collect();
        assert_eq!(jan, ["2027-01-04", "2027-01-11", "2027-01-18", "2027-01-25"]);
        assert_eq!(month_batch(parse_date("2026-12-28").unwrap()).len(), 1);
    }

    #[test]
    fn months_are_valid_and_balanced_at_month_end() {
        let mut data = Data::legacy_seed();
        let legacy = data.weeks.len();
        simulate_months(&mut data, 5);
        for w in &data.weeks[legacy..] {
            let hs = week_weights(&data, parse_date(&w.monday).unwrap());
            // Tuần có ngày lễ thì số ca ngày nghỉ nhiều hơn số người, không tránh được 2 ca.
            let has_holiday = hs.contains(&data.holiday_weight);
            let mut rest: HashMap<&str, u32> = HashMap::new();
            for d in 0..7 {
                let today = [&w.main[d], &w.sub[d][0], &w.sub[d][1]];
                assert!(today[0] != today[1] && today[0] != today[2] && today[1] != today[2], "{w:?}");
                for p in today {
                    *rest.entry(p).or_default() += (hs[d] > 1.0) as u32;
                }
            }
            assert!(has_holiday || rest.values().all(|&c| c <= 1), "2 ca ngày nghỉ trong một tuần: {w:?}");
        }
        let spread = stats(&data).iter().map(|s| s.balance).fold(0.0, f64::max);
        assert!(spread <= 1.5, "số dư lệch {spread}");
        // Riêng từng tháng trọn vẹn do ứng dụng xếp, điểm của mọi người cũng sát nhau.
        for m in monthly_stats(&data).iter().filter(|m| m.month.as_str() >= "2027-01") {
            let pts: Vec<f64> = m.rows.iter().map(|r| r.points).collect();
            let gap = pts.iter().copied().fold(0.0, f64::max) - pts.iter().copied().fold(f64::INFINITY, f64::min);
            println!("tháng {} lệch {gap}: {pts:?}", m.month);
            // Tháng đầu còn bù phần lệch của lịch cũ nên được nới hơn.
            let limit = if m.month == "2027-01" { 3.0 } else { 2.5 };
            assert!(gap <= limit, "tháng {} lệch {gap}: {pts:?}", m.month);
        }
    }

    #[test]
    fn inheritance_softens_legacy_gap() {
        let mut data = Data::legacy_seed();
        let spread = |d: &Data| stats(d).iter().map(|s| s.balance).fold(0.0, f64::max);
        data.inherit_pct = 100.0;
        let full = spread(&data);
        data.inherit_pct = 50.0;
        assert!((spread(&data) - full / 2.0).abs() < 0.11);
        data.inherit_pct = 0.0;
        assert_eq!(spread(&data), 0.0);
    }

    #[test]
    fn absent_person_is_not_scheduled() {
        let mut data = Data::legacy_seed();
        data.absences.push(Absence { name: "Sơn".into(), from: "2027-01-04".into(), to: "2027-01-17".into(), note: String::new(), kind: String::new() });
        simulate_months(&mut data, 2);
        for w in data.weeks.iter().filter(|w| w.monday == "2027-01-04" || w.monday == "2027-01-11") {
            assert!(week_people(w).all(|(_, _, p)| p != "Sơn"), "{w:?}");
            let mut main = w.main.clone();
            main.sort();
            main.dedup();
            assert_eq!(main.len(), 7);
        }
        assert!(week_people(data.weeks.last().unwrap()).any(|(_, _, p)| p == "Sơn"));
    }

    #[test]
    fn staff_change_keeps_rhythm_and_levels_newcomers() {
        let mut data = Data::legacy_seed();
        let monday = next_monday(&data);
        let prev = data.weeks.last().unwrap().main.clone();
        let mut ring: Vec<String> = data.ring.iter().filter(|p| *p != "Giang").cloned().collect();
        ring.push("An".into());
        apply_staff(&mut data, ring, vec!["Yến".into()], monday).unwrap();
        // Không ai trực chính trùng thứ với tuần liền trước.
        let row = ring_row(&data, monday);
        assert!((0..7).all(|d| row[d] != prev[d]), "{row:?} / {prev:?}");

        // An (mới hẳn) và Yến (từng có trong lịch cũ) đều bắt đầu ở mức trung bình.
        let names = people(&data);
        let b = balances(&data, &names, Some(monday));
        let mean_old: f64 = names.iter().filter(|p| *p != "An" && *p != "Yến").map(|p| b[p]).sum::<f64>() / 10.0;
        assert!((b["An"] - mean_old).abs() < 0.1 && (b["Yến"] - mean_old).abs() < 0.1, "{b:?}");

        simulate_months(&mut data, 2);
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            assert!(!w.main.contains(&"Yến".to_string()));
            assert!(week_people(w).all(|(_, _, p)| p != "Giang"));
        }
    }

    #[test]
    fn nine_people_still_balance_by_month() {
        let mut data = Data::legacy_seed();
        let monday = next_monday(&data);
        let ring: Vec<String> = data.ring.iter().take(9).cloned().collect();
        apply_staff(&mut data, ring, vec![], monday).unwrap();
        simulate_months(&mut data, 4);
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            for d in 0..7 {
                assert!(w.main[d] != w.sub[d][0] && w.main[d] != w.sub[d][1] && w.sub[d][0] != w.sub[d][1], "{w:?}");
            }
        }
        let spread = stats(&data).iter().map(|s| s.balance).fold(0.0, f64::max);
        println!("9 người: số dư lệch {spread}");
        for m in monthly_stats(&data).iter().filter(|m| m.month.as_str() >= "2027-01") {
            let pts: Vec<f64> = m.rows.iter().map(|r| r.points).collect();
            let ca: Vec<u32> = m.rows.iter().map(|r| r.main + r.sub).collect();
            println!("9 người tháng {}: điểm {pts:?} ca {ca:?}", m.month);
        }
        assert!(spread <= 2.0, "số dư lệch {spread}");
    }

    #[test]
    fn app_starts_with_current_staff_list() {
        let mut data = Data::seed();
        // Giang và Hải vẫn trong danh sách nhưng đi học từ 28.12.2026 đến 28.03.2027.
        assert_eq!(data.ring.len(), 11);
        assert!(["Giang", "Hải"].iter().all(|p| data.ring.iter().any(|x| x == p) && credited_away(&data, p, parse_date("2027-01-15").unwrap())));
        let prev = data.weeks.last().unwrap().main.clone();
        let prev_turn = turn_row(data.weeks.last().unwrap()).clone();
        simulate_months(&mut data, 2);
        // Tịnh tiến nối từ lịch cũ. Hải đang giữ lượt Thứ 4 thì đi học, nên rời vòng: ba người
        // phía sau dồn lên một ngày, bốn người phía trước lùi đúng một ngày như thường lệ.
        assert_eq!(prev_turn, ["Khoa", "Phong", "Hải", "Vinh", "Tâm", "Nga", "Dũng"]);
        assert_eq!(data.weeks[12].turn, ["Minh", "Sơn", "Khoa", "Phong", "Vinh", "Tâm", "Nga"]);
        // Dũng vừa trực Chủ nhật 27.12 thì nghỉ đúng hai tuần rồi vào lại ở Thứ 2 11.01, và từ
        // đó mỗi tuần lùi một ngày. Không ai phải trực chính thay người đi học.
        assert!(data.weeks[12..14].iter().all(|w| !w.main.iter().any(|p| p == "Dũng")), "{:?}", &data.weeks[12..14]);
        assert_eq!((data.weeks[14].main[0].as_str(), data.weeks[15].main[1].as_str(), data.weeks[16].main[2].as_str()), ("Dũng", "Dũng", "Dũng"));
        assert!(data.weeks[12..].iter().all(|w| w.main == w.turn), "{:?}", data.weeks[12..].iter().map(|w| (&w.main, &w.turn)).collect::<Vec<_>>());
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            println!("{} {:?} | {:?}", w.monday, w.main, w.sub);
        }
        let rest_weeks = |p: &str| -> Vec<bool> {
            data.weeks[11..].iter().map(|w| (0..7).any(|d| week_weights(&data, parse_date(&w.monday).unwrap())[d] > 1.0 && (w.main[d] == p || w.sub[d].iter().any(|x| x == p)))).collect()
        };
        let in_a_row: usize = data.ring.iter().map(|p| rest_weeks(p).windows(2).filter(|x| x[0] && x[1]).count()).sum();
        println!("số lần trực ngày nghỉ hai tuần liền: {in_a_row} trên {} tuần", data.weeks.len() - 12);
        assert!(data.weeks.iter().filter(|w| !w.legacy).all(|w| week_people(w).all(|(_, _, p)| p != "Giang" && p != "Hải")));
        // Nga trực Thứ 7 26.12 rồi Chủ nhật 03.01 là đúng lượt tịnh tiến.
        assert_eq!((prev[5].as_str(), data.weeks[12].main[6].as_str()), ("Nga", "Nga"));
        // Người đi học được ghi công nên khi về không phải trực bù: số dư sát mọi người.
        let b = balances(&data, &data.ring, None);
        let gap = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        println!("số dư: {b:?}");
        assert!(gap <= 2.5, "số dư lệch {gap}: {b:?}");
    }

    #[test]
    fn boost_period_puts_more_people_on_duty_and_fills_the_side_ledger() {
        // Tăng cường 50% tuần 11–17.01 (9 người có mặt → 5 người mỗi ngày), rồi 6 người ngày 20.01.
        let mut data = Data::seed();
        data.boosts.push(crate::model::Boost { from: "2027-01-11".into(), to: "2027-01-17".into(), percent: 50.0, count: 0, note: String::new() });
        data.boosts.push(crate::model::Boost { from: "2027-01-20".into(), to: "2027-01-20".into(), percent: 0.0, count: 6, note: String::new() });
        data.absences.push(Absence { name: "Khoa".into(), from: "2027-01-05".into(), to: "2027-01-07".into(), note: String::new(), kind: "mission".into() });
        simulate_months(&mut data, 2);
        let week = |m: &str| data.weeks.iter().find(|w| w.monday == m).unwrap();
        assert!(week("2027-01-11").sub.iter().all(|day| day.len() == 4), "{:?}", week("2027-01-11").sub);
        assert_eq!(week("2027-01-18").sub.iter().map(|d| d.len()).collect::<Vec<_>>(), [2, 2, 5, 2, 2, 2, 2]);
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            for d in 0..7 {
                let mut crew: Vec<&String> = std::iter::once(&w.main[d]).chain(w.sub[d].iter()).collect();
                crew.sort();
                crew.dedup();
                assert_eq!(crew.len(), w.sub[d].len() + 1, "{w:?}");
            }
        }
        let side = side_ledger(&data);
        assert_eq!(side.iter().map(|r| r.boost_shifts).sum::<u32>(), 7 * 2 + 3);
        let nhan = side.iter().find(|r| r.name == "Khoa").unwrap();
        assert!(nhan.mission_days == 3 && nhan.credit > 0.5, "{nhan:?}");
        assert_eq!(week_people(week("2027-01-04")).filter(|(d, _, p)| (1..=3).contains(d) && *p == "Khoa").count(), 0);
        let b = balances(&data, &data.ring, None);
        let gap = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        assert!(gap <= 2.5, "số dư lệch {gap}: {b:?}");
    }

    #[test]
    fn relief_applies_from_its_week_and_keeps_earlier_weeks() {
        let day = |s: &str| parse_date(s).unwrap();
        let wanted = |pct: f64| BTreeMap::from([("Vinh".to_string(), pct)]);
        let mut data = Data::seed();
        simulate_months(&mut data, 2); // tuần 28.12 và bốn tuần tháng 01
        let who = people(&data);
        // Lưu 20% từ tuần chưa xếp đầu tiên: các tuần đã xếp giữ nguyên cách tính.
        let before = balances(&data, &who, None);
        apply_relief(&mut data, &wanted(20.0), day("2027-02-01"));
        assert_eq!(before, balances(&data, &who, None));
        assert_eq!((relief_at(&data, "Vinh", day("2027-01-25")), relief_at(&data, "Vinh", day("2027-02-01"))), (0.0, 20.0));
        // Đổi thành 10% từ tháng 03 rồi bỏ hẳn từ tháng 04: mỗi giai đoạn giữ mức của nó.
        apply_relief(&mut data, &wanted(10.0), day("2027-03-01"));
        apply_relief(&mut data, &BTreeMap::new(), day("2027-04-05"));
        let at = |s: &str| relief_at(&data, "Vinh", day(s));
        assert_eq!([at("2027-02-22"), at("2027-03-01"), at("2027-03-29"), at("2027-04-05")], [20.0, 10.0, 10.0, 0.0]);
        assert!(!data.relief.contains_key("Vinh"));
        // Áp dụng lại từ một tuần sớm hơn thì các mốc từ đó về sau bị thay thế.
        apply_relief(&mut data, &wanted(15.0), day("2027-02-01"));
        assert_eq!(data.relief_steps["Vinh"], [ReliefStep { from: "2027-02-01".into(), percent: 15.0 }]);
        assert_eq!(data.relief["Vinh"], 15.0);

        // Dữ liệu cũ chỉ có `relief`: tính giảm ở mọi tuần do ứng dụng xếp; lần lưu sau giữ nguyên điều đó.
        let mut old = Data::seed();
        simulate_months(&mut old, 2);
        old.relief.insert("Vinh".into(), 15.0);
        assert_eq!(relief_at(&old, "Vinh", day("2026-12-28")), 15.0);
        let before = balances(&old, &who, None);
        apply_relief(&mut old, &wanted(15.0), day("2027-02-01"));
        assert_eq!(before, balances(&old, &who, None));
        assert_eq!(old.relief_steps["Vinh"], [ReliefStep { from: "2026-12-28".into(), percent: 15.0 }]);
    }

    #[test]
    fn relief_lowers_a_persons_share_of_duty_points() {
        // Vinh được giảm 20%: qua 4 tháng, điểm thực trực của Vinh khoảng 80% người khác.
        let mut data = Data::seed();
        data.relief.insert("Vinh".into(), 20.0);
        let before = raw_points(&data, None).1;
        simulate_months(&mut data, 4);
        let after = raw_points(&data, None).1;
        let earned = |p: &str| after.get(p).copied().unwrap_or(0.0) - before.get(p).copied().unwrap_or(0.0);
        let others: Vec<f64> = data.ring.iter().filter(|p| !["Vinh", "Giang", "Hải"].contains(&p.as_str())).map(|p| earned(p)).collect();
        let mean = others.iter().sum::<f64>() / others.len() as f64;
        let ratio = earned("Vinh") / mean;
        println!("Vinh {} điểm, người khác trung bình {mean:.1} điểm, tỷ lệ {ratio:.2}", earned("Vinh"));
        assert!((0.72..=0.88).contains(&ratio), "tỷ lệ {ratio}");
        let gap = others.iter().copied().fold(f64::MIN, f64::max) - others.iter().copied().fold(f64::MAX, f64::min);
        assert!(gap <= 3.0, "người khác lệch {gap}: {others:?}");
    }

    #[test]
    fn nobody_gets_main_duty_on_rest_days_two_weeks_running_after_legacy() {
        // Tuần 28.12 có ngày lễ 01.01 (Thứ 6): ai trực chính Thứ 7/CN tuần 21.12 thì không
        // được trực chính 01.01, Thứ 7 hay CN tuần 28.12.
        let mut data = Data::seed();
        simulate_months(&mut data, 2);
        let weeks: Vec<&Week> = data.weeks.iter().collect();
        for pair in weeks.windows(2).filter(|p| !p[1].legacy) {
            let (m0, m1) = (parse_date(&pair[0].monday).unwrap(), parse_date(&pair[1].monday).unwrap());
            // Kiểu tịnh tiến thì Thứ 7 rồi Chủ nhật là đúng lượt; chỉ người trực thay mới phải tránh.
            let before = rest_people(&data, m0, &pair[0].main);
            let covering: Vec<String> = (0..7).filter(|&d| pair[1].main[d] != pair[1].turn[d]).map(|d| pair[1].main[d].clone()).collect();
            let now: Vec<String> = rest_people(&data, m1, &pair[1].main).into_iter().filter(|p| covering.contains(p)).collect();
            assert!(now.iter().all(|p| !before.contains(p)), "{} {:?} sau {:?}", pair[1].monday, now, before);
        }
    }

    #[test]
    fn main_duty_moves_one_day_a_week_and_rests_after_sunday() {
        let mut data = Data::seed();
        assert_eq!(data.main_order, "classic");
        simulate_months(&mut data, 4);
        let weeks: Vec<&Week> = data.weeks.iter().collect();
        for pair in weeks.windows(2).filter(|p| !p[1].legacy) {
            let (prev, now) = (turn_row(pair[0]), &pair[1].turn);
            let monday = parse_date(&pair[1].monday).unwrap();
            // Người ở lại giữ nguyên thứ tự và dồn về phía Chủ nhật; ai rời vòng là người vắng.
            let stay: Vec<&String> = prev[..6].iter().filter(|p| now.contains(p)).collect();
            assert_eq!(stay, now[7 - stay.len()..].iter().collect::<Vec<_>>(), "{} {now:?} / {prev:?}", pair[1].monday);
            assert!(prev[..6].iter().filter(|p| !now.contains(p)).all(|p| absent(&data, p, monday)), "{} {now:?} / {prev:?}", pair[1].monday);
            // Người trực Chủ nhật tuần trước không có lượt tuần này.
            assert!(!now.contains(&prev[6]), "{} {now:?} / {prev:?}", pair[1].monday);
            // Người vào vòng là người có mặt; người đi học không được đưa vào vòng.
            assert!(now[..7 - stay.len()].iter().all(|p| !absent(&data, p, monday)), "{} {now:?}", pair[1].monday);
            // Sau tuần đầu (Hải rời vòng) thì ai cũng lùi đúng một ngày.
            if pair[1].monday.as_str() > "2026-12-28" && pair[1].monday.as_str() < "2027-03-29" {
                assert!((1..7).all(|d| now[d] == prev[d - 1]), "{} {now:?} / {prev:?}", pair[1].monday);
            }
        }
        // Chín người có mặt: không ô nào phải trực thay, và ai trực Chủ nhật xong cũng nghỉ đúng 2 tuần.
        let app: Vec<&&Week> = weeks.iter().filter(|w| !w.legacy && w.monday.as_str() < "2027-03-22").collect();
        assert!(app.iter().all(|w| w.main == w.turn), "{:?}", app.iter().map(|w| (&w.main, &w.turn)).collect::<Vec<_>>());
        for i in 0..app.len().saturating_sub(3) {
            let sunday = &app[i].main[6];
            assert!(!app[i + 1].main.contains(sunday) && !app[i + 2].main.contains(sunday) && &app[i + 3].main[0] == sunday, "{} {sunday}", app[i].monday);
        }
    }

    #[test]
    fn short_absence_keeps_the_turn_and_long_absence_leaves_it() {
        // Khoa giữ lượt Thứ 5 07.01 nhưng đi công tác 05–07.01: chỉ lỡ một ngày nên vẫn giữ
        // lượt, hôm đó người đang nghỉ lượt trực thay, tuần sau Khoa trực Thứ 6 như thường.
        let mut data = Data::seed();
        data.absences.push(Absence { name: "Khoa".into(), from: "2027-01-05".into(), to: "2027-01-07".into(), note: String::new(), kind: "mission".into() });
        simulate_months(&mut data, 2);
        let week = |m: &str| data.weeks.iter().find(|w| w.monday == m).unwrap();
        let (w1, w2) = (week("2027-01-04"), week("2027-01-11"));
        assert_eq!((w1.turn[3].as_str(), w2.turn[4].as_str(), w2.main[4].as_str()), ("Khoa", "Khoa", "Khoa"));
        assert!(w1.main[3] != "Khoa" && !w1.turn.contains(&w1.main[3]), "{:?} / {:?}", w1.main, w1.turn);

        // Vắng hết phần còn lại của lượt (từ hai ngày trực chính trở lên) thì rời vòng; riêng
        // người chỉ còn ngày Chủ nhật thì luôn giữ lượt.
        let monday = parse_date("2027-01-11").unwrap();
        data.absences.push(Absence { name: "Phong".into(), from: "2027-01-11".into(), to: "2027-02-27".into(), note: String::new(), kind: "study".into() });
        assert!(leaves_turn(&data, "Phong", monday, 5) && leaves_turn(&data, "Phong", monday, 1));
        assert!(!leaves_turn(&data, "Phong", monday, 6));
        assert!(!leaves_turn(&data, "Sơn", monday, 2));
        // Lượt bắt đầu Thứ 2 11.01 kết thúc Chủ nhật 28.02, lúc Phong đã về: chưa rời vòng.
        assert!(!leaves_turn(&data, "Phong", monday, 0));
    }

    /// Số đo chất lượng của phần lịch do ứng dụng xếp, để so các phiên bản thuật toán.
    #[derive(Debug, Default, Clone, Copy)]
    struct Quality {
        /// Lệch số dư cộng dồn giữa người cao nhất và thấp nhất.
        cum_spread: f64,
        /// Lệch điểm lớn nhất trong một đợt, giữa những người có mặt cả đợt.
        month_spread: f64,
        /// Số lần một người trực hai ngày liền nhau, và ba ngày liền nhau.
        adjacent: f64,
        three_row: f64,
        /// Số lần hai ca của một người chỉ cách nhau một ngày.
        gap_one: f64,
        /// Số lần một người trực ba ca trong năm ngày (cách nhật hai lần liền).
        dense: f64,
        /// Số người-tuần có từ 2 ca ngày nghỉ (không tính tuần có ngày lễ).
        two_rest: f64,
        /// Số lần một người có ca ngày nghỉ ở hai tuần liền, và ở ba tuần liền.
        rest_pairs: f64,
        rest_triples: f64,
        /// Số người-tuần có đúng 3 ca, và có từ 4 ca trở lên.
        three: f64,
        four_plus: f64,
        /// Số ngày mà số người cần hỗ trợ trong tổ trực lệch khỏi mức sát tỷ lệ nhất.
        mix_off: f64,
        /// Số lượt một người có 2 ca ngày nghỉ trong một tuần có ngày lễ.
        two_rest_holiday: f64,
        /// Số lượt một người có mặt mà không có ca nào từ Thứ 6 đến Chủ nhật, mức tối đa có
        /// thể (không ai trực hai ngày liền hay 2 ca ngày nghỉ một tuần), và số lượt của
        /// người được ít nhất, nhiều nhất trong những người có mặt suốt.
        free_weekends: f64,
        free_possible: f64,
        free_min: f64,
        free_max: f64,
        /// Số tuần liền dài nhất mà một người có mặt suốt không được nghỉ trọn Thứ 6 – Chủ nhật.
        free_drought: f64,
    }

    impl Quality {
        fn values(&self) -> [(&'static str, f64); 18] {
            [
                ("lệch cộng dồn", self.cum_spread),
                ("lệch đợt", self.month_spread),
                ("liền nhau", self.adjacent),
                ("3 ngày liền", self.three_row),
                ("cách 1 ngày", self.gap_one),
                ("3 ca/5 ngày", self.dense),
                ("2 ca nghỉ/tuần", self.two_rest),
                ("nghỉ 2 tuần liền", self.rest_pairs),
                ("nghỉ 3 tuần liền", self.rest_triples),
                ("3 ca/tuần", self.three),
                ("≥4 ca/tuần", self.four_plus),
                ("ngày lệch tỷ lệ", self.mix_off),
                ("nghỉ trọn T6–CN", self.free_weekends),
                ("tối đa có thể", self.free_possible),
                ("người ít nhất", self.free_min),
                ("người nhiều nhất", self.free_max),
                ("chuỗi không nghỉ trọn dài nhất", self.free_drought),
                ("2 ca nghỉ/tuần lễ", self.two_rest_holiday),
            ]
        }
    }

    fn quality(data: &Data) -> Quality {
        let mut q = Quality::default();
        let names = people(data);
        let app: Vec<(NaiveDate, &Week)> = data.weeks.iter().filter(|w| !w.legacy).map(|w| (parse_date(&w.monday).unwrap(), w)).collect();
        // Giãn ca: xét trên dãy ngày liên tục của phần lịch mới.
        let days: Vec<Vec<&String>> = app.iter().flat_map(|(_, w)| (0..7).map(move |d| std::iter::once(&w.main[d]).chain(&w.sub[d]).collect())).collect();
        for t in 0..days.len() {
            for p in &days[t] {
                let on = |k: usize| t + k < days.len() && days[t + k].contains(p);
                q.adjacent += on(1) as u8 as f64;
                q.three_row += (on(1) && on(2)) as u8 as f64;
                q.gap_one += (!on(1) && on(2)) as u8 as f64;
                q.dense += (!on(1) && on(2) && !on(3) && on(4)) as u8 as f64;
            }
        }
        // Tỷ lệ năng lực: ngày mà số người cần hỗ trợ không phải số nguyên sát tỷ lệ nhất.
        for (monday, w) in &app {
            for d in 0..7 {
                let day = *monday + Duration::days(d as i64);
                let present: Vec<&String> = names.iter().filter(|p| !absent(data, p, day)).collect();
                let crew: Vec<&String> = std::iter::once(&w.main[d]).chain(&w.sub[d]).collect();
                let weak = |list: &[&String]| list.iter().filter(|p| data.needs_support.contains(**p)).count() as f64;
                let target = crew.len() as f64 * weak(&present) / present.len() as f64;
                q.mix_off += ((weak(&crew) - target).abs() >= 1.0) as u8 as f64;
            }
        }
        // Theo người và tuần: số ca, số ca ngày nghỉ.
        let rest_in = |w: &Week, monday: NaiveDate, p: &String| {
            let hs = week_weights(data, monday);
            week_people(w).filter(|(d, _, x)| *x == p && hs[*d] > 1.0).count()
        };
        let legacy: Vec<&Week> = data.weeks.iter().filter(|w| w.legacy).collect();
        for p in &names {
            let mut streak = 0;
            for w in legacy.iter().rev().take(2).rev() {
                streak = if rest_in(w, parse_date(&w.monday).unwrap(), p) > 0 { streak + 1 } else { 0 };
            }
            for (monday, w) in &app {
                let shifts = week_people(w).filter(|(_, _, x)| *x == p).count();
                let rest = rest_in(w, *monday, p);
                let has_holiday = week_weights(data, *monday).contains(&data.holiday_weight);
                q.three += (shifts == 3) as u8 as f64;
                q.four_plus += (shifts >= 4) as u8 as f64;
                q.two_rest += (rest >= 2 && !has_holiday) as u8 as f64;
                q.two_rest_holiday += (rest >= 2 && has_holiday) as u8 as f64;
                streak = if rest > 0 { streak + 1 } else { 0 };
                q.rest_pairs += (streak >= 2) as u8 as f64;
                q.rest_triples += (streak >= 3) as u8 as f64;
            }
        }
        // Nghỉ trọn Thứ 6 – Chủ nhật: chỉ tính người có mặt cả ba ngày.
        let always: Vec<&String> = names.iter().filter(|p| app.iter().all(|(monday, _)| (0..7).all(|d| !absent(data, p, *monday + Duration::days(d))))).collect();
        let mut free: HashMap<&String, f64> = always.iter().map(|p| (*p, 0.0)).collect();
        let mut drought: HashMap<&String, f64> = HashMap::new();
        for (monday, w) in &app {
            let hs = week_weights(data, *monday);
            let here: Vec<&String> = names.iter().filter(|p| (FRIDAY..7).all(|d| !absent(data, p, *monday + Duration::days(d as i64)))).collect();
            let crew = |d: usize| 1 + w.sub[d].len();
            // Người trực Thứ 7 không trực được Thứ 6 hay Chủ nhật (liền ngày). Một người gánh
            // được cả Thứ 6 và Chủ nhật khi Thứ 6 là ngày thường, hoặc khi tuần lễ đằng nào
            // cũng buộc có người 2 ca ngày nghỉ.
            let rest_slots: usize = (0..7).filter(|&d| hs[d] > 1.0).map(crew).sum();
            let forced = rest_slots.saturating_sub(names.iter().filter(|p| (0..7).any(|d| !absent(data, p, *monday + Duration::days(d as i64)))).count());
            let both = if hs[FRIDAY] > 1.0 { forced.min(crew(FRIDAY)).min(crew(6)) } else { crew(FRIDAY).min(crew(6)) };
            let needed = crew(5) + crew(FRIDAY) + crew(6) - both;
            q.free_possible += here.len().saturating_sub(needed) as f64;
            for p in here {
                let off = (FRIDAY..7).all(|d| w.main[d] != *p && !w.sub[d].contains(p));
                q.free_weekends += off as u8 as f64;
                if let Some(count) = free.get_mut(p) {
                    *count += off as u8 as f64;
                    let run = drought.entry(p).or_default();
                    *run = if off { 0.0 } else { *run + 1.0 };
                    q.free_drought = q.free_drought.max(*run);
                }
            }
        }
        q.free_min = free.values().copied().fold(f64::MAX, f64::min);
        q.free_max = free.values().copied().fold(f64::MIN, f64::max);
        let b = balances(data, &data.ring, None);
        q.cum_spread = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        for m in monthly_stats(data) {
            let weeks: Vec<&(NaiveDate, &Week)> = app.iter().filter(|(_, w)| month_of(&w.monday) == m.month).collect();
            if weeks.is_empty() {
                continue;
            }
            let whole = |p: &String| weeks.iter().all(|(monday, _)| (0..7).all(|d| !absent(data, p, *monday + Duration::days(d))));
            let pts: Vec<f64> = m.rows.iter().filter(|r| data.ring.contains(&r.name) && whole(&r.name)).map(|r| r.points).collect();
            let gap = pts.iter().copied().fold(f64::MIN, f64::max) - pts.iter().copied().fold(f64::MAX, f64::min);
            q.month_spread = q.month_spread.max(gap);
        }
        q
    }

    /// Phòng có xếp loại năng lực và giảm định mức: 3 người cần hỗ trợ, Vinh được giảm 15%.
    fn seed_with_ranks_and_relief() -> Data {
        let mut data = Data::seed();
        data.needs_support = vec!["Minh".into(), "Dũng".into(), "Khoa".into()];
        data.relief.insert("Vinh".into(), 15.0);
        data
    }

    /// Các tình huống dùng để đo: tên, dữ liệu ban đầu, số đợt xếp.
    fn scenarios() -> Vec<(&'static str, Data, usize)> {
        let mut out = vec![("A: vòng 11, 9 có mặt", Data::seed(), 4), ("B: 11 người có mặt", Data::legacy_seed(), 5)];
        out.push(("C: như A + 3 người cần hỗ trợ + Vinh giảm 15%", seed_with_ranks_and_relief(), 4));
        let mut one = Data::seed();
        one.sub_periods.push(crate::model::SubPeriod { from: "2027-01-04".into(), to: String::new(), count: 1, note: String::new() });
        out.push(("D: như A, trực phụ 1 người từ 04.01", one, 4));
        let mut boost = Data::seed();
        boost.boosts.push(crate::model::Boost { from: "2027-02-15".into(), to: "2027-02-28".into(), percent: 50.0, count: 0, note: String::new() });
        out.push(("E: như A, tăng cường 50% hai tuần", boost, 4));
        let mut early = Data::seed();
        early.boosts.push(crate::model::Boost { from: "2027-01-11".into(), to: "2027-01-17".into(), percent: 50.0, count: 0, note: String::new() });
        early.boosts.push(crate::model::Boost { from: "2027-01-20".into(), to: "2027-01-20".into(), percent: 0.0, count: 6, note: String::new() });
        early.absences.push(Absence { name: "Khoa".into(), from: "2027-01-05".into(), to: "2027-01-07".into(), note: String::new(), kind: "mission".into() });
        out.push(("F: như A, tăng cường ngay tháng đầu + Khoa công tác 3 ngày", early, 2));
        out
    }

    /// Bảng đo chất lượng, trung bình trên ba hạt giống. Chạy:
    /// `cargo test quality_report -- --nocapture --ignored`
    #[test]
    #[ignore = "bảng đo để so các phiên bản thuật toán, không phải kiểm thử"]
    fn quality_report() {
        const SEEDS: u32 = 3;
        for (name, start, months) in scenarios() {
            let mut sum = [0.0; 18];
            let clock = std::time::Instant::now();
            for attempt in 0..SEEDS {
                let mut data = start.clone();
                for _ in 0..months {
                    let batch = month_batch(next_monday(&data));
                    let weeks = schedule_month(&data, batch[0], batch.len(), attempt).unwrap();
                    data.weeks.extend(weeks);
                }
                for (total, (_, value)) in sum.iter_mut().zip(quality(&data).values()) {
                    *total += value / SEEDS as f64;
                }
            }
            let line: Vec<String> = Quality::default().values().iter().zip(sum).map(|((label, _), value)| format!("{label} {value:.1}")).collect();
            println!("QUALITY {name} ({:.0} ms/đợt)\n   {}", clock.elapsed().as_secs_f64() * 1000.0 / (SEEDS as usize * months) as f64, line.join(" | "));
        }
    }

    /// Đo độ nhạy với cách xếp loại năng lực: thử mọi cách chọn 3 người cần hỗ trợ trong 9 người
    /// có mặt (84 cách), giữ nguyên người được giảm định mức, mỗi cách xếp 4 đợt.
    /// Chạy: `cargo test rank_choices_report -- --ignored --nocapture` (khoảng một phút).
    #[test]
    #[ignore]
    fn rank_choices_report() {
        let base = seed_with_ranks_and_relief();
        let present: Vec<String> = people(&base).into_iter().filter(|p| !base.absences.iter().any(|a| &a.name == p)).collect();
        assert_eq!(present.len(), 9);
        let (mut adjacent, mut clean, mut rows) = (0, 0, Vec::new());
        let mut failed = [0usize; 10];
        let mut labels = [""; 10];
        for a in 0..9 {
            for b in a + 1..9 {
                for c in b + 1..9 {
                    let mut data = base.clone();
                    data.needs_support = vec![present[a].clone(), present[b].clone(), present[c].clone()];
                    simulate_months(&mut data, 4);
                    let q = quality(&data);
                    adjacent += (q.adjacent > 0.0) as usize;
                    // Cùng các ngưỡng với bài `shifts_of_one_person_are_spaced_out` cho cấu hình có xếp loại.
                    // Số dư lệch đúng 2 điểm vẫn tính là đạt: phép cộng số thực để lại sai số cỡ 1e-15.
                    let checks = [
                        ("trực hai ngày liền", q.adjacent == 0.0),
                        ("2 ca ngày nghỉ trong tuần thường", q.two_rest == 0.0),
                        ("nghỉ trọn dưới 80% mức tối đa", q.free_weekends >= 0.8 * q.free_possible),
                        ("có người dưới 3 lượt nghỉ trọn", q.free_min >= 3.0),
                        ("lượt nghỉ trọn chênh quá 3", q.free_max - q.free_min <= 3.0),
                        ("quá 6 tuần liền không nghỉ trọn", q.free_drought <= 6.0),
                        ("ba ca trong năm ngày quá 10 lần", q.dense <= 10.0),
                        ("quá 2 ngày lệch tỷ lệ năng lực", q.mix_off <= 2.0),
                        ("cách một ngày quá 90 lần", q.gap_one <= 90.0),
                        ("số dư lệch quá 2 điểm", q.cum_spread <= 2.0 + 1e-9),
                    ];
                    let ok = checks.iter().all(|c| c.1);
                    for (i, c) in checks.iter().enumerate() {
                        labels[i] = c.0;
                        failed[i] += !c.1 as usize;
                    }
                    clean += ok as usize;
                    println!("RANKS {:?}: liền nhau {} | 3 ca/5 ngày {} | ngày lệch tỷ lệ {} | cách 1 ngày {} | nghỉ trọn {}/{} | lệch cộng dồn {:.2}{}", data.needs_support, q.adjacent, q.dense, q.mix_off, q.gap_one, q.free_weekends, q.free_possible, q.cum_spread, if ok { "" } else { " | vượt ngưỡng" });
                    rows.push(q);
                }
            }
        }
        let range = |f: fn(&Quality) -> f64| {
            let mut v: Vec<f64> = rows.iter().map(f).collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let r = |x: f64| (x * 100.0).round() / 100.0;
            format!("{} / {} / {}", r(v[0]), r(v[v.len() / 2]), r(v[v.len() - 1]))
        };
        println!("RANKS tổng: {} cách | có trực hai ngày liền: {adjacent} | đạt mọi ngưỡng của bài kiểm thử: {clean}", rows.len());
        println!("RANKS số cách vượt từng ngưỡng: {}", labels.iter().zip(failed).map(|(l, n)| format!("{l} {n}")).collect::<Vec<_>>().join(" | "));
        println!("RANKS nhỏ nhất / trung vị / lớn nhất: liền nhau {} | 3 ca/5 ngày {} | ngày lệch tỷ lệ {} | cách 1 ngày {} | nghỉ trọn {} | lệch cộng dồn {}", range(|q| q.adjacent), range(|q| q.dense), range(|q| q.mix_off), range(|q| q.gap_one), range(|q| q.free_weekends), range(|q| q.cum_spread));
    }

    #[test]
    fn shifts_of_one_person_are_spaced_out() {
        // 9 người có mặt, 3 người trực mỗi ngày. Người trực Thứ 7 không trực được Thứ 6 hay
        // Chủ nhật (liền ngày), nên muốn nhiều người nghỉ trọn Thứ 6 – Chủ nhật nhất thì ba
        // người gánh cả Thứ 6 lẫn Chủ nhật: mỗi tuần thường tối đa 3 người nghỉ trọn, và có
        // 3 cặp ca "cách một ngày" là chủ ý.
        // Khi có người cần hỗ trợ, tỷ lệ năng lực mỗi ngày được ưu tiên hơn, nên mức cho
        // phép rộng hơn một chút.
        // Số dư của người được giảm định mức nhảy từng bước 1/(1−%) điểm, nên cấu hình có giảm
        // định mức được phép lệch số dư tới 2 điểm (đo được 1,75).
        for (name, mut data, free_share, gap_one_limit, dense_limit, spread_limit) in [
            ("phòng 9 người có mặt", Data::seed(), 0.9, 76.0, 1.0, 1.75),
            ("thêm xếp loại năng lực và giảm định mức", seed_with_ranks_and_relief(), 0.8, 90.0, 10.0, 2.0),
        ] {
            simulate_months(&mut data, 4);
            let q = quality(&data);
            println!("SPACING {name}: {q:?}");
            assert_eq!(q.adjacent, 0.0, "{name}: không ai trực hai ngày liền");
            assert_eq!(q.two_rest, 0.0, "{name}: không ai có 2 ca ngày nghỉ trong một tuần thường");
            assert_eq!(q.two_rest_holiday, 9.0, "{name}: tuần Tết chỉ có đúng số người 2 ca ngày nghỉ bắt buộc");
            assert!(q.free_weekends >= free_share * q.free_possible, "{name}: {} lượt nghỉ trọn Thứ 6 – CN trên mức tối đa {}", q.free_weekends, q.free_possible);
            assert!(q.free_min >= 3.0 && q.free_max - q.free_min <= 3.0, "{name}: nghỉ trọn chia chưa đều, từ {} đến {} lượt", q.free_min, q.free_max);
            assert!(q.free_drought <= 6.0, "{name}: có người {} tuần liền không được nghỉ trọn", q.free_drought);
            assert!(q.dense <= dense_limit, "{name}: trực cách nhật hai lần liền {} lần", q.dense);
            assert!(q.mix_off <= 2.0, "{name}: {} ngày lệch tỷ lệ năng lực", q.mix_off);
            assert!(q.gap_one <= gap_one_limit, "{name}: hai ca cách nhau một ngày {} lần", q.gap_one);
            assert!(q.cum_spread <= spread_limit, "{name}: số dư lệch {}", q.cum_spread);
        }
    }

    #[test]
    fn sub_period_sets_one_or_two_sub_duty_people_per_day() {
        // Tháng 01/2027 trực phụ 1 người, từ tháng 02 trở lại 2 người.
        let mut data = Data::seed();
        data.sub_periods.push(crate::model::SubPeriod { from: "2027-01-04".into(), to: "2027-01-31".into(), count: 1, note: String::new() });
        simulate_months(&mut data, 3);
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            let want = if ("2027-01-04"..="2027-01-25").contains(&w.monday.as_str()) { 1 } else { 2 };
            assert!(w.sub.iter().all(|day| day.len() == want), "{} {:?}", w.monday, w.sub);
            assert!((0..7).all(|d| !w.sub[d].contains(&w.main[d])));
        }
        // Giai đoạn không có ngày kết thúc áp dụng cho đến khi có giai đoạn khai sau.
        data.sub_periods.push(crate::model::SubPeriod { from: "2027-04-05".into(), to: String::new(), count: 1, note: String::new() });
        assert_eq!(base_subs(&data, parse_date("2027-04-04").unwrap()), 2);
        assert_eq!(base_subs(&data, parse_date("2028-01-01").unwrap()), 1);
        data.sub_periods.push(crate::model::SubPeriod { from: "2027-06-07".into(), to: String::new(), count: 2, note: String::new() });
        assert_eq!(base_subs(&data, parse_date("2027-05-01").unwrap()), 1);
        assert_eq!(base_subs(&data, parse_date("2027-06-07").unwrap()), 2);
        assert_eq!(side_ledger(&data).iter().map(|r| r.boost_shifts).sum::<u32>(), 0);
        let b = balances(&data, &data.ring, None);
        let gap = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        assert!(gap <= 2.5, "số dư lệch {gap}: {b:?}");
    }

    #[test]
    fn service_dates_keep_people_listed_but_off_duty() {
        // Phong kết thúc ngày 17.01; "Yến" vào danh sách ngay nhưng bắt đầu trực từ 18.01.
        let mut data = Data::seed();
        let monday = next_monday(&data);
        let mut ring = data.ring.clone();
        ring.push("Yến".into());
        apply_staff(&mut data, ring, vec![], monday).unwrap();
        data.service.insert("Phong".into(), crate::model::Service { start: None, end: Some("2027-01-17".into()), listed: None });
        data.service.insert("Yến".into(), crate::model::Service { start: Some("2027-01-18".into()), end: None, listed: Some(iso(monday)) });
        simulate_months(&mut data, 2);
        assert!(data.ring.iter().any(|p| p == "Phong"));
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            let late = w.monday.as_str() >= "2027-01-18";
            assert!(week_people(w).all(|(_, _, p)| if late { p != "Phong" } else { p != "Yến" }), "{w:?}");
        }
        assert!(data.weeks.iter().any(|w| week_people(w).any(|(_, _, p)| p == "Yến")));
        let b = balances(&data, &data.ring, None);
        let gap = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        assert!(gap <= 2.5, "số dư lệch {gap}: {b:?}");
    }

    #[test]
    fn spread_order_never_gives_main_weekends_in_a_row() {
        let mut data = Data::seed();
        data.main_order = "spread".into();
        let monday = next_monday(&data);
        let (ring, sub_only) = (data.ring.clone(), data.sub_only.clone());
        apply_staff(&mut data, ring, sub_only, monday).unwrap();

        let prev = data.weeks.last().unwrap().main.clone();
        let rows: Vec<Vec<String>> = (0..3 * data.ring.len() as i64).map(|w| ring_row(&data, monday + Duration::days(7 * w))).collect();
        assert!(!rows[0][5..].iter().any(|p| prev[5..].contains(p)), "{:?} / {prev:?}", rows[0]);
        for pair in rows.windows(2) {
            assert!(!pair[1][5..].iter().any(|p| pair[0][5..].contains(p)), "{pair:?}");
        }
        // Qua 3 vòng, theo vòng xoay ai cũng đến lượt mỗi thứ đúng 3 lần.
        for p in &data.ring {
            for d in 0..7 {
                assert_eq!(rows.iter().filter(|r| &r[d] == p).count(), 3, "{p} thứ {d}");
            }
        }
    }

    #[test]
    fn people_off_main_duty_are_made_up_with_sub_duty() {
        // 9 người, 7 ca chính mỗi tuần: ai trực chính ít hơn trong tháng thì trực phụ nhiều hơn.
        let mut data = Data::seed();
        simulate_months(&mut data, 3);
        for m in monthly_stats(&data).iter().filter(|m| m.month.as_str() >= "2027-01") {
            // Chỉ xét người có mặt (Giang, Hải đang đi học).
            let fewest = m.rows.iter().filter(|r| r.main + r.sub > 0).min_by_key(|r| r.main).unwrap();
            let most = m.rows.iter().max_by_key(|r| r.main).unwrap();
            println!("tháng {}: {} {} chính + {} phụ = {} điểm | {} {} chính + {} phụ = {} điểm", m.month, fewest.name, fewest.main, fewest.sub, fewest.points, most.name, most.main, most.sub, most.points);
            assert!(fewest.main < most.main && fewest.sub > most.sub, "{:?} / {:?}", fewest, most);
            assert!((fewest.points - most.points).abs() <= 2.0);
        }
    }

    #[test]
    fn holiday_shifts_are_spread_evenly_on_their_own_ledger() {
        // Tết Nguyên đán 04–10.02.2027: 21 ca lễ cho 9 người, mỗi người 2 hoặc 3 ca.
        let mut data = Data::seed();
        simulate_months(&mut data, 3);
        let ledger = holiday_ledger(&data);
        let tet = ledger.occasions.iter().position(|o| o == "Tết Nguyên đán").unwrap();
        let counts: Vec<u32> = ledger.rows.iter().map(|r| r.counts[tet]).collect();
        assert!(ledger.long[tet] && ledger.long.iter().filter(|l| **l).count() == 1);
        // Giang và Hải đi học qua Tết nên không có ca nào; 9 người còn lại chia 21 ca.
        assert_eq!(counts.iter().sum::<u32>(), 21);
        assert_eq!(counts.iter().filter(|&&c| c == 0).count(), 2);
        assert!(counts.iter().all(|&c| c == 0 || c == 2 || c == 3), "{counts:?}");
        println!("Tết (lễ dài): {counts:?}");
        assert_eq!(ledger.rows.iter().map(|r| r.total_long).collect::<Vec<_>>(), counts);
        // Ca Tết vẫn nằm trong sổ điểm chung: điểm cộng dồn sau Tết vẫn sát nhau.
        let b = balances(&data, &data.ring, None);
        let spread = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        assert!(spread <= 2.5, "số dư lệch {spread}: {b:?}");
    }

    #[test]
    fn every_day_has_someone_self_reliant_and_the_mix_is_even() {
        // 4/9 người cần hỗ trợ: không ngày nào cả ba đều cần hỗ trợ, và điểm vẫn cân.
        let mut data = Data::seed();
        data.needs_support = ["Lâm", "Dũng", "Phong", "Sơn"].map(String::from).to_vec();
        simulate_months(&mut data, 3);
        let mut hist = [0u32; 4];
        for w in data.weeks.iter().filter(|w| !w.legacy) {
            for d in 0..7 {
                let trio = [&w.main[d], &w.sub[d][0], &w.sub[d][1]];
                assert!(mix_ok(&data, &trio), "{} thứ {d}: {trio:?}", w.monday);
                hist[trio.iter().filter(|p| data.needs_support.contains(p)).count()] += 1;
            }
        }
        let b = balances(&data, &data.ring, None);
        let spread = b.values().copied().fold(f64::MIN, f64::max) - b.values().copied().fold(f64::MAX, f64::min);
        println!("số ngày có 0/1/2/3 người cần hỗ trợ: {hist:?}; số dư lệch {spread}");
        assert_eq!(hist[3], 0);
        assert!(spread <= 2.5, "số dư lệch {spread}");
    }

    #[test]
    fn reroll_gives_another_valid_month() {
        let data = Data::legacy_seed();
        let first = parse_date("2027-01-04").unwrap();
        let subs = |attempt| schedule_month(&data, first, 4, attempt).unwrap().into_iter().map(|w| w.sub).collect::<Vec<_>>();
        assert_eq!(subs(0), subs(0));
        assert_ne!(subs(0), subs(1));
    }
}
