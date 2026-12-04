//! 番茄钟（0.4.0）：一轮计时结束后落一条记录，可按日期回看与统计。
//!
//! 与「学习打卡」（`StudySession`）是两套数据：打卡是手工补记的时长，
//! 番茄记录是计时器真实跑完的一轮。统计接口 `timer_stats` 单独供周报调用，
//! 不合并进打卡，避免同一个小时被算两遍。

use crate::db::{now_iso, AppError, CmdResult, Db};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use tauri::State;

/// 一条计时记录。时间统一用 RFC3339 本地时间，与既有表一致。
#[derive(Debug, Serialize, Clone)]
pub struct TimerRecord {
    pub id: i64,
    pub plan_id: Option<i64>,
    pub plan_title: Option<String>,
    pub start_time: String,
    pub end_time: String,
    /// 分钟，允许小数（0.5 = 30 秒，方便跑短轮验证）
    pub duration: f64,
    pub mode: String,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct TimerCreate {
    pub start_time: String,
    pub end_time: String,
    /// 分钟，允许小数
    pub duration: f64,
    /// focus / rest
    pub mode: String,
    pub plan_id: Option<i64>,
    pub note: Option<String>,
}

/// 按天聚合的专注时长，供折线/柱状图或周报取数。
#[derive(Debug, Serialize, Clone)]
pub struct TimerDay {
    pub date: String,
    pub minutes: f64,
    pub count: i64,
}

/// 区间统计：专注与休息分开计，`days` 只统计专注，避免休息把专注曲线抬高。
#[derive(Debug, Serialize, Clone)]
pub struct TimerStats {
    pub from: String,
    pub to: String,
    pub focus_count: i64,
    pub focus_minutes: f64,
    pub rest_count: i64,
    pub rest_minutes: f64,
    pub days: Vec<TimerDay>,
}

/// 上限：单轮不超过 4 小时，超过多半是计时器忘了停。
const MAX_MINUTES: f64 = 240.0;

fn check(input: &TimerCreate) -> CmdResult<()> {
    if input.mode != "focus" && input.mode != "rest" {
        return Err(AppError("模式只能是 focus 或 rest".into()));
    }
    if !(input.duration > 0.0) {
        return Err(AppError("时长必须大于 0 分钟".into()));
    }
    if input.duration > MAX_MINUTES {
        return Err(AppError(format!("单轮时长不能超过 {MAX_MINUTES} 分钟")));
    }
    let start = chrono::DateTime::parse_from_rfc3339(&input.start_time)
        .map_err(|_| AppError("开始时间格式应为 RFC3339".into()))?;
    let end = chrono::DateTime::parse_from_rfc3339(&input.end_time)
        .map_err(|_| AppError("结束时间格式应为 RFC3339".into()))?;
    if end < start {
        return Err(AppError("结束时间不能早于开始时间".into()));
    }
    Ok(())
}

/// 绑定计划时以库里的标题为准，避免前端传错或计划改名后记录对不上。
fn resolve_plan_title(conn: &Connection, plan_id: Option<i64>) -> CmdResult<Option<String>> {
    let Some(id) = plan_id else {
        return Ok(None);
    };
    let title: Option<String> = conn
        .query_row(
            "SELECT title FROM Plan WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .optional()?;
    match title {
        Some(t) => Ok(Some(t)),
        None => Err(AppError("关联的计划不存在或已删除".into())),
    }
}

fn query_one(conn: &Connection, id: i64) -> CmdResult<TimerRecord> {
    conn.query_row(
        "SELECT id, plan_id, plan_title, start_time, end_time, duration, mode, note, created_at
         FROM TimerRecord WHERE id = ?1",
        params![id],
        |r| {
            Ok(TimerRecord {
                id: r.get(0)?,
                plan_id: r.get(1)?,
                plan_title: r.get(2)?,
                start_time: r.get(3)?,
                end_time: r.get(4)?,
                duration: r.get(5)?,
                mode: r.get(6)?,
                note: r.get(7)?,
                created_at: r.get(8)?,
            })
        },
    )
    .map_err(|e| AppError(format!("记录不存在：{e}")))
}

pub fn create_record(db: &Db, input: TimerCreate) -> CmdResult<TimerRecord> {
    check(&input)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let plan_title = resolve_plan_title(&conn, input.plan_id)?;
    let note = input
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(2000).collect::<String>());
    conn.execute(
        "INSERT INTO TimerRecord(plan_id, plan_title, start_time, end_time, duration, mode, note, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            input.plan_id,
            plan_title,
            input.start_time,
            input.end_time,
            input.duration,
            input.mode,
            note,
            now_iso()
        ],
    )?;
    query_one(&conn, conn.last_insert_rowid())
}

/// `date` 为 `YYYY-MM-DD`；不传则返回最近 `limit` 条（默认 100，最多 500）。
pub fn list_records(
    db: &Db,
    date: Option<&str>,
    limit: Option<i64>,
) -> CmdResult<Vec<TimerRecord>> {
    let date = date.map(str::trim).filter(|s| !s.is_empty());
    if let Some(d) = date {
        if d.len() != 10 || d.chars().filter(|c| *c == '-').count() != 2 {
            return Err(AppError("日期格式应为 YYYY-MM-DD".into()));
        }
    }
    let limit = limit.unwrap_or(100).clamp(1, 500);
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, plan_id, plan_title, start_time, end_time, duration, mode, note, created_at
         FROM TimerRecord
         WHERE deleted_at IS NULL
           AND (?1 IS NULL OR substr(start_time, 1, 10) = ?1)
         ORDER BY start_time DESC, id DESC
         LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![date, limit], |r| {
        Ok(TimerRecord {
            id: r.get(0)?,
            plan_id: r.get(1)?,
            plan_title: r.get(2)?,
            start_time: r.get(3)?,
            end_time: r.get(4)?,
            duration: r.get(5)?,
            mode: r.get(6)?,
            note: r.get(7)?,
            created_at: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn set_note(db: &Db, id: i64, note: Option<String>) -> CmdResult<TimerRecord> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let note = note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(2000).collect::<String>());
    let n = conn.execute(
        "UPDATE TimerRecord SET note = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, note],
    )?;
    if n == 0 {
        return Err(AppError("记录不存在或已删除".into()));
    }
    query_one(&conn, id)
}

pub fn delete_record(db: &Db, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let n = conn.execute(
        "UPDATE TimerRecord SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_iso()],
    )?;
    if n == 0 {
        return Err(AppError("记录不存在或已删除".into()));
    }
    Ok(())
}

/// 闭区间统计。`from` / `to` 为 `YYYY-MM-DD`，按开始时间归日。
pub fn stats(db: &Db, from: &str, to: &str) -> CmdResult<TimerStats> {
    for d in [from, to] {
        if d.len() != 10 || d.chars().filter(|c| *c == '-').count() != 2 {
            return Err(AppError("日期格式应为 YYYY-MM-DD".into()));
        }
    }
    if from > to {
        return Err(AppError("开始日期不能晚于结束日期".into()));
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT substr(start_time, 1, 10) AS d, mode, SUM(duration), COUNT(*)
         FROM TimerRecord
         WHERE deleted_at IS NULL AND substr(start_time, 1, 10) BETWEEN ?1 AND ?2
         GROUP BY d, mode
         ORDER BY d",
    )?;
    let rows = stmt.query_map(params![from, to], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, f64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;

    let mut focus_count = 0;
    let mut focus_minutes = 0.0;
    let mut rest_count = 0;
    let mut rest_minutes = 0.0;
    let mut days: Vec<TimerDay> = Vec::new();
    for row in rows {
        let (date, mode, minutes, count) = row?;
        if mode == "focus" {
            focus_count += count;
            focus_minutes += minutes;
            match days.last_mut() {
                Some(last) if last.date == date => {
                    last.minutes += minutes;
                    last.count += count;
                }
                _ => days.push(TimerDay {
                    date,
                    minutes,
                    count,
                }),
            }
        } else {
            rest_count += count;
            rest_minutes += minutes;
        }
    }

    Ok(TimerStats {
        from: from.to_string(),
        to: to.to_string(),
        focus_count,
        focus_minutes,
        rest_count,
        rest_minutes,
        days,
    })
}

// ============ 命令层 ============

#[tauri::command]
pub fn timer_record_create(db: State<Db>, input: TimerCreate) -> CmdResult<TimerRecord> {
    create_record(db.inner(), input)
}

#[tauri::command]
pub fn timer_record_list(
    db: State<Db>,
    date: Option<String>,
    limit: Option<i64>,
) -> CmdResult<Vec<TimerRecord>> {
    list_records(db.inner(), date.as_deref(), limit)
}

#[tauri::command]
pub fn timer_record_set_note(
    db: State<Db>,
    id: i64,
    note: Option<String>,
) -> CmdResult<TimerRecord> {
    set_note(db.inner(), id, note)
}

#[tauri::command]
pub fn timer_record_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    delete_record(db.inner(), id)
}

#[tauri::command]
pub fn timer_stats(db: State<Db>, from: String, to: String) -> CmdResult<TimerStats> {
    stats(db.inner(), &from, &to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-timer-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn input(start: &str, end: &str, minutes: i64, mode: &str) -> TimerCreate {
        TimerCreate {
            start_time: format!("{start}T09:00:00+08:00"),
            end_time: format!("{end}T09:{minutes:02}:00+08:00"),
            duration: minutes as f64,
            mode: mode.into(),
            plan_id: None,
            note: None,
        }
    }

    #[test]
    fn create_keeps_fields_and_defaults_note_to_null() {
        let (db, dir) = temp_db("create");
        let r = create_record(&db, input("2026-12-03", "2026-12-03", 25, "focus")).unwrap();
        assert_eq!(r.duration, 25.0);
        assert_eq!(r.mode, "focus");
        assert!(r.note.is_none());
        assert!(r.plan_id.is_none());
        assert!(r.start_time.starts_with("2026-12-03T09:00:00"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn accepts_fractional_minutes_and_sums_them() {
        // 0.5 分钟（30 秒）用来跑短轮验证，存与聚合都不能被截成整数
        let (db, dir) = temp_db("fraction");
        let mut half = input("2026-12-03", "2026-12-03", 0, "focus");
        half.duration = 0.5;
        half.start_time = "2026-12-03T09:00:00+08:00".into();
        half.end_time = "2026-12-03T09:00:30+08:00".into();
        let r = create_record(&db, half).unwrap();
        assert_eq!(r.duration, 0.5);

        let mut another = input("2026-12-03", "2026-12-03", 0, "focus");
        another.duration = 0.5;
        another.start_time = "2026-12-03T10:00:00+08:00".into();
        another.end_time = "2026-12-03T10:00:30+08:00".into();
        create_record(&db, another).unwrap();

        let s = stats(&db, "2026-12-03", "2026-12-03").unwrap();
        assert_eq!(s.focus_count, 2);
        assert_eq!(s.focus_minutes, 1.0);
        assert_eq!(s.days[0].minutes, 1.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_bad_mode_duration_and_range() {
        let (db, dir) = temp_db("reject");
        let mut bad = input("2026-12-03", "2026-12-03", 25, "nap");
        assert!(create_record(&db, bad.clone()).is_err());
        bad.mode = "focus".into();
        bad.duration = 0.0;
        assert!(create_record(&db, bad.clone()).is_err());
        bad.duration = 25.0;
        bad.end_time = "2026-12-02T09:00:00+08:00".into();
        assert!(create_record(&db, bad).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_over_four_hours() {
        let (db, dir) = temp_db("too-long");
        let r = create_record(&db, input("2026-12-03", "2026-12-03", 300, "focus"));
        assert!(r.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_filters_by_date_and_orders_desc() {
        let (db, dir) = temp_db("list");
        let mut a = input("2026-12-01", "2026-12-01", 25, "focus");
        a.start_time = "2026-12-01T09:00:00+08:00".into();
        a.end_time = "2026-12-01T09:25:00+08:00".into();
        let mut b = input("2026-12-02", "2026-12-02", 25, "focus");
        b.start_time = "2026-12-02T09:00:00+08:00".into();
        b.end_time = "2026-12-02T09:25:00+08:00".into();
        create_record(&db, a).unwrap();
        create_record(&db, b).unwrap();

        let day = list_records(&db, Some("2026-12-02"), None).unwrap();
        assert_eq!(day.len(), 1);
        assert!(day[0].start_time.starts_with("2026-12-02"));

        let all = list_records(&db, None, None).unwrap();
        assert_eq!(all.len(), 2);
        // 倒序：12-02 在前
        assert!(all[0].start_time.starts_with("2026-12-02"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn list_rejects_bad_date() {
        let (db, dir) = temp_db("bad-date");
        assert!(list_records(&db, Some("2026/12/02"), None).is_err());
        assert!(stats(&db, "2026-12-01", "2026/12/03").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn note_can_be_set_and_cleared() {
        let (db, dir) = temp_db("note");
        let r = create_record(&db, input("2026-12-03", "2026-12-03", 25, "focus")).unwrap();
        let with = set_note(&db, r.id, Some("  第三章读完  ".into())).unwrap();
        assert_eq!(with.note.as_deref(), Some("第三章读完"));
        let cleared = set_note(&db, r.id, Some("   ".into())).unwrap();
        assert!(cleared.note.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn binding_plan_uses_db_title_and_survives_plan_deletion() {
        let (db, dir) = temp_db("bind");
        let plan = crate::commands::plan::create_plan(
            &db,
            crate::commands::plan::PlanCreate {
                title: "读完汇率第三章".into(),
                content: None,
                start_date: Some("2026-12-03".into()),
                end_date: None,
                priority: None,
                note: None,
                track: None,
                tags: None,
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        )
        .unwrap();

        let mut i = input("2026-12-03", "2026-12-03", 25, "focus");
        i.plan_id = Some(plan.id);
        let r = create_record(&db, i).unwrap();
        assert_eq!(r.plan_title.as_deref(), Some("读完汇率第三章"));

        // 计划软删除后，记录里的快照仍在
        crate::commands::plan::delete_plan(&db, plan.id).unwrap();
        let list = list_records(&db, None, None).unwrap();
        assert_eq!(list[0].plan_title.as_deref(), Some("读完汇率第三章"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn binding_missing_plan_is_rejected() {
        let (db, dir) = temp_db("bind-missing");
        let mut i = input("2026-12-03", "2026-12-03", 25, "focus");
        i.plan_id = Some(9999);
        assert!(create_record(&db, i).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stats_split_focus_and_rest_and_group_by_day() {
        let (db, dir) = temp_db("stats");
        let mut a = input("2026-12-03", "2026-12-03", 25, "focus");
        a.start_time = "2026-12-03T09:00:00+08:00".into();
        a.end_time = "2026-12-03T09:25:00+08:00".into();
        let mut b = input("2026-12-03", "2026-12-03", 25, "focus");
        b.start_time = "2026-12-03T10:00:00+08:00".into();
        b.end_time = "2026-12-03T10:25:00+08:00".into();
        let mut c = input("2026-12-03", "2026-12-03", 5, "rest");
        c.start_time = "2026-12-03T09:25:00+08:00".into();
        c.end_time = "2026-12-03T09:30:00+08:00".into();
        let mut d = input("2026-12-04", "2026-12-04", 30, "focus");
        d.start_time = "2026-12-04T09:00:00+08:00".into();
        d.end_time = "2026-12-04T09:30:00+08:00".into();
        // 区间外
        let mut e = input("2026-11-30", "2026-11-30", 50, "focus");
        e.start_time = "2026-11-30T09:00:00+08:00".into();
        e.end_time = "2026-11-30T09:50:00+08:00".into();
        for x in [a, b, c, d, e] {
            create_record(&db, x).unwrap();
        }

        let s = stats(&db, "2026-12-03", "2026-12-04").unwrap();
        assert_eq!(s.focus_count, 3);
        assert_eq!(s.focus_minutes, 80.0);
        assert_eq!(s.rest_count, 1);
        assert_eq!(s.rest_minutes, 5.0);
        assert_eq!(s.days.len(), 2);
        assert_eq!(s.days[0].date, "2026-12-03");
        assert_eq!(s.days[0].minutes, 50.0);
        assert_eq!(s.days[0].count, 2);
        assert_eq!(s.days[1].minutes, 30.0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn soft_delete_hides_from_list_and_lands_in_trash() {
        use crate::commands::backup::{list_trash, restore_trash};
        let (db, dir) = temp_db("delete");
        let r = create_record(&db, input("2026-12-03", "2026-12-03", 25, "focus")).unwrap();
        delete_record(&db, r.id).unwrap();

        assert!(list_records(&db, None, None).unwrap().is_empty());
        let s = stats(&db, "2026-12-03", "2026-12-03").unwrap();
        assert_eq!(s.focus_count, 0);

        let trash = list_trash(&db).unwrap();
        let item = trash
            .iter()
            .find(|t| t.entity == "timer" && t.id == r.id)
            .expect("计时记录应出现在回收站");
        assert_eq!(item.entity_label, "专注记录");

        restore_trash(&db, "timer", r.id).unwrap();
        assert_eq!(list_records(&db, None, None).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_v7_adds_timer_table() {
        let (db, dir) = temp_db("schema");
        let conn = db.0.lock().unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert!(version >= 7);
        let cols: i64 = conn
            .query_row("SELECT COUNT(*) FROM pragma_table_info('TimerRecord')", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(cols, 10);
        let indexes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = 'TimerRecord'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(indexes >= 4);
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }
}
