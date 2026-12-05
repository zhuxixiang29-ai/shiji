//! 提醒（0.12.0）：到期前 / 每天 / 每周三种，只回答「什么时候叫我」。
//!
//! 两段式设计：
//! 1) `due_at` 是纯函数 —— 给定「现在」，算出该响哪些提醒，不写库，可反复调；
//! 2) `mark_fired` 写 `last_fired_at` 去重。
//!
//! 三个刻意的决定：
//! - **判窗口，不判等号**。应用可能正好在 09:00:00 没跑到 tick，也可能休眠后唤醒，
//!   `now == 09:00` 会永久漏掉。命中条件是 `[目标, 目标 + 宽限]`，超出宽限的算补发。
//! - **去重键是「目标时刻」，不是「响过的时钟时间」**。这样宽限期内重复 tick 不会连环炸，
//!   改动提前量也不会把同一次提醒再响一遍。
//! - **迟到有上限**。超过宽限 + 回看窗口（默认 24 小时）的旧账不再补，
//!   否则重装/久未打开会被一堆两天前的提醒淹没。

use crate::dates::parse_day;
use crate::db::{now_iso, setting_get, AppError, CmdResult, Db};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::time::Duration as StdDuration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

/// 默认宽限：到点后 30 分钟内都算「准时」，避免一次 tick 没跑到就漏。
pub const GRACE_MIN: i64 = 30;
/// 默认回看：超过 24 小时的旧提醒不再补发。
pub const LOOKBACK_MIN: i64 = 24 * 60;

pub const KINDS: &[&str] = &["due", "daily", "weekly"];

const SELECT_COLS: &str = "r.id, r.plan_id, r.goal_id, r.kind, r.at_time, r.weekdays, r.lead_min, \
     r.title, r.enabled, r.builtin, r.last_fired_at, r.created_at, p.title";

fn check_kind(kind: &str) -> CmdResult<String> {
    if KINDS.contains(&kind) {
        Ok(kind.to_string())
    } else {
        Err(AppError("提醒类型只能是 due（到期前）、daily（每天）、weekly（每周）".into()))
    }
}

/// `09:00` / `9:05` 都可以，手写解析比 chrono 的格式串宽容。
fn parse_at_time(raw: &str) -> CmdResult<NaiveTime> {
    let s = raw.trim();
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 2 {
        return Err(AppError("提醒时间应写成 09:00".into()));
    }
    let h: u32 = parts[0]
        .trim()
        .parse()
        .map_err(|_| AppError("提醒时间应写成 09:00".into()))?;
    let m: u32 = parts[1]
        .trim()
        .parse()
        .map_err(|_| AppError("提醒时间应写成 09:00".into()))?;
    NaiveTime::from_hms_opt(h, m, 0)
        .ok_or_else(|| AppError("提醒时间超出范围：小时 0-23，分钟 0-59".into()))
}

fn check_lead(lead: i64) -> CmdResult<i64> {
    if (0..=10080).contains(&lead) {
        Ok(lead)
    } else {
        Err(AppError("提前量要在 0 到 7 天之间".into()))
    }
}

/// `1,3,5` → `Some("1,3,5")`；空串 → `None`（每天）。顺带排序去重，让存储只有一种写法。
fn normalize_weekdays(raw: &str) -> CmdResult<Option<String>> {
    let mut days: Vec<u32> = Vec::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let d: u32 = p
            .parse()
            .map_err(|_| AppError("星期几只能写 1-7 的数字（1 = 周一）".into()))?;
        if !(1..=7).contains(&d) {
            return Err(AppError("星期几只能写 1-7 的数字（1 = 周一）".into()));
        }
        days.push(d);
    }
    days.sort_unstable();
    days.dedup();
    if days.is_empty() {
        Ok(None)
    } else {
        Ok(Some(
            days.iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join(","),
        ))
    }
}

fn weekday_names(raw: &str) -> String {
    const NAMES: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
    raw.split(',')
        .filter_map(|p| p.trim().parse::<usize>().ok())
        .filter(|d| (1..=7).contains(d))
        .map(|d| NAMES[d - 1])
        .collect::<Vec<_>>()
        .join("、")
}

fn lead_label(lead_min: i64) -> String {
    match lead_min {
        0 => String::new(),
        m if m % 1440 == 0 => format!("提前 {} 天 ", m / 1440),
        m if m % 60 == 0 => format!("提前 {} 小时 ", m / 60),
        m => format!("提前 {m} 分钟 "),
    }
}

/// 人类可读的一行，前端列表直接显示，不在页面里再拼一遍。
fn describe(kind: &str, at_time: &str, weekdays: Option<&str>, lead_min: i64) -> String {
    let lead = lead_label(lead_min);
    match kind {
        "due" => format!("{lead}到期日 {at_time}"),
        "weekly" => {
            let days = weekdays.map(weekday_names).unwrap_or_default();
            format!("{lead}每周{days} {at_time}")
        }
        _ => format!("{lead}每天 {at_time}"),
    }
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Reminder {
    pub id: i64,
    pub plan_id: Option<i64>,
    pub goal_id: Option<i64>,
    pub plan_title: Option<String>,
    pub kind: String,
    pub at_time: String,
    pub weekdays: Option<String>,
    pub lead_min: i64,
    pub title: Option<String>,
    /// 派生：给列表显示的一句话
    pub display: String,
    pub enabled: bool,
    pub builtin: bool,
    pub last_fired_at: Option<String>,
    pub created_at: String,
}

fn row_to_reminder(r: &Row) -> rusqlite::Result<Reminder> {
    let kind: String = r.get(3)?;
    let at_time: String = r.get(4)?;
    let weekdays: Option<String> = r.get(5)?;
    let lead_min: i64 = r.get(6)?;
    Ok(Reminder {
        id: r.get(0)?,
        plan_id: r.get(1)?,
        goal_id: r.get(2)?,
        plan_title: r.get(12)?,
        display: describe(&kind, &at_time, weekdays.as_deref(), lead_min),
        kind,
        at_time,
        weekdays,
        lead_min,
        title: r.get(7)?,
        enabled: r.get::<_, i64>(8)? != 0,
        builtin: r.get::<_, i64>(9)? != 0,
        last_fired_at: r.get(10)?,
        created_at: r.get(11)?,
    })
}

fn get_reminder(conn: &Connection, id: i64) -> CmdResult<Reminder> {
    let sql = format!(
        "SELECT {SELECT_COLS} FROM Reminder r
         LEFT JOIN Plan p ON p.id = r.plan_id AND p.deleted_at IS NULL
         WHERE r.id = ?1 AND r.deleted_at IS NULL"
    );
    let mut stmt = conn.prepare(&sql)?;
    stmt.query_row(params![id], row_to_reminder)
        .optional()?
        .ok_or_else(|| AppError("提醒不存在或已删除".into()))
}

pub fn list_reminders(db: &Db, plan_id: Option<i64>) -> CmdResult<Vec<Reminder>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut sql = format!(
        "SELECT {SELECT_COLS} FROM Reminder r
         LEFT JOIN Plan p ON p.id = r.plan_id AND p.deleted_at IS NULL
         WHERE r.deleted_at IS NULL AND (r.plan_id IS NULL OR p.id IS NOT NULL)"
    );
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    match plan_id {
        // 0 表示「全局提醒」：挂在任务上的那些不要
        Some(0) => sql.push_str(" AND r.plan_id IS NULL"),
        Some(id) if id > 0 => {
            sql.push_str(" AND r.plan_id = ?");
            args.push(rusqlite::types::Value::Integer(id));
        }
        _ => {}
    }
    sql.push_str(" ORDER BY (r.plan_id IS NOT NULL) DESC, r.at_time ASC, r.id ASC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), row_to_reminder)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn check_plan(conn: &Connection, plan_id: Option<i64>) -> CmdResult<Option<i64>> {
    match plan_id {
        None | Some(0) => Ok(None),
        Some(id) => {
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Plan WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| r.get(0),
            )?;
            if exists == 0 {
                Err(AppError("要提醒的任务不存在或已删除".into()))
            } else {
                Ok(Some(id))
            }
        }
    }
}

fn check_goal(conn: &Connection, goal_id: Option<i64>) -> CmdResult<Option<i64>> {
    match goal_id {
        None | Some(0) => Ok(None),
        Some(id) => {
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Goal WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                |r| r.get(0),
            )?;
            if exists == 0 {
                Err(AppError("要提醒的目标不存在或已删除".into()))
            } else {
                Ok(Some(id))
            }
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct ReminderInput {
    pub id: Option<i64>,
    pub plan_id: Option<i64>,
    pub goal_id: Option<i64>,
    pub kind: Option<String>,
    pub at_time: Option<String>,
    pub weekdays: Option<String>,
    pub lead_min: Option<i64>,
    pub title: Option<String>,
    pub enabled: Option<bool>,
}

/// 新增或修改：只改传上来的字段，没传的沿用原值。
pub fn upsert_reminder(db: &Db, input: ReminderInput) -> CmdResult<Reminder> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let existing = match input.id {
        Some(id) if id > 0 => Some(get_reminder(&conn, id)?),
        _ => None,
    };
    let before = existing.as_ref();

    let plan_id = match input.plan_id {
        Some(v) => check_plan(&conn, Some(v))?,
        None => before.and_then(|r| r.plan_id),
    };
    let goal_id = match input.goal_id {
        Some(v) => check_goal(&conn, Some(v))?,
        None => before.and_then(|r| r.goal_id),
    };
    let kind = match input.kind.as_deref() {
        Some(k) => check_kind(k)?,
        None => before.map(|r| r.kind.clone()).unwrap_or_else(|| {
            if plan_id.is_some() {
                "due".into()
            } else {
                "daily".into()
            }
        }),
    };
    let at_time = match input.at_time.as_deref() {
        Some(raw) => parse_at_time(raw)?.format("%H:%M").to_string(),
        None => before
            .map(|r| r.at_time.clone())
            .unwrap_or_else(|| "09:00".into()),
    };
    let lead_min = match input.lead_min {
        Some(v) => check_lead(v)?,
        None => before.map(|r| r.lead_min).unwrap_or(0),
    };
    let weekdays = match input.weekdays.as_deref() {
        Some(raw) => normalize_weekdays(raw)?,
        None => before.and_then(|r| r.weekdays.clone()),
    };
    let title = match input.title.as_deref() {
        Some(t) => {
            let t = t.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        None => before.and_then(|r| r.title.clone()),
    };
    let enabled = input.enabled.unwrap_or_else(|| before.map(|r| r.enabled).unwrap_or(true));

    if kind == "weekly" && weekdays.is_none() {
        return Err(AppError("每周提醒要选星期几".into()));
    }
    if kind == "due" && plan_id.is_none() {
        return Err(AppError("到期提醒要挂在一条任务上".into()));
    }

    let now = now_iso();
    let id = match existing {
        Some(r) => {
            conn.execute(
                "UPDATE Reminder SET plan_id = ?2, goal_id = ?3, kind = ?4, at_time = ?5,
                    weekdays = ?6, lead_min = ?7, title = ?8, enabled = ?9, updated_at = ?10
                 WHERE id = ?1",
                params![
                    r.id, plan_id, goal_id, kind, at_time, weekdays, lead_min, title,
                    enabled as i64, now
                ],
            )?;
            r.id
        }
        None => {
            conn.execute(
                "INSERT INTO Reminder(plan_id, goal_id, kind, at_time, weekdays, lead_min,
                    title, enabled, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    plan_id, goal_id, kind, at_time, weekdays, lead_min, title,
                    enabled as i64, now
                ],
            )?;
            conn.last_insert_rowid()
        }
    };
    get_reminder(&conn, id)
}

pub fn set_enabled(db: &Db, id: i64, enabled: bool) -> CmdResult<Reminder> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let current = get_reminder(&conn, id)?;
    conn.execute(
        "UPDATE Reminder SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
        params![current.id, enabled as i64, now_iso()],
    )?;
    get_reminder(&conn, current.id)
}

pub fn delete_reminder(db: &Db, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let current = get_reminder(&conn, id)?;
    if current.builtin {
        return Err(AppError("内置提醒不能删除，关掉开关就行".into()));
    }
    conn.execute(
        "UPDATE Reminder SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![current.id, now_iso()],
    )?;
    Ok(())
}

// ---------- 到点判定 ----------

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Fired {
    pub reminder_id: i64,
    pub plan_id: Option<i64>,
    /// 通知标题
    pub title: String,
    /// 通知正文
    pub body: String,
    /// 本次目标时刻（未减提前量），同时是去重键
    pub target: String,
    /// true = 已过宽限，属于补发
    pub late: bool,
}

#[derive(Debug, Deserialize)]
pub struct FiredMark {
    pub reminder_id: i64,
    pub target: String,
}

fn weekday_hit(weekdays: Option<&str>, date: NaiveDate) -> bool {
    match weekdays {
        None => true,
        Some(raw) => {
            let today = date.weekday().number_from_monday();
            raw.split(',')
                .filter_map(|p| p.trim().parse::<u32>().ok())
                .any(|d| d == today)
        }
    }
}

/// 每日汇总的正文：今天的待办数、逾期数、预计分钟。
fn summary_body(conn: &Connection, today: NaiveDate) -> CmdResult<String> {
    let d = today.format("%Y-%m-%d").to_string();
    let (today_n, overdue_n, minutes): (i64, i64, i64) = conn.query_row(
        "SELECT
           (SELECT COUNT(*) FROM Plan WHERE deleted_at IS NULL
              AND status NOT IN ('done', 'cancelled') AND start_date <= ?1 AND end_date >= ?1),
           (SELECT COUNT(*) FROM Plan WHERE deleted_at IS NULL
              AND status NOT IN ('done', 'cancelled') AND end_date < ?1),
           (SELECT COALESCE(SUM(estimate_minutes), 0) FROM Plan WHERE deleted_at IS NULL
              AND status NOT IN ('done', 'cancelled') AND start_date <= ?1 AND end_date >= ?1)",
        params![d],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if today_n == 0 && overdue_n == 0 {
        return Ok("今天没有待办，留点时间给自己".into());
    }
    let mut s = format!("今天 {today_n} 条待办");
    if overdue_n > 0 {
        s.push_str(&format!("，另有 {overdue_n} 条已逾期"));
    }
    if minutes > 0 {
        s.push_str(&format!("，预计 {minutes} 分钟"));
    }
    Ok(s)
}

fn body_for(
    conn: &Connection,
    kind: &str,
    plan_title: Option<&str>,
    plan_end: Option<&str>,
    today: NaiveDate,
) -> CmdResult<String> {
    let Some(name) = plan_title else {
        return match kind {
            "weekly" => Ok("该看看本周的安排了".into()),
            _ => summary_body(conn, today),
        };
    };
    let end = plan_end.and_then(|e| NaiveDate::parse_from_str(e, "%Y-%m-%d").ok());
    let days = end.map(|e| (e - today).num_days()).unwrap_or(0);
    Ok(if kind == "due" {
        if days < 0 {
            format!("「{name}」已于 {} 到期", plan_end.unwrap_or(""))
        } else if days == 0 {
            format!("「{name}」今天到期")
        } else {
            format!("「{name}」还有 {days} 天到期")
        }
    } else if days < 0 {
        format!("「{name}」已逾期 {} 天，安排一下？", -days)
    } else {
        format!("「{name}」今天要做")
    })
}

/// 给定「现在」，算出该响的提醒。纯读，不写 last_fired_at —— 由调用方决定发不发。
///
/// 每种提醒取**最近一次**未响过的目标时刻：每日/每周会回看若干天，
/// 这样昨晚 23:50 的提醒在凌晨打开应用时还能补上。
pub fn due_at(
    conn: &Connection,
    now: NaiveDateTime,
    grace_min: i64,
    lookback_min: i64,
) -> CmdResult<Vec<Fired>> {
    let sql = "SELECT r.id, r.plan_id, r.kind, r.at_time, r.weekdays, r.lead_min,
                      r.title, r.last_fired_at, p.title, p.end_date, p.status
               FROM Reminder r
               LEFT JOIN Plan p ON p.id = r.plan_id AND p.deleted_at IS NULL
               WHERE r.deleted_at IS NULL AND r.enabled = 1
               ORDER BY r.at_time ASC, r.id ASC";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, Option<String>>(7)?,
            r.get::<_, Option<String>>(8)?,
            r.get::<_, Option<String>>(9)?,
            r.get::<_, Option<String>>(10)?,
        ))
    })?;

    let today = now.date();
    let mut out: Vec<Fired> = Vec::new();
    for row in rows {
        let (
            id,
            plan_id,
            kind,
            at_raw,
            weekdays,
            lead_min,
            custom_title,
            last_fired,
            plan_title,
            plan_end,
            plan_status,
        ) = row?;

        // 任务已删/已完成/已取消的提醒一律不响（挂任务的每日提醒也一样）
        if plan_id.is_some() {
            let Some(status) = plan_status.as_deref() else {
                continue;
            };
            if status == "done" || status == "cancelled" {
                continue;
            }
        }

        let at = match parse_at_time(&at_raw) {
            Ok(t) => t,
            Err(_) => continue, // 脏数据不拖垮整个 tick
        };

        // 候选目标时刻：多个里取「最近一次已经到点」的那一个
        let mut candidates: Vec<NaiveDateTime> = Vec::new();
        match kind.as_str() {
            "due" => {
                let Some(end) = plan_end.as_deref() else { continue };
                let Ok(d) = parse_day(end) else { continue };
                candidates.push(d.and_time(at));
            }
            "weekly" => {
                let back_days = (lookback_min / 1440).max(0);
                for back in 0..=back_days {
                    let date = today - Duration::days(back);
                    if weekday_hit(weekdays.as_deref(), date) {
                        candidates.push(date.and_time(at));
                    }
                }
            }
            _ => {
                let back_days = (lookback_min / 1440).max(0);
                for back in 0..=back_days {
                    candidates.push((today - Duration::days(back)).and_time(at));
                }
            }
        }

        let mut best: Option<(NaiveDateTime, bool)> = None;
        for base in candidates {
            let target = base - Duration::minutes(lead_min);
            if target > now {
                continue; // 还没到这一次
            }
            let key = base.format("%Y-%m-%dT%H:%M").to_string();
            if last_fired.as_deref() == Some(key.as_str()) {
                continue;
            }
            let deadline = target + Duration::minutes(grace_min + lookback_min);
            if now >= deadline {
                continue; // 太旧了，不补
            }
            let late = now >= target + Duration::minutes(grace_min);
            // 每日/每周的补发只认「当天这一次」：昨天 9 点的提醒今天 8 点才补，
            // 紧接着 9 点又要响一次，等于连炸两条。跨午夜的场景（23:50 的提醒
            // 拖到 00:05）在宽限内，不会走到这里。
            if late && base.date() != today && kind != "due" {
                continue;
            }
            // 取最近一次：后面的候选只会更早
            if best.as_ref().map(|(b, _)| base > *b).unwrap_or(true) {
                best = Some((base, late));
            }
        }

        let Some((base, late)) = best else { continue };
        let body = body_for(conn, &kind, plan_title.as_deref(), plan_end.as_deref(), today)?;
        let title = custom_title.unwrap_or_else(|| {
            match kind.as_str() {
                "due" => "拾级 · 任务到期".into(),
                "weekly" => "拾级 · 本周提醒".into(),
                _ => "拾级 · 今日提醒".into(),
            }
        });
        out.push(Fired {
            reminder_id: id,
            plan_id,
            title,
            body,
            target: base.format("%Y-%m-%dT%H:%M").to_string(),
            late,
        });
    }

    // 同一时刻的按提醒 id 稳定排序，便于前端/日志对账
    out.sort_by(|a, b| a.target.cmp(&b.target).then(a.reminder_id.cmp(&b.reminder_id)));
    Ok(out)
}

pub fn mark_fired(conn: &Connection, reminder_id: i64, target: &str) -> CmdResult<()> {
    conn.execute(
        "UPDATE Reminder SET last_fired_at = ?2, updated_at = ?3
         WHERE id = ?1 AND deleted_at IS NULL",
        params![reminder_id, target, now_iso()],
    )?;
    Ok(())
}

pub fn mark_all_fired(db: &Db, items: Vec<FiredMark>) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    for it in items {
        mark_fired(&conn, it.reminder_id, &it.target)?;
    }
    Ok(())
}

// ---------- 运行期调度 ----------

/// 一轮 tick 的结果。`missed` 只在启动首轮非空 —— 那一批合并成一条通知。
#[derive(Debug, Default, Serialize, Clone)]
pub struct TickOutcome {
    /// 逐条发出的（到点，或运行期迟到的）
    pub fired: Vec<Fired>,
    /// 启动时补发的迟到提醒，合并成一条
    pub missed: Vec<Fired>,
}

/// 一次 tick：算出该响的，**立即标记**，保证同一目标时刻只响一次。
///
/// `catch_up = true`（启动首轮）把迟到的单独拎出来合并；
/// 运行中迟到的（休眠唤醒）仍然逐条发，因为这时通常只有一两条。
/// 全局暂停开关的 Setting 键：`1` = 暂停。放在这里而不是 Reminder 表里，
/// 是因为它是「所有提醒」的总闸，不属于任何一条提醒。
pub const PAUSED_KEY: &str = "reminder:paused";

pub fn is_paused(conn: &Connection) -> bool {
    matches!(setting_get(conn, PAUSED_KEY), Ok(Some(v)) if v == "1")
}

/// 一次 tick 会算出该响的提醒，并**立即标记** `last_fired_at`，所以同一时刻绝不会响第二遍。
pub fn tick_at(conn: &Connection, now: NaiveDateTime, catch_up: bool) -> CmdResult<TickOutcome> {
    let all = due_at(conn, now, GRACE_MIN, LOOKBACK_MIN)?;
    let (missed, fired) = if catch_up {
        all.into_iter().partition::<Vec<_>, _>(|f| f.late)
    } else {
        (Vec::new(), all)
    };
    for f in fired.iter().chain(missed.iter()) {
        mark_fired(conn, f.reminder_id, &f.target)?;
    }
    Ok(TickOutcome { fired, missed })
}

/// 补发通知的正文：最多列两条，长的截断。
pub fn missed_body(items: &[Fired]) -> String {
    let mut s = format!("{} 条提醒没赶上：", items.len());
    let preview = items
        .iter()
        .take(2)
        .map(|f| f.body.as_str())
        .collect::<Vec<_>>()
        .join("；");
    s.push_str(&preview);
    if items.len() > 2 {
        s.push_str("…");
    }
    s
}

fn show(app: &AppHandle, title: &str, body: &str) {
    if let Err(e) = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .show()
    {
        // 通知发不出去不影响应用内提示，记一行日志就够了
        eprintln!("系统通知发送失败：{e}");
    }
}

/// 发通知 + 广播给前端（应用内横幅用同一份数据，不各算一遍）。
pub fn tick_and_notify(app: &AppHandle, catch_up: bool) {
    let outcome = {
        let db = app.state::<Db>();
        let conn = match db.0.lock() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("提醒调度拿不到数据库锁：{e}");
                return;
            }
        };
        // 总闸关着就整轮跳过：不响也不标记，恢复后按回看窗口照常补
        if is_paused(&conn) {
            return;
        }
        match tick_at(&conn, chrono::Local::now().naive_local(), catch_up) {
            Ok(o) => o,
            Err(e) => {
                eprintln!("提醒调度失败：{e}");
                return;
            }
        }
    };

    if outcome.fired.is_empty() && outcome.missed.is_empty() {
        return;
    }
    for f in &outcome.fired {
        show(app, &f.title, &f.body);
    }
    if !outcome.missed.is_empty() {
        show(app, "拾级 · 错过的提醒", &missed_body(&outcome.missed));
    }
    if let Err(e) = app.emit("reminder://fired", &outcome) {
        eprintln!("提醒事件广播失败：{e}");
    }
}

/// 调度线程：60 秒一轮，首轮做启动补发。
///
/// 放独立线程而不是前端定时器：切页面、最小化都不受影响，
/// 也不占主线程的事件循环。应用关掉就停 —— 这是既定边界。
pub fn start_scheduler(app: AppHandle) {
    std::thread::spawn(move || {
        // 先等界面挂上 `reminder://fired` 监听再跑首轮补发，
        // 否则启动补发的那条只有系统通知，应用内提醒条收不到。
        std::thread::sleep(StdDuration::from_secs(3));
        let mut catch_up = true;
        loop {
            tick_and_notify(&app, catch_up);
            catch_up = false;
            std::thread::sleep(StdDuration::from_secs(60));
        }
    });
}

// ---------- 命令层 ----------

#[tauri::command]
pub fn reminder_list(db: State<Db>, plan_id: Option<i64>) -> CmdResult<Vec<Reminder>> {
    list_reminders(db.inner(), plan_id)
}

#[tauri::command]
pub fn reminder_save(db: State<Db>, input: ReminderInput) -> CmdResult<Reminder> {
    upsert_reminder(db.inner(), input)
}

#[tauri::command]
pub fn reminder_toggle(db: State<Db>, id: i64, enabled: bool) -> CmdResult<Reminder> {
    set_enabled(db.inner(), id, enabled)
}

#[tauri::command]
pub fn reminder_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    delete_reminder(db.inner(), id)
}

/// 运行期调度调用：返回此刻该响的（含补发标记），但不写库 —— 发出去再调 mark。
#[tauri::command]
pub fn reminder_due_now(db: State<Db>) -> CmdResult<Vec<Fired>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    due_at(&conn, chrono::Local::now().naive_local(), GRACE_MIN, LOOKBACK_MIN)
}

#[tauri::command]
pub fn reminder_mark_fired(db: State<Db>, items: Vec<FiredMark>) -> CmdResult<()> {
    mark_all_fired(db.inner(), items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{apply_status, create_plan, delete_plan, PlanCreate};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-reminder-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        // 内置「今日清单」默认开着，会把每条断言都染上一条；
        // 测它的用例自己再打开。
        {
            let conn = db.0.lock().unwrap();
            conn.execute("UPDATE Reminder SET enabled = 0 WHERE builtin = 1", [])
                .unwrap();
        }
        (db, dir)
    }

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").unwrap()
    }

    fn due(db: &Db, now: &str) -> Vec<Fired> {
        let conn = db.0.lock().unwrap();
        due_at(&conn, at(now), GRACE_MIN, LOOKBACK_MIN).unwrap()
    }

    fn add(db: &Db, input: ReminderInput) -> Reminder {
        upsert_reminder(db, input).unwrap()
    }

    fn daily(db: &Db, at_time: &str, lead: i64) -> Reminder {
        add(
            db,
            ReminderInput {
                kind: Some("daily".into()),
                at_time: Some(at_time.into()),
                lead_min: Some(lead),
                ..Default::default()
            },
        )
    }

    fn make_plan(db: &Db, title: &str, start: &str, end: &str) -> crate::commands::plan::Plan {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                start_date: Some(start.into()),
                end_date: Some(end.into()),
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn daily_fires_inside_grace_only() {
        let (db, dir) = temp_db("grace");
        daily(&db, "09:00", 0);

        assert!(due(&db, "2026-12-07T08:59").is_empty());
        let f = due(&db, "2026-12-07T09:10");
        assert_eq!(f.len(), 1);
        assert!(!f[0].late);
        assert_eq!(f[0].target, "2026-12-07T09:00");
        // 宽限 30 分钟内仍算准时；刚过宽限变补发
        assert!(!due(&db, "2026-12-07T09:29")[0].late);
        assert!(due(&db, "2026-12-07T09:31")[0].late);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lead_shifts_target_but_dedup_key_stays() {
        let (db, dir) = temp_db("lead");
        daily(&db, "09:00", 30);

        assert!(due(&db, "2026-12-07T08:29").is_empty());
        let f = due(&db, "2026-12-07T08:35");
        assert_eq!(f.len(), 1);
        // 提前响，但去重键仍是 09:00 —— 改了提前量不会把同一次再响一遍
        assert_eq!(f[0].target, "2026-12-07T09:00");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn weekly_only_on_selected_weekdays() {
        let (db, dir) = temp_db("weekly");
        add(
            &db,
            ReminderInput {
                kind: Some("weekly".into()),
                at_time: Some("20:00".into()),
                weekdays: Some("3".into()),
                ..Default::default()
            },
        );
        // 2026-12-07 是周一
        assert!(due(&db, "2026-12-07T20:05").is_empty());
        assert_eq!(due(&db, "2026-12-09T20:05").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn weekly_does_not_cross_midnight_late() {
        let (db, dir) = temp_db("weekly-late");
        add(
            &db,
            ReminderInput {
                kind: Some("weekly".into()),
                at_time: Some("20:00".into()),
                weekdays: Some("1".into()),
                ..Default::default()
            },
        );
        // 周一 20:00 当天迟到算补发
        let f = due(&db, "2026-12-07T21:00");
        assert_eq!(f.len(), 1);
        assert!(f[0].late);
        // 第二天早上不补昨天的 —— 只补当天那一次，免得和下一次连炸
        assert!(due(&db, "2026-12-08T08:00").is_empty());
        // 下一周照常
        assert_eq!(due(&db, "2026-12-14T20:05").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn daily_crosses_midnight_inside_grace() {
        let (db, dir) = temp_db("midnight");
        daily(&db, "23:50", 0);
        let f = due(&db, "2026-12-08T00:05");
        assert_eq!(f.len(), 1);
        assert!(!f[0].late);
        assert_eq!(f[0].target, "2026-12-07T23:50");
        // 过了宽限的跨午夜不再补
        assert!(due(&db, "2026-12-08T00:40").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn due_reminder_follows_plan_end_and_status() {
        let (db, dir) = temp_db("due-plan");
        let plan = make_plan(&db, "交校责险方案", "2026-12-01", "2026-12-07");
        add(
            &db,
            ReminderInput {
                plan_id: Some(plan.id),
                kind: Some("due".into()),
                at_time: Some("09:00".into()),
                ..Default::default()
            },
        );

        // 还没到截止日
        assert!(due(&db, "2026-12-06T09:10").is_empty());
        let f = due(&db, "2026-12-07T09:10");
        assert_eq!(f.len(), 1);
        assert!(f[0].body.contains("今天到期"));
        assert!(f[0].body.contains("交校责险方案"));

        // 已完成 / 已取消都不该再催
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, plan.id, "done").unwrap();
        }
        assert!(due(&db, "2026-12-07T09:20").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_plan_stops_reminders() {
        let (db, dir) = temp_db("due-deleted");
        let plan = make_plan(&db, "会被删掉", "2026-12-07", "2026-12-07");
        add(
            &db,
            ReminderInput {
                plan_id: Some(plan.id),
                kind: Some("due".into()),
                at_time: Some("09:00".into()),
                ..Default::default()
            },
        );
        assert_eq!(due(&db, "2026-12-07T09:10").len(), 1);
        delete_plan(&db, plan.id).unwrap();
        assert!(due(&db, "2026-12-07T09:20").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fired_once_until_next_occurrence() {
        let (db, dir) = temp_db("dedup");
        daily(&db, "09:00", 0);
        let f = due(&db, "2026-12-07T09:05");
        {
            let conn = db.0.lock().unwrap();
            mark_fired(&conn, f[0].reminder_id, &f[0].target).unwrap();
        }
        // 同一刻再 tick 不重复；宽限内也一样
        assert!(due(&db, "2026-12-07T09:10").is_empty());
        assert!(due(&db, "2026-12-07T09:29").is_empty());
        // 第二天照常
        assert_eq!(due(&db, "2026-12-08T09:01").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn catchup_is_bounded_by_lookback() {
        let (db, dir) = temp_db("lookback");
        let plan = make_plan(&db, "拖到明天的事", "2026-12-07", "2026-12-07");
        add(
            &db,
            ReminderInput {
                plan_id: Some(plan.id),
                kind: Some("due".into()),
                at_time: Some("09:00".into()),
                ..Default::default()
            },
        );
        // 当天 12:00 打开：补发
        let f = due(&db, "2026-12-07T12:00");
        assert_eq!(f.len(), 1);
        assert!(f[0].late);
        // 第二天早上仍可补（23 小时内）
        assert_eq!(due(&db, "2026-12-08T08:00").len(), 1);
        // 隔了两天才打开：不再翻旧账
        assert!(due(&db, "2026-12-09T08:00").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn builtin_summary_counts_today_and_overdue() {
        let (db, dir) = temp_db("summary");
        make_plan(&db, "今天一", "2026-12-07", "2026-12-07");
        make_plan(&db, "今天二", "2026-12-05", "2026-12-07");
        make_plan(&db, "早就该做", "2026-12-01", "2026-12-03");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE Reminder SET enabled = 1, lead_min = 0, at_time = '09:00' WHERE builtin = 1",
                [],
            )
            .unwrap();
        }
        let f = due(&db, "2026-12-07T09:05");
        let summary = f.iter().find(|x| x.title == "今日清单").unwrap();
        assert!(summary.body.contains("今天 2 条待办"), "{}", summary.body);
        assert!(summary.body.contains("1 条已逾期"), "{}", summary.body);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn builtin_cannot_be_deleted_but_can_toggle() {
        let (db, dir) = temp_db("builtin");
        let builtin = {
            let conn = db.0.lock().unwrap();
            let mut stmt = conn
                .prepare("SELECT id FROM Reminder WHERE builtin = 1")
                .unwrap();
            stmt.query_row([], |r| r.get::<_, i64>(0)).unwrap()
        };
        assert!(delete_reminder(&db, builtin)
            .unwrap_err()
            .0
            .contains("内置提醒"));
        let r = set_enabled(&db, builtin, true).unwrap();
        assert!(r.enabled);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn create_rejects_bad_input() {
        let (db, dir) = temp_db("validate");
        let bad_time = upsert_reminder(
            &db,
            ReminderInput {
                kind: Some("daily".into()),
                at_time: Some("25:00".into()),
                ..Default::default()
            },
        );
        assert!(bad_time.unwrap_err().0.contains("提醒时间"));

        let bad_lead = upsert_reminder(
            &db,
            ReminderInput {
                kind: Some("daily".into()),
                lead_min: Some(99999),
                ..Default::default()
            },
        );
        assert!(bad_lead.unwrap_err().0.contains("提前量"));

        let weekly_no_days = upsert_reminder(
            &db,
            ReminderInput {
                kind: Some("weekly".into()),
                ..Default::default()
            },
        );
        assert!(weekly_no_days.unwrap_err().0.contains("星期几"));

        let due_no_plan = upsert_reminder(
            &db,
            ReminderInput {
                kind: Some("due".into()),
                ..Default::default()
            },
        );
        assert!(due_no_plan.unwrap_err().0.contains("任务"));

        let ghost_plan = upsert_reminder(
            &db,
            ReminderInput {
                plan_id: Some(9999),
                kind: Some("due".into()),
                ..Default::default()
            },
        );
        assert!(ghost_plan.unwrap_err().0.contains("不存在"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_shows_plan_title_and_display() {
        let (db, dir) = temp_db("display");
        let plan = make_plan(&db, "写周报", "2026-12-07", "2026-12-07");
        let r = add(
            &db,
            ReminderInput {
                plan_id: Some(plan.id),
                kind: Some("due".into()),
                at_time: Some("20:30".into()),
                lead_min: Some(1440),
                ..Default::default()
            },
        );
        assert_eq!(r.display, "提前 1 天 到期日 20:30");
        let list = list_reminders(&db, Some(plan.id)).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].plan_title.as_deref(), Some("写周报"));

        let weekly = add(
            &db,
            ReminderInput {
                kind: Some("weekly".into()),
                at_time: Some("20:00".into()),
                weekdays: Some("5,1,1".into()),
                ..Default::default()
            },
        );
        assert_eq!(weekly.weekdays.as_deref(), Some("1,5"));
        assert_eq!(weekly.display, "每周一、五 20:00");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn update_merges_partial_fields() {
        let (db, dir) = temp_db("merge");
        let plan = make_plan(&db, "改时间不改任务", "2026-12-07", "2026-12-07");
        let r = add(
            &db,
            ReminderInput {
                plan_id: Some(plan.id),
                kind: Some("due".into()),
                at_time: Some("09:00".into()),
                ..Default::default()
            },
        );
        let updated = upsert_reminder(
            &db,
            ReminderInput {
                id: Some(r.id),
                at_time: Some("21:15".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(updated.at_time, "21:15");
        assert_eq!(updated.kind, "due");
        assert_eq!(updated.plan_id, Some(plan.id));
        assert!(updated.enabled);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_hides_reminders_of_deleted_plans() {
        let (db, dir) = temp_db("list-deleted");
        let plan = make_plan(&db, "删了就别提醒", "2026-12-07", "2026-12-07");
        add(
            &db,
            ReminderInput {
                plan_id: Some(plan.id),
                kind: Some("due".into()),
                ..Default::default()
            },
        );
        assert_eq!(list_reminders(&db, Some(plan.id)).unwrap().len(), 1);
        delete_plan(&db, plan.id).unwrap();
        assert!(list_reminders(&db, Some(plan.id)).unwrap().is_empty());
        // 全量里只剩内置那条「今日清单」
        assert_eq!(list_reminders(&db, None).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tick_fires_then_marks_so_it_never_repeats() {
        let (db, dir) = temp_db("tick");
        daily(&db, "09:00", 0);
        let conn = db.0.lock().unwrap();
        let first = tick_at(&conn, at("2026-12-07T09:05"), false).unwrap();
        assert_eq!(first.fired.len(), 1);
        assert!(first.missed.is_empty());
        let again = tick_at(&conn, at("2026-12-07T09:10"), false).unwrap();
        assert!(again.fired.is_empty());
        assert!(again.missed.is_empty());
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn startup_merges_late_into_one_batch() {
        let (db, dir) = temp_db("tick-catchup");
        daily(&db, "09:00", 0);
        let conn = db.0.lock().unwrap();
        // 12:00 才打开：不逐条响，合并成补发
        let first = tick_at(&conn, at("2026-12-07T12:00"), true).unwrap();
        assert!(first.fired.is_empty());
        assert_eq!(first.missed.len(), 1);
        let body = missed_body(&first.missed);
        assert!(body.starts_with("1 条提醒没赶上："), "{body}");
        // 第二轮（同一进程内 60 秒后）不会再把补发的那条翻出来
        let second = tick_at(&conn, at("2026-12-07T12:01"), false).unwrap();
        assert!(second.fired.is_empty() && second.missed.is_empty());
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn runtime_late_is_still_sent_one_by_one() {
        let (db, dir) = temp_db("tick-late");
        daily(&db, "09:00", 0);
        let conn = db.0.lock().unwrap();
        // 非启动轮：休眠唤醒后迟到的仍要发，不能吞掉
        let o = tick_at(&conn, at("2026-12-07T12:00"), false).unwrap();
        assert_eq!(o.fired.len(), 1);
        assert!(o.fired[0].late);
        assert!(o.missed.is_empty());
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missed_body_lists_at_most_two() {
        let mk = |body: &str| Fired {
            reminder_id: 1,
            plan_id: None,
            title: "t".into(),
            body: body.into(),
            target: "2026-12-07T09:00".into(),
            late: true,
        };
        let items = vec![mk("一"), mk("二"), mk("三")];
        let body = missed_body(&items);
        assert!(body.starts_with("3 条提醒没赶上：一；二…"), "{body}");
    }

    #[test]
    fn paused_switch_is_read_from_setting() {
        let (db, dir) = temp_db("paused");
        let conn = db.0.lock().unwrap();
        // 没设过 = 不暂停，老库直接升级也不会静音
        assert!(!is_paused(&conn));
        conn.execute(
            "INSERT INTO Setting(key, value) VALUES(?1, '0')
             ON CONFLICT(key) DO UPDATE SET value = '0'",
            [PAUSED_KEY],
        )
        .unwrap();
        assert!(!is_paused(&conn));
        crate::db::setting_set(&conn, PAUSED_KEY, "1").unwrap();
        assert!(is_paused(&conn));
        // 坏值一律当「没暂停」，宁可多响一声也不能悄悄静音
        crate::db::setting_set(&conn, PAUSED_KEY, "yes").unwrap();
        assert!(!is_paused(&conn));
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disabled_reminder_is_silent_and_revives() {
        let (db, dir) = temp_db("toggle");
        let r = daily(&db, "09:00", 0);
        set_enabled(&db, r.id, false).unwrap();
        assert!(due(&db, "2026-12-07T09:05").is_empty());
        set_enabled(&db, r.id, true).unwrap();
        assert_eq!(due(&db, "2026-12-07T09:06").len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
