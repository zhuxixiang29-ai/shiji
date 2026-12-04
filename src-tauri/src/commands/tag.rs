//! 计划标签（0.9.0）：两级层级、独立于方向、可跨方向复用。
//!
//! 标签表本身就是「记忆」—— 输过的词留在库里，下次输入直接补全，不用重打。
//! 层级只用两层（父 → 子）：`保险 / 校责险`。第三层起界面和筛选都会变糊，
//! 真需要更细的分类，多挂几个同级标签比加深层级更好用。

use crate::db::{now_iso, AppError, CmdResult, Db};
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tauri::State;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    /// 展示用全路径：「保险 / 校责险」；一级标签就是自身名字
    pub path: String,
    pub ord: i64,
    /// 挂了这条标签、且未删除的计划数
    pub plan_count: i64,
}

#[derive(Debug, Deserialize)]
pub struct TagPath {
    pub path: String,
}

const COLS: &str = "t.id, t.name, t.parent_id, COALESCE(p.name, ''), t.ord";

fn row_to_tag(r: &rusqlite::Row) -> rusqlite::Result<Tag> {
    let name: String = r.get(1)?;
    let parent_name: String = r.get(3)?;
    let path = if parent_name.is_empty() {
        name.clone()
    } else {
        format!("{parent_name} / {name}")
    };
    Ok(Tag {
        id: r.get(0)?,
        name,
        parent_id: r.get(2)?,
        path,
        ord: r.get(4)?,
        plan_count: r.get(5)?,
    })
}

/// 名字规整：去空白、去路径分隔符（层级靠 parent_id 表达，不靠名字里的斜杠）。
fn clean_name(raw: &str) -> CmdResult<String> {
    let v = raw.trim();
    if v.is_empty() {
        return Err(AppError("标签名不能为空".into()));
    }
    if v.contains('/') || v.contains('／') {
        return Err(AppError("标签名里不能带斜杠，层级请用父标签选择".into()));
    }
    if v.chars().count() > 24 {
        return Err(AppError("标签名请控制在 24 个字以内".into()));
    }
    Ok(v.to_string())
}

fn get_tag(conn: &Connection, id: i64) -> CmdResult<Tag> {
    conn.query_row(
        &format!(
            "SELECT {COLS}, (
                SELECT COUNT(*) FROM PlanTag pt JOIN Plan p ON p.id = pt.plan_id
                WHERE pt.tag_id = t.id AND p.deleted_at IS NULL
             )
             FROM Tag t LEFT JOIN Tag p ON p.id = t.parent_id
             WHERE t.id = ?1 AND t.deleted_at IS NULL"
        ),
        params![id],
        row_to_tag,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => AppError("找不到这个标签".into()),
        other => other.into(),
    })
}

/// 全部标签，按「父在前、子紧随」排好，前端拿到就是一棵可展开的树。
pub fn list_tags(db: &Db) -> CmdResult<Vec<Tag>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS}, (
            SELECT COUNT(*) FROM PlanTag pt JOIN Plan p ON p.id = pt.plan_id
            WHERE pt.tag_id = t.id AND p.deleted_at IS NULL
         )
         FROM Tag t LEFT JOIN Tag p ON p.id = t.parent_id
         WHERE t.deleted_at IS NULL
         ORDER BY COALESCE(p.name, t.name) COLLATE NOCASE,
                  t.parent_id IS NOT NULL,
                  t.ord,
                  t.name COLLATE NOCASE"
    ))?;
    let rows = stmt.query_map([], row_to_tag)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// 建标签。同层重名不报错，直接返回已有那条 —— 输入即复用，这是「记忆」的入口。
pub fn create_tag(db: &Db, name: &str, parent_id: Option<i64>) -> CmdResult<Tag> {
    let name = clean_name(name)?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;

    if let Some(pid) = parent_id {
        let grand: Option<Option<i64>> = conn
            .query_row(
                "SELECT parent_id FROM Tag WHERE id = ?1 AND deleted_at IS NULL",
                params![pid],
                |r| r.get(0),
            )
            .ok();
        match grand {
            None => return Err(AppError("父标签不存在".into())),
            Some(Some(_)) => return Err(AppError("标签最多两级，子标签下不能再挂子标签".into())),
            Some(None) => {}
        }
    }

    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM Tag
             WHERE COALESCE(parent_id, 0) = COALESCE(?1, 0) AND name = ?2 COLLATE NOCASE
               AND deleted_at IS NULL",
            params![parent_id, name],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return get_tag(&conn, id);
    }

    conn.execute(
        "INSERT INTO Tag(name, parent_id, ord, created_at) VALUES(?1, ?2, 0, ?3)",
        params![name, parent_id, now_iso()],
    )?;
    get_tag(&conn, conn.last_insert_rowid())
}

pub fn rename_tag(db: &Db, id: i64, name: &str) -> CmdResult<Tag> {
    let name = clean_name(name)?;
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let current = get_tag(&conn, id)?;
        let clash: Option<i64> = conn
            .query_row(
                "SELECT id FROM Tag
                 WHERE COALESCE(parent_id, 0) = COALESCE(?1, 0) AND name = ?2 COLLATE NOCASE
                   AND id <> ?3 AND deleted_at IS NULL",
                params![current.parent_id, name, id],
                |r| r.get(0),
            )
            .ok();
        if let Some(other) = clash {
            return Err(AppError(format!(
                "同一层已经有「{name}」了（编号 {other}），要合并请用标签管理里的合并"
            )));
        }
        conn.execute(
            "UPDATE Tag SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, name, now_iso()],
        )?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    get_tag(&conn, id)
}

/// 删除：先拦子标签，再把计划上的关联一并摘掉。标签本身软删，便于日后排查。
pub fn delete_tag(db: &Db, id: i64) -> CmdResult<()> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let kids: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Tag WHERE parent_id = ?1 AND deleted_at IS NULL",
        params![id],
        |r| r.get(0),
    )?;
    if kids > 0 {
        return Err(AppError(format!(
            "这下面还有 {kids} 个子标签，先把它们删掉或合并到别处"
        )));
    }
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM PlanTag WHERE tag_id = ?1", params![id])?;
    let n = tx.execute(
        "UPDATE Tag SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now_iso()],
    )?;
    if n == 0 {
        return Err(AppError("找不到这个标签".into()));
    }
    tx.commit()?;
    Ok(())
}

/// 合并：把 from 的计划全部转挂到 into 上，然后软删 from。只允许同级合并。
pub fn merge_tag(db: &Db, from: i64, into: i64) -> CmdResult<Tag> {
    if from == into {
        return Err(AppError("不能和自己合并".into()));
    }
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let a = get_tag(&conn, from)?;
    let b = get_tag(&conn, into)?;
    if a.parent_id != b.parent_id {
        return Err(AppError("只能合并同一层的标签".into()));
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO PlanTag(plan_id, tag_id)
         SELECT plan_id, ?2 FROM PlanTag WHERE tag_id = ?1",
        params![from, into],
    )?;
    tx.execute("DELETE FROM PlanTag WHERE tag_id = ?1", params![from])?;
    tx.execute(
        "UPDATE Tag SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1",
        params![from, now_iso()],
    )?;
    tx.commit()?;
    get_tag(&conn, into)
}

/// 覆盖式写入某条计划的标签。
pub fn set_plan_tags(db: &Db, plan_id: i64, tag_ids: &[i64]) -> CmdResult<()> {
    let mut conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Plan WHERE id = ?1 AND deleted_at IS NULL",
        params![plan_id],
        |r| r.get(0),
    )?;
    if exists == 0 {
        return Err(AppError("找不到这条计划".into()));
    }
    for id in tag_ids {
        get_tag(&conn, *id)?;
    }
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM PlanTag WHERE plan_id = ?1", params![plan_id])?;
    {
        let mut stmt = tx.prepare("INSERT OR IGNORE INTO PlanTag(plan_id, tag_id) VALUES(?1, ?2)")?;
        for id in tag_ids {
            stmt.execute(params![plan_id, id])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// 批量取多条计划的标签，避免列表里逐条查（N+1）。
pub(crate) fn tags_of_plans(
    conn: &Connection,
    plan_ids: &[i64],
) -> CmdResult<HashMap<i64, Vec<Tag>>> {
    let mut out: HashMap<i64, Vec<Tag>> = HashMap::new();
    if plan_ids.is_empty() {
        return Ok(out);
    }
    let holder = vec!["?"; plan_ids.len()].join(",");
    let sql = format!(
        "SELECT pt.plan_id, t.id, t.name, t.parent_id, COALESCE(p.name, ''), t.ord
         FROM PlanTag pt
         JOIN Tag t ON t.id = pt.tag_id
         LEFT JOIN Tag p ON p.id = t.parent_id
         WHERE t.deleted_at IS NULL AND pt.plan_id IN ({holder})
         ORDER BY COALESCE(p.name, t.name) COLLATE NOCASE, t.parent_id IS NOT NULL, t.name"
    );
    let args: Vec<Value> = plan_ids.iter().map(|id| Value::Integer(*id)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params_from_iter(args.iter()))?;
    while let Some(r) = rows.next()? {
        let plan_id: i64 = r.get(0)?;
        let name: String = r.get(2)?;
        let parent_name: String = r.get(4)?;
        let path = if parent_name.is_empty() {
            name.clone()
        } else {
            format!("{parent_name} / {name}")
        };
        out.entry(plan_id).or_default().push(Tag {
            id: r.get(1)?,
            name,
            parent_id: r.get(3)?,
            path,
            ord: r.get(5)?,
            plan_count: 0,
        });
    }
    Ok(out)
}

#[tauri::command]
pub fn tag_list(db: State<Db>) -> CmdResult<Vec<Tag>> {
    list_tags(db.inner())
}

#[tauri::command]
pub fn tag_create(db: State<Db>, name: String, parent_id: Option<i64>) -> CmdResult<Tag> {
    create_tag(db.inner(), &name, parent_id)
}

#[tauri::command]
pub fn tag_rename(db: State<Db>, id: i64, name: String) -> CmdResult<Tag> {
    rename_tag(db.inner(), id, &name)
}

#[tauri::command]
pub fn tag_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    delete_tag(db.inner(), id)
}

#[tauri::command]
pub fn tag_merge(db: State<Db>, from: i64, into: i64) -> CmdResult<Tag> {
    merge_tag(db.inner(), from, into)
}

#[tauri::command]
pub fn plan_set_tags(db: State<Db>, plan_id: i64, tag_ids: Vec<i64>) -> CmdResult<()> {
    set_plan_tags(db.inner(), plan_id, &tag_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{create_plan, list_plans_with, PlanCreate};

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-tag-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn plan_with(db: &Db, title: &str, track: &str, tags: Vec<i64>) -> i64 {
        create_plan(
            db,
            PlanCreate {
                title: title.into(),
                content: None,
                start_date: Some("2026-12-04".into()),
                end_date: Some("2026-12-20".into()),
                priority: None,
                note: None,
                track: Some(track.into()),
                tags: Some(tags),
                goal_id: None,
                project_id: None,
                ..Default::default()
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn two_levels_only_and_same_name_is_reused() {
        let (db, dir) = temp_db("levels");

        let insurance = create_tag(&db, "保险", None).unwrap();
        assert_eq!(insurance.path, "保险");

        let liability = create_tag(&db, "校责险", Some(insurance.id)).unwrap();
        assert_eq!(liability.path, "保险 / 校责险");

        // 第三层要拦下来，否则层级会一直长下去，界面和筛选都撑不住
        let err = create_tag(&db, "条款", Some(liability.id)).unwrap_err().to_string();
        assert!(err.contains("最多两级"), "实际错误：{err}");

        // 同层重名不新建，直接复用（这就是「记忆」）
        let again = create_tag(&db, "保险", None).unwrap();
        assert_eq!(again.id, insurance.id, "同名同级应复用同一条");

        // 不同父级下可以同名
        let study = create_tag(&db, "学习", None).unwrap();
        let other = create_tag(&db, "校责险", Some(study.id)).unwrap();
        assert_ne!(other.id, liability.id);
        assert_eq!(other.path, "学习 / 校责险");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parent_filter_includes_children() {
        let (db, dir) = temp_db("filter");

        let insurance = create_tag(&db, "保险", None).unwrap();
        let liability = create_tag(&db, "校责险", Some(insurance.id)).unwrap();
        let car = create_tag(&db, "车险", Some(insurance.id)).unwrap();
        let study = create_tag(&db, "教育", None).unwrap();

        plan_with(&db, "校园风险调研", "work", vec![liability.id]);
        plan_with(&db, "车险条款", "work", vec![car.id]);
        plan_with(&db, "读汇率", "study", vec![study.id]);

        // 选父级「保险」应含两条子标签下的计划
        let hit = list_plans_with(&db, None, None, None, None, None, None, Some(insurance.id)).unwrap();
        assert_eq!(hit.len(), 2, "父级筛选应包含子级");

        let only_liability =
            list_plans_with(&db, None, None, None, None, None, None, Some(liability.id)).unwrap();
        assert_eq!(only_liability.len(), 1);
        assert_eq!(only_liability[0].title, "校园风险调研");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn track_defaults_to_study_and_filters_work() {
        let (db, dir) = temp_db("track");

        let a = create_plan(
            &db,
            PlanCreate {
                title: "默认方向".into(),
                content: None,
                start_date: None,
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
        assert_eq!(a.track, "study", "没指定方向的老计划一律归学习");

        plan_with(&db, "燃气方案", "work", vec![]);
        plan_with(&db, "跑步", "life", vec![]);

        let work = list_plans_with(&db, None, None, None, None, None, Some("work"), None).unwrap();
        assert_eq!(work.len(), 1);
        assert_eq!(work[0].title, "燃气方案");

        assert!(crate::commands::plan::check_track("health").is_err());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn merge_moves_plans_then_hides_source() {
        let (db, dir) = temp_db("merge");

        let insurance = create_tag(&db, "保险", None).unwrap();
        let a = create_tag(&db, "校责险", Some(insurance.id)).unwrap();
        let b = create_tag(&db, "学平险", Some(insurance.id)).unwrap();
        let plan = plan_with(&db, "校园风险调研", "work", vec![a.id]);

        merge_tag(&db, a.id, b.id).unwrap();

        let got = list_plans_with(&db, None, None, None, None, None, None, Some(b.id)).unwrap();
        assert_eq!(got.len(), 1, "合并后计划应挂到新标签上");
        assert_eq!(got[0].id, plan);

        let all = list_tags(&db).unwrap();
        assert!(all.iter().all(|t| t.id != a.id), "来源标签应从清单里消失");

        // 一级标签下还有子标签时不许直接删
        let err = delete_tag(&db, insurance.id).unwrap_err().to_string();
        assert!(err.contains("子标签"), "实际错误：{err}");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleting_tag_detaches_plan_tags() {
        let (db, dir) = temp_db("delete");

        let t = create_tag(&db, "临时", None).unwrap();
        let plan = plan_with(&db, "试一下", "life", vec![t.id]);

        delete_tag(&db, t.id).unwrap();

        let got = crate::commands::plan::list_plans_with(
            &db, None, None, None, None, None, None, None,
        )
        .unwrap();
        let row = got.iter().find(|p| p.id == plan).unwrap();
        assert!(row.tags.is_empty(), "标签删掉后计划上不该还挂着");

        let _ = std::fs::remove_dir_all(dir);
    }
}
