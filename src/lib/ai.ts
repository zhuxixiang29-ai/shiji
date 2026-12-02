/**
 * AI 增强层：默认关闭。关闭状态下本模块不发起任何网络请求。
 * key 只存本地 SQLite Setting 表，不写入日志、不随任何状态外发。
 */
import { getSetting } from "./ipc";

export interface AIConfig {
  enabled: boolean;
  apiKey: string;
  baseUrl: string;
  model: string;
}

const DEFAULT_BASE = "https://api.openai.com/v1";
const DEFAULT_MODEL = "gpt-4o-mini";

export async function loadAIConfig(): Promise<AIConfig> {
  const [enabled, apiKey, baseUrl, model] = await Promise.all([
    getSetting("ai_enabled"),
    getSetting("ai_api_key"),
    getSetting("ai_base_url"),
    getSetting("ai_model"),
  ]);
  return {
    enabled: enabled === "true",
    apiKey: apiKey ?? "",
    baseUrl: baseUrl || DEFAULT_BASE,
    model: model || DEFAULT_MODEL,
  };
}

export class AIError extends Error {
  constructor(
    message: string,
    public kind: "disabled" | "no-key" | "auth" | "network" | "api"
  ) {
    super(message);
  }
}

/** 发一条对话补全请求。未开启 / 无 key 时抛错，绝不发请求。 */
export async function askAI(prompt: string): Promise<string> {
  const cfg = await loadAIConfig();
  if (!cfg.enabled) {
    throw new AIError("AI 增强未开启", "disabled");
  }
  if (!cfg.apiKey) {
    throw new AIError("尚未填写 API Key", "no-key");
  }
  let res: Response;
  try {
    res = await fetch(`${cfg.baseUrl.replace(/\/$/, "")}/chat/completions`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${cfg.apiKey}`,
      },
      body: JSON.stringify({
        model: cfg.model,
        messages: [{ role: "user", content: prompt }],
        temperature: 0.4,
      }),
    });
  } catch {
    throw new AIError("网络不可达，AI 功能暂不可用", "network");
  }
  if (res.status === 401 || res.status === 403) {
    throw new AIError("API Key 无效或无权限", "auth");
  }
  if (!res.ok) {
    const text = await res.text().catch(() => "");
    throw new AIError(`请求失败（${res.status}）${text.slice(0, 120)}`, "api");
  }
  const data = await res.json();
  const content: string | undefined = data?.choices?.[0]?.message?.content;
  if (!content) throw new AIError("返回内容为空", "api");
  return content;
}

/** 三个固定用途的提示词，避免随手拼装导致风格漂移。 */
export const prompts = {
  summarize: (ctx: string) =>
    `下面是我的学习待办与复习记录。请用不超过 120 字总结重点，指出最该先做的一件事。不要客套话。\n\n${ctx}`,
  quiz: (title: string) =>
    `针对「${title}」出 3 道自测题，难度递进，只给题目不给答案，用 Markdown 列表。`,
  ask: (q: string) => `${q}\n\n请直接回答，控制在 200 字内，不确定的地方明确说不确定。`,
};
