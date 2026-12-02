use crate::db::{AppError, CmdResult, Db};
use crate::vault::{self, writer};
use rusqlite::params;
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

#[derive(Debug, Serialize)]
pub struct PendingConflict {
    pub rel_path: String,
    pub fields: HashMap<String, String>,
}

/// 技能等级变更后，把 pg_level 写回所有关联笔记的 frontmatter。
/// 返回冲突列表（hash 不一致的笔记），由前端弹窗让用户二选一，禁止静默覆盖。
#[tauri::command]
pub fn vault_sync_skill_level(
    db: State<Db>,
    skill_id: i64,
    level: i64,
) -> CmdResult<Vec<PendingConflict>> {
    let vault_path = match vault::vault_path_from_settings(&db) {
        Ok(p) => p,
        Err(_) => return Ok(vec![]), // 未配置 vault：静默跳过，不影响技能编辑
    };
    let rels: Vec<String> = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let mut stmt = conn.prepare(
            "SELECT vault_rel_path FROM NoteLink WHERE entity_type = 'skill' AND entity_id = ?1",
        )?;
        let rows = stmt.query_map(params![skill_id], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<_, _>>()?
    };
    if rels.is_empty() {
        return Ok(vec![]);
    }
    let mut fields = HashMap::new();
    fields.insert("pg_level".to_string(), level.to_string());
    let mut conflicts = Vec::new();
    for rel in rels {
        match writer::write_fields(&db, &vault_path, &rel, &fields, false) {
            Ok(writer::WriteResult::Ok) => {}
            Ok(writer::WriteResult::Conflict { rel_path }) => conflicts.push(PendingConflict {
                rel_path,
                fields: fields.clone(),
            }),
            Err(_) => { /* 单文件失败不阻断其他笔记 */ }
        }
    }
    Ok(conflicts)
}
