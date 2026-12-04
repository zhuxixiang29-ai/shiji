import { FieldHint, WeekPayload } from "./ipc";

/** 模板《填报说明》第 4 条：专业知识要写具体知识点，少于这个字数只提示不拦提交。 */
export const KNOWLEDGE_SOFT_MIN = 15;

/** 与 Rust 侧 hints() 保持一致：四条业务线必填维度 + 专业知识字数建议。 */
const REQUIRED: { key: "focus" | "actions" | "knowledge" | "next"; label: string }[] = [
  { key: "focus", label: "本周学习重点" },
  { key: "actions", label: "参与或推动的具体动作" },
  { key: "knowledge", label: "专业知识储备" },
  { key: "next", label: "下周动作" },
];

export function lineTitle(entry: { name: string; sub: string }): string {
  const sub = entry.sub.trim();
  return sub ? `${entry.name}（${sub}）` : entry.name;
}

export function computeHints(payload: WeekPayload): FieldHint[] {
  const out: FieldHint[] = [];
  for (const line of payload.lines) {
    const name = lineTitle(line);
    for (const field of REQUIRED) {
      const value = (line[field.key] ?? "").trim();
      if (!value) {
        out.push({
          line_id: line.line_id,
          line_name: name,
          field: field.key,
          label: field.label,
          soft: false,
          message: `${name}：${field.label}未填，无进展请写「无进展及原因」`,
        });
      }
    }
    const knowledge = line.knowledge.trim();
    if (knowledge && knowledge.length < KNOWLEDGE_SOFT_MIN) {
      out.push({
        line_id: line.line_id,
        line_name: name,
        field: "knowledge",
        label: "专业知识储备",
        soft: true,
        message: `${name}：专业知识储备只有 ${knowledge.length} 个字，建议写具体知识点（险种条款／监管要求／服务动作／报告写法）`,
      });
    }
  }
  return out;
}

const PLAN_MARK = "【来自计划模块】";

/** 建议块重复带入时整块替换，保留用户自己写的文字。 */
export function mergePlanBlock(current: string, block: string): string {
  if (!block.trim()) return current;
  const trimmed = current.trimEnd();
  const pos = trimmed.indexOf(PLAN_MARK);
  if (pos >= 0) {
    const head = trimmed.slice(0, pos).trimEnd();
    return head ? `${head}\n\n${block}` : block;
  }
  return trimmed ? `${trimmed}\n\n${block}` : block;
}

export function planSuggestionBlock(
  items: { title: string; end_date: string }[],
  max = 10,
): string {
  if (items.length === 0) return "";
  const lines = items
    .slice(0, max)
    .map((it) => `- [计划] ${it.title}（${it.end_date} 截止）`);
  if (items.length > max) lines.push(`- 另有 ${items.length - max} 条没列出，去计划页看全部`);
  return `${PLAN_MARK}\n接着推进这几条：\n${lines.join("\n")}`;
}

/** 空量化统计：模板要求「没有数据的填 0」，所以默认就是 0 而不是空。 */
export function emptyMetrics() {
  return {
    visits: 0,
    messages: 0,
    quotes: 0,
    following: 0,
    meetings: 0,
    materials: 0,
    other: "",
  };
}
