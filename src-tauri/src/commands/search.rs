//! 全局搜索（0.14.0）：一个输入框搜任务、笔记、日记、复盘、目标。
//!
//! 为什么用 LIKE 而不是 FTS5：
//! 数据量是「一个人自己的」量级（任务几千、笔记几千），LIKE 全表扫一次在
//! 十几毫秒内；FTS5 要额外维护虚表和分词器，中文还得接 tokenizer，
//! 换来的收益在这个量级上看不出来，却会引入「索引与主表不一致」这一类新问题。
//!
//! 排序口径只有一条：**命中标题的排在只在正文命中的前面**，同档按时间倒序。
//! 不引入相关度打分 —— 分数不透明，用户没法理解「为什么这条排第一」，
//! 但「标题里有这个词」是肉眼可验证的。

use crate::db::{AppError, CmdResult, Db};
use rusqlite::{params, Connection};
use serde::Serialize;
use tauri::State;

const DEFAULT_LIMIT: i64 = 20;
const MAX_LIMIT: i64 = 50;
/// 每个来源先取这么多候选，再统一排序截断：够用，也不会因为某个来源
/// 命中太多而把别的来源挤掉
const PER_SOURCE_LIMIT: i64 = 40;
/// 摘要前后各留多少字
const SNIPPET_LEAD: usize = 24;
const SNIPPET_TAIL: usize = 48;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct SearchHit {
    /// plan | note | diary | retro | goal
    pub kind: String,
    /// 任务/日记/复盘/目标用数字 id 的字符串；笔记用 vault 相对路径
    pub id: String,
    pub title: String,
    /// 命中处前后的一段原文，已去掉换行
    pub snippet: String,
    /// 用于排序与展示的时间：任务的开始日、笔记的更新时间、复盘区间起日……
    pub date: String,
    /// 补充标签，如「进行中」「工作」
    pub extra: Option<String>,
    /// 打开这条命中时需要的额外定位参数：目前只有复盘用（day / week / month）
    pub sub: Option<String>,
    /// 越小越靠前：0 标题完全相同、1 标题开头、2 标题包含、3 仅正文包含
    pub score: i64,
}

fn escape_like(q: &str) -> String {
    q.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// 摘要：把命中位置前后各取一段；正文没命中就取开头。
fn snippet_of(fields: &[&str], q: &str) -> String {
    let ql = lower(q);
    for field in fields {
        let flat = field.replace(['\n', '\r'], " ");
        if flat.trim().is_empty() {
            continue;
        }
        let fl = lower(&flat);
        if let Some(byte) = fl.find(&ql) {
            // 转成字符下标，避免在 UTF-8 多字节中间切
            let char_idx = fl[..byte].chars().count();
            let chars: Vec<char> = flat.chars().collect();
            let start = char_idx.saturating_sub(SNIPPET_LEAD);
            let end = (char_idx + ql.chars().count() + SNIPPET_TAIL).min(chars.len());
            let mut out: String = chars[start..end].iter().collect();
            if start > 0 {
                out.insert(0, '…');
            }
            if end < chars.len() {
                out.push('…');
            }
            return out.trim().to_string();
        }
    }
    let first = fields
        .iter()
        .find(|f| !f.trim().is_empty())
        .map(|f| f.replace(['\n', '\r'], " ").trim().to_string())
        .unwrap_or_default();
    let chars: Vec<char> = first.chars().collect();
    if chars.len() > SNIPPET_TAIL + SNIPPET_LEAD {
        format!("{}…", chars[..SNIPPET_TAIL].iter().collect::<String>())
    } else {
        first
    }
}

fn score_of(title: &str, fields: &[&str], q: &str) -> Option<i64> {
    let t = lower(title);
    let ql = lower(q);
    if t == ql {
        return Some(0);
    }
    if t.starts_with(&ql) {
        return Some(1);
    }
    if t.contains(&ql) {
        return Some(2);
    }
    if fields.iter().any(|f| lower(f).contains(&ql)) {
        return Some(3);
    }
    None
}

fn status_label(status: &str) -> &str {
    match status {
        "todo" => "待开始",
        "doing" => "进行中",
        "done" => "已完成",
        "cancelled" => "已取消",
        _ => "任务",
    }
}

fn retro_label(kind: &str, period_start: &str) -> String {
    let (name, tail) = match kind {
        "day" => ("日复盘", 5),
        "week" => ("周复盘", 5),
        "month" => ("月复盘", 7),
        _ => ("复盘", 5),
    };
    let short = period_start.chars().take(tail).collect::<String>();
    format!("{name} · {short}")
}

pub fn search_at(conn: &Connection, q: &str, limit: Option<i64>) -> CmdResult<Vec<SearchHit>> {
    let q = q.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let like = format!("%{}%", escape_like(q));
    let mut hits: Vec<SearchHit> = Vec::new();

    // ---- 任务 ----
    {
        let mut stmt = conn.prepare(
            "SELECT id, title, COALESCE(content, ''), COALESCE(note, ''),
                    start_date, status, track
               FROM Plan
              WHERE deleted_at IS NULL
                AND (title LIKE ?1 ESCAPE '\\' OR content LIKE ?1 ESCAPE '\\'
                     OR note LIKE ?1 ESCAPE '\\')
              ORDER BY start_date DESC, id DESC
              LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, PER_SOURCE_LIMIT], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
            ))
        })?;
        for row in rows {
            let (id, title, content, note, start, status, track) = row?;
            let fields = [content.as_str(), note.as_str()];
            if let Some(score) = score_of(&title, &fields, q) {
                let track_label = match track.as_str() {
                    "work" => "工作",
                    "life" => "生活",
                    _ => "学习",
                };
                hits.push(SearchHit {
                    kind: "plan".into(),
                    id: id.to_string(),
                    title: title.clone(),
                    snippet: snippet_of(&fields, q),
                    date: start,
                    extra: Some(format!("{} · {track_label}", status_label(&status))),
                    sub: None,
                    score,
                });
            }
        }
    }

    // ---- 笔记（只索引标题与路径；正文在磁盘上，读全文留给打开后再说）----
    {
        let mut stmt = conn.prepare(
            "SELECT rel_path, title, dir, updated_at
               FROM Note
              WHERE title LIKE ?1 ESCAPE '\\' OR rel_path LIKE ?1 ESCAPE '\\'
              ORDER BY updated_at DESC
              LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, PER_SOURCE_LIMIT], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for row in rows {
            let (rel, title, dir, updated) = row?;
            let fields = [rel.as_str()];
            if let Some(score) = score_of(&title, &fields, q) {
                hits.push(SearchHit {
                    kind: "note".into(),
                    id: rel.clone(),
                    title: title.clone(),
                    snippet: snippet_of(&fields, q),
                    date: updated.chars().take(10).collect(),
                    extra: if dir.is_empty() { None } else { Some(dir) },
                    sub: None,
                    score,
                });
            }
        }
    }

    // ---- 日记 ----
    {
        let mut stmt = conn.prepare(
            "SELECT id, date, content FROM Diary
              WHERE content LIKE ?1 ESCAPE '\\'
              ORDER BY date DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, PER_SOURCE_LIMIT], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (id, date, content) = row?;
            // 日记没有标题，用日期当标题；命中标题就不该发生，所以一律 3 分
            let fields = [content.as_str()];
            if lower(&content).contains(&lower(q)) {
                hits.push(SearchHit {
                    kind: "diary".into(),
                    id: id.to_string(),
                    title: format!("{date} 的日记"),
                    snippet: snippet_of(&fields, q),
                    date: date.clone(),
                    extra: None,
                    sub: None,
                    score: 3,
                });
            }
        }
    }

    // ---- 复盘 ----
    {
        let mut stmt = conn.prepare(
            "SELECT id, kind, period_start, COALESCE(good, ''), COALESCE(blockers, ''),
                    COALESCE(next_steps, '')
               FROM Retro
              WHERE deleted_at IS NULL
                AND (good LIKE ?1 ESCAPE '\\' OR blockers LIKE ?1 ESCAPE '\\'
                     OR next_steps LIKE ?1 ESCAPE '\\')
              ORDER BY period_start DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, PER_SOURCE_LIMIT], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        for row in rows {
            let (id, kind, period_start, good, blockers, next) = row?;
            let fields = [good.as_str(), blockers.as_str(), next.as_str()];
            let title = retro_label(&kind, &period_start);
            if let Some(score) = score_of(&title, &fields, q) {
                hits.push(SearchHit {
                    kind: "retro".into(),
                    id: id.to_string(),
                    title,
                    snippet: snippet_of(&fields, q),
                    date: period_start,
                    extra: None,
                    sub: Some(kind),
                    score,
                });
            }
        }
    }

    // ---- 目标 ----
    {
        let mut stmt = conn.prepare(
            "SELECT id, title, COALESCE(why, ''), COALESCE(note, ''), period_end, status
               FROM Goal
              WHERE deleted_at IS NULL
                AND (title LIKE ?1 ESCAPE '\\' OR why LIKE ?1 ESCAPE '\\'
                     OR note LIKE ?1 ESCAPE '\\')
              ORDER BY period_end DESC, id DESC
              LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![like, PER_SOURCE_LIMIT], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        for row in rows {
            let (id, title, why, note, end, status) = row?;
            let fields = [why.as_str(), note.as_str()];
            if let Some(score) = score_of(&title, &fields, q) {
                let label = match status.as_str() {
                    "active" => "推进中",
                    "paused" => "暂停",
                    "done" => "已达成",
                    "dropped" => "已放弃",
                    _ => "构想",
                };
                hits.push(SearchHit {
                    kind: "goal".into(),
                    id: id.to_string(),
                    title: title.clone(),
                    snippet: snippet_of(&fields, q),
                    date: end,
                    extra: Some(label.into()),
                    sub: None,
                    score,
                });
            }
        }
    }

    // 同分按时间倒序；时间相同按标题，保证结果稳定、不会每次顺序都变
    hits.sort_by(|a, b| {
        a.score
            .cmp(&b.score)
            .then(b.date.cmp(&a.date))
            .then(a.title.cmp(&b.title))
    });
    hits.truncate(limit as usize);
    Ok(hits)
}

#[tauri::command]
pub fn global_search(db: State<Db>, q: String, limit: Option<i64>) -> CmdResult<Vec<SearchHit>> {
    if q.trim().chars().count() > 80 {
        return Err(AppError("搜索词太长了，请精简一下".into()));
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    search_at(&conn, &q, limit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{create_plan, PlanCreate};
    use crate::commands::retro::{save_retro, RetroInput};
    use crate::db::now_iso;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-search-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn add_plan(db: &Db, title: &str, content: Option<&str>, start: &str) {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                content: content.map(|c| c.to_string()),
                start_date: Some(start.into()),
                end_date: Some(start.into()),
                ..Default::default()
            },
        )
        .unwrap();
    }

    fn run(db: &Db, q: &str, limit: Option<i64>) -> Vec<SearchHit> {
        search_at(&db.0.lock().unwrap(), q, limit).unwrap()
    }

    #[test]
    fn empty_query_returns_nothing() {
        let (db, dir) = temp_db("empty");
        assert!(run(&db, "   ", None).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn title_hits_rank_before_body_hits() {
        let (db, dir) = temp_db("rank");
        add_plan(&db, "校责险责任范围", None, "2026-12-01");
        add_plan(&db, "整理材料", Some("顺便看下校责险条款"), "2026-12-03");
        let hits = run(&db, "校责险", None);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "校责险责任范围");
        assert_eq!(hits[0].score, 1); // 标题开头
        assert_eq!(hits[1].score, 3); // 只在正文
        assert!(hits[1].snippet.contains("校责险"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_and_limit_are_respected() {
        let (db, dir) = temp_db("limit");
        for i in 0..5 {
            add_plan(&db, &format!("复盘 #{i}"), None, "2026-12-01");
        }
        let gone = create_plan(
            &db,
            PlanCreate {
                title: "复盘 要删的".into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-01".into()),
                ..Default::default()
            },
        )
        .unwrap();
        crate::commands::plan::delete_plan(&db, gone.id).unwrap();
        let hits = run(&db, "复盘", None);
        assert_eq!(hits.len(), 5);
        assert!(hits.iter().all(|h| h.title != "复盘 要删的"));
        assert_eq!(run(&db, "复盘", Some(2)).len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn like_wildcards_are_literal() {
        let (db, dir) = temp_db("wild");
        add_plan(&db, "100% 达标", None, "2026-12-01");
        add_plan(&db, "1000 达标", None, "2026-12-02");
        let hits = run(&db, "100%", None);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "100% 达标");
        // 下划线同样按字面匹配，不该变成「任意一个字符」
        add_plan(&db, "a_b", None, "2026-12-03");
        add_plan(&db, "axb", None, "2026-12-04");
        assert_eq!(run(&db, "a_b", None).len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn notes_diary_retro_goals_are_searched() {
        let (db, dir) = temp_db("kinds");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO Note(rel_path, title, dir, chars, hash, updated_at)
                 VALUES('a/b.md', '燃气保险笔记', 'a', 10, 'h', ?1)",
                params![now_iso()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO Diary(date, content, tags, created_at, updated_at)
                 VALUES('2026-12-02', '今天把燃气保险的条款读完了', '[]', ?1, ?1)",
                params![now_iso()],
            )
            .unwrap();
        }
        save_retro(
            &db,
            RetroInput {
                kind: "week".into(),
                period_start: "2026-11-30".into(),
                good: Some("燃气保险理赔流程跑通了".into()),
                blockers: None,
                next_steps: None,
                mood: Some(4),
                recalc: None,
            },
            "2026-12-05",
        )
        .unwrap();
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO Goal(title, period, period_start, period_end, status, priority,
                                  progress, created_at)
                 VALUES('成为燃气保险专家', 'year', '2026-01-01', '2026-12-31', 'active', 1, 10, ?1)",
                params![now_iso()],
            )
            .unwrap();
        }

        let hits = run(&db, "燃气保险", None);
        let kinds: Vec<&str> = hits.iter().map(|h| h.kind.as_str()).collect();
        for kind in ["goal", "note", "diary", "retro"] {
            assert!(kinds.contains(&kind), "缺少 {kind}：{kinds:?}");
        }
        // 标题命中的必须排在只命中正文的前面；同为标题命中时按时间倒序
        let first_body_only = hits.iter().position(|h| h.score == 3).unwrap_or(hits.len());
        assert!(hits[..first_body_only].iter().all(|h| h.score < 3));
        assert!(hits[first_body_only..].iter().all(|h| h.score == 3));
        let goal = hits.iter().find(|h| h.kind == "goal").unwrap();
        assert_eq!(goal.score, 2); // 标题中间命中
        let note_hit = hits.iter().find(|h| h.kind == "note").unwrap();
        assert_eq!(note_hit.score, 1); // 标题开头命中，排在目标之前
        let diary = hits.iter().find(|h| h.kind == "diary").unwrap();
        assert_eq!(diary.title, "2026-12-02 的日记");
        let retro = hits.iter().find(|h| h.kind == "retro").unwrap();
        assert!(retro.title.starts_with("周复盘"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn snippet_is_cut_on_char_boundaries() {
        let (db, dir) = temp_db("snippet");
        let long = format!("{}关键词{}", "前".repeat(80), "后".repeat(80));
        add_plan(&db, "长文", Some(&long), "2026-12-01");
        let hits = run(&db, "关键词", None);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.starts_with('…'));
        assert!(hits[0].snippet.ends_with('…'));
        assert!(hits[0].snippet.contains("关键词"));
        // 摘要里不该混进换行，否则浮层里一行会变成两行
        let multi = "第一行\n第二行 关键\n第三行";
        add_plan(&db, "多行", Some(multi), "2026-12-02");
        let hits = run(&db, "关键", None);
        assert!(hits.iter().all(|h| !h.snippet.contains('\n')));
        let _ = std::fs::remove_dir_all(dir);
    }
}
