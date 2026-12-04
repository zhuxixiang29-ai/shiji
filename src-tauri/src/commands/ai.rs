//! AI 落地：Keychain 存 key、DeepSeek/OpenAI 兼容流式补全、可取消。
//!
//! 纪律：
//! - 关闭或没有 key 时**不发任何请求**；
//! - 日志只记状态码与耗时，不记请求体、不记 key；
//! - 上下文超过 4000 字截断并告知调用方。

use crate::db::{AppError, CmdResult, Db};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

const SERVICE: &str = "cn.shiji.app";
const ACCOUNT: &str = "ai_api_key";
const DEFAULT_BASE: &str = "https://api.deepseek.com";
const DEFAULT_MODEL: &str = "deepseek-chat";
const MAX_CONTEXT_CHARS: usize = 4000;
const TIMEOUT_SECS: u64 = 60;

static CANCEL_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Serialize, Clone, Deserialize)]
pub struct AiConfig {
    pub enabled: bool,
    pub base_url: String,
    pub model: String,
    pub has_key: bool,
    pub privacy_accepted: bool,
}

#[derive(Debug, Serialize)]
pub struct AiText {
    pub text: String,
    pub truncated: bool,
}

fn get_setting(db: &Db, key: &str) -> CmdResult<Option<String>> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    let v = conn
        .query_row("SELECT value FROM Setting WHERE key = ?1", params![key], |r| {
            r.get::<_, String>(0)
        })
        .ok();
    Ok(v)
}

fn set_setting(db: &Db, key: &str, value: &str) -> CmdResult<()> {
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute(
        "INSERT INTO Setting(key, value) VALUES(?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn key_entry() -> CmdResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, ACCOUNT).map_err(|e| AppError(format!("无法访问钥匙串：{e}")))
}

fn read_key() -> CmdResult<String> {
    key_entry()?
        .get_password()
        .map_err(|_| AppError("读取钥匙串失败，请重新保存 API Key".into()))
}

pub fn config(db: &Db) -> CmdResult<AiConfig> {
    Ok(AiConfig {
        enabled: get_setting(db, "ai_enabled")?.as_deref() == Some("true"),
        base_url: get_setting(db, "ai_base_url")?
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_BASE.to_string()),
        model: get_setting(db, "ai_model")?
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_MODEL.to_string()),
        has_key: get_setting(db, "ai_key_ref")?.is_some(),
        privacy_accepted: get_setting(db, "ai_privacy_accepted")?.as_deref() == Some("true"),
    })
}

#[tauri::command]
pub fn ai_config_get(db: State<Db>) -> CmdResult<AiConfig> {
    config(db.inner())
}

/// 保存开关、地址、模型与隐私确认；key 不落库，只写钥匙串。
#[tauri::command]
pub fn ai_config_save(
    db: State<Db>,
    enabled: bool,
    base_url: String,
    model: String,
    privacy_accepted: bool,
) -> CmdResult<AiConfig> {
    if enabled && !privacy_accepted {
        return Err(AppError("首次开启需先确认隐私提示".into()));
    }
    let base = base_url.trim().trim_end_matches('/');
    if enabled && reqwest::Url::parse(base).is_err() {
        return Err(AppError("接口地址不是合法 URL".into()));
    }
    let model = model.trim();
    if enabled && model.is_empty() {
        return Err(AppError("模型名不能为空".into()));
    }
    set_setting(db.inner(), "ai_enabled", if enabled { "true" } else { "false" })?;
    set_setting(db.inner(), "ai_base_url", base)?;
    set_setting(db.inner(), "ai_model", model)?;
    set_setting(
        db.inner(),
        "ai_privacy_accepted",
        if privacy_accepted { "true" } else { "false" },
    )?;
    config(db.inner())
}

#[tauri::command]
pub fn ai_set_key(db: State<Db>, key: String) -> CmdResult<AiConfig> {
    let key = key.trim();
    if key.is_empty() {
        return Err(AppError("API Key 不能为空".into()));
    }
    key_entry()?
        .set_password(key)
        .map_err(|e| AppError(format!("写入钥匙串失败：{e}")))?;
    set_setting(db.inner(), "ai_key_ref", "keyring:default")?;
    config(db.inner())
}

#[tauri::command]
pub fn ai_clear_key(db: State<Db>) -> CmdResult<AiConfig> {
    let _ = key_entry().and_then(|e| {
        e.delete_credential()
            .map_err(|e| AppError(format!("删除钥匙串条目失败：{e}")))
    });
    set_setting(db.inner(), "ai_key_ref", "")?;
    let conn = db.0.lock().map_err(|e| AppError(e.to_string()))?;
    conn.execute("DELETE FROM Setting WHERE key = 'ai_key_ref'", [])?;
    drop(conn);
    config(db.inner())
}

fn client() -> CmdResult<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(TIMEOUT_SECS))
        .build()
        .map_err(|e| AppError(format!("初始化网络客户端失败：{e}")))
}

fn endpoint(base: &str) -> String {
    format!("{}/chat/completions", base.trim_end_matches('/'))
}

fn status_error(status: reqwest::StatusCode) -> String {
    match status.as_u16() {
        401 | 403 => "API Key 无效或无权限，请重新保存 Key".into(),
        402 => "账户余额不足".into(),
        429 => "请求过于频繁，稍后重试".into(),
        s if s >= 500 => "服务端异常，稍后重试".into(),
        s => format!("请求失败（{s}）"),
    }
}

/// 截断上下文，返回 (文本, 是否截断)。
fn clamp(text: &str) -> (String, bool) {
    if text.chars().count() <= MAX_CONTEXT_CHARS {
        return (text.to_string(), false);
    }
    (text.chars().take(MAX_CONTEXT_CHARS).collect(), true)
}

/// 测试连接：非流式小请求，返回耗时毫秒。
#[tauri::command]
pub async fn ai_test_key(db: State<'_, Db>) -> CmdResult<i64> {
    let cfg = config(db.inner())?;
    if !cfg.has_key {
        return Err(AppError("尚未保存 API Key".into()));
    }
    let key = read_key()?;
    let started = Instant::now();
    let res = client()?
        .post(endpoint(&cfg.base_url))
        .bearer_auth(&key)
        .json(&serde_json::json!({
            "model": cfg.model,
            "messages": [{ "role": "user", "content": "回复两个字：可用" }],
            "max_tokens": 16,
            "stream": false,
        }))
        .send()
        .await
        .map_err(|e| AppError(format!("网络不可达：{e}")))?;
    if !res.status().is_success() {
        return Err(AppError(status_error(res.status())));
    }
    let body: serde_json::Value = res
        .json()
        .await
        .map_err(|e| AppError(format!("返回内容无法解析：{e}")))?;
    let content = body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("")
        .trim()
        .to_string();
    if content.is_empty() {
        return Err(AppError("返回内容为空".into()));
    }
    Ok(started.elapsed().as_millis() as i64)
}

/// 取消指定的流式请求（只能取消当前这条）。
#[tauri::command]
pub fn ai_cancel(request_id: u64) {
    CANCEL_ID.store(request_id, Ordering::SeqCst);
}

fn cancelled(id: u64) -> bool {
    CANCEL_ID.load(Ordering::SeqCst) == id
}

/// 流式补全：逐段推 `ai://token`，结束时推 `ai://done`，出错推 `ai://error`。
async fn stream_chat(
    app: &AppHandle,
    cfg: &AiConfig,
    key: &str,
    request_id: u64,
    prompt: String,
) -> CmdResult<String> {
    let res = client()?
        .post(endpoint(&cfg.base_url))
        .bearer_auth(key)
        .header("Accept", "text/event-stream")
        .json(&serde_json::json!({
            "model": cfg.model,
            "messages": [{ "role": "user", "content": prompt }],
            "stream": true,
            "temperature": 0.4,
        }))
        .send()
        .await
        .map_err(|e| AppError(format!("网络不可达：{e}")))?;
    if !res.status().is_success() {
        let msg = status_error(res.status());
        let _ = app.emit(
            "ai://error",
            serde_json::json!({ "id": request_id, "message": msg }),
        );
        return Err(AppError(msg));
    }

    let mut out = String::new();
    let mut buf = String::new();
    let mut stream = res.bytes_stream();
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        if cancelled(request_id) {
            break;
        }
        let bytes = chunk.map_err(|e| AppError(format!("读取流式响应失败：{e}")))?;
        buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf.drain(..=pos);
            let Some(data) = line.strip_prefix("data:") else {
                continue;
            };
            let data = data.trim();
            if data == "[DONE]" {
                continue;
            }
            let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else {
                continue;
            };
            if let Some(delta) = v["choices"][0]["delta"]["content"].as_str() {
                if !delta.is_empty() {
                    out.push_str(delta);
                    let _ = app.emit(
                        "ai://token",
                        serde_json::json!({ "id": request_id, "text": delta }),
                    );
                }
            }
        }
    }
    if cancelled(request_id) {
        let _ = app.emit("ai://error", serde_json::json!({ "id": request_id, "message": "已取消" }));
        return Err(AppError("已取消".into()));
    }
    let _ = app.emit("ai://done", serde_json::json!({ "id": request_id }));
    Ok(out)
}

async fn run(
    app: &AppHandle,
    db: &Db,
    request_id: u64,
    prompt: String,
) -> CmdResult<String> {
    let cfg = config(db)?;
    if !cfg.enabled {
        return Err(AppError("AI 增强未开启".into()));
    }
    if !cfg.has_key {
        return Err(AppError("尚未保存 API Key".into()));
    }
    let key = read_key()?;
    CANCEL_ID.store(u64::MAX, Ordering::SeqCst);
    stream_chat(app, &cfg, &key, request_id, prompt).await
}

/// 总结：把一段文本压成 300 字内的结构化摘要。
#[tauri::command]
pub async fn ai_summarize(
    app: AppHandle,
    db: State<'_, Db>,
    request_id: u64,
    text: String,
) -> CmdResult<AiText> {
    let (ctx, truncated) = clamp(&text);
    let prompt = format!(
        "把下面的内容总结成不超过 300 字，分「做了什么 / 收获 / 待解决」三行，不要客套话，只输出正文。\n\n{ctx}"
    );
    let text = run(&app, db.inner(), request_id, prompt).await?;
    Ok(AiText { text, truncated })
}

/// 出题：根据内容生成 3–5 张复习卡，按「正面||背面」每行一张返回。
#[tauri::command]
pub async fn ai_quiz(
    app: AppHandle,
    db: State<'_, Db>,
    request_id: u64,
    text: String,
) -> CmdResult<AiText> {
    let (ctx, truncated) = clamp(&text);
    let prompt = format!(
        "根据下面的内容出 3 到 5 张复习卡。每行一张，格式必须是「正面内容||背面内容」，正面是问题，背面是答案，不要编号，不要额外说明。\n\n{ctx}"
    );
    let text = run(&app, db.inner(), request_id, prompt).await?;
    Ok(AiText { text, truncated })
}

/// 问答：基于给定上下文回答一个问题。
#[tauri::command]
pub async fn ai_ask(
    app: AppHandle,
    db: State<'_, Db>,
    request_id: u64,
    question: String,
    context: String,
) -> CmdResult<AiText> {
    let (ctx, truncated) = clamp(&context);
    let prompt = format!(
        "只依据下面的资料回答问题，资料没有的就说资料里没有，控制在 200 字内。\n\n资料：\n{ctx}\n\n问题：{question}"
    );
    let text = run(&app, db.inner(), request_id, prompt).await?;
    Ok(AiText { text, truncated })
}

/// 周报复盘：按四个固定小节输出，前端解析后逐段采纳，不自动覆盖已有内容。
#[tauri::command]
pub async fn ai_weekly_review(
    app: AppHandle,
    db: State<'_, Db>,
    request_id: u64,
    text: String,
) -> CmdResult<AiText> {
    let (ctx, truncated) = clamp(&text);
    let prompt = format!(
        "你是学习复盘助手。只依据下面的本周记录写复盘，不要编造没发生的事。\n\
         严格按四行小节输出，每节一行，不要编号、不要加粗、不要额外说明：\n\
         ## 完成\n（本周真正完成的事，2 到 4 条，用顿号分隔）\n\
         ## 收获\n（2 到 3 条具体认知，不要空话）\n\
         ## 问题\n（1 到 3 条，指出卡点或拖延的原因）\n\
         ## 下周\n（2 到 3 条可执行的具体动作，带数量或时间）\n\n{ctx}"
    );
    let text = run(&app, db.inner(), request_id, prompt).await?;
    Ok(AiText { text, truncated })
}

/// 周报填写助手：按业务线提炼三个维度，再给心得体会三段与下周动作。
///
/// 输出格式固定成「## 业务线 / 学习重点：/ 具体动作：/ 专业知识：」供前端逐段解析，
/// 采纳与否由用户决定，不自动覆盖已写内容。
#[tauri::command]
pub async fn ai_week_form(
    app: AppHandle,
    db: State<'_, Db>,
    request_id: u64,
    text: String,
) -> CmdResult<AiText> {
    let (ctx, truncated) = clamp(&text);
    let prompt = format!(
        "你是销售周报助手。只依据下面的本周记录填写，不要编造没发生的事；\
         某条业务线没有记录时，学习重点写「无进展及原因：本周记录中没有相关内容」。\n\
         严格按下面结构输出，不要编号、不要加粗、不要额外说明：\n\
         ## <业务线名称，照抄资料末尾给出的名称>\n\
         学习重点：（一句，40 字内）\n\
         具体动作：（一句，带对象或次数）\n\
         专业知识：（一个具体知识点，落在险种条款／监管要求／服务动作／报告写法上，60 字内）\n\
         （有几条业务线就写几段）\n\
         ## 心得体会\n\
         业务打法：（一句）\n\
         专业知识：（一句）\n\
         河南市场：（一句）\n\
         ## 下周动作\n\
         （2 到 3 行，每行一条，带数量或时间）\n\n{ctx}"
    );
    let text = run(&app, db.inner(), request_id, prompt).await?;
    Ok(AiText { text, truncated })
}

/// 今日问答：把今日待办、最近日记与相关笔记拼进上下文后回答。
#[tauri::command]
pub async fn ai_daily_ask(
    app: AppHandle,
    db: State<'_, Db>,
    request_id: u64,
    question: String,
    context: String,
) -> CmdResult<AiText> {
    let (ctx, truncated) = clamp(&context);
    let prompt = format!(
        "你是用户的学习助手。只依据下面的资料回答，资料里没有的直说没有，200 字内，语气平实不客套。\n\
         回答完在最后单独一行写「依据：」，列出你实际引用的条目名（用顿号分隔），没引用就写「无」。\n\n\
         资料：\n{ctx}\n\n问题：{question}"
    );
    let text = run(&app, db.inner(), request_id, prompt).await?;
    Ok(AiText { text, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_truncates_long_context() {
        let long = "字".repeat(MAX_CONTEXT_CHARS + 50);
        let (out, truncated) = clamp(&long);
        assert!(truncated);
        assert_eq!(out.chars().count(), MAX_CONTEXT_CHARS);

        let (short, t2) = clamp("短文本");
        assert!(!t2);
        assert_eq!(short, "短文本");
    }

    #[test]
    fn config_returns_defaults_when_unset() {
        let dir = std::env::temp_dir().join(format!("shiji-ai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = Db::open(dir.clone()).unwrap();
        let cfg = config(&db).unwrap();
        assert!(!cfg.enabled);
        assert!(!cfg.has_key);
        assert_eq!(cfg.base_url, DEFAULT_BASE);
        assert_eq!(cfg.model, DEFAULT_MODEL);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn endpoint_normalizes_trailing_slash() {
        assert_eq!(
            endpoint("https://api.deepseek.com/"),
            "https://api.deepseek.com/chat/completions"
        );
    }
}
