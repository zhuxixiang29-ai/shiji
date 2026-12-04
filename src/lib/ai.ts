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

export type AiKind = "summarize" | "quiz" | "ask" | "daily" | "weekly-review" | "week-form";

const COMMAND: Record<AiKind, string> = {
  summarize: "ai_summarize",
  quiz: "ai_quiz",
  ask: "ai_ask",
  daily: "ai_daily_ask",
  "weekly-review": "ai_weekly_review",
  "week-form": "ai_week_form",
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

/** 今日问答的上下文：只带今天真正在用的数据，条目名用于回答后标注引用。 */
export function dailyContext(input: {
  date: string;
  plans: { title: string; status: string; priority: number }[];
  diaries: { date: string; tags: string[]; content: string }[];
  focusMinutes: number;
  reviewDue: number;
  notes: { title: string; text: string }[];
}): string {
  const parts = [`日期：${input.date}`];
  parts.push(
    `今日专注 ${Math.round(input.focusMinutes)} 分钟；待复习 ${input.reviewDue} 张；待办 ${
      input.plans.filter((p) => p.status !== "done").length
    } 条`
  );
  if (input.plans.length) {
    parts.push("今日待办：");
    for (const p of input.plans.slice(0, 12)) {
      const mark = p.status === "done" ? "已完成" : "未完成";
      parts.push(`- ${p.title}（${mark}，优先级 ${p.priority}）`);
    }
  }
  if (input.diaries.length) {
    parts.push("最近日记：");
    for (const d of input.diaries) {
      parts.push(`- ${d.date}（${d.tags.join("/") || "无标签"}）：${d.content.slice(0, 600)}`);
    }
  }
  if (input.notes.length) {
    parts.push("关联笔记：");
    for (const n of input.notes) {
      parts.push(`- ${n.title}：${n.text.slice(0, 800)}`);
    }
  }
  return parts.join("\n");
}

/** 周报填写助手：在通用周上下文后面补上这次要填的业务线名单。 */
export function weekFormContext(
  input: Parameters<typeof weeklyContext>[0] & { lines: string[] }
): string {
  const base = weeklyContext(input);
  const lines = input.lines.filter((l) => l.trim());
  const tail = lines.length
    ? `\n本次要填的业务线：${lines.join("、")}\n每条业务线各写三段：学习重点、具体动作、专业知识。`
    : "";
  return base + tail;
}

/** 一条业务线的 AI 草稿 */
export interface AiLineDraft {
  name: string;
  focus: string;
  actions: string;
  knowledge: string;
}

export interface AiWeekForm {
  lines: AiLineDraft[];
  /** 心得体会三段，已按「业务打法／专业知识／河南市场」分行 */
  insight: string;
  nextPlan: string;
}

/**
 * 解析周报填写助手的输出。
 *
 * 模型不一定老实按格式来（多打星号、把内容写在同一行、加编号），
 * 所以这里按「标题行判断段落 + 冒号前标签判断字段」宽松匹配，认不出的行并入上一段。
 */
export function parseWeekForm(text: string): AiWeekForm {
  const out: AiWeekForm = { lines: [], insight: "", nextPlan: "" };
  const insightParts: string[] = [];
  const nextParts: string[] = [];
  let section: "line" | "insight" | "next" = "line";
  let current: AiLineDraft | null = null;

  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    // 先去加粗再去列表符：模型常写「**## 标题**」，反过来会把 ## 一起吃掉，
    // 标题就不再被认成标题，整条业务线会被静默丢弃。
    const clean = line
      .replace(/\*\*/g, "")
      .replace(/^[-*·]\s*/, "")
      .replace(/^(\d+[.、)]|[一二三四五六七八九十]+[、.])\s*/, "")
      .trim();
    if (!clean) continue;

    if (clean.startsWith("#")) {
      // 标题里常带序号（## 1. 教育保险），去掉以便和真实业务线名对上
      const title = clean
        .replace(/^#+\s*/, "")
        .trim()
        .replace(/^(\d+[.、)]|[一二三四五六七八九十]+[、.])\s*/, "")
        .replace(/[:：]$/, "")
        .trim();
      if (/心得/.test(title)) {
        section = "insight";
        current = null;
      } else if (/下周/.test(title)) {
        section = "next";
        current = null;
      } else {
        section = "line";
        current = { name: title, focus: "", actions: "", knowledge: "" };
        out.lines.push(current);
      }
      continue;
    }

    const labeled = clean.match(/^(学习重点|具体动作|专业知识|业务打法|河南市场)\s*[:：]\s*(.*)$/);
    if (labeled) {
      const [, label, rest] = labeled;
      if (section === "insight") {
        insightParts.push(`${label}：${rest.trim()}`);
        continue;
      }
      if (current) {
        if (label === "学习重点" && !current.focus) {
          current.focus = rest.trim();
          continue;
        }
        if (label === "具体动作" && !current.actions) {
          current.actions = rest.trim();
          continue;
        }
        if (label === "专业知识" && !current.knowledge) {
          current.knowledge = rest.trim();
          continue;
        }
      }
    }

    if (section === "insight") insightParts.push(clean);
    else if (section === "next") nextParts.push(clean);
    else if (current) current.focus = current.focus ? `${current.focus}\n${clean}` : clean;
  }

  out.insight = insightParts.join("\n");
  out.nextPlan = nextParts.join("\n");
  return out;
}

/** 周报复盘按「## 小节」切分，供逐段采纳。 */
export interface WeeklyReviewSections {
  completed: string;
  highlights: string;
  issues: string;
  next_plan: string;
}

const REVIEW_HEADINGS: { key: keyof WeeklyReviewSections; names: string[] }[] = [
  { key: "completed", names: ["完成", "本周完成", "完成事项"] },
  { key: "highlights", names: ["收获", "亮点", "本周收获"] },
  { key: "issues", names: ["问题", "不足", "问题与不足"] },
  { key: "next_plan", names: ["下周", "下周计划", "下周安排"] },
];

export function parseWeeklyReview(text: string): WeeklyReviewSections {
  const out: WeeklyReviewSections = { completed: "", highlights: "", issues: "", next_plan: "" };
  const clean = (s: string) => s.replace(/^[:：\s]+/, "").trim();
  // 模型偶尔会写成 **完成** 或 完成：，标题比较前统一去掉装饰字符
  const normalize = (s: string) => s.replace(/[#*【】\[\]:：\s]/g, "");
  let current: keyof WeeklyReviewSections | null = null;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    const heading = line.replace(/^#+\s*/, "").trim();
    // 只比较冒号前的标签，兼容「**完成**：A、B」这种把内容写在同一行的写法
    const normalized = normalize(heading.split(/[:：]/)[0]);
    const matched = REVIEW_HEADINGS.find((h) => h.names.some((n) => normalize(n) === normalized));
    if (matched) {
      current = matched.key;
      const rest = clean(heading.replace(/^[^:：]*/, ""));
      if (rest && normalize(rest) !== normalized) {
        out[matched.key] = out[matched.key] ? `${out[matched.key]}\n${rest}` : rest;
      }
      continue;
    }
    if (current) {
      const body = clean(line.replace(/^[-*·]\s*/, "").replace(/\*\*/g, ""));
      out[current] = out[current] ? `${out[current]}\n${body}` : body;
    }
  }
  return out;
}

/** 出题结果按「正面||背面」拆成卡片；忽略没有分隔符的噪声行。 */
export function parseQuizCards(text: string): { front: string; back: string }[] {
  const cards: { front: string; back: string }[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim().replace(/^\d+[.、)]\s*/, "");
    if (!line || !line.includes("||")) continue;
    const [front, back] = line.split("||");
    const f = front?.trim();
    const b = back?.trim();
    if (f && b) cards.push({ front: f, back: b });
  }
  return cards.slice(0, 8);
}

/** 从回答里取出「依据：」那行，转成引用条目。 */
export function splitCitations(text: string): { body: string; citations: string[] } {
  const idx = text.lastIndexOf("依据：") >= 0 ? text.lastIndexOf("依据：") : text.lastIndexOf("依据:");
  if (idx < 0) return { body: text.trim(), citations: [] };
  const body = text.slice(0, idx).trim();
  const tail = text.slice(idx + 3).replace(/^[：:\s]+/, "").trim();
  const citations = tail
    .split(/[、,，;；\n]/)
    .map((s) => s.trim())
    .filter((s) => s && s !== "无");
  return { body, citations };
}
