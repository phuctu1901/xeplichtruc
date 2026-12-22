//! Lệnh Tauri: cầu nối giữa giao diện và phần lõi xếp lịch.
mod excel;
mod explain;
mod model;
mod scheduler;

use chrono::{Duration, Local, NaiveDate};
use model::{Absence, CellRef, Change, Data, Debt, LegacyWeek, Store, Week};
use scheduler::{iso, month_batch, month_of, parse_date, parse_monday, people, schedule_month, MonthStat, Stat};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

const DAY_NAMES: [&str; 7] = ["Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7", "CN"];

#[derive(Serialize)]
struct View {
    data: Data,
    stats: Vec<Stat>,
    monthly: Vec<MonthStat>,
    holiday_ledger: scheduler::HolidayLedger,
    side: Vec<scheduler::SideRow>,
    next_monday: String,
    /// Các tuần (Thứ 2) sẽ được xếp ở lần bấm "Xếp tháng" kế tiếp.
    next_batch: Vec<String>,
    info: String,
}

fn next_monday(data: &Data) -> NaiveDate {
    data.weeks
        .last()
        .and_then(|w| parse_date(&w.monday).ok())
        .map(|d| d + Duration::days(7))
        .or_else(|| parse_date(&data.anchor).ok())
        .unwrap_or_else(|| Local::now().date_naive())
}

fn view(data: &Data, info: String) -> View {
    let next = next_monday(data);
    View {
        data: data.clone(),
        stats: scheduler::stats(data),
        monthly: scheduler::monthly_stats(data),
        holiday_ledger: scheduler::holiday_ledger(data),
        side: scheduler::side_ledger(data),
        next_monday: iso(next),
        next_batch: month_batch(next).into_iter().map(iso).collect(),
        info,
    }
}

/// Áp một thay đổi lên bản sao, chỉ ghi nhận khi mọi bước (kể cả lưu đĩa) thành công.
fn mutate(store: &Store, f: impl FnOnce(&mut Data) -> Result<String, String>) -> Result<View, String> {
    let mut guard = store.data.lock().map_err(|e| e.to_string())?;
    let mut draft = guard.clone();
    let info = f(&mut draft)?;
    store.save(&draft)?;
    *guard = draft;
    Ok(view(&guard, info))
}

fn cell<'a>(data: &'a mut Data, c: &CellRef) -> Result<&'a mut String, String> {
    let week = data.weeks.iter_mut().find(|w| w.monday == c.monday).ok_or("Không tìm thấy tuần.")?;
    match c.role.as_str() {
        "main" => week.main.get_mut(c.day),
        "sub" => week.sub.get_mut(c.day).and_then(|pair| pair.get_mut(c.idx)),
        _ => None,
    }
    .ok_or_else(|| "Ô trực không hợp lệ.".to_string())
}

fn cell_label(c: &CellRef) -> String {
    let date = parse_date(&c.monday).map(|m| (m + Duration::days(c.day as i64)).format("%d.%m").to_string()).unwrap_or_default();
    let role = if c.role == "main" { "Lịch phòng" } else { "Phụ" };
    format!("{role}, {} {date}", DAY_NAMES.get(c.day).copied().unwrap_or("?"))
}

fn check_day(data: &Data, c: &CellRef) -> Result<(), String> {
    let week = data.weeks.iter().find(|w| w.monday == c.monday).ok_or("Không tìm thấy tuần.")?;
    let crew: Vec<&String> = std::iter::once(&week.main[c.day]).chain(week.sub[c.day].iter()).collect();
    if let Some(twice) = crew.iter().enumerate().find(|(i, p)| crew[..*i].contains(p)).map(|(_, p)| *p) {
        return Err(format!("Sau khi đổi, {twice} bị xếp hai ca trong cùng một ngày ({}).", cell_label(c)));
    }
    if !scheduler::mix_ok(data, &crew) {
        return Err(format!("Sau khi đổi, ca {} chỉ còn toàn cán bộ cần hỗ trợ. Mỗi ngày phải có ít nhất một người tự chủ tốt.", cell_label(c)));
    }
    Ok(())
}

fn log_change(data: &mut Data, desc: String, note: String, cells: Vec<CellRef>) {
    let id = data.changes.iter().map(|c| c.id).max().unwrap_or(0) + 1;
    data.changes.push(Change { id, at: Local::now().format("%Y-%m-%d %H:%M").to_string(), desc, note: note.trim().to_string(), cells });
}

#[tauri::command]
fn get_state(store: State<Store>) -> Result<View, String> {
    let guard = store.data.lock().map_err(|e| e.to_string())?;
    Ok(view(&guard, String::new()))
}

/// Xếp liền các tuần còn lại của tháng kế tiếp (tháng tính theo ngày Thứ 2 của tuần).
#[tauri::command]
fn generate_month(store: State<Store>) -> Result<View, String> {
    mutate(&store, |data| {
        let batch = month_batch(next_monday(data));
        let weeks = schedule_month(data, batch[0], batch.len(), 0)?;
        data.weeks.extend(weeks);
        Ok(format!("Đã xếp {} tuần của tháng {}.", batch.len(), batch[0].format("%m/%Y")))
    })
}

/// Gỡ các tuần do ứng dụng xếp thuộc tháng cuối cùng, kèm nhật ký đổi ca của chúng.
fn pop_last_month(data: &mut Data) -> Result<Vec<Week>, String> {
    let last = data.weeks.last().ok_or("Chưa có tuần nào.")?;
    if last.legacy {
        return Err("Tuần kế thừa từ lịch cũ không xếp lại hay xoá được.".into());
    }
    let month = month_of(&last.monday).to_string();
    let keep = data.weeks.iter().rposition(|w| w.legacy || month_of(&w.monday) != month).map_or(0, |i| i + 1);
    let removed = data.weeks.split_off(keep);
    forget_weeks(data, &removed);
    Ok(removed)
}

/// Gỡ các tuần do ứng dụng xếp kể từ `monday` trở đi, kèm nhật ký đổi ca của chúng.
fn cut_from(data: &mut Data, monday: &str) -> Result<Vec<Week>, String> {
    let i = data.weeks.iter().position(|w| w.monday == monday).ok_or("Không tìm thấy tuần.")?;
    if data.weeks[i..].iter().any(|w| w.legacy) {
        return Err("Tuần kế thừa từ lịch cũ không xếp lại được.".into());
    }
    let removed = data.weeks.split_off(i);
    forget_weeks(data, &removed);
    Ok(removed)
}

/// Bỏ nhật ký đổi ca và các khoản nợ ca gắn với những tuần vừa gỡ khỏi lịch.
fn forget_weeks(data: &mut Data, removed: &[Week]) {
    let gone = |c: &CellRef| removed.iter().any(|w| w.monday == c.monday);
    data.changes.retain(|c| !c.cells.iter().any(gone));
    // Ca được trực thay không còn thì khoản nợ cũng không còn.
    data.debts.retain(|d| !gone(&d.cell));
    // Ca dùng để trả bị xếp lại thì khoản nợ mở lại.
    for d in data.debts.iter_mut().filter(|d| d.paid_cell.as_ref().is_some_and(gone)) {
        d.paid = None;
        d.paid_cell = None;
    }
}

/// Xếp lại đúng những tuần vừa gỡ, theo từng đợt tháng, giữ ghi chú của tuần.
fn refill(data: &mut Data, removed: Vec<Week>) -> Result<(), String> {
    let mut done = 0;
    while done < removed.len() {
        let first = parse_monday(&removed[done].monday)?;
        let count = month_batch(first).len().min(removed.len() - done);
        let mut weeks = schedule_month(data, first, count, removed[done].attempt + 1)?;
        for (new, old) in weeks.iter_mut().zip(&removed[done..]) {
            new.note = old.note.clone();
        }
        data.weeks.extend(weeks);
        done += count;
    }
    Ok(())
}

/// Xếp lại từ một tuần trở đi; các tuần trước đó (đã trực) giữ nguyên.
#[tauri::command]
fn reschedule_from(store: State<Store>, monday: String) -> Result<View, String> {
    mutate(&store, |data| {
        let removed = cut_from(data, &monday)?;
        let count = removed.len();
        refill(data, removed)?;
        Ok(format!("Đã xếp lại {count} tuần, các tuần trước đó giữ nguyên."))
    })
}

#[tauri::command]
fn delete_last(store: State<Store>) -> Result<View, String> {
    mutate(&store, |data| {
        let removed = pop_last_month(data)?;
        Ok(format!("Đã xoá {} tuần.", removed.len()))
    })
}

#[tauri::command]
fn swap_cells(store: State<Store>, a: CellRef, b: CellRef, note: String) -> Result<View, String> {
    mutate(&store, |data| {
        let (name_a, name_b) = (cell(data, &a)?.clone(), cell(data, &b)?.clone());
        if a == b || name_a == name_b {
            return Err("Hãy chọn hai ô của hai người khác nhau.".into());
        }
        *cell(data, &a)? = name_b.clone();
        *cell(data, &b)? = name_a.clone();
        check_day(data, &a)?;
        check_day(data, &b)?;
        let desc = format!("Đổi ca: {name_a} ({}) ↔ {name_b} ({})", cell_label(&a), cell_label(&b));
        log_change(data, desc, note, vec![a, b]);
        Ok(String::new())
    })
}

/// Đổi người trực của một ô, có kiểm tra trùng ngày. Trả về tên người cũ.
fn put(data: &mut Data, target: &CellRef, name: &str) -> Result<String, String> {
    if !people(data).iter().any(|p| p == name) {
        return Err(format!("{name} không có trong danh sách cán bộ."));
    }
    let old = cell(data, target)?.clone();
    if old == name {
        return Err("Người thay phải khác người đang trực.".into());
    }
    *cell(data, target)? = name.to_string();
    check_day(data, target)?;
    Ok(old)
}

/// Thay người trực một ca. `owe` = người được thay sẽ trực trả sau, app ghi nợ để nhắc.
#[tauri::command]
fn replace_cell(store: State<Store>, target: CellRef, name: String, note: String, owe: bool) -> Result<View, String> {
    mutate(&store, |data| {
        let old = put(data, &target, &name)?;
        let tail = if owe { format!("; {old} sẽ trực trả") } else { String::new() };
        let desc = format!("Trực thay: {name} trực thay {old} ({}){tail}", cell_label(&target));
        if owe {
            let id = data.debts.iter().map(|d| d.id).max().unwrap_or(0) + 1;
            data.debts.push(Debt { id, debtor: old, creditor: name, cell: target.clone(), at: Local::now().format("%Y-%m-%d %H:%M").to_string(), paid_cell: None, paid: None });
        }
        log_change(data, desc, note, vec![target]);
        Ok(String::new())
    })
}

/// Chốt một khoản nợ ca: người nợ nhận ca `target` của người đã trực thay, hoặc
/// (không có `target`) hai người đã tự thu xếp.
#[tauri::command]
fn settle_debt(store: State<Store>, id: u64, target: Option<CellRef>, note: String) -> Result<View, String> {
    mutate(&store, |data| {
        let debt = data.debts.iter().find(|d| d.id == id && d.paid.is_none()).cloned().ok_or("Không tìm thấy khoản trực trả này.")?;
        let paid = match &target {
            Some(t) => {
                if cell(data, t)?.as_str() != debt.creditor {
                    return Err(format!("Ca được chọn không phải ca của {}.", debt.creditor));
                }
                put(data, t, &debt.debtor)?;
                let desc = format!("Trực trả: {} trực trả {} ({}), trả cho ca {}", debt.debtor, debt.creditor, cell_label(t), cell_label(&debt.cell));
                log_change(data, desc, note, vec![t.clone()]);
                format!("Đã trả bằng ca {}", cell_label(t))
            }
            None => "Hai người đã tự thu xếp".to_string(),
        };
        let d = data.debts.iter_mut().find(|d| d.id == id).ok_or("Không tìm thấy khoản trực trả này.")?;
        d.paid = Some(paid);
        d.paid_cell = target;
        Ok("Đã ghi nhận trực trả.".into())
    })
}

/// Giải thích vì sao người trong ô này được xếp trực.
#[tauri::command]
fn explain_cell(store: State<Store>, target: CellRef) -> Result<explain::Explain, String> {
    let guard = store.data.lock().map_err(|e| e.to_string())?;
    explain::explain(&guard, &target)
}

#[tauri::command]
fn set_week_note(store: State<Store>, monday: String, note: String) -> Result<View, String> {
    mutate(&store, |data| {
        let week = data.weeks.iter_mut().find(|w| w.monday == monday).ok_or("Không tìm thấy tuần.")?;
        week.note = note.trim().to_string();
        Ok(String::new())
    })
}

#[tauri::command]
fn set_staff(store: State<Store>, ring: Vec<String>, sub_only: Vec<String>, needs_support: Vec<String>, service: Vec<ServiceInput>, relief: Vec<ReliefInput>, from: Option<String>) -> Result<View, String> {
    mutate(&store, |data| {
        let clean = |v: Vec<String>| v.into_iter().map(|p| p.trim().to_string()).collect::<Vec<_>>();
        // `from` là một tuần đã xếp: áp dụng từ đó và xếp lại các tuần từ đó trở đi.
        let (monday, removed) = match from {
            Some(m) => (parse_monday(&m)?, cut_from(data, &m)?),
            None => (next_monday(data), vec![]),
        };
        scheduler::apply_staff(data, clean(ring), clean(sub_only), monday)?;
        let staff = scheduler::people(data);
        data.needs_support = clean(needs_support).into_iter().filter(|p| staff.contains(p)).collect();
        // Giảm định mức có hiệu lực từ tuần `monday`; các tuần trước đó giữ mức cũ.
        let mut wanted = std::collections::BTreeMap::new();
        for r in relief {
            if !(0.0..=50.0).contains(&r.percent) {
                return Err(format!("{}: mức giảm phải từ 0 đến 50%.", r.name));
            }
            if staff.contains(&r.name) && r.percent > 0.0 {
                wanted.insert(r.name, r.percent);
            }
        }
        scheduler::apply_relief(data, &wanted, monday);
        // Ngày bắt đầu, ngày kết thúc: người rời đơn vị vẫn ở lại danh sách.
        let mut kept = std::collections::BTreeMap::new();
        for s in service {
            let date = |d: Option<String>| d.filter(|x| !x.trim().is_empty()).map(|x| parse_date(&x).map(iso)).transpose();
            let (start, end) = (date(s.start)?, date(s.end)?);
            if !staff.contains(&s.name) || (start.is_none() && end.is_none()) {
                continue;
            }
            if let (Some(a), Some(b)) = (&start, &end) {
                if a > b {
                    return Err(format!("{}: ngày bắt đầu phải trước ngày kết thúc.", s.name));
                }
            }
            let listed = data.service.get(&s.name).and_then(|old| old.listed.clone()).or_else(|| start.as_ref().map(|_| iso(monday)));
            kept.insert(s.name, model::Service { start, end, listed });
        }
        data.service = kept;
        let count = removed.len();
        refill(data, removed)?;
        let redo = if count > 0 { format!(" Đã xếp lại {count} tuần từ đó trở đi.") } else { String::new() };
        Ok(format!("Danh sách mới áp dụng từ tuần {}.{redo}", monday.format("%d.%m.%Y")))
    })
}

#[tauri::command]
fn set_sub_periods(store: State<Store>, periods: Vec<model::SubPeriod>) -> Result<View, String> {
    mutate(&store, |data| {
        for p in &periods {
            let from = parse_date(&p.from)?;
            if !p.to.trim().is_empty() && from > parse_date(&p.to)? {
                return Err("Ngày bắt đầu phải trước ngày kết thúc.".into());
            }
            if !(1..=2).contains(&p.count) {
                return Err("Số người trực phụ là 1 hoặc 2.".into());
            }
        }
        // Giai đoạn bắt đầu sau được ưu tiên, nên giữ thứ tự theo ngày bắt đầu.
        data.sub_periods = periods;
        data.sub_periods.sort_by(|a, b| a.from.cmp(&b.from));
        Ok("Đã lưu số người trực phụ. Tuần nào đã xếp thì mở tuần đó và bấm “Xếp lại từ tuần này”.".into())
    })
}

#[tauri::command]
fn add_boost(store: State<Store>, boost: model::Boost) -> Result<View, String> {
    mutate(&store, |data| {
        if parse_date(&boost.from)? > parse_date(&boost.to)? {
            return Err("Ngày bắt đầu phải trước ngày kết thúc.".into());
        }
        if !(0.0..=100.0).contains(&boost.percent) || (boost.percent == 0.0 && boost.count < 3) {
            return Err("Hãy nhập tỷ lệ từ 1 đến 100%, hoặc số người trực mỗi ngày từ 3 trở lên.".into());
        }
        data.boosts.push(boost);
        data.boosts.sort_by(|a, b| a.from.cmp(&b.from));
        Ok("Đã ghi đợt trực tăng cường. Tuần nào đã xếp thì mở tuần đó và bấm “Xếp lại từ tuần này”.".into())
    })
}

#[tauri::command]
fn remove_boost(store: State<Store>, index: usize) -> Result<View, String> {
    mutate(&store, |data| {
        if index >= data.boosts.len() {
            return Err("Không tìm thấy đợt trực tăng cường.".into());
        }
        data.boosts.remove(index);
        Ok(String::new())
    })
}

#[tauri::command]
fn add_absence(store: State<Store>, absence: Absence) -> Result<View, String> {
    mutate(&store, |data| {
        if !people(data).contains(&absence.name) {
            return Err("Hãy chọn cán bộ.".into());
        }
        if parse_date(&absence.from)? > parse_date(&absence.to)? {
            return Err("Ngày bắt đầu phải trước ngày kết thúc.".into());
        }
        data.absences.push(absence);
        data.absences.sort_by(|a, b| a.from.cmp(&b.from));
        Ok(String::new())
    })
}

#[tauri::command]
fn remove_absence(store: State<Store>, index: usize) -> Result<View, String> {
    mutate(&store, |data| {
        if index >= data.absences.len() {
            return Err("Không tìm thấy mục nghỉ.".into());
        }
        data.absences.remove(index);
        Ok(String::new())
    })
}

#[derive(Deserialize)]
struct ServiceInput {
    name: String,
    #[serde(default)]
    start: Option<String>,
    #[serde(default)]
    end: Option<String>,
}

#[derive(Deserialize)]
struct ReliefInput {
    name: String,
    percent: f64,
}

#[derive(Deserialize)]
struct HolidayInput {
    date: String,
    #[serde(default)]
    name: String,
    /// Lễ dài (ví dụ Tết) hay lễ ngắn.
    #[serde(default)]
    long: bool,
}

#[tauri::command]
fn set_settings(store: State<Store>, weekend_weight: f64, holiday_weight: f64, inherit_pct: f64, holidays: Vec<HolidayInput>, main_order: String) -> Result<View, String> {
    mutate(&store, |data| {
        if !(1.0..=5.0).contains(&weekend_weight) || !(1.0..=5.0).contains(&holiday_weight) {
            return Err("Hệ số phải từ 1 đến 5.".into());
        }
        if !(0.0..=100.0).contains(&inherit_pct) {
            return Err("Mức kế thừa phải từ 0 đến 100%.".into());
        }
        let mut names = std::collections::BTreeMap::new();
        for h in &holidays {
            let date = iso(parse_date(&h.date)?);
            let name = h.name.trim();
            names.insert(date, if name.is_empty() { "Ngày lễ khác".to_string() } else { name.to_string() });
        }
        let days: Vec<String> = names.keys().cloned().collect();
        data.holiday_long = holidays.iter().filter(|h| h.long).map(|h| parse_date(&h.date).map(iso)).collect::<Result<Vec<_>, _>>()?;
        data.holiday_long.retain(|d| days.contains(d));
        data.holiday_long.sort();
        data.holiday_long.dedup();
        data.holiday_names = names;
        data.weekend_weight = weekend_weight;
        data.holiday_weight = holiday_weight;
        data.inherit_pct = inherit_pct;
        data.holidays = days;
        if main_order != "classic" && main_order != "spread" {
            return Err("Thứ tự xoay vòng không hợp lệ.".into());
        }
        if main_order != data.main_order {
            // Căn lại vòng theo thứ tự mới, áp dụng cho các tuần chưa xếp.
            data.main_order = main_order;
            let monday = next_monday(data);
            scheduler::apply_staff(data, data.ring.clone(), data.sub_only.clone(), monday)?;
            return Ok(format!("Đã lưu. Thứ tự xoay vòng mới áp dụng từ tuần {}.", monday.format("%d.%m.%Y")));
        }
        Ok("Đã lưu cài đặt.".into())
    })
}

fn check_legacy_week(w: &LegacyWeek) -> Result<(), String> {
    parse_monday(&w.thu2)?;
    if w.chinh.len() != 7 || w.phu.len() != 7 || w.phu.iter().any(|p| p.len() != 2) {
        return Err(format!("Tuần {} không đủ 7 ngày hoặc thiếu người trực phụ.", w.thu2));
    }
    Ok(())
}

/// Nhập lịch cũ (định dạng `lich-su.json` của bản Python) làm dữ liệu kế thừa.
#[tauri::command]
async fn import_legacy(app: AppHandle, store: State<'_, Store>) -> Result<View, String> {
    let Some(file) = app.dialog().file().add_filter("JSON", &["json"]).blocking_pick_file() else {
        return get_state(store);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let weeks: Vec<LegacyWeek> = serde_json::from_str(&text).map_err(|e| format!("Tệp không đúng định dạng lịch cũ: {e}"))?;
    weeks.iter().try_for_each(check_legacy_week)?;
    mutate(&store, |data| {
        let (mut added, mut skipped) = (0, 0);
        for w in weeks {
            match data.weeks.iter().position(|x| x.monday == w.thu2) {
                Some(i) if !data.weeks[i].legacy => skipped += 1,
                Some(i) => {
                    let note = std::mem::take(&mut data.weeks[i].note);
                    data.weeks[i] = Week { note, ..Week::from(w) };
                    added += 1;
                }
                None => {
                    data.weeks.push(Week::from(w));
                    added += 1;
                }
            }
        }
        data.weeks.sort_by(|a, b| a.monday.cmp(&b.monday));
        Ok(format!("Đã nhập {added} tuần lịch cũ, bỏ qua {skipped} tuần đã xếp bằng ứng dụng."))
    })
}

/// Sao lưu: ghi toàn bộ dữ liệu (lịch, cán bộ, cài đặt, nhật ký) ra một tệp do người dùng chọn.
#[tauri::command]
async fn backup_data(app: AppHandle, store: State<'_, Store>, name: String) -> Result<String, String> {
    let data = store.data.lock().map_err(|e| e.to_string())?.clone();
    let Some(file) = app.dialog().file().add_filter("Bản sao lưu", &["json"]).set_file_name(name).blocking_save_file() else {
        return Ok(String::new());
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("Không ghi được tệp sao lưu: {e}"))?;
    Ok(path.display().to_string())
}

/// Đọc một bản sao lưu và kiểm tra nó đúng là dữ liệu của ứng dụng.
fn parse_backup(text: &str) -> Result<Data, String> {
    let data: Data = serde_json::from_str(text).map_err(|e| format!("Tệp không phải bản sao lưu của ứng dụng: {e}"))?;
    if data.weeks.is_empty() || data.ring.len() < 7 {
        return Err("Tệp không phải bản sao lưu của ứng dụng (thiếu lịch hoặc danh sách cán bộ).".into());
    }
    for w in &data.weeks {
        parse_date(&w.monday)?;
        if w.main.len() != 7 || w.sub.len() != 7 {
            return Err(format!("Bản sao lưu bị hỏng ở tuần {}.", w.monday));
        }
    }
    Ok(data)
}

/// Khôi phục: thay toàn bộ dữ liệu bằng một bản sao lưu. Dữ liệu ngay trước đó vẫn được giữ ở
/// `data.bak.json` như mọi lần ghi.
#[tauri::command]
async fn restore_data(app: AppHandle, store: State<'_, Store>) -> Result<View, String> {
    let Some(file) = app.dialog().file().add_filter("Bản sao lưu", &["json"]).blocking_pick_file() else {
        return get_state(store);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let restored = parse_backup(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?)?;
    mutate(&store, |data| {
        let weeks = restored.weeks.len();
        *data = restored;
        Ok(format!("Đã khôi phục dữ liệu từ bản sao lưu ({weeks} tuần lịch)."))
    })
}

/// Mở hộp thoại in của hệ điều hành cho trang đang hiển thị (giao diện đã dựng sẵn bản in).
#[tauri::command]
fn print_page(window: tauri::WebviewWindow) -> Result<(), String> {
    window.print().map_err(|e| format!("Không mở được hộp thoại in: {e}"))
}

#[tauri::command]
async fn export_excel(app: AppHandle, store: State<'_, Store>, mondays: Vec<String>) -> Result<String, String> {
    let data = store.data.lock().map_err(|e| e.to_string())?.clone();
    let name = match mondays.as_slice() {
        [one] => format!("lich-truc-{one}.xlsx"),
        _ => "lich-truc.xlsx".to_string(),
    };
    let Some(file) = app.dialog().file().add_filter("Excel", &["xlsx"]).set_file_name(name).blocking_save_file() else {
        return Ok(String::new());
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    excel::export(&data, &mondays, &path)?;
    Ok(path.display().to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(Store::open(dir.join("data.json"))?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state, generate_month, reschedule_from, delete_last, swap_cells, replace_cell, settle_debt, explain_cell,
            set_week_note, set_staff, add_absence, remove_absence, add_boost, remove_boost, set_sub_periods, print_page, backup_data, restore_data, set_settings, import_legacy,
            export_excel
        ])
        .run(tauri::generate_context!())
        .expect("không khởi động được ứng dụng");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scheduled(months: usize) -> Data {
        let mut data = Data::seed();
        for _ in 0..months {
            let batch = month_batch(next_monday(&data));
            let weeks = schedule_month(&data, batch[0], batch.len(), 0).unwrap();
            data.weeks.extend(weeks);
        }
        data
    }

    #[test]
    fn staff_change_mid_month_keeps_earlier_weeks() {
        let mut data = scheduled(2); // tuần 28.12 và bốn tuần tháng 01
        let before = data.weeks.clone();
        log_change(&mut data, "đổi thử".into(), String::new(), vec![CellRef { monday: "2027-01-25".into(), day: 0, role: "main".into(), idx: 0 }]);
        log_change(&mut data, "đổi cũ".into(), String::new(), vec![CellRef { monday: "2027-01-04".into(), day: 0, role: "main".into(), idx: 0 }]);

        // Dũng chuyển đi, An về từ tuần 18.01.
        let from = "2027-01-18";
        let removed = cut_from(&mut data, from).unwrap();
        assert_eq!(removed.len(), 2);
        let mut ring: Vec<String> = data.ring.iter().filter(|p| *p != "Dũng").cloned().collect();
        ring.push("An".into());
        scheduler::apply_staff(&mut data, ring, vec![], parse_monday(from).unwrap()).unwrap();
        refill(&mut data, removed).unwrap();

        assert_eq!(data.weeks.len(), before.len());
        for (new, old) in data.weeks.iter().zip(&before) {
            assert_eq!(new.monday, old.monday);
            if new.monday.as_str() < from {
                assert_eq!((&new.main, &new.sub), (&old.main, &old.sub), "tuần {} phải giữ nguyên", new.monday);
            } else {
                let all: Vec<&String> = new.main.iter().chain(new.sub.iter().flatten()).collect();
                assert!(!all.iter().any(|p| *p == "Dũng"), "{new:?}");
            }
        }
        assert!(data.weeks.iter().rev().take(2).any(|w| w.main.iter().chain(w.sub.iter().flatten()).any(|p| p == "An")));
        // Nhật ký đổi ca của tuần bị xếp lại thì bỏ, của tuần giữ nguyên thì còn.
        assert_eq!(data.changes.iter().map(|c| c.desc.as_str()).collect::<Vec<_>>(), ["đổi cũ"]);
    }

    #[test]
    fn cover_creates_debt_and_reschedule_reopens_or_drops_it() {
        let mut data = scheduled(2);
        let covered = CellRef { monday: "2027-01-04".into(), day: 0, role: "main".into(), idx: 0 };
        let payback = CellRef { monday: "2027-01-25".into(), day: 0, role: "main".into(), idx: 0 };
        let debtor = data.weeks[13].main[0].clone();
        let creditor = data.ring.iter().find(|p| **p != debtor && !data.weeks[13].sub[0].contains(p)).unwrap().clone();
        assert_eq!(put(&mut data, &covered, &creditor).unwrap(), debtor);
        data.debts.push(Debt { id: 1, debtor: debtor.clone(), creditor, cell: covered.clone(), at: String::new(), paid_cell: Some(payback), paid: Some("đã trả".into()) });

        // Trùng ngày thì không cho thay.
        let clash = data.weeks[13].sub[1][0].clone();
        assert!(put(&mut data, &CellRef { day: 1, ..covered.clone() }, &clash).is_err());

        // Xếp lại tuần chứa ca trả: khoản nợ mở lại.
        let removed = cut_from(&mut data, "2027-01-25").unwrap();
        refill(&mut data, removed).unwrap();
        assert!(data.debts[0].paid.is_none() && data.debts[0].paid_cell.is_none());
        // Xếp lại tuần chứa ca được trực thay: khoản nợ không còn.
        let removed = cut_from(&mut data, "2027-01-04").unwrap();
        refill(&mut data, removed).unwrap();
        assert!(data.debts.is_empty());
    }

    #[test]
    fn relief_survives_deleting_and_rescheduling_weeks() {
        // Lưu mức giảm khi tháng 01 đã xếp, áp dụng từ tuần 28.12 và xếp lại từ đó.
        let mut data = scheduled(2);
        let wanted = std::collections::BTreeMap::from([("Vinh".to_string(), 20.0)]);
        let removed = cut_from(&mut data, "2026-12-28").unwrap();
        scheduler::apply_relief(&mut data, &wanted, parse_monday("2026-12-28").unwrap());
        refill(&mut data, removed).unwrap();
        // Xoá đợt cuối rồi xếp lại, thêm hai tháng nữa: mức giảm vẫn có tác dụng trên mọi tuần.
        pop_last_month(&mut data).unwrap();
        for _ in 0..3 {
            let batch = month_batch(next_monday(&data));
            let weeks = schedule_month(&data, batch[0], batch.len(), 0).unwrap();
            data.weeks.extend(weeks);
        }
        assert!(!data.bonus.contains_key("Vinh"), "mức giảm không được để lại khoản bù trừ nào trong điểm khởi đầu");
        let earned = scheduler::raw_points(&data, None).1;
        let others: Vec<f64> = people(&data).iter().filter(|p| !["Vinh", "Giang", "Hải"].contains(&p.as_str())).map(|p| earned[p]).collect();
        let mean = others.iter().sum::<f64>() / others.len() as f64;
        let ratio = earned["Vinh"] / mean;
        println!("Vinh {} điểm, người khác trung bình {mean:.1} điểm, tỷ lệ {ratio:.2}", earned["Vinh"]);
        assert!((0.72..=0.88).contains(&ratio), "tỷ lệ {ratio}");
    }

    #[test]
    fn legacy_weeks_cannot_be_rescheduled() {
        let mut data = scheduled(1);
        assert!(cut_from(&mut data, "2026-12-21").is_err());
        assert_eq!(data.weeks.len(), 13);
    }

    #[test]
    fn backup_round_trips_and_rejects_other_files() {
        let data = scheduled(1);
        let back = parse_backup(&serde_json::to_string_pretty(&data).unwrap()).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&data).unwrap());
        // Tệp lịch cũ (một mảng) và tệp JSON lạ đều bị từ chối, không làm mất dữ liệu.
        assert!(parse_backup("[]").is_err());
        assert!(parse_backup("{}").is_err());
        assert!(parse_backup("không phải json").is_err());
    }

    #[test]
    fn bundled_default_data_is_valid_and_can_be_scheduled() {
        // Kiểm thử luôn dùng dữ liệu mẫu trong kho mã, kể cả khi máy có tệp dữ liệu riêng.
        let data = Data::bundled();
        assert!(!data.weeks.is_empty() && data.ring.len() >= 7, "bản đi kèm phải có lịch cũ và danh sách cán bộ");
        assert!(parse_backup(&serde_json::to_string(&data).unwrap()).is_ok());
        // Xếp tiếp được tháng kế tiếp từ dữ liệu đi kèm.
        let mut next = data.clone();
        let batch = month_batch(next_monday(&next));
        let weeks = schedule_month(&next, batch[0], batch.len(), 0).unwrap();
        next.weeks.extend(weeks);
        assert!(next.weeks.len() > data.weeks.len());
    }
}
