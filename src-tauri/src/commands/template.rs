//! 任务模板与「复制上周」（0.14.0）。
//!
//! 这一版只解决一件事：**把一段安排再用一次**，不做自动重复规则。
//! 自动重复需要准点调度，漏跑一次就会在下次启动时倒进去一批任务；
//! 而「应用一次」生成的是普通任务 —— 看得见、删得掉、改得了，出错也不会留下痕迹。
//!
//! 两条口径：
//! 1) 模板存相对偏移（第几天 / 持续几天），应用时以起始日为基准展开。
//!    绝对日期在第二次使用时就错了。
//! 2) 复制上周只搬「没取消」的顶层任务及其子任务，一律以 todo 落库，
//!    并且同名任务已存在就跳过 —— 同一周点两次不应该出现两遍。

use crate::commands::plan::{self, Plan, PlanCreate};
use crate::dates::{monday_of, parse_day, week_end};
use crate::db::{now_iso, today, AppError, CmdResult, Db};
use chrono::{Duration, NaiveDate};
use rusqlite::{params, params_from_iter, types::Value, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;

pub const ITEM_LIMIT: usize = 60;
/// 偏移上限：一年。再长就不像「一段安排」了，更像排期表。
const OFFSET_LIMIT: i64 = 365;

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct TemplateItem {
    pub id: i64,
    pub template_id: i64,
    pub parent_id: Option<i64>,
    pub title: String,
    pub content: Option<String>,
    pub note: Option<String>,
    pub priority: i64,
    pub estimate_minutes: Option<i64>,
    pub track: String,
    /// 从应用起始日算起的天数偏移
    pub start_offset: i64,
    /// 持续天数；0 表示当天结束
    pub span_days: i64,
    pub tags: Vec<i64>,
    pub ord: i64,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub note: Option<String>,
    /// manual | week
    pub source: String,
    pub use_count: i64,
    pub last_used_at: Option<String>,
    pub ord: i64,
    pub created_at: String,
    pub updated_at: Option<String>,
    pub item_count: i64,
    pub items: Vec<TemplateItem>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct TemplateItemInput {
    pub title: String,
    pub content: Option<String>,
    pub note: Option<String>,
    pub priority: Option<i64>,
    pub estimate_minutes: Option<i64>,
    pub track: Option<String>,
    pub start_offset: Option<i64>,
    pub span_days: Option<i64>,
    pub tags: Option<Vec<i64>>,
    /// 父条目在**本数组**里的下标；只允许指向更靠前的条目，天然杜绝环与三层嵌套
    pub parent_index: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct TemplateInput {
    pub id: Option<i64>,
    pub name: String,
    pub note: Option<String>,
    /// 整组替换：模板条目通常不超过十条，比对增删改反而更容易出错
    pub items: Vec<TemplateItemInput>,
    /// manual（默认）| week
    pub source: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ApplyResult {
    pub template_id: i64,
    pub created: Vec<i64>,
    pub start_date: String,
}

#[derive(Debug, Serialize)]
pub struct CopyWeekResult {
    pub source_week: String,
    pub target_week: String,
    pub created: Vec<i64>,
    pub skipped: i64,
}

fn non_empty(value: &str, what: &str) -> CmdResult<String> {
    let v = value.trim();
    if v.is_empty() {
        return Err(AppError(format!("{what}不能为空")));
    }
    Ok(v.to_string())
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value.and_then(|v| {
        let t = v.trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    })
}

fn tags_to_json(ids: &[i64]) -> String {
    let mut uniq: Vec<i64> = Vec::new();
    for id in ids {
        if !uniq.contains(id) {
            uniq.push(*id);
        }
    }
    format!(
        "[{}]",
        uniq.iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn tags_from_json(raw: &str) -> Vec<i64> {
    serde_json::from_str::<Vec<i64>>(raw).unwrap_or_default()
}

fn check_offset(value: i64) -> CmdResult<i64> {
    if !(0..=OFFSET_LIMIT).contains(&value) {
        return Err(AppError(format!(
            "第几天要在 0 到 {OFFSET_LIMIT} 之间"
        )));
    }
    Ok(value)
}

fn check_span(value: i64) -> CmdResult<i64> {
    if !(0..=OFFSET_LIMIT).contains(&value) {
        return Err(AppError(format!(
            "持续天数要在 0 到 {OFFSET_LIMIT} 之间"
        )));
    }
    Ok(value)
}

fn check_priority(value: i64) -> CmdResult<i64> {
    if (1..=3).contains(&value) {
        Ok(value)
    } else {
        Err(AppError("优先级只能是 1（高）、2（中）、3（低）".into()))
    }
}

fn check_estimate(value: Option<i64>) -> CmdResult<Option<i64>> {
    match value {
        None | Some(0) => Ok(None),
        Some(m) if m < 0 => Err(AppError("预计耗时不能是负数".into())),
        Some(m) => Ok(Some(m)),
    }
}

/// 只保留还活着的标签：模板应用不该因为一个被删的标签而整体失败，
/// 也不该顺手把标签体系改了。
fn live_tag_ids(conn: &Connection, ids: &[i64]) -> CmdResult<Vec<i64>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let args: Vec<Value> = ids.iter().map(|i| Value::Integer(*i)).collect();
    // SQLite 不支持直接绑定数组，按数量拼占位符（最多 60 条，代价可忽略）
    let holes = vec!["?"; ids.len()].join(",");
    let sql = format!("SELECT id FROM Tag WHERE deleted_at IS NULL AND id IN ({holes})");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), |r| r.get::<_, i64>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn load_items(conn: &Connection, template_ids: &[i64]) -> CmdResult<Vec<(i64, TemplateItem)>> {
    if template_ids.is_empty() {
        return Ok(Vec::new());
    }
    let holes = vec!["?"; template_ids.len()].join(",");
    let sql = format!(
        "SELECT id, template_id, parent_id, title, content, note, priority,
                estimate_minutes, track, start_offset, span_days, tags, ord
           FROM TemplateItem WHERE template_id IN ({holes})
          ORDER BY template_id, ord, id"
    );
    let args: Vec<Value> = template_ids.iter().map(|i| Value::Integer(*i)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), |r| {
        Ok((
            r.get::<_, i64>(1)?,
            TemplateItem {
                id: r.get(0)?,
                template_id: r.get(1)?,
                parent_id: r.get(2)?,
                title: r.get(3)?,
                content: r.get(4)?,
                note: r.get(5)?,
                priority: r.get(6)?,
                estimate_minutes: r.get(7)?,
                track: r.get(8)?,
                start_offset: r.get(9)?,
                span_days: r.get(10)?,
                tags: tags_from_json(&r.get::<_, String>(11)?),
                ord: r.get(12)?,
            },
        ))
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn list_templates(conn: &Connection) -> CmdResult<Vec<Template>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, note, source, use_count, last_used_at, ord, created_at, updated_at
           FROM Template WHERE deleted_at IS NULL
          ORDER BY use_count DESC, ord, id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Template {
            id: r.get(0)?,
            name: r.get(1)?,
            note: r.get(2)?,
            source: r.get(3)?,
            use_count: r.get(4)?,
            last_used_at: r.get(5)?,
            ord: r.get(6)?,
            created_at: r.get(7)?,
            updated_at: r.get(8)?,
            item_count: 0,
            items: Vec::new(),
        })
    })?;
    let mut list = rows.collect::<Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = list.iter().map(|t| t.id).collect();
    let items = load_items(conn, &ids)?;
    for t in list.iter_mut() {
        t.items = items
            .iter()
            .filter(|(tid, _)| *tid == t.id)
            .map(|(_, i)| i.clone())
            .collect();
        t.item_count = t.items.len() as i64;
    }
    Ok(list)
}

fn get_template(conn: &Connection, id: i64) -> CmdResult<Template> {
    let mut t = conn
        .query_row(
            "SELECT id, name, note, source, use_count, last_used_at, ord, created_at, updated_at
               FROM Template WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| {
                Ok(Template {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    note: r.get(2)?,
                    source: r.get(3)?,
                    use_count: r.get(4)?,
                    last_used_at: r.get(5)?,
                    ord: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                    item_count: 0,
                    items: Vec::new(),
                })
            },
        )
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => AppError("找不到这个模板".into()),
            other => other.into(),
        })?;
    t.items = load_items(conn, &[id])?
        .into_iter()
        .map(|(_, i)| i)
        .collect();
    t.item_count = t.items.len() as i64;
    Ok(t)
}

/// 校验并规整条目，父下标只允许指向更靠前的条目。
fn normalize_items(inputs: &[TemplateItemInput]) -> CmdResult<Vec<TemplateItemInput>> {
    if inputs.is_empty() {
        return Err(AppError("模板里至少要有一条任务".into()));
    }
    if inputs.len() > ITEM_LIMIT {
        return Err(AppError(format!("一个模板最多 {ITEM_LIMIT} 条任务")));
    }
    let normalized: Vec<TemplateItemInput> = inputs
        .iter()
        .map(|item| {
            Ok(TemplateItemInput {
                title: non_empty(&item.title, "任务名称")?,
                content: clean_opt(item.content.clone()),
                note: clean_opt(item.note.clone()),
                priority: Some(check_priority(item.priority.unwrap_or(2))?),
                estimate_minutes: check_estimate(item.estimate_minutes)?,
                track: Some(plan::check_track(item.track.as_deref().unwrap_or("study"))?),
                start_offset: Some(check_offset(item.start_offset.unwrap_or(0))?),
                span_days: Some(check_span(item.span_days.unwrap_or(0))?),
                tags: item.tags.clone(),
                parent_index: item.parent_index,
            })
        })
        .collect::<CmdResult<Vec<_>>>()?;

    for (i, item) in normalized.iter().enumerate() {
        if let Some(pi) = item.parent_index {
            if pi >= i {
                return Err(AppError("子任务只能挂在它前面的任务下".into()));
            }
            if normalized[pi].parent_index.is_some() {
                return Err(AppError("子任务下面不能再挂子任务，最多两级".into()));
            }
        }
    }
    Ok(normalized)
}

pub fn save_template(db: &Db, input: TemplateInput) -> CmdResult<Template> {
    let name = non_empty(&input.name, "模板名称")?;
    if name.chars().count() > 40 {
        return Err(AppError("模板名称请控制在 40 个字以内".into()));
    }
    let items = normalize_items(&input.items)?;
    let source = match input.source.as_deref().unwrap_or("manual") {
        "manual" => "manual",
        "week" => "week",
        other => return Err(AppError(format!("模板来源只能是 manual 或 week，收到 {other}"))),
    };
    let now = now_iso();
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;

    let id = match input.id {
        Some(id) => {
            let changed = conn.execute(
                "UPDATE Template SET name = ?1, note = ?2, updated_at = ?3
                  WHERE id = ?4 AND deleted_at IS NULL",
                params![name, clean_opt(input.note.clone()), now, id],
            )?;
            if changed == 0 {
                return Err(AppError("找不到这个模板".into()));
            }
            id
        }
        None => {
            let dup: i64 = conn.query_row(
                "SELECT COUNT(*) FROM Template WHERE name = ?1 AND deleted_at IS NULL",
                params![name],
                |r| r.get(0),
            )?;
            if dup > 0 {
                return Err(AppError("已经有同名模板了，改个名字再存".into()));
            }
            let ord: i64 = conn.query_row(
                "SELECT COALESCE(MAX(ord), 0) + 1 FROM Template WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO Template(name, note, source, ord, created_at)
                 VALUES(?1, ?2, ?3, ?4, ?5)",
                params![name, clean_opt(input.note.clone()), source, ord, now],
            )?;
            conn.last_insert_rowid()
        }
    };

    // 整组替换：先清旧条目再按顺序插入，父条目一定先于子条目落库
    conn.execute("DELETE FROM TemplateItem WHERE template_id = ?1", params![id])?;
    let mut new_ids: Vec<i64> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let parent_id = item.parent_index.and_then(|pi| new_ids.get(pi).copied());
        let tags = live_tag_ids(&conn, item.tags.as_deref().unwrap_or(&[]))?;
        conn.execute(
            "INSERT INTO TemplateItem(template_id, parent_id, title, content, note, priority,
                                      estimate_minutes, track, start_offset, span_days, tags, ord)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                parent_id,
                item.title,
                item.content,
                item.note,
                item.priority.unwrap_or(2),
                item.estimate_minutes,
                item.track.as_deref().unwrap_or("study"),
                item.start_offset.unwrap_or(0),
                item.span_days.unwrap_or(0),
                tags_to_json(&tags),
                idx as i64
            ],
        )?;
        new_ids.push(conn.last_insert_rowid());
    }
    get_template(&conn, id)
}

/// 从若干任务打包成模板。子任务只有在父任务也被选中时才保持挂接，
/// 否则升级为顶层条目 —— 宁可多一条任务，也不要生成孤儿。
pub fn build_from_plans(db: &Db, name: &str, plan_ids: &[i64]) -> CmdResult<Template> {
    let name = non_empty(name, "模板名称")?;
    if plan_ids.is_empty() {
        return Err(AppError("先选几条任务再存模板".into()));
    }
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let plans = load_plans(&conn, plan_ids)?;
    if plans.is_empty() {
        return Err(AppError("选中的任务都不在了，刷新后再试".into()));
    }
    // 以最早的开始日为基准日，后面的条目都按偏移存
    let base = plans
        .iter()
        .map(|p| parse_day(&p.start_date))
        .collect::<CmdResult<Vec<_>>>()?
        .into_iter()
        .min()
        .unwrap_or_else(|| parse_day(&today()).unwrap_or_default());

    let order = sort_for_template(&plans);
    // 顶层在前、子任务在后，和 normalize_items 的「父下标更靠前」一致
    let mut items: Vec<TemplateItemInput> = Vec::new();
    let mut index_of: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    let mut deferred: Vec<&Plan> = Vec::new();

    for p in order.iter() {
        if p.parent_id.is_some() {
            deferred.push(p);
            continue;
        }
        index_of.insert(p.id, items.len());
        items.push(item_from_plan(p, base));
    }
    for p in deferred.iter() {
        let parent_index = p
            .parent_id
            .and_then(|pid| index_of.get(&pid).copied());
        index_of.insert(p.id, items.len());
        items.push(item_from_plan(p, base));
        if let Some(last) = items.last_mut() {
            last.parent_index = parent_index;
        }
    }
    drop(conn);
    save_template(
        db,
        TemplateInput {
            id: None,
            name,
            note: None,
            items,
            source: Some("week".into()),
        },
    )
}

fn item_from_plan(p: &Plan, base: NaiveDate) -> TemplateItemInput {
    let start = parse_day(&p.start_date).unwrap_or(base);
    let end = parse_day(&p.end_date).unwrap_or(start);
    let offset = (start - base).num_days().max(0);
    let span = (end - start).num_days().max(0);
    TemplateItemInput {
        title: p.title.clone(),
        content: p.content.clone(),
        note: p.note.clone(),
        priority: Some(p.priority),
        estimate_minutes: p.estimate_minutes,
        track: Some(p.track.clone()),
        start_offset: Some(offset),
        span_days: Some(span),
        tags: Some(p.tags.iter().map(|t| t.id).collect()),
        parent_index: None,
    }
}

/// 顶层按截止日、优先级排；子任务跟着父任务走。模板的顺序就是生成的顺序。
fn sort_for_template(plans: &[Plan]) -> Vec<Plan> {
    let mut list: Vec<Plan> = plans.to_vec();
    list.sort_by(|a, b| {
        a.parent_id
            .is_some()
            .cmp(&b.parent_id.is_some())
            .then(a.start_date.cmp(&b.start_date))
            .then(a.priority.cmp(&b.priority))
            .then(a.id.cmp(&b.id))
    });
    list
}

fn load_plans(conn: &Connection, ids: &[i64]) -> CmdResult<Vec<Plan>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let holes = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT {} FROM Plan p WHERE p.deleted_at IS NULL AND p.id IN ({holes})",
        plan::PLAN_COLS
    );
    let args: Vec<Value> = ids.iter().map(|i| Value::Integer(*i)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(args.iter()), plan::row_to_plan)?;
    let mut plans = rows.collect::<Result<Vec<_>, _>>()?;
    let tag_map = crate::commands::tag::tags_of_plans(conn, ids)?;
    for p in plans.iter_mut() {
        p.tags = tag_map.get(&p.id).cloned().unwrap_or_default();
    }
    Ok(plans)
}

/// 应用模板：按起始日展开相对偏移，逐条建任务。
///
/// 注意建任务走 `plan::create_plan`（它会自己拿锁），所以这里不能持锁调用。
pub fn apply_template(
    db: &Db,
    template_id: i64,
    start_date: Option<String>,
) -> CmdResult<ApplyResult> {
    let items = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let t = get_template(&conn, template_id)?;
        if t.items.is_empty() {
            return Err(AppError("这个模板里没有任务，先补几条再用".into()));
        }
        t.items
    };
    let base = match start_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => parse_day(s)?,
        None => parse_day(&today())?,
    };

    let mut created: Vec<i64> = Vec::new();
    let mut plan_of: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    // 先顶层后子任务：条目加载已按 ord 排序，而 parent_id 只指向更早的条目
    let mut ordered = items.clone();
    ordered.sort_by_key(|i| (i.parent_id.is_some(), i.ord));

    for item in ordered.iter() {
        let start = base + Duration::days(item.start_offset);
        let end = start + Duration::days(item.span_days);
        let parent_id = item.parent_id.and_then(|pid| plan_of.get(&pid).copied());
        let plan = plan::create_plan(
            db,
            PlanCreate {
                title: item.title.clone(),
                content: item.content.clone(),
                start_date: Some(start.format("%Y-%m-%d").to_string()),
                end_date: Some(end.format("%Y-%m-%d").to_string()),
                priority: Some(item.priority),
                note: item.note.clone(),
                track: Some(item.track.clone()),
                tags: Some(item.tags.clone()),
                goal_id: None,
                project_id: None,
                parent_id,
                estimate_minutes: item.estimate_minutes,
                progress: None,
            },
        )?;
        plan_of.insert(item.id, plan.id);
        created.push(plan.id);
    }

    {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        conn.execute(
            "UPDATE Template SET use_count = use_count + 1, last_used_at = ?1 WHERE id = ?2",
            params![now_iso(), template_id],
        )?;
    }
    Ok(ApplyResult {
        template_id,
        created,
        start_date: base.format("%Y-%m-%d").to_string(),
    })
}

/// 复制上周：把上周的顶层任务（含子任务）平移到目标周。
///
/// 跳过两类：已取消的（明确不做了，别每周搬一遍）；
/// 目标周已有同名顶层任务的（同一周点两次不该出现两遍）。
pub fn copy_last_week(db: &Db, target_week: Option<String>) -> CmdResult<CopyWeekResult> {
    let target = match target_week.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => monday_of(s)?,
        None => monday_of(&today())?,
    };
    let source = target - Duration::days(7);

    let (rows, existing) = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        let ids = ids_of_week(&conn, source)?;
        let plans = if ids.is_empty() {
            Vec::new()
        } else {
            load_plans(&conn, &ids)?
        };
        let mut titles: Vec<String> = Vec::new();
        let mut stmt = conn.prepare(
            "SELECT title FROM Plan WHERE week_start = ?1 AND parent_id IS NULL
               AND deleted_at IS NULL",
        )?;
        let rs = stmt.query_map(params![target.format("%Y-%m-%d").to_string()], |r| {
            r.get::<_, String>(0)
        })?;
        for t in rs {
            titles.push(t?);
        }
        (plans, titles)
    };

    if rows.is_empty() {
        return Ok(CopyWeekResult {
            source_week: source.format("%Y-%m-%d").to_string(),
            target_week: target.format("%Y-%m-%d").to_string(),
            created: Vec::new(),
            skipped: 0,
        });
    }

    let shift = (target - source).num_days();
    let mut created: Vec<i64> = Vec::new();
    let mut skipped = 0i64;
    let mut plan_of: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();

    // 顶层在前：parent_id 为空的是父任务，能不能搬先看它
    let mut ordered = rows.clone();
    ordered.sort_by_key(|p| (p.parent_id.is_some(), p.start_date.clone(), p.ord, p.id));
    let mut kept: std::collections::HashSet<i64> = std::collections::HashSet::new();

    for p in ordered.iter() {
        let title = p.title.trim().to_string();
        let parent_new = p.parent_id.and_then(|pid| plan_of.get(&pid).copied());

        if p.parent_id.is_none() {
            if p.status == "cancelled" {
                skipped += 1;
                continue;
            }
            if existing.iter().any(|t| t.trim() == title) {
                skipped += 1;
                continue;
            }
        } else if parent_new.is_none() {
            // 父任务没搬，子任务也不搬，否则会突然冒出一组孤儿
            skipped += 1;
            continue;
        }

        let start = parse_day(&p.start_date)? + Duration::days(shift);
        let end = parse_day(&p.end_date)? + Duration::days(shift);
        let new_plan = plan::create_plan(
            db,
            PlanCreate {
                title: p.title.clone(),
                content: p.content.clone(),
                start_date: Some(start.format("%Y-%m-%d").to_string()),
                end_date: Some(end.format("%Y-%m-%d").to_string()),
                priority: Some(p.priority),
                note: p.note.clone(),
                track: Some(p.track.clone()),
                tags: Some(p.tags.iter().map(|t| t.id).collect()),
                goal_id: p.goal_id,
                project_id: p.project_id,
                parent_id: parent_new,
                estimate_minutes: p.estimate_minutes,
                progress: None,
            },
        )?;
        plan_of.insert(p.id, new_plan.id);
        kept.insert(p.id);
        created.push(new_plan.id);
    }

    Ok(CopyWeekResult {
        source_week: source.format("%Y-%m-%d").to_string(),
        target_week: target.format("%Y-%m-%d").to_string(),
        created,
        skipped,
    })
}

/// 某一周（按 week_start）未删除的计划 id，连同它们的子任务。
/// 子任务的 week_start 跟自己的开始日走，可能落在别的周，所以按 parent 再补一轮。
fn ids_of_week(conn: &Connection, monday: NaiveDate) -> CmdResult<Vec<i64>> {
    let m = monday.format("%Y-%m-%d").to_string();
    let mut stmt = conn.prepare(
        "SELECT id FROM Plan WHERE week_start = ?1 AND deleted_at IS NULL
          ORDER BY parent_id IS NOT NULL, start_date, ord, id",
    )?;
    let tops = stmt
        .query_map(params![m], |r| r.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    if tops.is_empty() {
        return Ok(Vec::new());
    }
    let mut all = tops.clone();
    let holes = vec!["?"; tops.len()].join(",");
    let sql = format!(
        "SELECT id FROM Plan WHERE parent_id IN ({holes}) AND deleted_at IS NULL
          ORDER BY start_date, ord, id"
    );
    let args: Vec<Value> = tops.iter().map(|i| Value::Integer(*i)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let kids = stmt
        .query_map(params_from_iter(args.iter()), |r| r.get::<_, i64>(0))?
        .collect::<Result<Vec<_>, _>>()?;
    all.extend(kids);
    Ok(all)
}

// ============ 命令层 ============

#[tauri::command]
pub fn template_list(db: State<Db>) -> CmdResult<Vec<Template>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    list_templates(&conn)
}

#[tauri::command]
pub fn template_get(db: State<Db>, id: i64) -> CmdResult<Template> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    get_template(&conn, id)
}

#[tauri::command]
pub fn template_save(db: State<Db>, input: TemplateInput) -> CmdResult<Template> {
    save_template(&db, input)
}

#[tauri::command]
pub fn template_delete(db: State<Db>, id: i64) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let changed = conn.execute(
        "UPDATE Template SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
        params![now_iso(), id],
    )?;
    if changed == 0 {
        return Err(AppError("找不到这个模板".into()));
    }
    // 条目没有独立含义，跟着模板块一起清掉，回收站里恢复模板时再按需重建
    conn.execute("DELETE FROM TemplateItem WHERE template_id = ?1", params![id])?;
    Ok(())
}

#[tauri::command]
pub fn template_apply(
    db: State<Db>,
    id: i64,
    start_date: Option<String>,
) -> CmdResult<ApplyResult> {
    apply_template(&db, id, start_date)
}

#[tauri::command]
pub fn template_from_week(
    db: State<Db>,
    name: String,
    week_start: Option<String>,
) -> CmdResult<Template> {
    let monday = match week_start.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => monday_of(s)?,
        None => monday_of(&today())?,
    };
    let ids = {
        let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
        ids_of_week(&conn, monday)?
    };
    if ids.is_empty() {
        return Err(AppError("这一周还没有任务，先排几条再存模板".into()));
    }
    build_from_plans(&db, &name, &ids)
}

#[tauri::command]
pub fn template_from_plans(
    db: State<Db>,
    name: String,
    plan_ids: Vec<i64>,
) -> CmdResult<Template> {
    build_from_plans(&db, &name, &plan_ids)
}

#[tauri::command]
pub fn plan_copy_last_week(db: State<Db>, target_week: Option<String>) -> CmdResult<CopyWeekResult> {
    copy_last_week(&db, target_week)
}

/// 一周的起止日（前端不自己算月历，统一走后端）。
#[tauri::command]
pub fn week_bounds(monday: String) -> CmdResult<(String, String)> {
    let m = parse_day(&monday)?;
    Ok((
        m.format("%Y-%m-%d").to_string(),
        week_end(m).format("%Y-%m-%d").to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::plan::{apply_status, create_plan, PlanCreate};
    use crate::commands::tag;

    fn temp_db(name: &str) -> (Db, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("shiji-tpl-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        (db, dir)
    }

    fn add(db: &Db, title: &str, start: &str, end: &str) -> Plan {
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

    fn item(title: &str, offset: i64, span: i64) -> TemplateItemInput {
        TemplateItemInput {
            title: title.into(),
            content: None,
            note: None,
            priority: Some(2),
            estimate_minutes: None,
            track: Some("study".into()),
            start_offset: Some(offset),
            span_days: Some(span),
            tags: None,
            parent_index: None,
        }
    }

    fn save(db: &Db, name: &str, items: Vec<TemplateItemInput>) -> Template {
        save_template(
            db,
            TemplateInput {
                id: None,
                name: name.into(),
                note: None,
                items,
                source: None,
            },
        )
        .unwrap()
    }

    #[test]
    fn save_keeps_order_and_parent_links() {
        let (db, dir) = temp_db("save");
        let mut child = item("写总结", 3, 2);
        child.parent_index = Some(0);
        let t = save(&db, "一周节奏", vec![item("读书", 0, 0), child]);
        assert_eq!(t.item_count, 2);
        assert_eq!(t.items[0].title, "读书");
        assert_eq!(t.items[1].parent_id, Some(t.items[0].id));

        let list = list_templates(&db.0.lock().unwrap()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].items.len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn parent_index_must_point_backwards_and_two_levels() {
        let (db, dir) = temp_db("parent");
        let mut first = item("A", 0, 0);
        first.parent_index = Some(0);
        let err = save_template(
            &db,
            TemplateInput {
                id: None,
                name: "错".into(),
                note: None,
                items: vec![first],
                source: None,
            },
        )
        .unwrap_err();
        assert!(err.0.contains("前面的任务"));

        let mut a = item("A", 0, 0);
        a.parent_index = None;
        let mut b = item("B", 1, 0);
        b.parent_index = Some(0);
        let mut c = item("C", 2, 0);
        c.parent_index = Some(1);
        let err = save_template(
            &db,
            TemplateInput {
                id: None,
                name: "三层".into(),
                note: None,
                items: vec![a, b, c],
                source: None,
            },
        )
        .unwrap_err();
        assert!(err.0.contains("最多两级"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn duplicate_name_and_empty_items_are_rejected() {
        let (db, dir) = temp_db("dup");
        save(&db, "重复名", vec![item("A", 0, 0)]);
        let err = save_template(
            &db,
            TemplateInput {
                id: None,
                name: "重复名".into(),
                note: None,
                items: vec![item("B", 0, 0)],
                source: None,
            },
        )
        .unwrap_err();
        assert!(err.0.contains("同名"));

        let err = save_template(
            &db,
            TemplateInput {
                id: None,
                name: "空模板".into(),
                note: None,
                items: vec![],
                source: None,
            },
        )
        .unwrap_err();
        assert!(err.0.contains("至少要有一条"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_expands_offsets_and_attaches_children() {
        let (db, dir) = temp_db("apply");
        let mut child = item("写总结", 3, 2);
        child.parent_index = Some(0);
        let t = save(&db, "节奏", vec![item("读书", 0, 0), child]);

        let r = apply_template(&db, t.id, Some("2026-12-07".into())).unwrap();
        assert_eq!(r.created.len(), 2);
        assert_eq!(r.start_date, "2026-12-07");

        let plans = load_plans(
            &db.0.lock().unwrap(),
            &r.created,
        )
        .unwrap();
        let parent = plans.iter().find(|p| p.title == "读书").unwrap();
        let kid = plans.iter().find(|p| p.title == "写总结").unwrap();
        assert_eq!(parent.start_date, "2026-12-07");
        assert_eq!(parent.end_date, "2026-12-07");
        assert_eq!(kid.start_date, "2026-12-10");
        assert_eq!(kid.end_date, "2026-12-12");
        assert_eq!(kid.parent_id, Some(parent.id));
        // 新建任务一律从 todo 开始，不带模板里的「做到哪」
        assert_eq!(parent.status, "todo");

        let after = get_template(&db.0.lock().unwrap(), t.id).unwrap();
        assert_eq!(after.use_count, 1);
        assert!(after.last_used_at.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn apply_rejects_bad_date() {
        let (db, dir) = temp_db("baddate");
        let t = save(&db, "x", vec![item("A", 0, 0)]);
        assert!(apply_template(&db, t.id, Some("2026/12/07".into())).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn from_plans_keeps_relative_dates_and_tags() {
        let (db, dir) = temp_db("fromplans");
        let tag = tag::create_tag(&db, "保险", None).unwrap();
        let parent = create_plan(
            &db,
            PlanCreate {
                title: "父任务".into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-02".into()),
                tags: Some(vec![tag.id]),
                estimate_minutes: Some(30),
                ..Default::default()
            },
        )
        .unwrap();
        create_plan(
            &db,
            PlanCreate {
                title: "子任务".into(),
                start_date: Some("2026-12-04".into()),
                end_date: Some("2026-12-04".into()),
                parent_id: Some(parent.id),
                ..Default::default()
            },
        )
        .unwrap();

        let t = build_from_plans(&db, "打包", &[parent.id]).unwrap();
        assert_eq!(t.items.len(), 1);
        assert_eq!(t.items[0].start_offset, 0);
        assert_eq!(t.items[0].span_days, 1);
        assert_eq!(t.items[0].estimate_minutes, Some(30));
        assert_eq!(t.items[0].tags, vec![tag.id]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_tag_is_dropped_instead_of_failing() {
        let (db, dir) = temp_db("deadtag");
        let tag = tag::create_tag(&db, "临时", None).unwrap();
        tag::delete_tag(&db, tag.id).unwrap();
        let mut it = item("A", 0, 0);
        it.tags = Some(vec![tag.id, 9999]);
        let t = save(&db, "带死标签", vec![it]);
        assert!(t.items[0].tags.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copy_week_shifts_days_and_skips_cancelled_and_existing() {
        let (db, dir) = temp_db("copy");
        let a = add(&db, "A", "2026-12-01", "2026-12-01");
        create_plan(
            &db,
            PlanCreate {
                title: "A-子".into(),
                start_date: Some("2026-12-02".into()),
                end_date: Some("2026-12-02".into()),
                parent_id: Some(a.id),
                ..Default::default()
            },
        )
        .unwrap();
        let b = add(&db, "B", "2026-12-03", "2026-12-03");
        {
            let conn = db.0.lock().unwrap();
            apply_status(&conn, b.id, "cancelled").unwrap();
        }
        // 目标周已经有一条同名任务：不该再复制一份
        add(&db, "A", "2026-12-08", "2026-12-08");

        let r = copy_last_week(&db, Some("2026-12-07".into())).unwrap();
        assert_eq!(r.source_week, "2026-11-30");
        assert_eq!(r.target_week, "2026-12-07");
        // A 目标周已存在 → 跳过；子任务跟着父任务一起跳过；B 已取消 → 跳过
        assert!(r.created.is_empty());
        assert_eq!(r.skipped, 3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn copy_week_is_idempotent() {
        let (db, dir) = temp_db("copy2");
        let a = add(&db, "A", "2026-12-01", "2026-12-01");
        create_plan(
            &db,
            PlanCreate {
                title: "A-子".into(),
                start_date: Some("2026-12-01".into()),
                end_date: Some("2026-12-01".into()),
                parent_id: Some(a.id),
                ..Default::default()
            },
        )
        .unwrap();

        let first = copy_last_week(&db, Some("2026-12-07".into())).unwrap();
        assert_eq!(first.created.len(), 2);
        let conn = db.0.lock().unwrap();
        let shifted: String = conn
            .query_row(
                "SELECT start_date FROM Plan WHERE title = 'A' AND week_start = '2026-12-07'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(shifted, "2026-12-08");
        drop(conn);

        let second = copy_last_week(&db, Some("2026-12-07".into())).unwrap();
        assert!(second.created.is_empty());
        assert_eq!(second.skipped, 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_hides_template_and_frees_the_name() {
        let (db, dir) = temp_db("del");
        let t = save(&db, "可删", vec![item("A", 0, 0)]);
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "UPDATE Template SET deleted_at = ?1 WHERE id = ?2",
                params!["2026-12-05T10:00:00+08:00", t.id],
            )
            .unwrap();
            conn.execute("DELETE FROM TemplateItem WHERE template_id = ?1", params![t.id])
                .unwrap();
        }
        let list = list_templates(&db.0.lock().unwrap()).unwrap();
        assert!(list.is_empty());
        // 同名可以再用
        let again = save(&db, "可删", vec![item("B", 0, 0)]);
        assert!(again.id > t.id);
        let _ = std::fs::remove_dir_all(dir);
    }
}
