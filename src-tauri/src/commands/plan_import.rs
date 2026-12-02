//! 计划批量导入（0.3.0 P2）：CSV / Excel 解析 → 预览 → 单事务提交 → 整批撤销。
//!
//! 解析只读第一个工作表；前端只做预览与修正，提交时后端把每一行再校验一遍。
//! 撤销按 `source_batch` 软删除，计划进回收站，30 天内可恢复。

use crate::db::{now_iso, today, AppError, CmdResult, Db};
use crate::dates::parse_day;
use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Duration, NaiveDate};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use tauri::State;

/// 单文件上限，超过就请用户拆分。
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// 单次导入行数上限，避免一次塞进几万行。
const MAX_ROWS: usize = 500;
/// 单个字段字符上限，超长截断并提示。
const MAX_FIELD_CHARS: usize = 2000;
/// 返回给前端的提示条数上限。
const MAX_WARNINGS: usize = 20;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct ParsedRow {
    /// 源文件里的行号（1 基，含表头），用于回查。
    pub row: i64,
    pub title: String,
    pub content: Option<String>,
    pub start_date: String,
    pub end_date: String,
    pub priority: i64,
    pub note: Option<String>,
    /// ok / warn / error
    pub status: String,
    pub message: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ParsedFile {
    pub file: String,
    pub sheet: Option<String>,
    pub total: i64,
    pub rows: Vec<ParsedRow>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ImportRowInput {
    pub title: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CommitResult {
    pub batch_id: String,
    pub imported: i64,
    pub skipped: i64,
    pub errors: Vec<String>,
    pub source: String,
}

/// 单元格中间表示：Excel 日期单独保留，避免先转字符串再解析丢精度。
#[derive(Debug, Clone)]
enum Cell {
    Text(String),
    Date(NaiveDate),
    Number(f64),
    Empty,
}

impl Cell {
    fn is_empty(&self) -> bool {
        matches!(self, Cell::Empty)
    }

    fn text(&self) -> String {
        match self {
            Cell::Text(s) => s.clone(),
            Cell::Date(d) => d.format("%Y-%m-%d").to_string(),
            Cell::Number(n) => {
                if n.fract() == 0.0 {
                    format!("{}", *n as i64)
                } else {
                    n.to_string()
                }
            }
            Cell::Empty => String::new(),
        }
    }

    fn date(&self) -> Option<NaiveDate> {
        match self {
            Cell::Date(d) => Some(*d),
            Cell::Text(s) => parse_flexible_date(s),
            Cell::Number(n) => serial_to_date(*n, false),
            Cell::Empty => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ColMap {
    title: usize,
    content: Option<usize>,
    start: Option<usize>,
    end: Option<usize>,
    priority: Option<usize>,
    note: Option<usize>,
}

/// 固定六列顺序，作为认不出表头时的兜底。
fn positional_map() -> ColMap {
    ColMap {
        title: 0,
        content: Some(1),
        start: Some(2),
        end: Some(3),
        priority: Some(4),
        note: Some(5),
    }
}

const ALIAS_TITLE: &[&str] = &[
    "计划名称", "计划", "名称", "标题", "任务", "事项", "学习计划", "学什么", "plan", "title",
    "name", "task", "item",
];
const ALIAS_CONTENT: &[&str] = &[
    "学习内容", "内容", "详情", "具体内容", "描述", "content", "detail", "details", "description",
];
const ALIAS_START: &[&str] = &[
    "开始日期", "起始日期", "开始时间", "开始", "起始", "起", "start", "startdate", "from", "begin",
];
const ALIAS_END: &[&str] = &[
    "截止日期", "结束日期", "截止时间", "截止", "结束", "至", "end", "enddate", "due", "duedate",
    "deadline", "finish",
];
const ALIAS_PRIORITY: &[&str] = &[
    "优先级", "优先", "重要程度", "重要性", "priority", "level", "prio",
];
const ALIAS_NOTE: &[&str] = &[
    "备注", "注释", "说明", "笔记", "note", "notes", "remark", "remarks", "comment", "memo",
];

/// 归一化表头：去空白与常见标点，转小写，便于中英文别名匹配。
fn header_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .filter(|c| {
            !c.is_whitespace()
                && !matches!(c, '_' | '-' | ':' | '：' | '(' | ')' | '（' | '）' | '*' | '#' | '【' | '】')
        })
        .collect()
}

fn alias_hit(key: &str, list: &[&str]) -> bool {
    list.iter().any(|a| header_key(a) == key)
}

/// 识别表头；返回 None 表示第一行不是表头（按固定列序读）。
fn detect_header(row: &[Cell]) -> Option<ColMap> {
    let keys: Vec<String> = row.iter().map(|c| header_key(&c.text())).collect();
    let title = keys.iter().position(|k| !k.is_empty() && alias_hit(k, ALIAS_TITLE))?;
    let find = |list: &[&str]| keys.iter().position(|k| !k.is_empty() && alias_hit(k, list));
    Some(ColMap {
        title,
        content: find(ALIAS_CONTENT),
        start: find(ALIAS_START),
        end: find(ALIAS_END),
        priority: find(ALIAS_PRIORITY),
        note: find(ALIAS_NOTE),
    })
}

/// 支持 `2026-12-01`、`2026/12/1`、`2026年12月1日`、`2026.12.1`、`12/1/2026`、
/// `20261201` 以及 Excel 序列值（1900 / 1904 两种日期系统）。
pub fn parse_flexible_date(raw: &str) -> Option<NaiveDate> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // 去掉时间部分：`2026-12-01 00:00:00` / `2026-12-01T00:00`
    let head = s
        .split(|c: char| c == ' ' || c == 'T' || c == '\u{3000}')
        .next()
        .unwrap_or(s);
    let cleaned: String = head
        .chars()
        .map(|c| match c {
            '年' | '月' => '-',
            '日' => ' ',
            '／' => '/',
            '－' | '—' | '–' => '-',
            _ => c,
        })
        .collect();
    let cleaned = cleaned.trim();

    for fmt in [
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%Y.%m.%d",
        "%m/%d/%Y",
        "%m-%d-%Y",
        "%Y%m%d",
    ] {
        if let Ok(d) = NaiveDate::parse_from_str(cleaned, fmt) {
            return Some(d);
        }
    }

    // Excel 序列值：只接受 1954 年之后的区间，避免把 2026 这样的年份当成序列
    if cleaned.chars().all(|c| c.is_ascii_digit() || c == '.') {
        if let Ok(v) = cleaned.parse::<f64>() {
            return serial_to_date(v, false);
        }
    }
    None
}

/// Excel 序列值 → 日期。`is_1904` 对应 Mac 版 Excel 的 1904 日期系统。
pub fn serial_to_date(serial: f64, is_1904: bool) -> Option<NaiveDate> {
    let days = serial.floor();
    if !(20000.0..=80000.0).contains(&days) {
        return None;
    }
    let base = if is_1904 {
        NaiveDate::from_ymd_opt(1904, 1, 1)?
    } else {
        // 1900 系统含 1900-02-29 的历史 bug，用 1899-12-30 作基点刚好抵消
        NaiveDate::from_ymd_opt(1899, 12, 30)?
    };
    base.checked_add_signed(Duration::days(days as i64))
}

/// 归一化优先级：高/中/低、1/2/3、P0/P1/P2、紧急/重要/普通 都落到 1/2/3。
/// 认不出的按「中」处理，并把提示带回前端。
pub fn parse_priority(raw: &str) -> (i64, Option<String>) {
    let s = raw.trim().to_lowercase();
    if s.is_empty() {
        return (2, None);
    }
    let high = ["高", "高优先级", "1", "p0", "紧急", "特急", "highest", "high"];
    let mid = ["中", "中优先级", "2", "p1", "重要", "medium", "normal"];
    let low = ["低", "低优先级", "3", "p2", "p3", "普通", "low", "lowest"];
    if high.contains(&s.as_str()) {
        (1, None)
    } else if mid.contains(&s.as_str()) {
        (2, None)
    } else if low.contains(&s.as_str()) {
        (3, None)
    } else {
        (2, Some(format!("优先级「{}」没认出来，按「中」处理", raw.trim())))
    }
}

fn decode_text(bytes: &[u8]) -> CmdResult<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(rest.to_vec())
            .map_err(|_| AppError("文件不是有效的 UTF-8 编码".into()));
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Ok(s.to_string());
    }
    let (cow, _, had_errors) = encoding_rs::GB18030.decode(bytes);
    if had_errors {
        return Err(AppError(
            "文件编码既不是 UTF-8 也不是 GBK，请另存为 UTF-8 后重试".into(),
        ));
    }
    Ok(cow.into_owned())
}

fn guess_delimiter(text: &str, ext: &str) -> u8 {
    if ext == "tsv" {
        return b'\t';
    }
    let line = text
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .to_string();
    let mut best = (b',', 0usize);
    for d in [b',', b'\t', b';', b'|'] {
        let n = line.bytes().filter(|b| *b == d).count();
        if n > best.1 {
            best = (d, n);
        }
    }
    best.0
}

fn read_csv(path: &Path, ext: &str) -> CmdResult<Vec<Vec<Cell>>> {
    let bytes = std::fs::read(path)?;
    let text = decode_text(&bytes)?;
    let delimiter = guess_delimiter(&text, ext);
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut out = Vec::new();
    for (i, rec) in rdr.records().enumerate() {
        let rec = rec.map_err(|e| AppError(format!("第 {} 行解析失败：{e}", i + 1)))?;
        out.push(
            rec.iter()
                .map(|f| {
                    let t = f.trim();
                    if t.is_empty() {
                        Cell::Empty
                    } else {
                        Cell::Text(t.to_string())
                    }
                })
                .collect(),
        );
    }
    Ok(out)
}

fn read_sheet(path: &Path, warnings: &mut Vec<String>) -> CmdResult<(Option<String>, Vec<Vec<Cell>>)> {
    let mut wb = open_workbook_auto(path)
        .map_err(|e| AppError(format!("打不开这个表格：{e}。请确认文件没有加密或损坏")))?;
    let names = wb.sheet_names().to_owned();
    let first = names
        .first()
        .cloned()
        .ok_or_else(|| AppError("表格里没有工作表".into()))?;
    if names.len() > 1 {
        warnings.push(format!(
            "只读取第一个工作表「{first}」，其余 {} 个工作表已跳过",
            names.len() - 1
        ));
    }
    let range = wb
        .worksheet_range_at(0)
        .ok_or_else(|| AppError("表格里没有工作表".into()))?
        .map_err(|e| AppError(format!("读取工作表失败：{e}")))?;

    let mut out = Vec::new();
    for row in range.rows() {
        out.push(
            row.iter()
                .map(|d| match d {
                    Data::Empty => Cell::Empty,
                    Data::String(s) => {
                        let t = s.trim();
                        if t.is_empty() {
                            Cell::Empty
                        } else {
                            Cell::Text(t.to_string())
                        }
                    }
                    // calamine 已按工作表自带的 1900 / 1904 日期系统换算
                    Data::DateTime(dt) => {
                        if dt.is_datetime() {
                            dt.as_datetime()
                                .map(|d| Cell::Date(d.date()))
                                .unwrap_or(Cell::Empty)
                        } else {
                            Cell::Text(dt.to_string())
                        }
                    }
                    Data::DateTimeIso(s) => parse_flexible_date(s)
                        .map(Cell::Date)
                        .unwrap_or_else(|| Cell::Text(s.clone())),
                    Data::DurationIso(s) => Cell::Text(s.clone()),
                    Data::Float(f) => Cell::Number(*f),
                    Data::Int(i) => Cell::Number(*i as f64),
                    Data::Bool(b) => Cell::Text(if *b { "是".into() } else { "否".into() }),
                    _ => Cell::Empty,
                })
                .collect(),
        );
    }
    Ok((Some(first), out))
}

fn source_of(file: &str) -> &'static str {
    match Path::new(file)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase()
        .as_str()
    {
        "xlsx" | "xls" | "xlsm" | "ods" => "xlsx",
        "csv" | "tsv" | "txt" => "csv",
        _ => "text",
    }
}

fn clip(raw: &str) -> String {
    let t = raw.trim();
    if t.chars().count() <= MAX_FIELD_CHARS {
        t.to_string()
    } else {
        t.chars().take(MAX_FIELD_CHARS).collect()
    }
}

fn blank_to_none(value: String) -> Option<String> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

fn field(cells: &[Cell], idx: Option<usize>) -> String {
    idx.and_then(|i| cells.get(i))
        .map(|c| c.text())
        .unwrap_or_default()
}

fn existing_keys(db: &Db) -> CmdResult<HashSet<(String, String)>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare("SELECT title, start_date FROM Plan WHERE deleted_at IS NULL")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<HashSet<_>, _>>()?)
}

fn build_row(
    row_no: i64,
    cells: &[Cell],
    map: &ColMap,
    existing: &HashSet<(String, String)>,
    seen: &mut HashSet<(String, String)>,
    warnings: &mut Vec<String>,
) -> ParsedRow {
    let title = clip(&field(cells, Some(map.title)));
    let content = clip(&field(cells, map.content));
    let note = clip(&field(cells, map.note));
    if field(cells, map.content).chars().count() > MAX_FIELD_CHARS
        || field(cells, map.note).chars().count() > MAX_FIELD_CHARS
    {
        warnings.push(format!(
            "第 {row_no} 行的内容或备注超过 {MAX_FIELD_CHARS} 字，已截断"
        ));
    }

    let start_raw = field(cells, map.start);
    let end_raw = field(cells, map.end);
    let start_parsed = map.start.and_then(|i| cells.get(i)).and_then(|c| c.date());
    let end_parsed = map.end.and_then(|i| cells.get(i)).and_then(|c| c.date());

    let fallback = parse_day(&today()).unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    let mut error: Option<String> = None;
    if title.is_empty() {
        error = Some("计划名称不能为空".into());
    } else if start_parsed.is_none() && !start_raw.trim().is_empty() {
        error = Some(format!("开始日期「{}」无法识别", start_raw.trim()));
    } else if end_parsed.is_none() && !end_raw.trim().is_empty() {
        error = Some(format!("截止日期「{}」无法识别", end_raw.trim()));
    }
    let start_date = start_parsed.unwrap_or(fallback);
    let end_date = end_parsed.unwrap_or(start_date);
    if error.is_none() && end_date < start_date {
        error = Some("截止日期早于开始日期".into());
    }

    let (priority, prio_warn) = parse_priority(&field(cells, map.priority));

    let start_str = start_date.format("%Y-%m-%d").to_string();
    let end_str = end_date.format("%Y-%m-%d").to_string();
    let key = (title.clone(), start_str.clone());
    let duplicated = existing.contains(&key) || !seen.insert(key);

    let (status, message) = match error {
        Some(e) => ("error", Some(e)),
        None if duplicated => (
            "warn",
            Some("库里已有同名同起止日的计划，默认不勾选".to_string()),
        ),
        None => ("ok", prio_warn),
    };

    ParsedRow {
        row: row_no,
        title,
        content: blank_to_none(content),
        start_date: start_str,
        end_date: end_str,
        priority,
        note: blank_to_none(note),
        status: status.to_string(),
        message,
    }
}

fn trim_warnings(mut warnings: Vec<String>) -> Vec<String> {
    if warnings.len() > MAX_WARNINGS {
        let rest = warnings.len() - MAX_WARNINGS;
        warnings.truncate(MAX_WARNINGS);
        warnings.push(format!("…另有 {rest} 条提示未显示"));
    }
    warnings
}

pub fn parse_file(db: &Db, path: &str) -> CmdResult<ParsedFile> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err(AppError("找不到这个文件，请重新选择".into()));
    }
    let size = std::fs::metadata(p)?.len();
    if size > MAX_BYTES {
        return Err(AppError(format!(
            "文件 {}，超过 5 MB 上限，请拆成几份再导入",
            human_size(size)
        )));
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let mut warnings: Vec<String> = Vec::new();
    let (sheet, table) = match ext.as_str() {
        "csv" | "tsv" | "txt" => (None, read_csv(p, &ext)?),
        "xlsx" | "xls" | "xlsm" | "ods" => read_sheet(p, &mut warnings)?,
        other => {
            return Err(AppError(format!(
                "暂不支持 .{other}，请用 CSV 或 Excel（xlsx / xls / ods）"
            )))
        }
    };

    // 去掉整行空白的行，保留原始行号用于回查
    let mut rows: Vec<(i64, Vec<Cell>)> = table
        .into_iter()
        .enumerate()
        .map(|(i, r)| (i as i64 + 1, r))
        .filter(|(_, r)| r.iter().any(|c| !c.is_empty()))
        .collect();
    if rows.is_empty() {
        return Err(AppError("这个文件里没有可读的行".into()));
    }

    let (map, header_consumed) = match detect_header(&rows[0].1) {
        Some(m) => (m, 1usize),
        None => {
            warnings.push(
                "没认出表头，按「计划名称 / 学习内容 / 开始日期 / 截止日期 / 优先级 / 备注」的列序读取"
                    .into(),
            );
            (positional_map(), 0)
        }
    };
    let mut data = rows.split_off(header_consumed);
    let total = data.len() as i64;
    if data.len() > MAX_ROWS {
        warnings.push(format!(
            "一共 {total} 行，本次只读前 {MAX_ROWS} 行，请拆分文件后分次导入"
        ));
        data.truncate(MAX_ROWS);
    }

    let existing = existing_keys(db)?;
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut out = Vec::with_capacity(data.len());
    for (row_no, cells) in &data {
        out.push(build_row(
            *row_no,
            cells,
            &map,
            &existing,
            &mut seen,
            &mut warnings,
        ));
    }

    Ok(ParsedFile {
        file: p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(path)
            .to_string(),
        sheet,
        total,
        rows: out,
        warnings: trim_warnings(warnings),
    })
}

fn human_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1024.0 / 1024.0)
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

#[tauri::command]
pub fn plan_import_parse(db: State<Db>, path: String) -> CmdResult<ParsedFile> {
    parse_file(db.inner(), &path)
}

pub fn commit(
    db: &Db,
    file: &str,
    sheet: Option<&str>,
    rows: Vec<ImportRowInput>,
) -> CmdResult<CommitResult> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let fallback = parse_day(&today()).unwrap_or_else(|_| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());

    let mut valid: Vec<(String, Option<String>, NaiveDate, NaiveDate, i64, Option<String>)> =
        Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let no = i + 1;
        let title = r.title.trim();
        if title.is_empty() {
            errors.push(format!("第 {no} 行：计划名称不能为空"));
            continue;
        }
        let start = match r
            .start_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(s) => match parse_day(s) {
                Ok(d) => d,
                Err(_) => {
                    errors.push(format!("第 {no} 行：开始日期「{s}」无法识别"));
                    continue;
                }
            },
            None => fallback,
        };
        let end = match r.end_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => match parse_day(s) {
                Ok(d) => d,
                Err(_) => {
                    errors.push(format!("第 {no} 行：截止日期「{s}」无法识别"));
                    continue;
                }
            },
            None => start,
        };
        if end < start {
            errors.push(format!("第 {no} 行：截止日期早于开始日期"));
            continue;
        }
        let priority = r.priority.unwrap_or(2);
        if !(1..=3).contains(&priority) {
            errors.push(format!("第 {no} 行：优先级只能是 1 / 2 / 3"));
            continue;
        }
        valid.push((
            clip(title),
            blank_to_none(clip(r.content.as_deref().unwrap_or(""))),
            start,
            end,
            priority,
            blank_to_none(clip(r.note.as_deref().unwrap_or(""))),
        ));
    }

    if valid.is_empty() {
        return Err(AppError(if errors.is_empty() {
            "没有要导入的行".into()
        } else {
            format!("没有可导入的行：{}", errors.join("；"))
        }));
    }

    let batch_id = uuid::Uuid::new_v4().to_string();
    let source = source_of(file);
    let now = now_iso();
    let tx = conn.transaction()?;
    for (ord, (title, content, start, end, priority, note)) in valid.iter().enumerate() {
        let start_str = start.format("%Y-%m-%d").to_string();
        let week_start = crate::dates::monday_of(&start_str)?
            .format("%Y-%m-%d")
            .to_string();
        tx.execute(
            "INSERT INTO Plan(title, content, start_date, end_date, status, priority, note,
                              week_start, source, source_batch, ord, created_at)
             VALUES(?1, ?2, ?3, ?4, 'todo', ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                title,
                content,
                start_str,
                end.format("%Y-%m-%d").to_string(),
                priority,
                note,
                week_start,
                source,
                batch_id,
                ord as i64,
                now
            ],
        )?;
    }
    let imported = valid.len() as i64;
    let skipped = rows.len() as i64 - imported;
    let error_text = if errors.is_empty() {
        None
    } else {
        Some(errors.join("\n"))
    };
    tx.execute(
        "INSERT INTO ImportRecord(file, at, count, errors, kind, batch_id, sheet, skipped)
         VALUES(?1, ?2, ?3, ?4, 'plan', ?5, ?6, ?7)",
        params![file, now, imported, error_text, batch_id, sheet, skipped],
    )?;
    tx.commit()?;

    Ok(CommitResult {
        batch_id,
        imported,
        skipped,
        errors,
        source: source.to_string(),
    })
}

#[tauri::command]
pub fn plan_import_commit(
    db: State<Db>,
    file: String,
    sheet: Option<String>,
    rows: Vec<ImportRowInput>,
) -> CmdResult<CommitResult> {
    commit(db.inner(), &file, sheet.as_deref(), rows)
}

pub fn undo(db: &Db, batch_id: &str) -> CmdResult<i64> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let undone: Option<Option<String>> = conn
        .query_row(
            "SELECT undone_at FROM ImportRecord WHERE batch_id = ?1 ORDER BY id DESC LIMIT 1",
            params![batch_id],
            |r| r.get(0),
        )
        .optional()?;
    match undone {
        None => return Err(AppError("找不到这批导入的记录".into())),
        Some(Some(_)) => return Err(AppError("这批导入已经撤销过".into())),
        Some(None) => {}
    }
    let now = now_iso();
    let tx = conn.transaction()?;
    let n = tx.execute(
        "UPDATE Plan SET deleted_at = ?1, updated_at = ?1
         WHERE source_batch = ?2 AND deleted_at IS NULL",
        params![now, batch_id],
    )?;
    tx.execute(
        "UPDATE ImportRecord SET undone_at = ?1 WHERE batch_id = ?2",
        params![now, batch_id],
    )?;
    tx.commit()?;
    Ok(n as i64)
}

#[tauri::command]
pub fn plan_import_undo(db: State<Db>, batch_id: String) -> CmdResult<i64> {
    undo(db.inner(), &batch_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{list_plans, PlanCreate};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-import-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("shiji-import-file-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn csv_20_rows() -> String {
        let mut s = String::from("计划名称,学习内容,开始日期,截止日期,优先级,备注\n");
        for i in 1..=20 {
            s.push_str(&format!(
                "计划 {i},内容 {i},2026-12-{:02},2026-12-{:02},中,备注 {i}\n",
                (i % 28) + 1,
                (i % 28) + 2
            ));
        }
        s
    }

    #[test]
    fn parses_utf8_csv_with_header_aliases() {
        let (db, dir) = temp_db("csv-utf8");
        let p = temp_file("plans.csv", csv_20_rows().as_bytes());
        let r = parse_file(&db, p.to_str().unwrap()).unwrap();
        assert_eq!(r.total, 20);
        assert_eq!(r.rows.len(), 20);
        assert!(r.rows.iter().all(|x| x.status == "ok"));
        assert_eq!(r.rows[0].title, "计划 1");
        assert_eq!(r.rows[0].content.as_deref(), Some("内容 1"));
        assert_eq!(r.rows[0].start_date, "2026-12-02");
        assert_eq!(r.rows[0].end_date, "2026-12-03");
        assert_eq!(r.rows[0].priority, 2);
        assert_eq!(r.rows[0].note.as_deref(), Some("备注 1"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn parses_gbk_csv_without_mojibake() {
        let (db, dir) = temp_db("csv-gbk");
        let text = "计划名称,学习内容,开始日期,截止日期,优先级,备注\n读完《汇率的本质》,第三章,2026/12/1,2026/12/7,高,周三前\n";
        let (bytes, _, had_errors) = encoding_rs::GB18030.encode(text);
        assert!(!had_errors);
        let p = temp_file("gbk.csv", &bytes);
        let r = parse_file(&db, p.to_str().unwrap()).unwrap();
        assert_eq!(r.rows.len(), 1);
        assert_eq!(r.rows[0].title, "读完《汇率的本质》");
        assert_eq!(r.rows[0].content.as_deref(), Some("第三章"));
        assert_eq!(r.rows[0].start_date, "2026-12-01");
        assert_eq!(r.rows[0].end_date, "2026-12-07");
        assert_eq!(r.rows[0].priority, 1);
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn parses_xlsx_dates_in_both_epochs() {
        let (db, dir) = temp_db("xlsx");
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for (name, expected) in [
            ("dates_1900.xlsx", "2026-12-01"),
            ("dates_1904.xlsx", "2026-12-01"),
        ] {
            let p = base.join(name);
            let r = parse_file(&db, p.to_str().unwrap()).unwrap();
            assert_eq!(r.sheet.as_deref(), Some("计划"), "{name} 工作表名");
            assert_eq!(r.rows.len(), 2, "{name} 行数");
            assert_eq!(r.rows[0].title, "读《资本论》第一卷", "{name} 标题");
            assert_eq!(r.rows[0].start_date, expected, "{name} 开始日期");
            assert_eq!(r.rows[0].end_date, "2026-12-07", "{name} 截止日期");
            assert_eq!(r.rows[0].priority, 1, "{name} 优先级");
            assert_eq!(r.rows[1].start_date, "2026-12-03", "{name} 第二行开始日期");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn flags_reversed_range_and_bad_date() {
        let (db, dir) = temp_db("errors");
        let text = "计划名称,开始日期,截止日期\n倒挂,2026-12-05,2026-12-01\n日期乱写,下周一,2026-12-03\n,2026-12-01,2026-12-02\n";
        let p = temp_file("bad.csv", text.as_bytes());
        let r = parse_file(&db, p.to_str().unwrap()).unwrap();
        assert_eq!(r.rows[0].status, "error");
        assert!(r.rows[0].message.as_deref().unwrap().contains("早于"));
        assert_eq!(r.rows[1].status, "error");
        assert!(r.rows[1].message.as_deref().unwrap().contains("开始日期"));
        assert_eq!(r.rows[2].status, "error");
        assert!(r.rows[2].message.as_deref().unwrap().contains("计划名称"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn duplicates_are_warned_and_unchecked_by_default() {
        let (db, dir) = temp_db("dup");
        crate::commands::plan::create_plan(
            &db,
            PlanCreate {
                title: "读《资本论》".into(),
                content: None,
                start_date: Some("2026-12-01".into()),
                end_date: None,
                priority: None,
                note: None,
            },
        )
        .unwrap();
        let text = "计划名称,开始日期\n读《资本论》,2026-12-01\n另一个,2026-12-01\n另一个,2026-12-01\n";
        let p = temp_file("dup.csv", text.as_bytes());
        let r = parse_file(&db, p.to_str().unwrap()).unwrap();
        assert_eq!(r.rows[0].status, "warn");
        assert_eq!(r.rows[1].status, "ok");
        // 同一文件内重复也标 warn
        assert_eq!(r.rows[2].status, "warn");
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn positional_fallback_when_header_unknown() {
        let (db, dir) = temp_db("positional");
        let text = "散步,每天 3000 步,2026-12-01,2026-12-01,低,\n";
        let p = temp_file("plain.csv", text.as_bytes());
        let r = parse_file(&db, p.to_str().unwrap()).unwrap();
        assert_eq!(r.rows.len(), 1);
        assert_eq!(r.rows[0].title, "散步");
        assert_eq!(r.rows[0].priority, 3);
        assert!(r.warnings.iter().any(|w| w.contains("没认出表头")));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn date_formats_and_priority_aliases() {
        assert_eq!(parse_flexible_date("2026-12-01").unwrap().to_string(), "2026-12-01");
        assert_eq!(parse_flexible_date("2026/12/1").unwrap().to_string(), "2026-12-01");
        assert_eq!(parse_flexible_date("2026年12月1日").unwrap().to_string(), "2026-12-01");
        assert_eq!(parse_flexible_date("12/1/2026").unwrap().to_string(), "2026-12-01");
        assert_eq!(parse_flexible_date("2026-12-01 08:30").unwrap().to_string(), "2026-12-01");
        // 46357 = 2026-12-01（Excel 1900 序列）
        assert_eq!(parse_flexible_date("46357").unwrap().to_string(), "2026-12-01");
        assert!(parse_flexible_date("2026").is_none());
        assert!(parse_flexible_date("下周一").is_none());

        assert_eq!(parse_priority("高").0, 1);
        assert_eq!(parse_priority("1").0, 1);
        assert_eq!(parse_priority("P0").0, 1);
        assert_eq!(parse_priority("紧急").0, 1);
        assert_eq!(parse_priority("中").0, 2);
        assert_eq!(parse_priority("P1").0, 2);
        assert_eq!(parse_priority("低").0, 3);
        assert_eq!(parse_priority("P2").0, 3);
        assert_eq!(parse_priority("普通").0, 3);
        assert_eq!(parse_priority("").0, 2);
        assert!(parse_priority("随便").1.is_some());
    }

    #[test]
    fn commit_inserts_batch_and_undo_soft_deletes() {
        let (db, dir) = temp_db("commit");
        let text = "计划名称,开始日期,截止日期,优先级\nA,2026-12-01,2026-12-02,高\nB,2026-12-03,2026-12-05,低\n";
        let p = temp_file("commit.csv", text.as_bytes());
        let parsed = parse_file(&db, p.to_str().unwrap()).unwrap();
        let rows: Vec<ImportRowInput> = parsed
            .rows
            .iter()
            .map(|r| ImportRowInput {
                title: r.title.clone(),
                content: r.content.clone(),
                start_date: Some(r.start_date.clone()),
                end_date: Some(r.end_date.clone()),
                priority: Some(r.priority),
                note: r.note.clone(),
            })
            .collect();
        let res = commit(&db, "commit.csv", None, rows).unwrap();
        assert_eq!(res.imported, 2);
        assert_eq!(res.skipped, 0);
        assert_eq!(res.source, "csv");

        let list = list_plans(&db, None, None, None, None, None).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|p| p.source_batch.as_deref() == Some(&res.batch_id)));
        assert!(list.iter().any(|p| p.source == "csv" && p.priority == 1));

        let n = undo(&db, &res.batch_id).unwrap();
        assert_eq!(n, 2);
        assert!(list_plans(&db, None, None, None, None, None).unwrap().is_empty());
        // 撤销后进回收站，可见
        let trash = crate::commands::backup::list_trash(&db).unwrap();
        assert_eq!(trash.iter().filter(|t| t.entity == "plan").count(), 2);
        // 重复撤销给出明确提示
        assert!(undo(&db, &res.batch_id).unwrap_err().0.contains("已经撤销"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }

    #[test]
    fn commit_skips_invalid_rows_and_records_errors() {
        let (db, dir) = temp_db("commit-skip");
        let rows = vec![
            ImportRowInput {
                title: "好的".into(),
                content: None,
                start_date: Some("2026-12-01".into()),
                end_date: None,
                priority: Some(2),
                note: None,
            },
            ImportRowInput {
                title: "  ".into(),
                content: None,
                start_date: None,
                end_date: None,
                priority: None,
                note: None,
            },
            ImportRowInput {
                title: "倒挂".into(),
                content: None,
                start_date: Some("2026-12-05".into()),
                end_date: Some("2026-12-01".into()),
                priority: None,
                note: None,
            },
        ];
        let res = commit(&db, "x.csv", None, rows).unwrap();
        assert_eq!(res.imported, 1);
        assert_eq!(res.skipped, 2);
        assert_eq!(res.errors.len(), 2);
        // 全错时整批拒绝
        let err = commit(
            &db,
            "x.csv",
            None,
            vec![ImportRowInput {
                title: "".into(),
                content: None,
                start_date: None,
                end_date: None,
                priority: None,
                note: None,
            }],
        )
        .unwrap_err();
        assert!(err.0.contains("没有可导入的行"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_v6_extends_import_record() {
        let (db, dir) = temp_db("schema");
        let conn = db.0.lock().unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 6);
        let cols: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_table_info('ImportRecord')", [], |r| r.get(0))
            .unwrap();
        // 原有 5 列 + 导入新增 5 列
        assert_eq!(cols, 10);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_too_large_and_unknown_type() {
        let (db, dir) = temp_db("limits");
        let big = temp_file("big.csv", &vec![b'a'; (MAX_BYTES + 1) as usize]);
        let err = parse_file(&db, big.to_str().unwrap()).unwrap_err();
        assert!(err.0.contains("5 MB"));
        let other = temp_file("plans.pdf", b"%PDF-1.4");
        let err = parse_file(&db, other.to_str().unwrap()).unwrap_err();
        assert!(err.0.contains("暂不支持"));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(big.parent().unwrap());
    }

    #[test]
    fn caps_rows_at_max() {
        let (db, dir) = temp_db("cap");
        let mut s = String::from("计划名称\n");
        for i in 0..(MAX_ROWS + 10) {
            s.push_str(&format!("计划 {i}\n"));
        }
        let p = temp_file("many.csv", s.as_bytes());
        let r = parse_file(&db, p.to_str().unwrap()).unwrap();
        assert_eq!(r.total, MAX_ROWS as i64 + 10);
        assert_eq!(r.rows.len(), MAX_ROWS);
        assert!(r.warnings.iter().any(|w| w.contains("只读前")));
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
    }
}
