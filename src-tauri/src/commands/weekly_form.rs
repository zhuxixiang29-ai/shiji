//! 周报（外派工作汇报单）：业务线 × 维度矩阵 + 量化统计 + 三段文字 + 导师评语。
//!
//! 结构化内容整体存 `WeeklyReport.payload` 一列 JSON：周报永远按「整周一份」读写，
//! 不为矩阵拆表。旧的四段文本列继续写入镜像值，历史关键词检索、旧周报只读回显、
//! 上一周并排对比都还靠它们，所以不能停写。

use crate::db::{now_iso, AppError, CmdResult, Db};
use chrono::{Datelike, Duration, NaiveDate};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::State;

/// 模板抬头，profile 里没写标题时用它。
const DEFAULT_TITLE: &str = "工作周报（河南分公司外派学习）";
/// 「专业知识储备」少于这个字数只给软提示，不拦提交（模板要求「写具体知识点，不写空话」）。
const KNOWLEDGE_SOFT_MIN: usize = 15;

// ============ 结构 ============

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct LineEntry {
    pub line_id: i64,
    pub name: String,
    pub sub: String,
    /// 本周学习重点
    pub focus: String,
    /// 参与或推动的具体动作
    pub actions: String,
    /// 客户（保险公司）沟通数
    pub touches: i64,
    /// 专业知识储备（学到什么）
    pub knowledge: String,
    /// 问题与待支持
    pub blockers: String,
    /// 下周动作
    pub next: String,
}

impl LineEntry {
    fn display_name(&self) -> String {
        let sub = self.sub.trim();
        if sub.is_empty() {
            self.name.clone()
        } else {
            format!("{}（{}）", self.name, sub)
        }
    }

    fn has_content(&self) -> bool {
        self.touches != 0
            || [
                &self.focus,
                &self.actions,
                &self.knowledge,
                &self.blockers,
                &self.next,
            ]
            .iter()
            .any(|s| !s.trim().is_empty())
    }
}

/// 二、本周量化统计。数字一律非负，没有就存 0，不留空。
#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct Metrics {
    /// 客户拜访数
    pub visits: i64,
    /// 电话／微信沟通
    pub messages: i64,
    /// 报价份数
    pub quotes: i64,
    /// 待跟进客户（保险公司）数量
    pub following: i64,
    /// 参会／培训次数
    pub meetings: i64,
    /// 报告／材料产出
    pub materials: i64,
    /// 其他
    pub other: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct WeekPayload {
    pub lines: Vec<LineEntry>,
    pub metrics: Metrics,
    /// 三、本周心得体会
    pub insight: String,
    /// 四、遇到的问题与需要的支持
    pub support: String,
    /// 五、下周工作计划
    pub next_plan: String,
    /// 六、导师评语
    pub mentor: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ReportProfile {
    pub name: String,
    pub post: String,
    pub unit: String,
    pub mentor: String,
    pub signature: String,
    pub title: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct BusinessLine {
    pub id: i64,
    pub name: String,
    pub sub: String,
    pub ord: i64,
}

/// 缺项 / 软提示。`soft` 为 true 时只是建议，不拦提交。
#[derive(Debug, Serialize, Clone)]
pub struct FieldHint {
    pub line_id: i64,
    pub line_name: String,
    pub field: String,
    pub label: String,
    pub soft: bool,
    pub message: String,
}

/// 0.7.0 及更早的周报只有四段文本，这里原样带出来给前端只读展示。
#[derive(Debug, Serialize, Clone)]
pub struct LegacySections {
    pub completed: String,
    pub highlights: String,
    pub issues: String,
    pub next_plan: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct WeekForm {
    pub week_start: String,
    pub week_end: String,
    /// 年内第几周，模板信息带的「第 __ 周」
    pub week_no: i64,
    pub profile: ReportProfile,
    pub payload: WeekPayload,
    /// draft / submitted
    pub status: String,
    pub submitted_at: Option<String>,
    pub updated_at: Option<String>,
    pub hints: Vec<FieldHint>,
    pub legacy: Option<LegacySections>,
}

struct StoredForm {
    payload: String,
    status: String,
    submitted_at: Option<String>,
    updated_at: String,
    completed: String,
    highlights: String,
    issues: String,
    next_plan: String,
}

// ============ 读取辅助 ============

fn monday_of(date: &str) -> CmdResult<NaiveDate> {
    crate::dates::monday_of(date)
}

fn read_profile(conn: &rusqlite::Connection) -> CmdResult<ReportProfile> {
    let row = conn
        .query_row(
            "SELECT name, post, unit, mentor, signature, title FROM ReportProfile WHERE id = 1",
            [],
            |r| {
                Ok(ReportProfile {
                    name: r.get(0)?,
                    post: r.get(1)?,
                    unit: r.get(2)?,
                    mentor: r.get(3)?,
                    signature: r.get(4)?,
                    title: r.get(5)?,
                })
            },
        )
        .optional()?;
    let mut profile = row.unwrap_or_default();
    if profile.title.trim().is_empty() {
        profile.title = DEFAULT_TITLE.to_string();
    }
    Ok(profile)
}

fn active_lines(conn: &rusqlite::Connection) -> CmdResult<Vec<BusinessLine>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sub, ord FROM BusinessLine
         WHERE archived_at IS NULL ORDER BY ord, id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(BusinessLine {
                id: r.get(0)?,
                name: r.get(1)?,
                sub: r.get(2)?,
                ord: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

/// 按当前业务线补行、改名（业务线改名后历史周报也跟着显示新名），
/// 已归档但本周填过内容的行保留在末尾，不让数据凭空消失。
fn normalize(payload: &mut WeekPayload, lines: &[BusinessLine]) {
    let mut next: Vec<LineEntry> = Vec::with_capacity(lines.len());
    for line in lines {
        match payload.lines.iter().find(|e| e.line_id == line.id) {
            Some(existing) => {
                let mut entry = existing.clone();
                entry.name = line.name.clone();
                entry.sub = line.sub.clone();
                next.push(entry);
            }
            None => next.push(LineEntry {
                line_id: line.id,
                name: line.name.clone(),
                sub: line.sub.clone(),
                ..Default::default()
            }),
        }
    }
    for entry in &payload.lines {
        if !next.iter().any(|n| n.line_id == entry.line_id) && entry.has_content() {
            next.push(entry.clone());
        }
    }
    payload.lines = next;
}

fn hints(payload: &WeekPayload) -> Vec<FieldHint> {
    const REQUIRED: &[(&str, &str)] = &[
        ("focus", "本周学习重点"),
        ("actions", "参与或推动的具体动作"),
        ("knowledge", "专业知识储备"),
        ("next", "下周动作"),
    ];
    let mut out = Vec::new();
    for line in &payload.lines {
        let name = line.display_name();
        for (field, label) in REQUIRED {
            let value = match *field {
                "focus" => &line.focus,
                "actions" => &line.actions,
                "knowledge" => &line.knowledge,
                _ => &line.next,
            };
            if value.trim().is_empty() {
                out.push(FieldHint {
                    line_id: line.line_id,
                    line_name: name.clone(),
                    field: (*field).to_string(),
                    label: (*label).to_string(),
                    soft: false,
                    message: format!("{name}：{label}未填，无进展请写「无进展及原因」"),
                });
            }
        }
        let knowledge = line.knowledge.trim();
        if !knowledge.is_empty() && knowledge.chars().count() < KNOWLEDGE_SOFT_MIN {
            out.push(FieldHint {
                line_id: line.line_id,
                line_name: name.clone(),
                field: "knowledge".to_string(),
                label: "专业知识储备".to_string(),
                soft: true,
                message: format!(
                    "{name}：专业知识储备只有 {} 个字，建议写具体知识点（险种条款／监管要求／服务动作／报告写法）",
                    knowledge.chars().count()
                ),
            });
        }
    }
    out
}

/// 把结构化内容镜像回四段文本列，历史检索与旧版对比靠它。
fn mirror(payload: &WeekPayload) -> (String, String, String, String) {
    let mut completed = String::new();
    for line in &payload.lines {
        if !line.has_content() {
            continue;
        }
        if !completed.is_empty() {
            completed.push('\n');
        }
        completed.push_str(&format!("【{}】", line.display_name()));
        for (label, value) in [
            ("学习重点", &line.focus),
            ("具体动作", &line.actions),
            ("专业知识", &line.knowledge),
            ("问题与待支持", &line.blockers),
            ("下周动作", &line.next),
        ] {
            if !value.trim().is_empty() {
                completed.push_str(&format!("\n- {label}：{}", value.trim()));
            }
        }
        if line.touches != 0 {
            completed.push_str(&format!("\n- 客户沟通数：{}", line.touches));
        }
    }
    if completed.is_empty() {
        completed.push_str("（本周各业务线均未填写）");
    }
    (
        completed,
        payload.insight.clone(),
        payload.support.clone(),
        payload.next_plan.clone(),
    )
}

fn load(conn: &rusqlite::Connection, week_start: &str) -> CmdResult<Option<StoredForm>> {
    let row = conn
        .query_row(
            "SELECT payload, status, submitted_at, updated_at,
                    completed, highlights, issues, next_plan
             FROM WeeklyReport WHERE week_start = ?1 AND deleted_at IS NULL",
            [week_start],
            |r| {
                Ok(StoredForm {
                    payload: r.get(0)?,
                    status: r.get(1)?,
                    submitted_at: r.get(2)?,
                    updated_at: r.get(3)?,
                    completed: r.get(4)?,
                    highlights: r.get(5)?,
                    issues: r.get(6)?,
                    next_plan: r.get(7)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

// ============ 读写 ============

pub(crate) fn build_form(db: &Db, week_start: &str) -> CmdResult<WeekForm> {
    let monday = monday_of(week_start)?;
    let key = monday.format("%Y-%m-%d").to_string();
    let end = (monday + Duration::days(6)).format("%Y-%m-%d").to_string();
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;

    let stored = load(&conn, &key)?;
    let mut payload: WeekPayload = stored
        .as_ref()
        .and_then(|s| serde_json::from_str(&s.payload).ok())
        .unwrap_or_default();
    let lines = active_lines(&conn)?;
    normalize(&mut payload, &lines);
    let profile = read_profile(&conn)?;

    // payload 为空且四段里有字的，是 0.7.0 之前生成的旧周报
    let legacy = stored.as_ref().and_then(|s| {
        let blank = s.payload.trim().is_empty();
        let any_text = [&s.completed, &s.highlights, &s.issues, &s.next_plan]
            .iter()
            .any(|t| !t.trim().is_empty());
        if blank && any_text {
            Some(LegacySections {
                completed: s.completed.clone(),
                highlights: s.highlights.clone(),
                issues: s.issues.clone(),
                next_plan: s.next_plan.clone(),
            })
        } else {
            None
        }
    });

    let week_hints = hints(&payload);
    Ok(WeekForm {
        week_start: key,
        week_end: end,
        week_no: monday.iso_week().week() as i64,
        profile,
        payload,
        status: stored
            .as_ref()
            .map(|s| s.status.clone())
            .unwrap_or_else(|| "draft".to_string()),
        submitted_at: stored.as_ref().and_then(|s| s.submitted_at.clone()),
        updated_at: stored.as_ref().map(|s| s.updated_at.clone()),
        hints: week_hints,
        legacy,
    })
}

fn write_payload(db: &Db, week_start: &str, payload: &mut WeekPayload) -> CmdResult<()> {
    let monday = monday_of(week_start)?;
    let key = monday.format("%Y-%m-%d").to_string();
    let end = (monday + Duration::days(6)).format("%Y-%m-%d").to_string();
    let now = now_iso();
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;

    if let Some(stored) = load(&conn, &key)? {
        if stored.status == "submitted" {
            return Err(AppError("这份周报已提交，先点「解锁修改」再改".into()));
        }
    }

    normalize(payload, &active_lines(&conn)?);
    let json = serde_json::to_string(payload).map_err(|e| AppError(format!("周报序列化失败: {e}")))?;
    let (completed, highlights, issues, next_plan) = mirror(payload);
    conn.execute(
        "INSERT INTO WeeklyReport(week_start, week_end, completed, highlights, issues, next_plan,
                                  source_snapshot, generated_at, updated_at, payload, status)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, '{}', ?7, ?7, ?8, 'draft')
         ON CONFLICT(week_start) DO UPDATE SET
           week_end = excluded.week_end,
           completed = excluded.completed,
           highlights = excluded.highlights,
           issues = excluded.issues,
           next_plan = excluded.next_plan,
           updated_at = excluded.updated_at,
           payload = excluded.payload,
           deleted_at = NULL",
        rusqlite::params![key, end, completed, highlights, issues, next_plan, now, json],
    )?;
    Ok(())
}

fn submit_form(db: &Db, week_start: &str, mut payload: WeekPayload) -> CmdResult<WeekForm> {
    let monday = monday_of(week_start)?;
    let key = monday.format("%Y-%m-%d").to_string();
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        if let Some(stored) = load(&conn, &key)? {
            if stored.status == "submitted" {
                return Err(AppError("这份周报已经提交过了".into()));
            }
        }
        normalize(&mut payload, &active_lines(&conn)?);
    }

    let blocking: Vec<String> = hints(&payload)
        .into_iter()
        .filter(|h| !h.soft)
        .map(|h| h.message)
        .collect();
    if !blocking.is_empty() {
        let mut msg = String::from("还差这些必填项，补齐后再提交：\n");
        for item in blocking.iter().take(12) {
            msg.push_str(&format!("· {item}\n"));
        }
        if blocking.len() > 12 {
            msg.push_str(&format!("· 另有 {} 条\n", blocking.len() - 12));
        }
        return Err(AppError(msg));
    }

    write_payload(db, &key, &mut payload)?;
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "UPDATE WeeklyReport SET status = 'submitted', submitted_at = ?2, updated_at = ?2
             WHERE week_start = ?1",
            rusqlite::params![key, now_iso()],
        )?;
    }
    build_form(db, &key)
}

fn reopen_form(db: &Db, week_start: &str) -> CmdResult<WeekForm> {
    let key = monday_of(week_start)?.format("%Y-%m-%d").to_string();
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "UPDATE WeeklyReport SET status = 'draft', submitted_at = NULL, updated_at = ?2
             WHERE week_start = ?1",
            rusqlite::params![key, now_iso()],
        )?;
    }
    build_form(db, &key)
}

// ============ 命令 ============

#[tauri::command]
pub fn week_form_get(db: State<Db>, week_start: String) -> CmdResult<WeekForm> {
    build_form(db.inner(), &week_start)
}

#[tauri::command]
pub fn week_form_save(
    db: State<Db>,
    week_start: String,
    payload: WeekPayload,
) -> CmdResult<WeekForm> {
    let mut payload = payload;
    write_payload(db.inner(), &week_start, &mut payload)?;
    build_form(db.inner(), &week_start)
}

#[tauri::command]
pub fn week_form_submit(
    db: State<Db>,
    week_start: String,
    payload: WeekPayload,
) -> CmdResult<WeekForm> {
    submit_form(db.inner(), &week_start, payload)
}

#[tauri::command]
pub fn week_form_reopen(db: State<Db>, week_start: String) -> CmdResult<WeekForm> {
    reopen_form(db.inner(), &week_start)
}

#[tauri::command]
pub fn report_profile_get(db: State<Db>) -> CmdResult<ReportProfile> {
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    read_profile(&conn)
}

/// 写 profile。init 时已插入 id = 1 的空行，这里统一走 upsert，恢复备份后也不会丢。
fn save_profile(db: &Db, profile: &ReportProfile) -> CmdResult<ReportProfile> {
    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "INSERT INTO ReportProfile(id, name, post, unit, mentor, signature, title, updated_at)
             VALUES(1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name, post = excluded.post, unit = excluded.unit,
               mentor = excluded.mentor, signature = excluded.signature,
               title = excluded.title, updated_at = excluded.updated_at",
            rusqlite::params![
                profile.name,
                profile.post,
                profile.unit,
                profile.mentor,
                profile.signature,
                profile.title,
                now_iso()
            ],
        )?;
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    read_profile(&conn)
}

#[tauri::command]
pub fn report_profile_save(db: State<Db>, profile: ReportProfile) -> CmdResult<ReportProfile> {
    save_profile(db.inner(), &profile)
}

#[tauri::command]
pub fn business_line_list(db: State<Db>) -> CmdResult<Vec<BusinessLine>> {
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    active_lines(&conn)
}

#[tauri::command]
pub fn business_line_create(db: State<Db>, name: String, sub: String) -> CmdResult<Vec<BusinessLine>> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError("业务线名称不能为空".into()));
    }
    {
        let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
        let next_ord: i64 = conn.query_row(
            "SELECT COALESCE(MAX(ord), 0) + 1 FROM BusinessLine WHERE archived_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        conn.execute(
            "INSERT INTO BusinessLine(name, sub, ord) VALUES(?1, ?2, ?3)",
            rusqlite::params![name, sub.trim(), next_ord],
        )?;
    }
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    active_lines(&conn)
}

#[tauri::command]
pub fn business_line_update(
    db: State<Db>,
    id: i64,
    name: String,
    sub: String,
) -> CmdResult<Vec<BusinessLine>> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(AppError("业务线名称不能为空".into()));
    }
    {
        let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "UPDATE BusinessLine SET name = ?2, sub = ?3 WHERE id = ?1",
            rusqlite::params![id, name, sub.trim()],
        )?;
    }
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    active_lines(&conn)
}

/// 归档而不是删除：历史周报里的行还带着名称，翻回去看不会变成空白。
fn archive_line(db: &Db, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let remain: i64 = conn.query_row(
        "SELECT COUNT(*) FROM BusinessLine WHERE archived_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    if remain <= 1 {
        return Err(AppError("至少保留一条业务线".into()));
    }
    conn.execute(
        "UPDATE BusinessLine SET archived_at = ?2 WHERE id = ?1",
        rusqlite::params![id, now_iso()],
    )?;
    Ok(())
}

#[tauri::command]
pub fn business_line_archive(db: State<Db>, id: i64) -> CmdResult<Vec<BusinessLine>> {
    archive_line(db.inner(), id)?;
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    active_lines(&conn)
}

#[tauri::command]
pub fn business_line_reorder(db: State<Db>, ids: Vec<i64>) -> CmdResult<Vec<BusinessLine>> {
    {
        let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
        for (ord, id) in ids.iter().enumerate() {
            conn.execute(
                "UPDATE BusinessLine SET ord = ?2 WHERE id = ?1",
                rusqlite::params![id, ord as i64],
            )?;
        }
    }
    let conn = db.inner().0.lock().map_err(|e| AppError(e.to_string()))?;
    active_lines(&conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-weekform-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn filled_line(payload: &mut WeekPayload, idx: usize) {
        let line = &mut payload.lines[idx];
        line.focus = "校责险市场格局".into();
        line.actions = "跟人保河南分公司对接三次".into();
        line.touches = 3;
        line.knowledge = "校责险监管要求与理赔数据获取方式".into();
        line.next = "拿到信阳教育局的需求清单".into();
    }

    #[test]
    fn migration_seeds_four_business_lines() {
        let (db, dir) = temp_db("seed");
        let form = build_form(&db, "2026-11-30").unwrap();
        assert_eq!(form.payload.lines.len(), 4);
        let names: Vec<&str> = form.payload.lines.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["教育保险", "燃气保险", "宠物运输保险", "其他业务"]);
        assert_eq!(form.payload.lines[0].sub, "校责险");
        assert_eq!(form.week_start, "2026-11-30");
        assert_eq!(form.week_end, "2026-12-06");
        assert_eq!(form.profile.title, DEFAULT_TITLE);
        assert_eq!(form.status, "draft");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_week_reports_missing_fields_per_line() {
        let (db, dir) = temp_db("hints");
        let form = build_form(&db, "2026-11-30").unwrap();
        let blocking: Vec<&FieldHint> = form.hints.iter().filter(|h| !h.soft).collect();
        // 4 条业务线 × 4 个必填维度
        assert_eq!(blocking.len(), 16);
        assert!(blocking.iter().any(|h| h.message.contains("教育保险（校责险）")
            && h.label == "本周学习重点"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn short_knowledge_is_soft_hint_only() {
        let (db, dir) = temp_db("soft");
        let mut payload = build_form(&db, "2026-11-30").unwrap().payload;
        filled_line(&mut payload, 0);
        payload.lines[0].knowledge = "学了点东西".into();
        let list = hints(&payload);
        assert!(list
            .iter()
            .any(|h| h.soft && h.line_id == payload.lines[0].line_id && h.label == "专业知识储备"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn save_roundtrips_payload_and_mirrors_legacy_columns() {
        let (db, dir) = temp_db("save");
        let mut payload = build_form(&db, "2026-11-30").unwrap().payload;
        filled_line(&mut payload, 0);
        payload.metrics.visits = 5;
        payload.metrics.quotes = 2;
        payload.insight = "河南市场碎片化，靠服务切入".into();
        payload.support = "需要总部给理赔数据模板".into();
        payload.next_plan = "下周跑信阳和商丘".into();

        let saved = save_form(&db, "2026-11-30", payload.clone()).unwrap();
        assert_eq!(saved.payload.lines[0].touches, 3);
        assert_eq!(saved.payload.metrics.visits, 5);
        assert_eq!(saved.payload.insight, "河南市场碎片化，靠服务切入");

        let conn = db.0.lock().unwrap();
        let stored = load(&conn, "2026-11-30").unwrap().unwrap();
        assert!(stored.completed.contains("【教育保险（校责险）】"));
        assert!(stored.completed.contains("客户沟通数：3"));
        assert_eq!(stored.highlights, "河南市场碎片化，靠服务切入");
        assert_eq!(stored.issues, "需要总部给理赔数据模板");
        assert_eq!(stored.next_plan, "下周跑信阳和商丘");
        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn submit_blocks_on_missing_then_locks_editing() {
        let (db, dir) = temp_db("submit");
        let payload = build_form(&db, "2026-11-30").unwrap().payload;
        let err = submit_form(&db, "2026-11-30", payload.clone()).unwrap_err();
        assert!(err.to_string().contains("还差这些必填项"));

        let mut full = payload;
        for i in 0..4 {
            filled_line(&mut full, i);
        }
        let done = submit_form(&db, "2026-11-30", full).unwrap();
        assert_eq!(done.status, "submitted");
        assert!(done.submitted_at.is_some());

        // 提交后不能再改
        let err = write_payload(&db, "2026-11-30", &mut done.payload.clone()).unwrap_err();
        assert!(err.to_string().contains("已提交"));

        // 解锁后可以继续改
        let reopened = reopen_form(&db, "2026-11-30").unwrap();
        assert_eq!(reopened.status, "draft");
        let mut payload = reopened.payload;
        payload.metrics.messages = 9;
        assert!(write_payload(&db, "2026-11-30", &mut payload).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn archived_line_leaves_history_but_not_new_week() {
        let (db, dir) = temp_db("archive");
        let mut payload = build_form(&db, "2026-11-30").unwrap().payload;
        let pet_id = payload.lines[2].line_id;
        filled_line(&mut payload, 2);
        payload.lines[2].next = "继续跟平安谈".into();
        write_payload(&db, "2026-11-30", &mut payload).unwrap();

        archive_line(&db, pet_id).unwrap();

        // 新的一周不再出现这条
        let next_week = build_form(&db, "2026-12-07").unwrap();
        assert!(!next_week.payload.lines.iter().any(|l| l.line_id == pet_id));

        // 历史那周仍在，且写过的内容没丢
        let history = build_form(&db, "2026-11-30").unwrap();
        let kept = history
            .payload
            .lines
            .iter()
            .find(|l| l.line_id == pet_id)
            .unwrap();
        assert_eq!(kept.next, "继续跟平安谈");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cannot_archive_last_business_line() {
        let (db, dir) = temp_db("archive-last");
        let ids: Vec<i64> = active_lines(&db.0.lock().unwrap()).unwrap().iter().map(|l| l.id).collect();
        for id in &ids[..ids.len() - 1] {
            archive_line(&db, *id).unwrap();
        }
        let err = archive_line(&db, ids[ids.len() - 1]).unwrap_err();
        assert!(err.to_string().contains("至少保留一条"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn legacy_four_section_report_is_exposed_readonly() {
        let (db, dir) = temp_db("legacy");
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO WeeklyReport(week_start, week_end, completed, highlights, issues, next_plan,
                                          source_snapshot, generated_at, updated_at)
                 VALUES('2026-11-23','2026-11-29','旧完成项','旧亮点','旧问题','旧计划','{}',
                        '2026-11-29T10:00:00+08:00','2026-11-29T10:00:00+08:00')",
                [],
            )
            .unwrap();
        }
        let form = build_form(&db, "2026-11-23").unwrap();
        let legacy = form.legacy.expect("旧周报应只读带出");
        assert_eq!(legacy.completed, "旧完成项");
        assert_eq!(legacy.issues, "旧问题");
        // 新结构仍然是空的四条业务线
        assert_eq!(form.payload.lines.len(), 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn profile_saves_once_and_is_shared_across_weeks() {
        let (db, dir) = temp_db("profile");
        let profile = ReportProfile {
            name: "祝晞翔".into(),
            post: "管培生".into(),
            unit: "河南分公司".into(),
            mentor: "胡桐、张宏".into(),
            signature: String::new(),
            title: DEFAULT_TITLE.into(),
        };
        save_profile(&db, &profile).unwrap();
        let a = build_form(&db, "2026-11-30").unwrap();
        let b = build_form(&db, "2026-12-07").unwrap();
        assert_eq!(a.profile.name, "祝晞翔");
        assert_eq!(b.profile.mentor, "胡桐、张宏");
        let _ = std::fs::remove_dir_all(dir);
    }

    // 测试直连内部实现，避开 State<Db> 包装
    fn save_form(db: &Db, week_start: &str, mut payload: WeekPayload) -> CmdResult<WeekForm> {
        write_payload(db, week_start, &mut payload)?;
        build_form(db, week_start)
    }
}
