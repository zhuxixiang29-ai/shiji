//! 笔记库读取：列表（供「笔记」页浏览与搜索）与正文（阅读用，不截断到 AI 的 4000 字）。
//! 正文始终留在 vault，数据库只存索引；所有路径都以 vault 相对路径为准。

use crate::db::{AppError, CmdResult, Db};
use crate::vault::frontmatter::FrontmatterDoc;
use crate::vault::{self, scanner};
use rusqlite::params;
use serde::Serialize;
use std::path::Path;
use tauri::State;

/// 阅读时允许的正文字数上限：再长就只给前面一段，避免一次把几十万字塞进 webview。
const BODY_MAX_CHARS: usize = 200_000;

#[derive(Debug, Serialize, Clone)]
pub struct NoteRow {
    pub rel_path: String,
    pub title: String,
    pub dir: String,
    pub chars: i64,
    pub updated_at: String,
    /// 该笔记挂到的实体（技能/路径/复习卡），没有则为空
    pub entity_type: Option<String>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct NoteDetail {
    pub rel_path: String,
    pub title: String,
    pub dir: String,
    pub body: String,
    pub chars: usize,
    pub truncated: bool,
    pub updated_at: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct NoteStats {
    pub total: i64,
    pub linked: i64,
    pub dirs: i64,
    pub last_scan: Option<String>,
    pub vault_path: Option<String>,
}

/// 笔记列表：`query` 为空时返回全部，按目录 + 标题排序；
/// `dir` 传了就只看该目录（前端分组点击时用）。
#[tauri::command]
pub fn note_list(
    db: State<Db>,
    query: Option<String>,
    dir: Option<String>,
) -> CmdResult<Vec<NoteRow>> {
    let q = query.unwrap_or_default();
    let d = dir.unwrap_or_default();
    let like = format!("%{}%", q.trim());
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT n.rel_path, n.title, n.dir, n.chars, n.updated_at, l.entity_type, l.entity_id
         FROM Note n
         LEFT JOIN NoteLink l ON l.vault_rel_path = n.rel_path
         WHERE (?1 = '' OR n.title LIKE ?2 OR n.rel_path LIKE ?2)
           AND (?3 = '' OR n.dir = ?3)
         ORDER BY n.dir, n.title",
    )?;
    let rows = stmt.query_map(params![q.trim(), like, d], |r| {
        Ok(NoteRow {
            rel_path: r.get(0)?,
            title: r.get(1)?,
            dir: r.get(2)?,
            chars: r.get(3)?,
            updated_at: r.get(4)?,
            entity_type: r.get(5)?,
            entity_id: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// 笔记概览：总数、已关联数、目录数、上次扫描时间，用于空态与页头。
#[tauri::command]
pub fn note_stats(db: State<Db>) -> CmdResult<NoteStats> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let total: i64 = conn.query_row("SELECT COUNT(*) FROM Note", [], |r| r.get(0))?;
    let linked: i64 = conn.query_row(
        "SELECT COUNT(*) FROM Note n JOIN NoteLink l ON l.vault_rel_path = n.rel_path",
        [],
        |r| r.get(0),
    )?;
    let dirs: i64 =
        conn.query_row("SELECT COUNT(DISTINCT dir) FROM Note", [], |r| r.get(0))?;
    let last_scan = crate::db::setting_get(&conn, "vault_last_scan")?;
    let vault_path = crate::db::setting_get(&conn, vault::SETTING_VAULT_PATH)?;
    Ok(NoteStats {
        total,
        linked,
        dirs,
        last_scan,
        vault_path,
    })
}

/// 读正文：完整返回（上限 20 万字），不走 AI 用的 4000 字截断。
#[tauri::command]
pub fn note_body(db: State<Db>, rel_path: String) -> CmdResult<NoteDetail> {
    let vault_path = vault::vault_path_from_settings(&db)?;
    let full = vault::resolve_in_vault(&vault_path, &rel_path)?;
    let meta = std::fs::metadata(&full).map_err(|_| AppError("笔记不存在或已被移动".into()))?;
    if !meta.is_file() {
        return Err(AppError("这不是一篇笔记文件".into()));
    }
    let raw = std::fs::read(&full).map_err(|e| AppError(format!("读取失败: {e}")))?;
    let text = String::from_utf8_lossy(&raw).to_string();
    let doc = FrontmatterDoc::parse(&text);
    let title = scanner::note_title(&doc, &rel_path);
    let chars = doc.body.chars().count();
    let truncated = chars > BODY_MAX_CHARS;
    let body = if truncated {
        doc.body.chars().take(BODY_MAX_CHARS).collect()
    } else {
        doc.body.clone()
    };
    let dir = Path::new(&rel_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();

    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let link: Option<(String, i64)> = conn
        .query_row(
            "SELECT entity_type, entity_id FROM NoteLink WHERE vault_rel_path = ?1",
            params![rel_path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let updated_at: String = conn
        .query_row(
            "SELECT updated_at FROM Note WHERE rel_path = ?1",
            params![rel_path],
            |r| r.get(0),
        )
        .unwrap_or_default();
    Ok(NoteDetail {
        rel_path,
        title,
        dir,
        body,
        chars,
        truncated,
        updated_at,
        entity_type: link.as_ref().map(|(t, _)| t.clone()),
        entity_id: link.map(|(_, id)| id),
    })
}

/// 单篇重新索引：文件在外部被改过（或导入后立刻登记）时用。
#[tauri::command]
pub fn note_reindex(db: State<Db>, rel_path: String) -> CmdResult<String> {
    let vault_path = vault::vault_path_from_settings(&db)?;
    scanner::index_one(&db, &vault_path, &rel_path)
}

/// 模板第二张表「业务学习指引」的正文，导入成一篇笔记，供填周报时翻。
const GUIDE_MD: &str = r#"# 业务学习指引（河南外派）

> 来源：《工作周报（河南分公司外派学习）》第二张表，依据两份调研会议纪要整理。
> 填周报「专业知识储备」时可以回到这里，找对应业务线的可验证要点。

## 教育保险（校责险）

### 纪要里的可验证业务要点

- 北京联合 2016 年退出后，市场由三家经纪公司分割，普遍只做通道、缺风险管理服务；省教育厅统筹意愿低，权力下放县区，市场碎片化。破局靠借力人保、专业服务切入。
- 专业服务四件事：每月向教育部门／保险公司出校园风险管理报告与理赔分析；内部讲师免费安全培训；「孙悟空」系列安全教育内容；线上公众服务平台。
- 合规红线：避免直接利益输送嫌疑；商丘存在重复收费、不入账等乱象，需警惕。

### 应重点学习与储备

- 校责险市场格局；省级战略合作对地市业务的背书作用；专业服务如何替代费用竞争。
- 理赔数据获取与报告撰写；查勘系统录入学校风险数据；安全培训组织；服务留痕的做法。
- 监管审计关注点；合规边界与书面留痕。

### 备注

- 信阳、商丘为重点区域；郑州市场混乱，暂不首选。
- 总部支持：数据模板、案例库、AI 报告工具、讲师资源。
- 信阳因领导受审计影响较谨慎，靠持续服务建立信任。

## 燃气保险（服务型家财）

### 纪要里的可验证业务要点

- 「报行合一」下把前端手续费转为后端理赔服务费；保单生成后自动触发上门服务（油烟机清洗、灶具调火），先有保单后有服务，形成闭环。
- 以天伦燃气为标杆，年底前落地书面方案（含市场分析、合规路径、建议方案），高层陪同递交；目标规模 5–10 亿，向全国复制；「作战地图」扫荡 10 万户以上燃气公司。
- 利用燃气入户积累的家庭数据（地址、电话），向家庭责任险、宠物险等场景化产品延伸；优先门槛低、纠纷少的财险产品。

### 应重点学习与储备

- 监管背景与费用转化逻辑；服务动作的现场留痕（拍照对比）；成本与合规的平衡。
- 书面解决方案的写法与盖章递交流程；标杆案例复制方法；总分联动的分工与分润机制。
- 客户数据到场景产品的转化思路；产品选择的合规与纠纷风险判断。

### 备注

- 服务须有物理动作和留痕，确保保险公司审计合规。
- 优先与人保、中华、太保合作；华泰推进难度较大。
- 「宠物险」在纪要里只有这一句依据，未见平安财险或宠物运输保险的具体内容。

## 宠物运输保险（平安财险合作）

> 待补充：原始纪要里没有这条业务线的具体内容，只有上一节末尾「宠物险」的一句话依据。
> 这条业务线的周报可以先按「无进展及原因」填写，等有了实质材料再补。

## 其他业务

> 按实际情况添加。新增的业务线可以在这里同步记一段要点，方便下次填周报时引用。
"#;

/// 把「业务学习指引」写进笔记库并建索引；已存在则原样保留，只补索引。
#[tauri::command]
pub fn learning_guide_import(db: State<Db>) -> CmdResult<String> {
    let vault = vault::vault_path_from_settings(db.inner())?;
    let rel = "导入/业务学习指引（河南外派）.md";
    let full = vault.join(rel);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if !full.exists() {
        std::fs::write(&full, GUIDE_MD)?;
    }
    scanner::index_one(db.inner(), &vault, rel)?;
    Ok(rel.to_string())
}
