//! 周数据汇总：只做罗列，不做提炼。一周按周一至周日。

use crate::commands::diary::{list_diaries, Diary};
use crate::db::{AppError, CmdResult, Db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::params;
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
         WHERE m.done = 1 AND m.done_at >= ?1 AND m.done_at <= ?2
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

#[tauri::command]
pub fn weekly_data(db: State<Db>, week_start: String) -> CmdResult<WeeklyData> {
    collect_weekly_data(db.inner(), &week_start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::diary::save_diary;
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
        save_diary(&db, "2026-12-01", "周一日记", vec!["学习".into()]).unwrap();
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
        save_diary(&db, "2026-11-29", "上周日", vec![]).unwrap();
        save_diary(&db, "2026-11-30", "本周一", vec![]).unwrap();
        let data = collect_weekly_data(&db, "2026-11-30").unwrap();
        assert_eq!(data.diaries.len(), 1);
        assert_eq!(data.diaries[0].date, "2026-11-30");
        let _ = std::fs::remove_dir_all(dir);
    }
}
