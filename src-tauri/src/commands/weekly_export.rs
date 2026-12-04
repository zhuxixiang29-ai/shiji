//! 按模板版式导出周报 xlsx。
//!
//! 版式对齐《工作周报（河南分公司外派学习）》：A1:H 合并标题、浅蓝信息带与分节标题、
//! 浅黄表头、细实线四边框、六段纵向排布。业务线条数跟着实际数据走，不写死 4 行。

use crate::db::{off_main, CmdResult, Db};
use crate::commands::weekly_form::{build_form, WeekForm};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde::Serialize;
use tauri::State;

const BLUE: Color = Color::RGB(0xD9E1F2);
const YELLOW: Color = Color::RGB(0xFFF2CC);
const COLS: u32 = 8;

#[derive(Debug, Serialize, Clone)]
pub struct ExportResult {
    pub path: String,
    pub lines: usize,
}

fn base() -> Format {
    Format::new()
        .set_font_name("宋体")
        .set_font_size(10)
        .set_border(FormatBorder::Thin)
        .set_text_wrap()
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
}

fn left() -> Format {
    base().set_align(FormatAlign::Left)
}

fn label() -> Format {
    base().set_bold().set_background_color(BLUE)
}

fn head() -> Format {
    base().set_bold().set_background_color(YELLOW)
}

fn section() -> Format {
    base()
        .set_bold()
        .set_background_color(BLUE)
        .set_align(FormatAlign::Left)
}

fn body_text() -> Format {
    left().set_align(FormatAlign::Top)
}

/// 生成工作簿并保存，返回写入的绝对路径。
pub fn write_workbook(form: &WeekForm, path: &std::path::Path) -> CmdResult<String> {
    let mut book = Workbook::new();
    let ws = book.add_worksheet();
    ws.set_name("工作周报")?;

    let widths = [16.0, 24.0, 30.0, 12.0, 14.0, 26.0, 22.0, 22.0];
    for (i, w) in widths.iter().enumerate() {
        ws.set_column_width(i as u16, *w)?;
    }

    let p = &form.profile;
    let payload = &form.payload;

    // ---- 标题带 ----
    let mut row: u32 = 0;
    let title = if p.title.trim().is_empty() {
        "工作周报"
    } else {
        p.title.trim()
    };
    ws.merge_range(
        row,
        0,
        row,
        (COLS - 1) as u16,
        title,
        &Format::new()
            .set_font_name("黑体")
            .set_font_size(16)
            .set_bold()
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter),
    )?;
    ws.set_row_height(row, 42)?;

    // ---- 信息带：第 2、3 行，A–H 交替「标签 | 值」 ----
    row = 1;
    let info: [[(String, String); 4]; 2] = [
        [
            ("姓名".into(), p.name.clone()),
            ("岗位".into(), p.post.clone()),
            ("外派单位".into(), p.unit.clone()),
            ("周次".into(), format!("第 {} 周", form.week_no)),
        ],
        [
            ("报告周期".into(), period_text(&form.week_start, &form.week_end)),
            ("上报日期".into(), report_date(form)),
            ("导师".into(), p.mentor.clone()),
            ("上报人签字".into(), p.signature.clone()),
        ],
    ];
    for (i, line) in info.iter().enumerate() {
        let r = row + i as u32;
        for (j, (k, v)) in line.iter().enumerate() {
            let col = (j * 2) as u16;
            ws.write_string_with_format(r, col, k, &label())?;
            ws.write_string_with_format(r, col + 1, v, &base())?;
        }
        ws.set_row_height(r, 26)?;
    }

    // ---- 一、业务线记录 ----
    // 信息带占第 2、3 行，第 4 行空一行，板块一从第 5 行开始
    row = 4;
    row = write_section(ws, row, "一、本周业务线与学习／拓展记录")?;

    let headers = [
        (0u16, 1u16, "业务线"),
        (1, 1, "本周学习重点"),
        (2, 1, "参与或推动的具体动作"),
        (3, 2, "客户（保险公司）沟通数"),
        (5, 1, "专业知识储备（学到什么）"),
        (6, 1, "问题与待支持"),
        (7, 1, "下周动作"),
    ];
    for (col, span, text) in headers {
        if span == 2 {
            ws.merge_range(row, col, row, col + 1, text, &head())?;
        } else {
            ws.write_string_with_format(row, col, text, &head())?;
        }
    }
    ws.set_row_height(row, 30)?;
    row += 1;

    for entry in &payload.lines {
        let name = if entry.sub.trim().is_empty() {
            entry.name.clone()
        } else {
            format!("{}\n（{}）", entry.name, entry.sub.trim())
        };
        ws.write_string_with_format(row, 0, &name, &base())?;
        ws.write_string_with_format(row, 1, &entry.focus, &left())?;
        ws.write_string_with_format(row, 2, &entry.actions, &left())?;
        ws.merge_range(row, 3, row, 4, &entry.touches.to_string(), &base())?;
        ws.write_string_with_format(row, 5, &entry.knowledge, &left())?;
        ws.write_string_with_format(row, 6, &entry.blockers, &left())?;
        ws.write_string_with_format(row, 7, &entry.next, &left())?;
        ws.set_row_height(row, 46)?;
        row += 1;
    }

    // ---- 二、量化统计 ----
    row += 1;
    row = write_section(ws, row, "二、本周量化统计")?;

    let m = &payload.metrics;
    let metrics: [(u16, u16, &str); 7] = [
        (0, 1, "客户拜访数"),
        (1, 1, "电话／微信沟通"),
        (2, 1, "报价份数"),
        (3, 2, "待跟进客户（保险公司）数量"),
        (5, 1, "参会／培训次数"),
        (6, 1, "报告／材料产出"),
        (7, 1, "其他"),
    ];
    for (col, span, text) in metrics {
        if span == 2 {
            ws.merge_range(row, col, row, col + 1, text, &head())?;
        } else {
            ws.write_string_with_format(row, col, text, &head())?;
        }
    }
    ws.set_row_height(row, 26)?;
    row += 1;

    let values: [Option<f64>; 7] = [
        Some(m.visits as f64),
        Some(m.messages as f64),
        Some(m.quotes as f64),
        Some(m.following as f64),
        Some(m.meetings as f64),
        Some(m.materials as f64),
        None,
    ];
    for (i, (col, span, _)) in metrics.iter().enumerate() {
        match values[i] {
            Some(v) => {
                if *span == 2 {
                    ws.merge_range(row, *col, row, *col + 1, &fmt_num(v), &base())?;
                } else {
                    ws.write_number_with_format(row, *col, v, &base())?;
                }
            }
            None => {
                ws.write_string_with_format(row, *col, &m.other, &base())?;
            }
        }
    }
    ws.set_row_height(row, 30)?;

    // ---- 三～六 ----
    let blocks: [(&str, &str, f64); 4] = [
        (
            "三、本周心得体会（学到的业务打法、专业知识点、对河南市场的认识）",
            &payload.insight,
            92.0,
        ),
        ("四、遇到的问题与需要的支持", &payload.support, 64.0),
        ("五、下周工作计划", &payload.next_plan, 64.0),
        ("六、导师评语", &payload.mentor, 56.0),
    ];
    for (title, text, height) in blocks {
        row += 1;
        row = write_section(ws, row, title)?;
        ws.merge_range(row, 0, row, (COLS - 1) as u16, text, &body_text())?;
        ws.set_row_height(row, height)?;
        row += 1;
    }

    book.save(path)
        .map_err(|e| crate::db::AppError(format!("导出失败：{e}")))?;
    Ok(path.to_string_lossy().to_string())
}

/// 写一条分节标题（整行合并、左对齐、浅蓝底），返回下一行行号。
fn write_section(
    ws: &mut rust_xlsxwriter::Worksheet,
    row: u32,
    title: &str,
) -> CmdResult<u32> {
    ws.merge_range(row, 0, row, (COLS - 1) as u16, title, &section())?;
    ws.set_row_height(row, 22)?;
    Ok(row + 1)
}

/// 模板要求周五下班前提交：已提交用提交日，未提交按本周五算。
fn report_date(form: &WeekForm) -> String {
    // 单个日期不写成区间，模板里「上报日期」就是一格日期
    if let Some(at) = &form.submitted_at {
        return one_date(&at[..10.min(at.len())]);
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(&form.week_start, "%Y-%m-%d") {
        return one_date(&(d + chrono::Duration::days(4)).format("%Y-%m-%d").to_string());
    }
    String::new()
}

/// "2026-12-04" → "2026年12月4日"
fn one_date(iso: &str) -> String {
    let parts: Vec<&str> = iso.split('-').collect();
    if parts.len() == 3 {
        let m = parts[1].trim_start_matches('0');
        let d = parts[2].trim_start_matches('0');
        return format!("{}年{}月{}日", parts[0], m, d);
    }
    iso.to_string()
}

/// 合并单元格的接口只收 &str，数字先转成不带小数的写法。
fn fmt_num(v: f64) -> String {
    if (v.fract()).abs() < f64::EPSILON {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn period_text(start: &str, end: &str) -> String {
    let f = |d: &str| {
        let mut it = d.split('-');
        let (y, m, day) = (it.next(), it.next(), it.next());
        match (y, m, day) {
            (Some(y), Some(m), Some(day)) => format!("{y}年{}月{}日", num(m), num(day)),
            _ => d.to_string(),
        }
    };
    format!("{} — {}", f(start), f(end))
}

/// "06" → "6"，"11" → "11"
fn num(s: &str) -> String {
    s.parse::<u32>()
        .map(|n| n.to_string())
        .unwrap_or_else(|_| s.to_string())
}

#[tauri::command]
pub async fn week_report_export(
    db: State<'_, Db>,
    week_start: String,
    path: String,
) -> CmdResult<ExportResult> {
    let form = build_form(db.inner(), &week_start)?;
    let lines = form.payload.lines.len();
    let mut target = std::path::PathBuf::from(&path);
    if target.extension().is_none() {
        target.set_extension("xlsx");
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let saved = off_main(move || write_workbook(&form, &target)).await?;
    Ok(ExportResult { path: saved, lines })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use calamine::{open_workbook, Reader, Xlsx};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-xlsx-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn cell_text(range: &calamine::Range<calamine::Data>, row: u32, col: u32) -> String {
        range
            .get_value((row, col))
            .map(|v| v.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn export_matches_template_shape() {
        let (db, dir) = temp_db("shape");
        let mut form = build_form(&db, "2026-11-30").unwrap();
        form.payload.lines[0].focus = "校责险市场格局".into();
        form.payload.lines[0].actions = "跟人保河南对接三次".into();
        form.payload.lines[0].touches = 3;
        form.payload.insight = "河南市场碎片化".into();
        form.payload.metrics.visits = 5;

        let path = dir.join("周报.xlsx");
        write_workbook(&form, &path).unwrap();
        assert!(path.exists());

        let mut wb: Xlsx<_> = open_workbook(&path).unwrap();
        let range = wb.worksheet_range("工作周报").unwrap().clone();

        // 第 1 行标题（A1:H1 合并）
        assert!(cell_text(&range, 0, 0).contains("工作周报"));
        // 第 2 行信息带：标签列与值列交替
        assert_eq!(cell_text(&range, 1, 0), "姓名");
        assert_eq!(cell_text(&range, 1, 6), "周次");
        // 第 5 行是「一、」分节标题
        assert!(cell_text(&range, 4, 0).starts_with("一、本周业务线与学习"));
        // 第 6 行表头
        assert_eq!(cell_text(&range, 5, 0), "业务线");
        assert_eq!(cell_text(&range, 5, 3), "客户（保险公司）沟通数");
        // 第 7 行第一条业务线
        assert!(cell_text(&range, 6, 0).contains("教育保险"));
        assert_eq!(cell_text(&range, 6, 1), "校责险市场格局");
        assert_eq!(cell_text(&range, 6, 3), "3");
        // 量化统计与心得体会都写进去了
        let mut seen_metrics = false;
        let mut seen_insight = false;
        for row in 0..range.height() {
            let first = cell_text(&range, row as u32, 0);
            if first.starts_with("二、本周量化统计") {
                seen_metrics = true;
                assert_eq!(cell_text(&range, row as u32 + 2, 0), "5");
            }
            if first.starts_with("三、本周心得体会") {
                seen_insight = true;
                assert_eq!(cell_text(&range, row as u32 + 1, 0), "河南市场碎片化");
            }
        }
        assert!(seen_metrics && seen_insight);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn export_accepts_extra_business_lines() {
        let (db, dir) = temp_db("extra");
        let conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO BusinessLine(name, sub, ord) VALUES('健康险', '补充医疗', 9)",
            [],
        )
        .unwrap();
        drop(conn);

        let form = build_form(&db, "2026-11-30").unwrap();
        assert_eq!(form.payload.lines.len(), 5);
        let path = dir.join("多一条.xlsx");
        write_workbook(&form, &path).unwrap();

        let mut wb: Xlsx<_> = open_workbook(&path).unwrap();
        let range = wb.worksheet_range("工作周报").unwrap().clone();
        // 第五条业务线落在第 7+4 行
        assert!(cell_text(&range, 10, 0).contains("健康险"));
        // 量化统计整体下移，仍然存在
        let mut found = false;
        for row in 0..range.height() {
            if cell_text(&range, row as u32, 0).starts_with("二、本周量化统计") {
                found = true;
            }
        }
        assert!(found);
        let _ = std::fs::remove_dir_all(dir);
    }


    /// 「上报日期」是一格日期，不能写成自己到自己的区间
    #[test]
    fn report_date_is_a_single_date() {
        let (db, dir) = temp_db("date");
        let form = build_form(&db, "2026-11-30").unwrap();
        assert_eq!(report_date(&form), "2026年12月4日");
        let _ = std::fs::remove_dir_all(dir);
    }

}
