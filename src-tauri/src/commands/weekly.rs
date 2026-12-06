//! 周数据汇总：只做罗列，不做提炼。一周按周一至周日。

use crate::commands::diary::{list_diaries, Diary};
use crate::db::{today, AppError, CmdResult, Db};
use chrono::{Duration, NaiveDate};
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
    /// draft / submitted：新版周报按六段填报后才有意义，旧周报一律 draft
    pub status: String,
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

/// 与本周有日期交集但尚未完成的计划，用于「下周计划」建议。
#[derive(Debug, Serialize, Clone)]
pub struct PlanWeekItem {
    pub id: i64,
    pub title: String,
    pub priority: i64,
    pub start_date: String,
    pub end_date: String,
    pub status: String,
    pub overdue: bool,
}

/// 本周计划完成情况。`rate` 为 null 表示本周没有计划，前端显示空态而不是 0%。
#[derive(Debug, Serialize, Clone)]
pub struct PlanWeekStats {
    pub week_start: String,
    pub week_end: String,
    pub total: i64,
    pub done: i64,
    pub pending: i64,
    pub overdue: i64,
    pub rate: Option<f64>,
    pub items: Vec<PlanWeekItem>,
}

#[derive(Debug, Clone, Default)]
struct PlanBlocks {
    issues: String,
    next_plan: String,
}

/// 建议块的标记行：重复写入时按它替换旧块，不叠加。
const PLAN_BLOCK_MARK: &str = "【来自计划模块】";
/// 建议块里最多列几条未完成计划，多出来的给一条汇总。
const MAX_BLOCK_ITEMS: usize = 10;

fn monday_of(date: &str) -> CmdResult<NaiveDate> {
    crate::dates::monday_of(date)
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

/// 本周计划完成情况：与本周有交集（`start_date <= 周日` 且 `end_date >= 周一`）的计划。
/// 完成数还要求 `done_at` 落在本周，避免把上周做完、本周还在排期里的条目录进来。
pub fn plan_week_stats(db: &Db, week_start: &str) -> CmdResult<PlanWeekStats> {
    let monday = monday_of(week_start)?;
    let sunday = monday + Duration::days(6);
    let start = monday.format("%Y-%m-%d").to_string();
    let end = sunday.format("%Y-%m-%d").to_string();
    let today_str = today();

    let mut total = 0i64;
    let mut done = 0i64;
    let mut overdue = 0i64;
    let mut items: Vec<PlanWeekItem> = Vec::new();

    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let mut stmt = conn.prepare(
            // 取消的任务不算进本周计划：它既不是「欠着的」，也不该拉低完成率
            "SELECT id, title, priority, start_date, end_date, status, done_at
             FROM Plan
             WHERE deleted_at IS NULL AND status <> 'cancelled'
               AND start_date <= ?1 AND end_date >= ?2",
        )?;
        let rows = stmt.query_map(params![end, start], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })?;

        for row in rows {
            let (id, title, priority, start_date, end_date, status, done_at) = row?;
            total += 1;
            if status == "done" {
                // 只比日期部分：done_at 是带时区的 RFC3339，字符串前缀就是本地日期
                let day = done_at.as_deref().and_then(|s| s.get(0..10)).unwrap_or("");
                if day >= start.as_str() && day <= end.as_str() {
                    done += 1;
                }
                continue;
            }
            let late = end_date.as_str() < today_str.as_str();
            if late {
                overdue += 1;
            }
            items.push(PlanWeekItem {
                id,
                title,
                priority,
                start_date,
                end_date,
                status,
                overdue: late,
            });
        }
    }

    // 未完成清单按「优先级 → 截止日期 → id」排，和计划列表页一致
    items.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then_with(|| a.end_date.cmp(&b.end_date))
            .then_with(|| a.id.cmp(&b.id))
    });

    let rate = if total > 0 {
        Some(done as f64 / total as f64)
    } else {
        None
    };

    Ok(PlanWeekStats {
        week_start: start,
        week_end: end,
        total,
        done,
        pending: items.len() as i64,
        overdue,
        rate,
        items,
    })
}

/// 把统计变成两段建议文字。本周没有计划时两段都为空，不往周报里塞空块。
/// 「下周工作计划」到底带哪一批计划。
///
/// 优先带**下周已排**的计划——这一栏写的就是下周要做什么。下周还没排时，
/// 才退回**本周没做完**的条目（它也是下周确实要接着推的事），并把开头写明，
/// 免得读者以为是下周的排期。
struct NextPlanPick {
    items: Vec<PlanWeekItem>,
    from_next: bool,
    week_start: String,
    week_end: String,
}

fn pick_next_plan(db: &Db, cur: &PlanWeekStats) -> CmdResult<NextPlanPick> {
    let start = shift_date_str(&cur.week_start, 7)?;
    let end = shift_date_str(&cur.week_end, 7)?;
    let next = plan_week_stats(db, &start)?;
    if !next.items.is_empty() {
        return Ok(NextPlanPick {
            items: next.items,
            from_next: true,
            week_start: start,
            week_end: end,
        });
    }
    Ok(NextPlanPick {
        items: cur.items.clone(),
        from_next: false,
        week_start: start,
        week_end: end,
    })
}

/// `2026-12-07` → `12/7`，块里写周区间用。
fn month_day(date: &str) -> String {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| d.format("%-m/%-d").to_string())
        .unwrap_or_else(|_| date.to_string())
}

fn plan_blocks(stats: &PlanWeekStats, pick: &NextPlanPick) -> PlanBlocks {
    // 完成率与逾期讲的是本周，跟「下周计划」无关，所以照旧用本周统计
    let mut issues = String::new();
    if stats.total > 0 {
        let percent = stats.rate.unwrap_or(0.0) * 100.0;
        issues = format!(
            "{PLAN_BLOCK_MARK}\n- 计划完成率 {percent:.0}%（完成 {} / 共 {}）",
            stats.done, stats.total
        );
        if stats.overdue > 0 {
            issues.push_str(&format!("\n- 逾期未完成 {} 条", stats.overdue));
        }
    }

    let mut next_plan = String::new();
    if !pick.items.is_empty() {
        next_plan.push_str(PLAN_BLOCK_MARK);
        if pick.from_next {
            next_plan.push_str(&format!(
                "\n下周（{}–{}）已排：",
                month_day(&pick.week_start),
                month_day(&pick.week_end)
            ));
        } else {
            next_plan.push_str("\n本周还没收尾，接着推进：");
        }
        for item in pick.items.iter().take(MAX_BLOCK_ITEMS) {
            next_plan.push_str(&format!(
                "\n- [计划] {}（{} 截止）",
                item.title, item.end_date
            ));
        }
        if pick.items.len() > MAX_BLOCK_ITEMS {
            next_plan.push_str(&format!(
                "\n- 另有 {} 条没列出，去计划页看全部",
                pick.items.len() - MAX_BLOCK_ITEMS
            ));
        }
        // 下周已经排了计划时，本周的欠账单独提醒一句，别让它悄悄消失
        if pick.from_next && stats.pending > 0 {
            next_plan.push_str(&format!(
                "\n- 另外，本周还有 {} 条没完成，记得收尾",
                stats.pending
            ));
        }
    }

    PlanBlocks { issues, next_plan }
}

/// 追加建议块：段里已有旧块就整块替换（保留块前的用户文字），没有就接在末尾。
fn merge_plan_block(current: &str, block: &str) -> String {
    if block.is_empty() {
        return current.to_string();
    }
    let trimmed = current.trim_end();
    if let Some(pos) = trimmed.find(PLAN_BLOCK_MARK) {
        let head = trimmed[..pos].trim_end();
        return if head.is_empty() {
            block.to_string()
        } else {
            format!("{head}\n\n{block}")
        };
    }
    if trimmed.is_empty() {
        block.to_string()
    } else {
        format!("{trimmed}\n\n{block}")
    }
}

fn query_report(conn: &rusqlite::Connection, week_start: &str) -> CmdResult<Option<WeeklyReport>> {
    let mut stmt = conn.prepare(
        "SELECT week_start, week_end, completed, highlights, issues, next_plan,
                source_snapshot, generated_at, updated_at, status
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
            status: r.get(9)?,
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

fn snapshot_json(
    data: &WeeklyData,
    overdue: usize,
    upcoming: usize,
    plans: &PlanWeekStats,
) -> String {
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
        "plan_total": plans.total,
        "plan_done": plans.done,
        "plan_pending": plans.pending,
        "plan_overdue": plans.overdue,
    });
    value.to_string()
}

fn write_report(
    db: &Db,
    week_start: &str,
    week_end: &str,
    sections: ReportSections,
    snapshot: String,
    blocks: &PlanBlocks,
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

    // 计划建议块统一在这里合并：空段落直接写入，有用户文字就接在末尾
    let issues = merge_plan_block(&issues, &blocks.issues);
    let next_plan = merge_plan_block(&next_plan, &blocks.next_plan);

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
    let stats = plan_week_stats(db, &data.week_start)?;
    let pick = pick_next_plan(db, &stats)?;
    let blocks = plan_blocks(&stats, &pick);
    let snapshot = snapshot_json(&data, overdue.len(), upcoming.len(), &stats);
    write_report(
        db,
        &data.week_start,
        &data.week_end,
        sections,
        snapshot,
        &blocks,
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

/// 把计划建议写进指定段落：`all` / `issues` / `next_plan`。重复调用是幂等的。
fn apply_suggestions(db: &Db, week_start: &str, target: &str) -> CmdResult<WeeklyReport> {
    if !matches!(target, "all" | "issues" | "next_plan") {
        return Err(AppError("target 只能是 all / issues / next_plan".into()));
    }
    let key = monday_of(week_start)?.format("%Y-%m-%d").to_string();
    let existing = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        query_report(&conn, &key)?
    };
    // 还没有周报就先按模板生成一份，再往里补建议
    let report = match existing {
        Some(r) => r,
        None => generate_report(db, week_start, false)?,
    };
    let stats = plan_week_stats(db, &report.week_start)?;
    let pick = pick_next_plan(db, &stats)?;
    let blocks = plan_blocks(&stats, &pick);
    if blocks.issues.is_empty() && blocks.next_plan.is_empty() {
        return Ok(report);
    }

    let mut issues = report.issues.clone();
    let mut next_plan = report.next_plan.clone();
    if matches!(target, "all" | "issues") {
        issues = merge_plan_block(&issues, &blocks.issues);
    }
    if matches!(target, "all" | "next_plan") {
        next_plan = merge_plan_block(&next_plan, &blocks.next_plan);
    }
    save_report_sections(
        db,
        &report.week_start,
        &report.completed,
        &report.highlights,
        &issues,
        &next_plan,
    )
}

#[tauri::command]
pub fn week_plan_stats(db: State<Db>, week_start: String) -> CmdResult<PlanWeekStats> {
    plan_week_stats(db.inner(), &week_start)
}

/// 「下周工作计划」的一段现成文本，前端直接塞进输入框。
///
/// 块文本只在这里生成一份，前端不再自己拼——两处拼两套文案，早晚会不一致。
#[derive(Debug, Serialize)]
pub struct NextPlanPreview {
    pub text: String,
    /// 这段文本里有几条计划
    pub count: usize,
    /// true：来自下周已排的计划；false：下周没排，退回本周未完成的
    pub from_next_week: bool,
    /// 这段文本对应的周区间（from_next_week 为 true 时是下周）
    pub week_start: String,
    pub week_end: String,
    /// 本周还有几条没完成，用于「下周已排 + 本周欠账」的提示
    pub pending_this_week: i64,
}

fn next_plan_preview_at(db: &Db, week_start: &str) -> CmdResult<NextPlanPreview> {
    let key = monday_of(week_start)?.format("%Y-%m-%d").to_string();
    let cur = plan_week_stats(db, &key)?;
    let pick = pick_next_plan(db, &cur)?;
    let text = plan_blocks(&cur, &pick).next_plan;
    Ok(NextPlanPreview {
        count: pick.items.len(),
        text,
        from_next_week: pick.from_next,
        week_start: pick.week_start,
        week_end: pick.week_end,
        pending_this_week: cur.pending,
    })
}

#[tauri::command]
pub fn week_next_plan_preview(db: State<Db>, week_start: String) -> CmdResult<NextPlanPreview> {
    next_plan_preview_at(db.inner(), &week_start)
}

#[tauri::command]
pub fn week_report_apply_suggestions(
    db: State<Db>,
    week_start: String,
    target: Option<String>,
) -> CmdResult<WeeklyReport> {
    apply_suggestions(db.inner(), &week_start, target.as_deref().unwrap_or("all"))
}

fn query_all_reports(conn: &rusqlite::Connection) -> CmdResult<Vec<WeeklyReport>> {
    let mut stmt = conn.prepare(
        "SELECT week_start, week_end, completed, highlights, issues, next_plan,
                source_snapshot, generated_at, updated_at, status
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
            status: r.get(9)?,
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

    // ============ 计划联动（P4） ============

    /// 直接落库，便于钉死 done_at；`create_plan` 会把状态写成 todo 且用当前时间。
    fn get_report(db: &Db, week_start: &str) -> Option<WeeklyReport> {
        let conn = db.0.lock().unwrap();
        query_report(&conn, week_start).unwrap()
    }

    fn seed_plan(
        db: &Db,
        title: &str,
        start: &str,
        end: &str,
        priority: i64,
        done_at: Option<&str>,
    ) -> i64 {
        let week_start = crate::dates::monday_of(start)
            .unwrap()
            .format("%Y-%m-%d")
            .to_string();
        let conn = db.0.lock().unwrap();
        conn.execute(
            "INSERT INTO Plan(title, start_date, end_date, status, priority, week_start,
                              source, ord, created_at, done_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, 'manual', 0, '2026-11-30T09:00:00+08:00', ?7)",
            params![
                title,
                start,
                end,
                if done_at.is_some() { "done" } else { "todo" },
                priority,
                week_start,
                done_at
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn plan_stats_counts_intersections_and_done_in_week() {
        let (db, dir) = temp_db("plan-stats");
        seed_plan(&db, "完成的甲", "2026-11-30", "2026-12-02", 2, Some("2026-12-01T10:00:00+08:00"));
        seed_plan(&db, "完成的乙", "2026-12-01", "2026-12-03", 1, Some("2026-12-02T10:00:00+08:00"));
        seed_plan(&db, "完成的丙", "2026-12-01", "2026-12-06", 1, Some("2026-12-03T10:00:00+08:00"));
        seed_plan(&db, "没做的甲", "2026-12-04", "2026-12-05", 3, None);
        seed_plan(&db, "没做的乙", "2026-11-30", "2026-12-06", 2, None);
        // 完全在周外，不该计入
        seed_plan(&db, "上周的", "2026-11-20", "2026-11-22", 1, None);
        seed_plan(&db, "下周的", "2026-12-07", "2026-12-09", 1, None);

        let stats = plan_week_stats(&db, "2026-12-02").unwrap();
        assert_eq!(stats.week_start, "2026-11-30");
        assert_eq!(stats.week_end, "2026-12-06");
        assert_eq!(stats.total, 5);
        assert_eq!(stats.done, 3);
        assert_eq!(stats.pending, 2);
        assert_eq!(stats.rate, Some(0.6));
        assert_eq!(stats.items.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn plan_stats_only_counts_done_at_within_week() {
        let (db, dir) = temp_db("plan-done-week");
        // 日期落在本周，但上周就勾完成了
        seed_plan(&db, "上周做完", "2026-11-30", "2026-12-02", 2, Some("2026-11-20T10:00:00+08:00"));
        let stats = plan_week_stats(&db, "2026-11-30").unwrap();
        assert_eq!(stats.total, 1);
        assert_eq!(stats.done, 0);
        assert_eq!(stats.pending, 0);
        assert_eq!(stats.rate, Some(0.0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn plan_stats_sorts_pending_by_priority_then_end() {
        let (db, dir) = temp_db("plan-sort");
        seed_plan(&db, "低-早", "2026-11-30", "2026-12-01", 3, None);
        seed_plan(&db, "中-晚", "2026-11-30", "2026-12-05", 2, None);
        seed_plan(&db, "高-晚", "2026-11-30", "2026-12-06", 1, None);
        seed_plan(&db, "高-早", "2026-11-30", "2026-12-02", 1, None);

        let stats = plan_week_stats(&db, "2026-11-30").unwrap();
        let titles: Vec<&str> = stats.items.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, vec!["高-早", "高-晚", "中-晚", "低-早"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn plan_stats_marks_overdue_against_today() {
        let (db, dir) = temp_db("plan-overdue");
        let monday = shift_date_str(&monday_of(&today()).unwrap().format("%Y-%m-%d").to_string(), -7)
            .unwrap();
        let mid = shift_date_str(&monday, 2).unwrap();
        seed_plan(&db, "上周没做完", &monday, &mid, 1, None);

        let stats = plan_week_stats(&db, &monday).unwrap();
        assert_eq!(stats.pending, 1);
        assert_eq!(stats.overdue, 1);
        assert!(stats.items[0].overdue);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_week_has_no_rate_and_no_block() {
        let (db, dir) = temp_db("plan-empty");
        let stats = plan_week_stats(&db, "2026-11-30").unwrap();
        assert_eq!(stats.total, 0);
        assert_eq!(stats.rate, None);

        let report = generate_report(&db, "2026-11-30", false).unwrap();
        assert!(!report.issues.contains(PLAN_BLOCK_MARK));
        assert!(!report.next_plan.contains(PLAN_BLOCK_MARK));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn generate_injects_completion_rate_and_pending_items() {
        let (db, dir) = temp_db("plan-inject");
        seed_plan(&db, "读第三章", "2026-11-30", "2026-12-02", 1, Some("2026-12-01T10:00:00+08:00"));
        seed_plan(&db, "整理错题", "2026-12-01", "2026-12-02", 2, Some("2026-12-02T10:00:00+08:00"));
        seed_plan(&db, "写小结", "2026-12-01", "2026-12-03", 3, Some("2026-12-03T10:00:00+08:00"));
        seed_plan(&db, "补笔记", "2026-12-04", "2026-12-05", 1, None);
        seed_plan(&db, "做练习", "2026-12-05", "2026-12-06", 2, None);

        let report = generate_report(&db, "2026-11-30", false).unwrap();
        assert!(
            report.issues.contains("计划完成率 60%（完成 3 / 共 5）"),
            "issues={}",
            report.issues
        );
        assert!(report.next_plan.contains("【来自计划模块】"));
        assert!(report.next_plan.contains("[计划] 补笔记（2026-12-05 截止）"));
        assert!(report.next_plan.contains("[计划] 做练习（2026-12-06 截止）"));
        // 高优先级排在前
        let a = report.next_plan.find("补笔记").unwrap();
        let b = report.next_plan.find("做练习").unwrap();
        assert!(a < b);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn generate_appends_block_after_manual_text() {
        let (db, dir) = temp_db("plan-append");
        seed_plan(&db, "读第三章", "2026-11-30", "2026-12-02", 1, Some("2026-12-01T10:00:00+08:00"));
        seed_plan(&db, "补笔记", "2026-12-04", "2026-12-05", 1, None);
        save_report_sections(&db, "2026-11-30", "手写完成", "手写亮点", "手写问题", "手写计划").unwrap();

        let report = generate_report(&db, "2026-11-30", false).unwrap();
        assert_eq!(report.completed, "手写完成");
        assert_eq!(report.highlights, "手写亮点");
        assert!(report.issues.starts_with("手写问题"));
        assert!(report.issues.contains("计划完成率 50%（完成 1 / 共 2）"));
        assert!(report.next_plan.starts_with("手写计划"));
        assert!(report.next_plan.contains("[计划] 补笔记"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_suggestions_targets_one_section_and_is_idempotent() {
        let (db, dir) = temp_db("plan-apply");
        seed_plan(&db, "读第三章", "2026-11-30", "2026-12-02", 1, Some("2026-12-01T10:00:00+08:00"));
        seed_plan(&db, "补笔记", "2026-12-04", "2026-12-05", 1, None);
        save_report_sections(&db, "2026-11-30", "", "", "手写问题", "手写计划").unwrap();

        let only_issues = apply_suggestions(&db, "2026-11-30", "issues").unwrap();
        assert!(only_issues.issues.contains(PLAN_BLOCK_MARK));
        assert_eq!(only_issues.next_plan, "手写计划");

        let only_next = apply_suggestions(&db, "2026-11-30", "next_plan").unwrap();
        assert!(only_next.next_plan.contains("[计划] 补笔记"));
        assert_eq!(only_next.next_plan.matches(PLAN_BLOCK_MARK).count(), 1);

        // 再点三次也不该叠出多份
        apply_suggestions(&db, "2026-11-30", "all").unwrap();
        let again = apply_suggestions(&db, "2026-11-30", "all").unwrap();
        assert_eq!(again.issues.matches(PLAN_BLOCK_MARK).count(), 1);
        assert_eq!(again.next_plan.matches(PLAN_BLOCK_MARK).count(), 1);
        assert!(again.issues.starts_with("手写问题"));
        assert!(again.next_plan.starts_with("手写计划"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_suggestions_creates_report_when_missing() {
        let (db, dir) = temp_db("plan-apply-new");
        seed_plan(&db, "补笔记", "2026-12-04", "2026-12-05", 1, None);
        assert!(get_report(&db, "2026-11-30").is_none());

        let report = apply_suggestions(&db, "2026-11-30", "next_plan").unwrap();
        assert!(report.next_plan.contains("[计划] 补笔记"));
        assert!(!report.completed.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn acceptance_five_plans_three_done_shows_sixty_percent() {
        // 验收第一条：本周 5 条计划、完成 3 条 → 60%（3/5）；第二条：未完成 2 条进建议并可带入
        let (db, dir) = temp_db("plan-acceptance");
        let monday = monday_of(&today()).unwrap();
        let day = |n: i64| (monday + Duration::days(n)).format("%Y-%m-%d").to_string();
        let done_at = format!("{}T10:00:00+08:00", today());
        for (i, title) in ["读完第三章", "整理错题", "写小结"].iter().enumerate() {
            seed_plan(&db, title, &day(0), &day(4), 2, Some(&done_at));
            let _ = i;
        }
        seed_plan(&db, "补笔记", &day(3), &day(4), 1, None);
        seed_plan(&db, "做练习", &day(3), &day(5), 2, None);

        let stats = plan_week_stats(&db, &day(0)).unwrap();
        assert_eq!((stats.total, stats.done, stats.pending), (5, 3, 2));
        assert_eq!(stats.rate, Some(0.6));

        let report = generate_report(&db, &day(0), false).unwrap();
        assert!(report.issues.contains("计划完成率 60%（完成 3 / 共 5）"));
        assert!(report.next_plan.contains("[计划] 补笔记"));
        assert!(report.next_plan.contains("[计划] 做练习"));

        let applied = apply_suggestions(&db, &day(0), "next_plan").unwrap();
        assert!(applied.next_plan.contains("【来自计划模块】"));
        assert_eq!(applied.next_plan.matches("[计划] 补笔记").count(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn next_plan_block_prefers_next_week_plans() {
        let (db, dir) = temp_db("next-plan-prefers");
        seed_plan(&db, "本周没做完", "2026-12-04", "2026-12-05", 1, None);
        seed_plan(&db, "下周排的甲", "2026-12-07", "2026-12-09", 1, None);
        seed_plan(&db, "下周排的乙", "2026-12-10", "2026-12-12", 2, None);

        let preview = next_plan_preview_at(&db, "2026-11-30").unwrap();
        assert!(preview.from_next_week);
        assert_eq!(preview.count, 2);
        assert_eq!(preview.week_start, "2026-12-07");
        assert!(preview.text.contains("下周（12/7–12/13）已排："));
        assert!(preview.text.contains("[计划] 下周排的甲"));
        assert!(preview.text.contains("[计划] 下周排的乙"));
        // 本周没做完的不该混进「下周已排」清单，只留一句提醒
        assert!(!preview.text.contains("[计划] 本周没做完"));
        assert!(preview.text.contains("本周还有 1 条没完成"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn next_plan_block_falls_back_to_this_week_when_next_is_empty() {
        let (db, dir) = temp_db("next-plan-fallback");
        seed_plan(&db, "本周没做完", "2026-12-04", "2026-12-05", 1, None);

        let preview = next_plan_preview_at(&db, "2026-11-30").unwrap();
        assert!(!preview.from_next_week);
        assert_eq!(preview.count, 1);
        assert!(preview.text.contains("本周还没收尾，接着推进："));
        assert!(preview.text.contains("[计划] 本周没做完"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn next_plan_block_works_when_this_week_is_empty() {
        // 本周一条计划都没有、下周已经排好：以前 total==0 会把整块清空，现在只跳过完成率
        let (db, dir) = temp_db("next-plan-only-next");
        seed_plan(&db, "下周排的", "2026-12-08", "2026-12-09", 1, None);

        let preview = next_plan_preview_at(&db, "2026-11-30").unwrap();
        assert!(preview.from_next_week);
        assert_eq!(preview.count, 1);
        assert!(preview.text.contains("[计划] 下周排的"));

        let stats = plan_week_stats(&db, "2026-11-30").unwrap();
        let pick = pick_next_plan(&db, &stats).unwrap();
        let blocks = plan_blocks(&stats, &pick);
        assert!(blocks.issues.is_empty(), "本周没计划就不写完成率");
        let _ = std::fs::remove_dir_all(dir);
    }
}
