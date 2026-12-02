use crate::db::{AppError, CmdResult, Db};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize)]
pub struct Skill {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,
    pub level: i64,
    pub radar_group: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RadarAxis {
    pub group: String,
    pub avg_level: f64,
}

#[derive(Debug, Deserialize)]
pub struct SkillCreate {
    pub name: String,
    pub parent_id: Option<i64>,
    pub level: Option<i64>,
    pub radar_group: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SkillUpdate {
    pub id: i64,
    pub name: Option<String>,
    pub parent_id: Option<i64>,
    pub level: Option<i64>,
    pub radar_group: Option<String>,
}

fn row_to_skill(r: &rusqlite::Row) -> rusqlite::Result<Skill> {
    Ok(Skill {
        id: r.get(0)?,
        name: r.get(1)?,
        parent_id: r.get(2)?,
        level: r.get(3)?,
        radar_group: r.get(4)?,
    })
}

#[tauri::command]
pub fn skill_tree(db: State<Db>) -> CmdResult<Vec<Skill>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, parent_id, level, radar_group FROM Skill
         WHERE deleted_at IS NULL
         ORDER BY parent_id IS NOT NULL, parent_id, id",
    )?;
    let rows = stmt.query_map([], row_to_skill)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[tauri::command]
pub fn skill_create(db: State<Db>, input: SkillCreate) -> CmdResult<i64> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "INSERT INTO Skill(name, parent_id, level, radar_group) VALUES(?1, ?2, ?3, ?4)",
        params![
            input.name,
            input.parent_id,
            input.level.unwrap_or(1).clamp(1, 5),
            input.radar_group
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn skill_update(db: State<Db>, input: SkillUpdate) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    if let Some(level) = input.level {
        conn.execute(
            "UPDATE Skill SET level = ?2 WHERE id = ?1",
            params![input.id, level.clamp(1, 5)],
        )?;
    }
    if let Some(name) = input.name {
        conn.execute(
            "UPDATE Skill SET name = ?2 WHERE id = ?1",
            params![input.id, name],
        )?;
    }
    if let Some(g) = input.radar_group {
        conn.execute(
            "UPDATE Skill SET radar_group = ?2 WHERE id = ?1",
            params![input.id, g],
        )?;
    }
    if let Some(pid) = input.parent_id {
        if pid == input.id {
            return Err(AppError("技能不能作为自己的父节点".into()));
        }
        conn.execute(
            "UPDATE Skill SET parent_id = ?2 WHERE id = ?1",
            params![input.id, pid],
        )?;
    }
    Ok(())
}

#[tauri::command]
pub fn skill_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE Skill SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, crate::db::now_iso()],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这个技能".into()));
    }
    Ok(())
}

/// 雷达图数据：按 radar_group 聚合 level 均值（映射写死，不得自由发挥）。
#[tauri::command]
pub fn skill_radar(db: State<Db>) -> CmdResult<Vec<RadarAxis>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT radar_group, AVG(level) FROM Skill
         WHERE radar_group IS NOT NULL AND radar_group != '' AND deleted_at IS NULL
         GROUP BY radar_group ORDER BY radar_group",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(RadarAxis {
            group: r.get(0)?,
            avg_level: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}
