//! Xuất lịch trực ra Excel theo đúng mẫu bảng đang dùng.
use crate::model::Data;
use crate::scheduler::{is_rest, monthly_stats, parse_date, stats, Tally};
use chrono::Duration;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError};
use std::path::Path;

const DAY_NAMES: [&str; 7] = ["Thứ 2", "Thứ 3", "Thứ 4", "Thứ 5", "Thứ 6", "Thứ 7", "CN"];
const REST_FILL: u32 = 0xFDE9D9;

fn base() -> Format {
    Format::new().set_font_name("Times New Roman").set_font_size(13)
}

fn boxed() -> Format {
    base().set_border(FormatBorder::Thin).set_align(FormatAlign::Center).set_align(FormatAlign::VerticalCenter).set_text_wrap()
}

fn schedule_sheet(ws: &mut Worksheet, data: &Data, mondays: &[String]) -> Result<(), XlsxError> {
    ws.set_name("Lịch trực")?;
    for col in 0..7 {
        ws.set_column_width(col, 14)?;
    }
    ws.set_column_width(7, 16)?;
    let title = base().set_bold().set_font_size(14);
    let note = base().set_italic().set_text_wrap().set_align(FormatAlign::Top);
    let mut row = 0u32;
    for week in data.weeks.iter().filter(|w| mondays.contains(&w.monday)) {
        let Ok(monday) = parse_date(&week.monday) else { continue };
        let sunday = monday + Duration::days(6);
        ws.write_string_with_format(row, 0, format!("Lịch trực tuần {} – {}", monday.format("%d.%m.%Y"), sunday.format("%d.%m.%Y")), &title)?;
        row += 1;
        ws.set_row_height(row, 36)?;
        ws.set_row_height(row + 2, 36)?;
        for d in 0..7u16 {
            let day = monday + Duration::days(d as i64);
            let fmt = if is_rest(data, day) { boxed().set_background_color(Color::RGB(REST_FILL)) } else { boxed() };
            let i = d as usize;
            ws.write_string_with_format(row, d, format!("{}\n({})", DAY_NAMES[i], day.format("%d.%m")), &fmt.clone().set_bold())?;
            ws.write_string_with_format(row + 1, d, &week.main[i], &fmt)?;
            ws.write_string_with_format(row + 2, d, week.sub[i].join(", "), &fmt)?;
        }
        ws.write_string_with_format(row, 7, "Ghi chú", &boxed().set_bold())?;
        ws.write_string_with_format(row + 1, 7, "Lịch phòng", &boxed())?;
        ws.write_string_with_format(row + 2, 7, "Phụ", &boxed())?;
        row += 3;

        let mut notes: Vec<String> = Vec::new();
        if !week.note.is_empty() {
            notes.push(week.note.clone());
        }
        for c in data.changes.iter().filter(|c| c.cells.iter().any(|x| x.monday == week.monday)) {
            notes.push(if c.note.is_empty() { c.desc.clone() } else { format!("{} — {}", c.desc, c.note) });
        }
        for line in notes {
            ws.merge_range(row, 0, row, 7, &format!("Ghi chú: {line}"), &note)?;
            row += 1;
        }
        row += 1;
    }
    Ok(())
}

const TALLY_HEADS: [&str; 7] = ["Ca chính", "Ca phụ", "Tổng ca", "Ca cuối tuần", "Ca ngày lễ", "Điểm", "Nghỉ trọn T6–CN"];

fn tally_cells(t: &Tally) -> [f64; 7] {
    [t.main as f64, t.sub as f64, (t.main + t.sub) as f64, t.weekend as f64, t.holiday as f64, t.points, t.free_weekends as f64]
}

fn write_row(ws: &mut Worksheet, row: u32, name: &str, nums: &[f64]) -> Result<(), XlsxError> {
    ws.write_string_with_format(row, 0, name, &boxed())?;
    for (c, v) in nums.iter().enumerate() {
        ws.write_number_with_format(row, c as u16 + 1, *v, &boxed())?;
    }
    Ok(())
}

fn write_heads(ws: &mut Worksheet, row: u32, extra: &[&str]) -> Result<(), XlsxError> {
    let head = boxed().set_bold();
    for (c, h) in ["Cán bộ"].iter().chain(&TALLY_HEADS).chain(extra).enumerate() {
        ws.set_column_width(c as u16, 15)?;
        ws.write_string_with_format(row, c as u16, *h, &head)?;
    }
    Ok(())
}

fn stats_sheet(ws: &mut Worksheet, data: &Data) -> Result<(), XlsxError> {
    ws.set_name("Thống kê")?;
    write_heads(ws, 0, &["Số dư chia ca"])?;
    for (r, s) in stats(data).iter().enumerate() {
        let mut nums = tally_cells(&s.tally).to_vec();
        nums.push(s.balance);
        write_row(ws, r as u32 + 1, &s.tally.name, &nums)?;
    }
    Ok(())
}

fn monthly_sheet(ws: &mut Worksheet, data: &Data) -> Result<(), XlsxError> {
    ws.set_name("Điểm theo tháng")?;
    let title = base().set_bold().set_font_size(14);
    let mut row = 0u32;
    for m in monthly_stats(data) {
        ws.write_string_with_format(row, 0, format!("Tháng {}/{}", &m.month[5..], &m.month[..4]), &title)?;
        write_heads(ws, row + 1, &[])?;
        for (i, t) in m.rows.iter().enumerate() {
            write_row(ws, row + 2 + i as u32, &t.name, &tally_cells(t))?;
        }
        row += m.rows.len() as u32 + 3;
    }
    Ok(())
}

fn changes_sheet(ws: &mut Worksheet, data: &Data) -> Result<(), XlsxError> {
    ws.set_name("Nhật ký đổi ca")?;
    let head = boxed().set_bold();
    let left = base().set_border(FormatBorder::Thin).set_text_wrap().set_align(FormatAlign::Top);
    for (c, (h, w)) in [("Thời điểm", 18), ("Nội dung", 60), ("Ghi chú", 50)].iter().enumerate() {
        ws.set_column_width(c as u16, *w)?;
        ws.write_string_with_format(0, c as u16, *h, &head)?;
    }
    for (r, c) in data.changes.iter().enumerate() {
        let r = r as u32 + 1;
        ws.write_string_with_format(r, 0, &c.at, &left)?;
        ws.write_string_with_format(r, 1, &c.desc, &left)?;
        ws.write_string_with_format(r, 2, &c.note, &left)?;
    }
    Ok(())
}

pub fn export(data: &Data, mondays: &[String], path: &Path) -> Result<(), String> {
    let mut wb = Workbook::new();
    let run = |wb: &mut Workbook| -> Result<(), XlsxError> {
        schedule_sheet(wb.add_worksheet(), data, mondays)?;
        stats_sheet(wb.add_worksheet(), data)?;
        monthly_sheet(wb.add_worksheet(), data)?;
        changes_sheet(wb.add_worksheet(), data)?;
        wb.save(path)
    };
    run(&mut wb).map_err(|e| format!("Không xuất được Excel: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_writes_a_workbook() {
        let data = Data::seed();
        let mondays: Vec<String> = data.weeks.iter().map(|w| w.monday.clone()).collect();
        let path = std::env::temp_dir().join("xeplichtruc-test-export.xlsx");
        export(&data, &mondays, &path).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > 2000);
        std::fs::remove_file(path).ok();
    }
}
