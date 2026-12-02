/**
 * AI 增强层：默认关闭。关闭状态下本模块不发起任何网络请求。
 *
 * key 存在 macOS 钥匙串（service=cn.shiji.app），SQLite 只记 `ai_key_ref`；
 * 请求全部走 Rust 侧，前端只收 `ai://token` 事件，key 从不出现在渲染进程。
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface AiConfig {
  enabled: boolean;
  base_url: string;
  model: string;
  has_key: boolean;
  privacy_accepted: boolean;
}

export interface AiText {
  text: string;
  truncated: boolean;
}

export const loadAiConfig = () => invoke<AiConfig>("ai_config_get");

export const saveAiConfig = (c: {
  enabled: boolean;
  baseUrl: string;
  model: string;
  privacyAccepted: boolean;
}) =>
  invoke<AiConfig>("ai_config_save", {
    enabled: c.enabled,
    baseUrl: c.baseUrl,
    model: c.model,
    privacyAccepted: c.privacyAccepted,
  });

export const setAiKey = (key: string) => invoke<AiConfig>("ai_set_key", { key });
export const clearAiKey = () => invoke<AiConfig>("ai_clear_key");
/** 返回往返毫秒数；失败抛错（401 / 429 / 网络不可达都有明确文案）。 */
export const testAiKey = () => invoke<number>("ai_test_key");
export const aiCancel = (requestId: number) => invoke<void>("ai_cancel", { requestId });

let seq = 0;

export type AiKind = "summarize" | "quiz" | "ask";

const COMMAND: Record<AiKind, string> = {
  summarize: "ai_summarize",
  quiz: "ai_quiz",
  ask: "ai_ask",
};

/**
 * 发起一次流式请求：token 逐段回调，返回完整文本。
 * 出错时抛错，调用方负责保留草稿。
 */
export async function aiStream(
  kind: AiKind,
  args: { text?: string; question?: string; context?: string },
  onToken: (chunk: string) => void,
  onId?: (requestId: number) => void
): Promise<AiText> {
  const requestId = ++seq;
  onId?.(requestId);
  const un = await listen<{ id: number; text: string }>("ai://token", (e) => {
    if (e.payload.id === requestId) onToken(e.payload.text);
  });
  try {
    return await invoke<AiText>(COMMAND[kind], { requestId, ...args });
  } finally {
    un();
  }
}

/** 三个固定用途的提示词在 Rust 侧拼装，这里只负责取上下文。 */
export function weeklyContext(input: {
  weekStart: string;
  weekEnd: string;
  diaries: { date: string; content: string; tags: string[] }[];
  minutes: number;
  reviewCount: number;
  milestones: { title: string; path_title: string }[];
}): string {
  const parts = [`本周：${input.weekStart} ~ ${input.weekEnd}`];
  parts.push(`学习时长：${input.minutes} 分钟；复习 ${input.reviewCount} 次`);
  if (input.milestones.length) {
    parts.push(
      `完成的任务：${input.milestones.map((m) => `${m.path_title}/${m.title}`).join("、")}`
    );
  }
  if (input.diaries.length) {
    parts.push("日记：");
    for (const d of input.diaries) {
      parts.push(`- ${d.date}（${d.tags.join("/") || "无标签"}）：${d.content}`);
    }
  }
  return parts.join("\n");
}
