//! CSV 导出（0.14.0）：任务清单与专注记录。
//!
//! 为什么单独做 CSV 而不是再叠一个 xlsx：
//! 周报的 xlsx 有合并单元格、配色、固定版式，是「要交出去的表」；
//! 这里的用途是「拿去自己算」—— 透视、拉数、喂给别的工具。
//! CSV 谁都能读，也永远不会因为版式调整而变形。
//!
//! 两个细节决定这个文件能不能直接用：
//! 1) 开头写 UTF-8 BOM：不写的话 Excel 会按 GBK 解，中文全是乱码。
//! 2) 行尾用 CRLF、含逗号/引号/换行的字段加引号并把内部引号翻倍：
//!    这是 RFC 4180 的口径，Excel 和 pandas 都认。

use crate::commands::plan::STATUSES;
use crate::db::{today, AppError, CmdResult, Db};
use crate::dates::parse_day;
use rusqlite::{params_from_iter, types::Value, Connection};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
pub struct CsvResult {
    pub path: String,
    pub rows: i64,
}

fn esc(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn line(fields: &[String]) -> String {
    let mut s = fields.iter().map(|f| esc(f)).collect::<Vec<_>>().join(",");
    s.push_str("\r\n");
    s
}

fn track_label(track: &str) -> &str {
    match track {
        "work" => "工作",
        "life" => "生活",
        _ => "学习",
    }
}

fn status_label(status: &str) -> &str {
    match status {
        "todo" => "待开始",
        "doing" => "进行中",
        "done" => "已完成",
        "cancelled" => "已取消",
        _ => status,
    }
}

#[derive(Debug, Default)]
pub struct PlanFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub track: Option<String>,
    pub status: Option<String>,
}

fn check_filter(filter: &PlanFilter) -> CmdResult<()> {
    if let Some(f) = filter.from.as_deref().filter(|s| !s.trim().is_empty()) {
        parse_day(f)?;
    }
    if let Some(t) = filter.to.as_deref().filter(|s| !s.trim().is_empty()) {
        parse_day(t)?;
    }
    if let Some(track) = filter.track.as_deref().filter(|s| !s.trim().is_empty()) {
        if !crate::commands::plan::TRACKS.contains(&track) {
            return Err(AppError("方向只能是 study、work、life".into()));
        }
    }
    if let Some(status) = filter.status.as_deref().filter(|s| !s.trim().is_empty()) {
        if !STATUSES.contains(&status) {
            return Err(AppError(
                "状态只能是 todo、doing、done、cancelled".into(),
            ));
        }
    }
    Ok(())
}

pub fn plans_csv(conn: &Connection, filter: &PlanFilter, as_of: &str) -> CmdResult<String> {
    check_filter(filter)?;
    let mut where_sql = String::from("p.deleted_at IS NULL");
    let mut args: Vec<Value> = Vec::new();
    if let Some(from) = filter.from.as_deref().filter(|s| !s.trim().is_empty()) {
        where_sql.push_str(" AND p.start_date >= ?");
        args.push(Value::Text(from.trim().to_string()));
    }
    if let Some(to) = filter.to.as_deref().filter(|s| !s.trim().is_empty()) {
        where_sql.push_str(" AND p.start_date <= ?");
        args.push(Value::Text(to.trim().to_string()));
    }
    if let Some(track) = filter.track.as_deref().filter(|s| !s.trim().is_empty()) {
        where_sql.push_str(" AND p.track = ?");
        args.push(Value::Text(track.trim().to_string()));
    }
    if let Some(status) = filter.status.as_deref().filter(|s| !s.trim().is_empty()) {
        where_sql.push_str(" AND p.status = ?");
        args.push(Value::Text(status.trim().to_string()));
    }

    let sql = format!(
        "SELECT p.title, COALESCE(pp.title, ''), p.track, p.status, p.priority,
                p.start_date, p.end_date, p.estimate_minutes,
                (SELECT CAST(ROUND(COALESCE(SUM(r.duration), 0)) AS INTEGER) FROM TimerRecord r
                   WHERE r.plan_id = p.id AND r.mode = 'focus' AND r.deleted_at IS NULL),
                p.progress,
                COALESCE(g.title, ''), COALESCE(pa.title, ''),
                (SELECT group_concat(COALESCE(tp.name || ' / ', '') || t.name, '、')
                   FROM PlanTag pt JOIN Tag t ON t.id = pt.tag_id
                   LEFT JOIN Tag tp ON tp.id = t.parent_id
                  WHERE pt.plan_id = p.id AND t.deleted_at IS NULL),
                COALESCE(p.content, ''), COALESCE(p.note, '')
           FROM Plan p
           LEFT JOIN Plan pp ON pp.id = p.parent_id
           LEFT JOIN Goal g ON g.id = p.goal_id
           LEFT JOIN Path pa ON pa.id = p.project_id
          WHERE {where_sql}
          ORDER BY p.start_date, p.priority, p.parent_id IS NOT NULL, p.ord, p.id"
    );

    let mut out = String::from("\u{feff}");
    out.push_str(&line(
        &[
            "任务".into(),
            "父任务".into(),
            "方向".into(),
            "状态".into(),
            "优先级".into(),
            "开始日".into(),
            "截止日".into(),
            "预计分钟".into(),
            "专注分钟".into(),
            "进度".into(),
            "目标".into(),
            "项目".into(),
            "标签".into(),
            "内容".into(),
            "备注".into(),
            "是否逾期".into(),
        ]
        .map(|s: &str| s.to_string()),
    ));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, Option<i64>>(7)?,
            r.get::<_, i64>(8)?,
            r.get::<_, i64>(9)?,
            r.get::<_, String>(10)?,
            r.get::<_, String>(11)?,
            r.get::<_, Option<String>>(12)?,
            r.get::<_, String>(13)?,
            r.get::<_, String>(14)?,
        ))
    })?;

    for row in rows {
        let (title, parent, track, status, priority, start, end, est, focus, progress, goal, project, tags, content, note) = row?;
        // 逾期是算出来的，与界面上「逾期」的判定保持一致：未完成且截止日早于今天
        let overdue = status != "done" && status != "cancelled" && end.as_str() < as_of;
        out.push_str(&line(&[
            title,
            parent,
            track_label(&track).to_string(),
            status_label(&status).to_string(),
            match priority {
                1 => "高".to_string(),
                3 => "低".to_string(),
                _ => "中".to_string(),
            },
            start,
            end,
            est.map(|m| m.to_string()).unwrap_or_default(),
            focus.to_string(),
            format!("{progress}%"),
            goal,
            project,
            tags.unwrap_or_default(),
            content,
            note,
            if overdue { "是".into() } else { String::new() },
        ]));
    }
    Ok(out)
}

pub fn timers_csv(
    conn: &Connection,
    from: Option<&str>,
    to: Option<&str>,
) -> CmdResult<String> {
    let mut where_sql = String::from("deleted_at IS NULL");
    let mut args: Vec<Value> = Vec::new();
    if let Some(f) = from.filter(|s| !s.trim().is_empty()) {
        parse_day(f.trim())?;
        where_sql.push_str(" AND substr(start_time, 1, 10) >= ?");
        args.push(Value::Text(f.trim().to_string()));
    }
    if let Some(t) = to.filter(|s| !s.trim().is_empty()) {
        parse_day(t.trim())?;
        where_sql.push_str(" AND substr(start_time, 1, 10) <= ?");
        args.push(Value::Text(t.trim().to_string()));
    }
    let sql = format!(
        "SELECT start_time, end_time, duration, mode, COALESCE(plan_title, ''),
                COALESCE(note, '')
           FROM TimerRecord WHERE {where_sql}
          ORDER BY start_time"
    );
    let mut out = String::from("\u{feff}");
    out.push_str(&line(
        &["日期", "开始", "结束", "分钟", "类型", "任务", "备注"]
            .map(|s: &str| s.to_string()),
    ));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
        ))
    })?;
    for row in rows {
        let (start, end, duration, mode, plan, note) = row?;
        let day = start.chars().take(10).collect::<String>();
        let hhmm = |iso: &str| {
            // RFC3339 的 "2026-12-05T09:30:00+08:00" → "09:30"
            iso.split('T')
                .nth(1)
                .map(|t| t.chars().take(5).collect::<String>())
                .unwrap_or_default()
        };
        out.push_str(&line(&[
            day,
            hhmm(&start),
            hhmm(&end),
            duration.to_string(),
            if mode == "focus" { "专注".into() } else { "休息".into() },
            plan,
            note,
        ]));
    }
    Ok(out)
}

fn resolve_path(path: &str, default_name: &str) -> std::path::PathBuf {
    let mut target = std::path::PathBuf::from(path.trim());
    if target.as_os_str().is_empty() {
        target = std::env::temp_dir().join(default_name);
    }
    if target.extension().is_none() {
        target.set_extension("csv");
    }
    target
}

fn write_csv(path: &std::path::Path, body: &str) -> CmdResult<(String, i64)> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, body.as_bytes())?;
    let rows = body.matches("\r\n").count().saturating_sub(1) as i64;
    Ok((path.to_string_lossy().to_string(), rows))
}

#[tauri::command]
pub async fn plan_export_csv(
    db: State<'_, Db>,
    path: String,
    from: Option<String>,
    to: Option<String>,
    track: Option<String>,
    status: Option<String>,
) -> CmdResult<CsvResult> {
    let filter = PlanFilter {
        from,
        to,
        track,
        status,
    };
    let target = resolve_path(&path, "拾级-任务.csv");
    let body = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        plans_csv(&conn, &filter, &today())?
    };
    let lines = body.matches("\r\n").count().saturating_sub(1) as i64;
    let (saved, _) = crate::db::off_main(move || write_csv(&target, &body)).await?;
    Ok(CsvResult {
        path: saved,
        rows: lines,
    })
}

#[tauri::command]
pub async fn timer_export_csv(
    db: State<'_, Db>,
    path: String,
    from: Option<String>,
    to: Option<String>,
) -> CmdResult<CsvResult> {
    let target = resolve_path(&path, "拾级-专注记录.csv");
    let body = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        timers_csv(&conn, from.as_deref(), to.as_deref())?
    };
    let lines = body.matches("\r\n").count().saturating_sub(1) as i64;
    let (saved, _) = crate::db::off_main(move || write_csv(&target, &body)).await?;
    Ok(CsvResult {
        path: saved,
        rows: lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{create_plan, PlanCreate};
    use crate::commands::tag;
    use crate::commands::timer::{create_record, TimerCreate};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-csv-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    #[test]
    fn header_and_bom() {
        let (db, dir) = temp_db("empty");
        let body = plans_csv(&db.0.lock().unwrap(), &PlanFilter::default(), "2026-12-05").unwrap();
        assert!(body.starts_with('\u{feff}'));
        assert!(body.contains("任务,父任务,方向"));
        assert!(body.ends_with("\r\n"));
        assert_eq!(body.matches("\r\n").count(), 1); // 只有表头
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn commas_quotes_and_newlines_are_escaped() {
        let (db, dir) = temp_db("esc");
        create_plan(
            &db,
            PlanCreate {
                title: "含,逗号".into(),
                content: Some("有\"引号\"\n有换行".into()),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-01".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let body = plans_csv(&db.0.lock().unwrap(), &PlanFilter::default(), "2026-12-05").unwrap();
        assert!(body.contains("\"含,逗号\""));
        assert!(body.contains("\"有\"\"引号\"\"\n有换行\""));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn filters_and_labels() {
        let (db, dir) = temp_db("filter");
        let tag = tag::create_tag(&db, "保险", None).unwrap();
        create_plan(
            &db,
            PlanCreate {
                title: "已完成的".into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-01".into()),
                track: Some("work".into()),
                tags: Some(vec![tag.id]),
                ..Default::default()
            },
        )
        .unwrap();
        create_plan(
            &db,
            PlanCreate {
                title: "逾期的".into(),
                start_date: Some("2026-11-01".into()),
                end_date: Some("2026-11-02".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let conn = db.0.lock().unwrap();
        let all = plans_csv(&conn, &PlanFilter::default(), "2026-12-05").unwrap();
        assert!(all.contains("工作"));
        assert!(all.contains("保险"));
        assert!(all.contains("逾期的,,") || all.contains("逾期的"));
        // 逾期列只对未完成且过期的行填「是」
        let overdue_row = all
            .lines()
            .find(|l| l.starts_with("逾期的"))
            .unwrap()
            .to_string();
        assert!(overdue_row.ends_with(",是"));

        let filtered = plans_csv(
            &conn,
            &PlanFilter {
                track: Some("work".into()),
                ..Default::default()
            },
            "2026-12-05",
        )
        .unwrap();
        assert!(filtered.contains("已完成的"));
        assert!(!filtered.contains("逾期的"));

        let bad = plans_csv(
            &conn,
            &PlanFilter {
                status: Some("bogus".into()),
                ..Default::default()
            },
            "2026-12-05",
        );
        assert!(bad.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn timer_csv_has_day_and_clock() {
        let (db, dir) = temp_db("timer");
        let plan = create_plan(
            &db,
            PlanCreate {
                title: "读书".into(),
                start_date: Some("2026-12-05".into()),
                end_date: Some("2026-12-05".into()),
                ..Default::default()
            },
        )
        .unwrap();
        create_record(
            &db,
            TimerCreate {
                plan_id: Some(plan.id),
                start_time: "2026-12-05T09:30:00+08:00".into(),
                end_time: "2026-12-05T10:00:00+08:00".into(),
                duration: 30.0,
                mode: "focus".into(),
                note: Some("第一章".into()),
            },
        )
        .unwrap();
        let body = timers_csv(&db.0.lock().unwrap(), Some("2026-12-01"), Some("2026-12-31")).unwrap();
        assert!(body.contains("2026-12-05,09:30,10:00,30,专注,读书,第一章"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn path_defaults_to_csv_extension() {
        assert_eq!(
            resolve_path("/tmp/x/报表", "d.csv").to_string_lossy(),
            "/tmp/x/报表.csv"
        );
        assert_eq!(
            resolve_path("/tmp/x/报表.txt", "d.csv")
                .extension()
                .unwrap()
                .to_string_lossy(),
            "txt"
        );
    }
}
