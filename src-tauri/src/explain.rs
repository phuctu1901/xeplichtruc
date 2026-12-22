//! Giải thích vì sao một người được xếp vào một ô trực, bằng các con số thuật toán đã dùng.
use crate::model::{CellRef, Data};
use crate::scheduler::{absent, balances, day_kind, free_weekend, holiday_counts, month_of, monthly_stats, out_of_service, parse_date, people, relief_at, ring_row, turn_row, week_weights, DayKind};
use chrono::{Duration, NaiveDate};
use serde::Serialize;

const DAY_NAMES: [&str; 7] = ["Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7", "CN"];

#[derive(Serialize)]
pub struct Explain {
    pub title: String,
    pub lines: Vec<String>,
}

/// Số kiểu Việt: bỏ ".0", dùng dấu phẩy thập phân.
fn num(v: f64) -> String {
    let v = (v * 10.0).round() / 10.0;
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}").replace('.', ",") }
}

fn day_label(date: NaiveDate, d: usize) -> String {
    format!("{} {}", DAY_NAMES[d], date.format("%d.%m"))
}

/// Vì sao một người vắng ngày `d`, viết gọn để ghép vào câu giải thích.
fn away_reason(data: &Data, name: &str, d: NaiveDate) -> String {
    let covering = data.absences.iter().find(|a| a.name == name && matches!((parse_date(&a.from), parse_date(&a.to)), (Ok(f), Ok(t)) if f <= d && d <= t));
    match covering {
        Some(a) => {
            let what = match a.kind.as_str() {
                "study" => "đi học",
                "mission" => "đi công tác",
                _ => "nghỉ phép",
            };
            format!("{what} đến {}", parse_date(&a.to).map_or(a.to.clone(), |t| t.format("%d.%m.%Y").to_string()))
        }
        None if out_of_service(data, name, d) => "ngoài thời gian tham gia trực".to_string(),
        None => "không còn trong vòng trực chính".to_string(),
    }
}

/// Mọi ca của một người trong toàn bộ lịch: (ngày, là ca chính).
fn shifts_of(data: &Data, name: &str) -> Vec<(NaiveDate, bool)> {
    let mut out = Vec::new();
    for w in &data.weeks {
        let Ok(monday) = parse_date(&w.monday) else { continue };
        for d in 0..7 {
            let date = monday + Duration::days(d as i64);
            if w.main[d] == name {
                out.push((date, true));
            }
            if w.sub[d].iter().any(|p| p == name) {
                out.push((date, false));
            }
        }
    }
    out.sort();
    out
}

pub fn explain(data: &Data, c: &CellRef) -> Result<Explain, String> {
    let week = data.weeks.iter().find(|w| w.monday == c.monday).ok_or("Không tìm thấy tuần.")?;
    let is_main = c.role == "main";
    let name = if is_main { week.main.get(c.day) } else { week.sub.get(c.day).and_then(|p| p.get(c.idx)) }
        .ok_or("Ô trực không hợp lệ.")?
        .clone();
    let monday = parse_date(&c.monday)?;
    let date = monday + Duration::days(c.day as i64);
    let role = if is_main { "Lịch phòng" } else { "Phụ" };
    let mut lines = Vec::new();
    if !data.needs_support.is_empty() && !week.legacy {
        let crew: Vec<&String> = std::iter::once(&week.main[c.day]).chain(week.sub[c.day].iter()).collect();
        let weak = crew.iter().filter(|p| data.needs_support.contains(p)).count();
        lines.push(format!(
            "Năng lực: ngày này có {} người tự chủ tốt và {weak} người cần hỗ trợ. Ngày nào cũng phải có ít nhất một người tự chủ tốt.",
            crew.len() - weak
        ));
    }
    let relief = relief_at(data, &name, monday);
    if relief > 0.0 && !week.legacy {
        lines.push(format!(
            "Người này được chỉ huy giảm {}% định mức trực vì làm việc nặng nhọc: phần mềm xếp sao cho tổng điểm trực của họ thấp hơn mọi người khoảng chừng đó.",
            num(relief)
        ));
    }
    if c.role != "main" && c.idx >= crate::scheduler::base_subs(data, date) {
        lines.push(format!(
            "Đây là ca trực tăng cường: trong đợt này ngày hôm đó có {} người cùng trực. Ca tăng cường tính điểm như ca thường và được ghi vào sổ phụ.",
            week.sub[c.day].len() + 1
        ));
    }

    let weight = week_weights(data, monday)[c.day];
    lines.push(match day_kind(data, date) {
        DayKind::Normal => "Ngày thường: ca này tính 1 điểm.".to_string(),
        DayKind::Weekend => format!("Cuối tuần: ca này tính {} điểm.", num(weight)),
        DayKind::Holiday => format!(
            "Ngày lễ ({}): ca này tính {} điểm.",
            data.holiday_names.get(&crate::scheduler::iso(date)).map_or("ngày lễ", |s| s.as_str()),
            num(weight)
        ),
    });

    // Nguồn gốc của ô: chỉnh tay, lịch cũ, vòng xoay hay thuật toán.
    let edits: Vec<String> = data
        .changes
        .iter()
        .filter(|ch| ch.cells.contains(c))
        .map(|ch| if ch.note.is_empty() { ch.desc.clone() } else { format!("{} — {}", ch.desc, ch.note) })
        .collect();
    if !edits.is_empty() {
        lines.push(format!("Ô này đã được chỉnh tay: {}.", edits.join("; ")));
    } else if week.legacy {
        lines.push("Tuần này kế thừa từ lịch cũ, do người xếp tay trước khi dùng ứng dụng.".to_string());
    } else if is_main {
        // Vòng hiện tại chỉ đúng từ mốc `anchor`; tuần xếp trước lần đổi danh sách gần nhất
        // thì coi như đúng vòng tại thời điểm đó.
        let in_current_ring = parse_date(&data.anchor).is_ok_and(|a| monday >= a);
        let expected = if week.turn.len() == 7 {
            week.turn[c.day].clone()
        } else if in_current_ring {
            ring_row(data, monday)[c.day].clone()
        } else {
            name.clone()
        };
        if expected == name {
            let prev = data.weeks.iter().find(|w| parse_date(&w.monday).is_ok_and(|m| m == monday - Duration::days(7)));
            // Lượt của tuần trước (không phải người thực trực), để ô đổi tay hay trực thay không làm sai lời giải thích.
            let prev_turn = prev.map(turn_row);
            let prev_day = prev_turn.and_then(|t| t.iter().position(|p| p == &name));
            // Chỉ nói "lùi sang" khi hai tuần đúng là hai bước liền nhau của chuỗi xoay vòng.
            let order = crate::scheduler::day_order(data);
            let step = |day: usize| order.iter().position(|&x| x == day);
            let follows = prev_day.is_some_and(|d| step(d).map(|j| j + 1) == step(c.day));
            // Người đứng trước ô này trong hàng tuần trước nay đã rời vòng: vì họ mà hàng dồn lên.
            let left: Vec<String> = prev_turn
                .filter(|_| week.turn.len() == 7 && data.main_order != "spread")
                .map(|t| t[..6].iter().enumerate().filter(|(i, p)| !week.turn.contains(p) && prev_day.is_none_or(|d| *i > d)).map(|(i, p)| format!("{p} ({})", away_reason(data, p, monday + Duration::days(i as i64 + 1)))).collect())
                .unwrap_or_default();
            let today = DAY_NAMES[c.day];
            lines.push(match prev_day {
                Some(d) if follows => format!("Trực chính theo vòng xoay tịnh tiến: tuần trước lượt của {name} là {}, tuần này lùi sang {today}.", DAY_NAMES[d]),
                Some(d) if !left.is_empty() && c.day > d + 1 => format!(
                    "Trực chính theo vòng xoay tịnh tiến: tuần trước lượt của {name} là {}. {} rời vòng trực chính, nên những người phía sau dồn lên: tuần này {name} trực {today} thay vì {}. Nhờ vậy không ai đang nghỉ lượt phải quay lại trực thay.",
                    DAY_NAMES[d],
                    left.join(", "),
                    DAY_NAMES[d + 1]
                ),
                Some(d) if prev.is_some_and(|w| w.legacy) => format!(
                    "Trực chính theo vòng xoay mới: tuần này đến lượt {name} ở {today}. Tuần trước lượt của {name} là {} theo lịch cũ (xếp tay), nên hai tuần này chưa nối đúng chuỗi; từ tuần sau {name} đi tiếp theo chuỗi.",
                    DAY_NAMES[d]
                ),
                Some(d) => format!(
                    "Trực chính theo vòng xoay: tuần này đến lượt {name} ở {today}. Lượt {} tuần trước của {name} không nối với lượt này (vòng vừa được căn lại).",
                    DAY_NAMES[d]
                ),
                None if !left.is_empty() && c.day > 0 => format!(
                    "Trực chính theo vòng xoay tịnh tiến: {name} là người kế tiếp trong danh sách nên tuần này vào vòng. {} rời vòng trực chính, hàng dồn lên, nên {name} vào thẳng {today} thay vì Thứ 2.",
                    left.join(", ")
                ),
                None => format!("Trực chính theo vòng xoay: tuần trước {name} đang nghỉ lượt, tuần này là người kế tiếp trong danh sách nên vào vòng ở {today}."),
            });
        } else {
            let reason = if absent(data, &expected, date) { format!("vì {expected} vắng ngày này ({})", away_reason(data, &expected, date)) } else { "theo dữ liệu đã lưu".to_string() };
            lines.push(format!("Theo vòng xoay, ô này là lượt của {expected}; {name} trực thay {reason}. {expected} chỉ lỡ một ngày trực chính nên vẫn giữ lượt; người thay là người đang nghỉ lượt tuần này và ít điểm nhất."));
        }
    } else {
        lines.push(format!(
            "Trực phụ do thuật toán xếp liền cho cả đợt {}, sao cho điểm cộng dồn của mọi người sát nhau nhất; không ai trực phụ trùng ngày mình trực chính.",
            period_text(monday)
        ));
        // Quân số nhiều hơn 7 thì mỗi tuần có người đến lượt nghỉ trực chính.
        let n = data.ring.iter().filter(|p| !crate::scheduler::absent(data, p, date)).count();
        if n > 7 && data.ring.contains(&name) && !week.main.contains(&name) {
            lines.push(format!(
                "Tuần này {name} đến lượt nghỉ trực chính: hiện có {n} người có mặt mà mỗi tuần chỉ 7 ca chính, nên mỗi tuần {} người nghỉ. Ca chính và ca phụ đều tính điểm như nhau, nên người nghỉ trực chính được xếp trực phụ nhiều hơn để điểm cộng dồn vẫn ngang mọi người.",
                n - 7
            ));
        }
    }

    // Trực cả Thứ 6 lẫn Chủ nhật là chủ ý, để người khác được nghỉ trọn ba ngày cuối tuần.
    let on = |d: usize| week.main[d] == name || week.sub[d].contains(&name);
    if !week.legacy && (c.day == 4 || c.day == 6) && on(4) && on(6) {
        let free = free_weekend(data, week);
        lines.push(format!(
            "Tuần này {name} trực cả Thứ 6 lẫn Chủ nhật. Đó là chủ ý: người trực Thứ 7 không trực được hai ngày sát bên, nên gộp Thứ 6 và Chủ nhật cho cùng một người thì có thêm người được nghỉ trọn Thứ 6 – Chủ nhật{}.",
            if free.is_empty() { String::new() } else { format!(" (tuần này: {})", free.join(", ")) }
        ));
    }

    let names = people(data);
    if names.contains(&name) {
        let month = month_of(&c.monday);
        if let Some(m) = monthly_stats(data).into_iter().find(|m| m.month == month) {
            let avg = m.rows.iter().map(|r| r.points).sum::<f64>() / m.rows.len().max(1) as f64;
            if let Some(r) = m.rows.iter().find(|r| r.name == name) {
                lines.push(format!(
                    "Trong đợt {}: {name} có {} ca chính và {} ca phụ, gồm {} ca cuối tuần, {} ca ngày lễ — {} điểm; trung bình mỗi người {} điểm.",
                    period_text(monday), r.main, r.sub, r.weekend, r.holiday, num(r.points), num(avg)
                ));
            }
        }
        if !week.legacy {
            // Số dư ngay trước đợt xếp của tháng này: căn cứ để chia ca ngày nghỉ.
            let month = month_of(&c.monday);
            let first = data.weeks.iter().find(|w| !w.legacy && month_of(&w.monday) == month).and_then(|w| parse_date(&w.monday).ok());
            if let Some(first) = first {
                let b = balances(data, &names, Some(first));
                let floor = b.values().copied().fold(f64::INFINITY, f64::min);
                let rank = b.values().filter(|v| **v < b[&name]).count() + 1;
                lines.push(format!(
                    "Trước khi xếp tháng này, số dư của {name} cao hơn người thấp nhất {} điểm (đứng thứ {rank}/{} tính từ thấp lên). Số dư càng thấp càng được ưu tiên nhận ca cuối tuần, ngày lễ.",
                    num(b[&name] - floor), names.len()
                ));
            }
        }
        if day_kind(data, date) == DayKind::Holiday && data.holiday_long.contains(&crate::scheduler::iso(date)) {
            let counts = holiday_counts(data, &names, None);
            let avg = counts.values().sum::<f64>() / names.len() as f64;
            lines.push(format!(
                "Đây là lễ dài. Ngoài điểm chung, ca này còn được đếm vào sổ lễ dài: tính đến hết lịch đã xếp, {name} có {} ca; trung bình mỗi người {}. Ca lễ dài được chia đều theo đầu người, không đổi lấy ca ngày thường.",
                num(counts[&name]),
                num(avg)
            ));
        }
    } else {
        lines.push(format!("{name} không còn trong danh sách cán bộ hiện tại nên không được tính điểm."));
    }

    let shifts = shifts_of(data, &name);
    let describe = |(d, main): &(NaiveDate, bool)| {
        let gap = (*d - date).num_days().abs();
        format!("{} {} (cách {gap} ngày)", if *main { "lịch phòng" } else { "phụ" }, day_label(*d, chrono::Datelike::weekday(d).num_days_from_monday() as usize))
    };
    let before = shifts.iter().rev().find(|(d, _)| *d < date).map(describe);
    let after = shifts.iter().find(|(d, _)| *d > date).map(describe);
    match (before, after) {
        (Some(b), Some(a)) => lines.push(format!("Ca liền trước: {b}. Ca liền sau: {a}.")),
        (Some(b), None) => lines.push(format!("Ca liền trước: {b}. Chưa có ca nào sau ca này.")),
        (None, Some(a)) => lines.push(format!("Đây là ca đầu tiên trong lịch. Ca liền sau: {a}.")),
        (None, None) => {}
    }

    Ok(Explain { title: format!("{name} — {role}, {}", day_label(date, c.day)), lines })
}

/// Đợt xếp lịch chứa tuần `monday`, viết thành khoảng ngày để không nhầm với tháng dương lịch.
fn period_text(monday: NaiveDate) -> String {
    let (from, to) = crate::scheduler::period_of(monday);
    format!("{} – {}", from.format("%d.%m.%Y"), to.format("%d.%m.%Y"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{month_batch, schedule_month};

    fn cell(monday: &str, day: usize, role: &str, idx: usize) -> CellRef {
        CellRef { monday: monday.into(), day, role: role.into(), idx }
    }

    #[test]
    fn explains_rotation_holiday_and_legacy() {
        let mut data = Data::seed();
        let batch = month_batch(parse_date("2026-12-28").unwrap());
        let weeks = schedule_month(&data, batch[0], batch.len(), 0).unwrap();
        data.weeks.extend(weeks);

        let main = explain(&data, &cell("2026-12-28", 4, "main", 0)).unwrap();
        assert!(main.title.contains("Lịch phòng, Thứ 6 01.01"), "{}", main.title);
        assert!(main.lines[0].contains("Ngày lễ") && main.lines[0].contains("2 điểm"), "{:?}", main.lines);
        assert!(main.lines[1].contains("vòng xoay"), "{:?}", main.lines);

        let sub = explain(&data, &cell("2026-12-28", 5, "sub", 1)).unwrap();
        println!("{}\n- {}\n{}\n- {}", main.title, main.lines.join("\n- "), sub.title, sub.lines.join("\n- "));
        assert!(sub.lines[0].contains("1,5 điểm"), "{:?}", sub.lines);
        assert!(sub.lines.iter().any(|l| l.contains("số dư")), "{:?}", sub.lines);
        assert!(sub.lines.iter().any(|l| l.contains("Ca liền trước")), "{:?}", sub.lines);

        // Người nghỉ trực chính tuần 28.12 được giải thích là đến lượt nghỉ.
        let week = data.weeks.last().unwrap();
        let off = data.ring.iter().find(|p| !week.main.contains(p) && week.sub.iter().flatten().any(|x| x == *p)).unwrap();
        let (d, k) = (0..7).flat_map(|d| (0..2).map(move |k| (d, k))).find(|&(d, k)| &week.sub[d][k] == off && !["Giang", "Hải"].contains(&off.as_str())).unwrap();
        let rest = explain(&data, &cell("2026-12-28", d, "sub", k)).unwrap();
        assert!(rest.lines.iter().any(|l| l.contains("nghỉ trực chính") && l.contains("2 người nghỉ")), "{:?}", rest.lines);

        let legacy = explain(&data, &cell("2026-10-05", 0, "sub", 1)).unwrap();
        assert!(legacy.lines[1].contains("lịch cũ"), "{:?}", legacy.lines);
    }
}
