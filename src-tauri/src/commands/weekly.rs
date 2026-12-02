//! 周数据汇总：只做罗列，不做提炼。一周按周一至周日。

use crate::commands::diary::{list_diaries, Diary};
use crate::db::{today, AppError, CmdResult, Db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::{params, params_from_iter, types::Value};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize, Clone)]
pub struct StudySessionRow {
    pub id: i64,
    pub date: String,
    pub minutes: i64,
    pub path_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ReviewLogRow {
    pub id: i64,
    pub card_id: i64,
    pub reviewed_at: String,
    pub quality: i64,
    pub interval_after: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct CompletedMilestoneRow {
    pub id: i64,
    pub title: String,
    pub path_title: String,
    pub done_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct WeeklyData {
    pub week_start: String,
    pub week_end: String,
    pub diaries: Vec<Diary>,
    pub study_sessions: Vec<StudySessionRow>,
    pub review_logs: Vec<ReviewLogRow>,
    pub completed_milestones: Vec<CompletedMilestoneRow>,
}

#[derive(Debug, Serialize, Clone)]
pub struct WeeklyReport {
    pub week_start: String,
    pub week_end: String,
    pub completed: String,
    pub highlights: String,
    pub issues: String,
    pub next_plan: String,
    pub source_snapshot: String,
    pub generated_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
struct ReportSections {
    completed: String,
    highlights: String,
    issues: String,
    next_plan: String,
}

#[derive(Debug, Serialize, Clone)]
struct PendingMilestoneRow {
    id: i64,
    title: String,
    path_title: String,
    due_date: Option<String>,
}

fn monday_of(date: &str) -> CmdResult<NaiveDate> {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| AppError("日期格式应为 YYYY-MM-DD".into()))?;
    let back = d.weekday().num_days_from_monday() as i64;
    Ok(d - Duration::days(back))
}

pub fn collect_weekly_data(db: &Db, week_start: &str) -> CmdResult<WeeklyData> {
    let monday = monday_of(week_start)?;
    let sunday = monday + Duration::days(6);
    let start = monday.format("%Y-%m-%d").to_string();
    let end = sunday.format("%Y-%m-%d").to_string();

    let diaries = list_diaries(db, Some(start.clone()), Some(end.clone()), None, None)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;

    let mut study_stmt = conn.prepare(
        "SELECT id, date, minutes, path_id FROM StudySession
         WHERE date >= ?1 AND date <= ?2 ORDER BY date, id",
    )?;
    let study_sessions = study_stmt
        .query_map(params![start, end], |r| {
            Ok(StudySessionRow {
                id: r.get(0)?,
                date: r.get(1)?,
                minutes: r.get(2)?,
                path_id: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    let mut review_stmt = conn.prepare(
        "SELECT id, card_id, reviewed_at, quality, interval_after FROM ReviewLog
         WHERE reviewed_at >= ?1 AND reviewed_at <= ?2 ORDER BY reviewed_at, id",
    )?;
    let review_logs = review_stmt
        .query_map(
            params![
                format!("{start}T00:00:00"),
                format!("{end}T23:59:59")
            ],
            |r| {
                Ok(ReviewLogRow {
                    id: r.get(0)?,
                    card_id: r.get(1)?,
                    reviewed_at: r.get(2)?,
                    quality: r.get(3)?,
                    interval_after: r.get(4)?,
                })
            },
        )?
        .collect::<Result<_, _>>()?;

    let mut milestone_stmt = conn.prepare(
        "SELECT m.id, m.title, p.title, m.done_at FROM Milestone m
         JOIN Path p ON p.id = m.path_id
         WHERE m.done = 1 AND m.deleted_at IS NULL AND p.deleted_at IS NULL
           AND m.done_at >= ?1 AND m.done_at <= ?2
         ORDER BY m.done_at, m.id",
    )?;
    let completed_milestones = milestone_stmt
        .query_map(
            params![
                format!("{start}T00:00:00"),
                format!("{end}T23:59:59")
            ],
            |r| {
                Ok(CompletedMilestoneRow {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    path_title: r.get(2)?,
                    done_at: r.get(3)?,
                })
            },
        )?
        .collect::<Result<_, _>>()?;

    Ok(WeeklyData {
        week_start: start,
        week_end: end,
        diaries,
        study_sessions,
        review_logs,
        completed_milestones,
    })
}

fn query_report(conn: &rusqlite::Connection, week_start: &str) -> CmdResult<Option<WeeklyReport>> {
    let mut stmt = conn.prepare(
        "SELECT week_start, week_end, completed, highlights, issues, next_plan,
                source_snapshot, generated_at, updated_at
         FROM WeeklyReport WHERE week_start = ?1 AND deleted_at IS NULL",
    )?;
    let mut rows = stmt.query(params![week_start])?;
    match rows.next()? {
        Some(r) => Ok(Some(WeeklyReport {
            week_start: r.get(0)?,
            week_end: r.get(1)?,
            completed: r.get(2)?,
            highlights: r.get(3)?,
            issues: r.get(4)?,
            next_plan: r.get(5)?,
            source_snapshot: r.get(6)?,
            generated_at: r.get(7)?,
            updated_at: r.get(8)?,
        })),
        None => Ok(None),
    }
}

fn pending_milestones(
    db: &Db,
    due_before: Option<&str>,
    due_from: Option<&str>,
) -> CmdResult<Vec<PendingMilestoneRow>> {
    let mut sql = String::from(
        "SELECT m.id, m.title, p.title, m.due_date FROM Milestone m
         JOIN Path p ON p.id = m.path_id
         WHERE m.done = 0 AND m.deleted_at IS NULL AND p.deleted_at IS NULL",
    );
    let mut values: Vec<Value> = Vec::new();
    if let Some(b) = due_before {
        sql.push_str(" AND m.due_date < ?");
        values.push(Value::Text(b.to_string()));
    }
    if let Some(f) = due_from {
        sql.push_str(" AND m.due_date >= ?");
        values.push(Value::Text(f.to_string()));
    }
    sql.push_str(" ORDER BY m.due_date, m.id");
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params_from_iter(values), |r| {
            Ok(PendingMilestoneRow {
                id: r.get(0)?,
                title: r.get(1)?,
                path_title: r.get(2)?,
                due_date: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

fn keyword_lines(text: &str, keywords: &[&str]) -> Vec<String> {
    text.lines()
        .filter(|line| {
            let l = line.trim();
            !l.is_empty() && keywords.iter().any(|k| l.contains(k))
        })
        .map(|line| line.trim().to_string())
        .collect()
}

fn build_sections(
    data: &WeeklyData,
    overdue: &[PendingMilestoneRow],
    upcoming: &[PendingMilestoneRow],
    today: &str,
) -> ReportSections {
    let _ = today; // 逾期判定已在查询时完成，这里保留参数便于后续扩展。
    let mut completed = Vec::new();
    for m in &data.completed_milestones {
        completed.push(format!("- 完成【{}】里程碑：{}", m.path_title, m.title));
    }
    let minutes: i64 = data.study_sessions.iter().map(|s| s.minutes).sum();
    completed.push(format!(
        "- 学习打卡 {} 次，共 {} 分钟；复习 {} 次",
        data.study_sessions.len(),
        minutes,
        data.review_logs.len()
    ));

    let mut highlights = Vec::new();
    for d in data.diaries.iter().filter(|d| d.tags.iter().any(|t| t == "学习")) {
        highlights.push(format!("【{}】", d.date));
        for line in d.content.lines() {
            highlights.push(line.to_string());
        }
    }
    if !data.review_logs.is_empty() {
        let good = data.review_logs.iter().filter(|r| r.quality >= 4).count();
        let rate = good as f64 / data.review_logs.len() as f64 * 100.0;
        highlights.push(format!("- 复习良好率 {rate:.0}%"));
    }
    if highlights.iter().all(|l| l.trim().is_empty()) {
        highlights.push("（待补充）".into());
    }

    const KEYWORDS: &[&str] = &["问题", "困难", "不足", "卡住", "没完成"];
    let mut issues = Vec::new();
    for d in data.diaries.iter().filter(|d| {
        d.tags.iter().any(|t| t == "工作" || t == "生活")
    }) {
        for line in keyword_lines(&d.content, KEYWORDS) {
            issues.push(format!("【{}】{}", d.date, line));
        }
    }
    for m in overdue {
        issues.push(format!("- 逾期未完成：{}", m.title));
    }
    if issues.is_empty() {
        issues.push("（待补充）".into());
    }

    let mut next_plan = Vec::new();
    for m in upcoming {
        next_plan.push(format!("- 推进【{}】：{}", m.path_title, m.title));
    }
    next_plan.push("- （在此补充下周计划）".into());

    ReportSections {
        completed: completed.join("\n"),
        highlights: highlights.join("\n"),
        issues: issues.join("\n"),
        next_plan: next_plan.join("\n"),
    }
}

fn snapshot_json(data: &WeeklyData, overdue: usize, upcoming: usize) -> String {
    let value = serde_json::json!({
        "week_start": data.week_start,
        "week_end": data.week_end,
        "diaries": data.diaries.len(),
        "study_sessions": data.study_sessions.len(),
        "study_minutes": data.study_sessions.iter().map(|s| s.minutes).sum::<i64>(),
        "review_logs": data.review_logs.len(),
        "completed_milestones": data.completed_milestones.len(),
        "overdue_milestones": overdue,
        "upcoming_milestones": upcoming,
    });
    value.to_string()
}

fn write_report(
    db: &Db,
    week_start: &str,
    week_end: &str,
    sections: ReportSections,
    snapshot: String,
    force: bool,
) -> CmdResult<WeeklyReport> {
    let existing = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        query_report(&conn, week_start)?
    };
    let now = crate::db::now_iso();
    let generated_at = existing
        .as_ref()
        .map(|r| r.generated_at.clone())
        .unwrap_or_else(|| now.clone());

    let (completed, highlights, issues, next_plan) = if force {
        (
            sections.completed,
            sections.highlights,
            sections.issues,
            sections.next_plan,
        )
    } else if let Some(old) = &existing {
        (
            if old.completed.trim().is_empty() { sections.completed } else { old.completed.clone() },
            if old.highlights.trim().is_empty() { sections.highlights } else { old.highlights.clone() },
            if old.issues.trim().is_empty() { sections.issues } else { old.issues.clone() },
            if old.next_plan.trim().is_empty() { sections.next_plan } else { old.next_plan.clone() },
        )
    } else {
        (
            sections.completed,
            sections.highlights,
            sections.issues,
            sections.next_plan,
        )
    };

    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "INSERT INTO WeeklyReport(week_start, week_end, completed, highlights, issues, next_plan,
                                      source_snapshot, generated_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(week_start) DO UPDATE SET
               week_end = excluded.week_end,
               completed = excluded.completed,
               highlights = excluded.highlights,
               issues = excluded.issues,
               next_plan = excluded.next_plan,
               source_snapshot = excluded.source_snapshot,
               updated_at = excluded.updated_at,
               deleted_at = NULL",
            params![
                week_start,
                week_end,
                completed,
                highlights,
                issues,
                next_plan,
                snapshot,
                generated_at,
                now
            ],
        )?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    query_report(&conn, week_start)?.ok_or_else(|| AppError("周报保存后未能读回".into()))
}

fn generate_report(db: &Db, week_start_input: &str, force: bool) -> CmdResult<WeeklyReport> {
    let data = collect_weekly_data(db, week_start_input)?;
    let next_monday = shift_date_str(&data.week_start, 7)?;
    let overdue = pending_milestones(db, Some(&today()), None)?;
    let upcoming = pending_milestones(db, None, Some(&next_monday))?;
    let sections = build_sections(&data, &overdue, &upcoming, &today());
    let snapshot = snapshot_json(&data, overdue.len(), upcoming.len());
    write_report(
        db,
        &data.week_start,
        &data.week_end,
        sections,
        snapshot,
        force,
    )
}

fn shift_date_str(date: &str, days: i64) -> CmdResult<String> {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| AppError("日期格式应为 YYYY-MM-DD".into()))?;
    Ok((d + Duration::days(days)).format("%Y-%m-%d").to_string())
}

#[tauri::command]
pub fn weekly_data(db: State<Db>, week_start: String) -> CmdResult<WeeklyData> {
    collect_weekly_data(db.inner(), &week_start)
}

#[tauri::command]
pub fn weekly_report_get(db: State<Db>, week_start: String) -> CmdResult<Option<WeeklyReport>> {
    let monday = monday_of(&week_start)?;
    let key = monday.format("%Y-%m-%d").to_string();
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    query_report(&conn, &key)
}

#[tauri::command]
pub fn weekly_report_generate(db: State<Db>, week_start: String) -> CmdResult<WeeklyReport> {
    generate_report(db.inner(), &week_start, false)
}

#[tauri::command]
pub fn weekly_report_reset(db: State<Db>, week_start: String) -> CmdResult<WeeklyReport> {
    generate_report(db.inner(), &week_start, true)
}

fn save_report_sections(
    db: &Db,
    week_start: &str,
    completed: &str,
    highlights: &str,
    issues: &str,
    next_plan: &str,
) -> CmdResult<WeeklyReport> {
    let monday = monday_of(week_start)?;
    let key = monday.format("%Y-%m-%d").to_string();
    let end = (monday + Duration::days(6)).format("%Y-%m-%d").to_string();
    let now = crate::db::now_iso();
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "INSERT INTO WeeklyReport(week_start, week_end, completed, highlights, issues, next_plan,
                                      source_snapshot, generated_at, updated_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, '{}', ?7, ?7)
             ON CONFLICT(week_start) DO UPDATE SET
               completed = excluded.completed,
               highlights = excluded.highlights,
               issues = excluded.issues,
               next_plan = excluded.next_plan,
               updated_at = excluded.updated_at,
               deleted_at = NULL",
            params![key, end, completed, highlights, issues, next_plan, now],
        )?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    query_report(&conn, &key)?.ok_or_else(|| AppError("周报保存后未能读回".into()))
}

#[tauri::command]
pub fn weekly_report_save(
    db: State<Db>,
    week_start: String,
    completed: String,
    highlights: String,
    issues: String,
    next_plan: String,
) -> CmdResult<WeeklyReport> {
    save_report_sections(
        db.inner(),
        &week_start,
        &completed,
        &highlights,
        &issues,
        &next_plan,
    )
}

fn query_all_reports(conn: &rusqlite::Connection) -> CmdResult<Vec<WeeklyReport>> {
    let mut stmt = conn.prepare(
        "SELECT week_start, week_end, completed, highlights, issues, next_plan,
                source_snapshot, generated_at, updated_at
         FROM WeeklyReport WHERE deleted_at IS NULL ORDER BY week_start DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(WeeklyReport {
            week_start: r.get(0)?,
            week_end: r.get(1)?,
            completed: r.get(2)?,
            highlights: r.get(3)?,
            issues: r.get(4)?,
            next_plan: r.get(5)?,
            source_snapshot: r.get(6)?,
            generated_at: r.get(7)?,
            updated_at: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn list_reports(db: &Db, keyword: Option<String>) -> CmdResult<Vec<WeeklyReport>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut rows = query_all_reports(&conn)?;
    if let Some(k) = keyword {
        let needle = k.trim().to_lowercase();
        if !needle.is_empty() {
            rows.retain(|r| {
                [&r.completed, &r.highlights, &r.issues, &r.next_plan]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&needle))
            });
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn weekly_report_list(db: State<Db>, keyword: Option<String>) -> CmdResult<Vec<WeeklyReport>> {
    list_reports(db.inner(), keyword)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::diary::create_diary;
    use crate::db::Db;
    use rusqlite::params;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-weekly-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    #[test]
    fn week_starts_on_monday_even_if_midweek_date_passed() {
        let (db, dir) = temp_db("monday");
        let data = collect_weekly_data(&db, "2026-12-02").unwrap();
        assert_eq!(data.week_start, "2026-11-30");
        assert_eq!(data.week_end, "2026-12-06");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn weekly_data_lists_all_four_sources() {
        let (db, dir) = temp_db("sources");
        create_diary(&db, "2026-12-01", "周一日记", vec!["学习".into()]).unwrap();
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO StudySession(date, minutes) VALUES('2026-12-02', 45)",
                params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO ReviewCard(source_type, source_ref, due_date) VALUES('note','卡片','2026-12-01')",
                params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO ReviewLog(card_id, reviewed_at, quality, interval_after) VALUES(1,'2026-12-02T10:00:00+08:00',4,3)",
                params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Path(title, type, status) VALUES('统计课程','course','active')",
                params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Milestone(path_id, title, ord, done, done_at) VALUES(1,'完成第一章',1,1,'2026-12-03T09:00:00+08:00')",
                params![],
            )
            .unwrap();
        }
        let data = collect_weekly_data(&db, "2026-11-30").unwrap();
        assert_eq!(data.diaries.len(), 1);
        assert_eq!(data.study_sessions.len(), 1);
        assert_eq!(data.review_logs.len(), 1);
        assert_eq!(data.completed_milestones.len(), 1);
        assert_eq!(data.completed_milestones[0].path_title, "统计课程");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn weekly_data_excludes_out_of_range_rows() {
        let (db, dir) = temp_db("range");
        create_diary(&db, "2026-11-29", "上周日", vec![]).unwrap();
        create_diary(&db, "2026-11-30", "本周一", vec![]).unwrap();
        let data = collect_weekly_data(&db, "2026-11-30").unwrap();
        assert_eq!(data.diaries.len(), 1);
        assert_eq!(data.diaries[0].date, "2026-11-30");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn seed_report_data(db: &Db) -> String {
        let monday = monday_of(&today()).unwrap().format("%Y-%m-%d").to_string();
        let tuesday = shift_date_str(&monday, 1).unwrap();
        let overdue = shift_date_str(&today(), -1).unwrap();
        let upcoming = shift_date_str(&today(), 14).unwrap();
        create_diary(db, &monday, "学到复习算法\n周末再练一遍", vec!["学习".into()]).unwrap();
        create_diary(db, &tuesday, "开会卡住了", vec!["工作".into()]).unwrap();
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO StudySession(date, minutes) VALUES(?1, 30)",
                params![monday],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO ReviewCard(source_type, source_ref, due_date) VALUES('note','卡片',?1)",
                params![monday],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO ReviewLog(card_id, reviewed_at, quality, interval_after)
                 VALUES(1, ?1, 5, 4)",
                params![format!("{monday}T10:00:00+08:00")],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Path(title, type, status) VALUES('统计课程','course','active')",
                params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Milestone(path_id, title, ord, done, done_at)
                 VALUES(1,'完成第一章',1,1,?1)",
                params![format!("{tuesday}T09:00:00+08:00")],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Milestone(path_id, title, ord, due_date)
                 VALUES(1,'补旧笔记',2,?1)",
                params![overdue],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Milestone(path_id, title, ord, due_date)
                 VALUES(1,'准备第二章',3,?1)",
                params![upcoming],
            )
            .unwrap();
        }
        monday
    }

    #[test]
    fn report_template_uses_four_fixed_sections() {
        let (db, dir) = temp_db("template");
        let monday = seed_report_data(&db);
        let report = generate_report(&db, &monday, false).unwrap();
        assert!(report.completed.contains("完成【统计课程】里程碑：完成第一章"));
        assert!(report.completed.contains("学习打卡 1 次，共 30 分钟；复习 1 次"));
        assert!(report.highlights.contains("学到复习算法"));
        assert!(report.highlights.contains("复习良好率 100%"));
        assert!(report.issues.contains("开会卡住了"));
        assert!(report.issues.contains("逾期未完成：补旧笔记"));
        assert!(
            report.next_plan.contains("推进【统计课程】：准备第二章"),
            "next_plan={}",
            report.next_plan
        );
        assert!(report.next_plan.contains("（在此补充下周计划）"));
        assert!(report.source_snapshot.contains("\"diaries\":2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn generate_does_not_overwrite_manual_text() {
        let (db, dir) = temp_db("keep");
        let monday = seed_report_data(&db);
        generate_report(&db, &monday, false).unwrap();
        save_report_sections(&db, &monday, "手写完成项", "手写亮点", "手写问题", "手写计划").unwrap();
        let again = generate_report(&db, &monday, false).unwrap();
        assert_eq!(again.completed, "手写完成项");
        assert_eq!(again.highlights, "手写亮点");
        assert_eq!(again.issues, "手写问题");
        assert_eq!(again.next_plan, "手写计划");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reset_overwrites_manual_text_with_template() {
        let (db, dir) = temp_db("reset");
        let monday = seed_report_data(&db);
        generate_report(&db, &monday, false).unwrap();
        save_report_sections(&db, &monday, "手写完成项", "手写亮点", "手写问题", "手写计划").unwrap();
        let reset = generate_report(&db, &monday, true).unwrap();
        assert!(reset.completed.contains("完成【统计课程】里程碑：完成第一章"));
        assert_ne!(reset.completed, "手写完成项");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn report_list_filters_by_keyword() {
        let (db, dir) = temp_db("list");
        let monday = seed_report_data(&db);
        generate_report(&db, &monday, false).unwrap();
        let all = list_reports(&db, None).unwrap();
        assert_eq!(all.len(), 1);
        let matched = list_reports(&db, Some("复习算法".into())).unwrap();
        assert_eq!(matched.len(), 1);
        let missed = list_reports(&db, Some("不存在的词".into())).unwrap();
        assert!(missed.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
