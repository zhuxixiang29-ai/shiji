import { useMemo, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { AiOutput } from "../ai/AiOutput";
import { useAiReady, useAiRun } from "../ai/useAiRun";
import { parseWeekForm, weekFormContext } from "../../lib/ai";
import { WeekLineEntry, WeekPayload } from "../../lib/ipc";

/** 页面负责拼的部分（业务线名单由卡片自己补） */
type WeekContextInput = Omit<Parameters<typeof weekFormContext>[0], "lines">;

interface Props {
  payload: WeekPayload;
  /** 由页面拼好的本周上下文（日记、打卡、完成项） */
  contextInput: WeekContextInput;
  onApplyLine: (
    lineId: number,
    fields: Partial<Pick<WeekLineEntry, "focus" | "actions" | "knowledge">>
  ) => void;
  onApplyInsight: (text: string) => void;
  onApplyNextPlan: (text: string) => void;
}

/**
 * AI 辅助填写：一次请求拿到「按业务线的三个维度 + 心得体会三段 + 下周动作」，
 * 分块展示、逐块采纳，已写过的内容不会被自动覆盖。
 */
export function AiInsightCard({
  payload,
  contextInput,
  onApplyLine,
  onApplyInsight,
  onApplyNextPlan,
}: Props) {
  const [question, setQuestion] = useState("");
  const aiReady = useAiReady();
  const fill = useAiRun();
  const ask = useAiRun();

  const context = useMemo(
    () => weekFormContext({ ...contextInput, lines: payload.lines.map((l) => l.name) }),
    [contextInput, payload.lines]
  );

  const drafts = useMemo(() => parseWeekForm(fill.text), [fill.text]);
  const hasDrafts = drafts.lines.length > 0 || !!drafts.insight || !!drafts.nextPlan;

  const matchLine = (name: string) =>
    payload.lines.find(
      (l) =>
        name.includes(l.name) ||
        l.name.includes(name) ||
        (l.sub.trim() !== "" && name.includes(l.sub.trim()))
    ) ?? null;

  /** 只填空白维度，已经写过的保持原样——采纳不该覆盖手写内容 */
  const emptyFieldsOf = (target: WeekLineEntry | null) => {
    if (!target) return null;
    const fields: Partial<Pick<WeekLineEntry, "focus" | "actions" | "knowledge">> = {};
    if (!target.focus.trim()) fields.focus = "";
    if (!target.actions.trim()) fields.actions = "";
    if (!target.knowledge.trim()) fields.knowledge = "";
    return fields;
  };

  const runFill = async () => {
    await fill.run("week-form", { text: context });
  };

  const submitQuestion = async () => {
    if (!question.trim()) return;
    await ask.run("ask", { question: question.trim(), context });
  };

  if (aiReady === false) {
    return (
      <Card>
        <h3>
          <Sparkles size={16} aria-hidden /> AI 辅助填写
        </h3>
        <p className="muted weekly-tip-line">
          AI 未开启或没有 Key。到设置页「AI 增强」打开并填入 Key 后，可以按本周记录起草每条业务线的学习重点、具体动作与专业知识；关闭状态下不会发起任何请求。
        </p>
      </Card>
    );
  }

  return (
    <Card>
      <div className="page-header">
        <h3>
          <Sparkles size={16} aria-hidden /> AI 辅助填写
        </h3>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          只发送本周文本，不发送 Key
        </span>
      </div>

      <div className="weekly-inline-action">
        <Button variant="primary" onClick={() => void runFill()} disabled={fill.busy}>
          按记录起草
        </Button>
        <span className="muted">
          按业务线给出三个维度，再补心得体会三段与下周动作；逐块确认后才写进表格
        </span>
      </div>

      <AiOutput
        busy={fill.busy}
        text={fill.busy ? fill.text : ""}
        error={fill.error}
        truncated={fill.truncated}
        onCancel={fill.cancel}
        hint="起草只用本周日记、学习打卡与完成的任务，没记录的业务线会写明「无进展及原因」"
      />

      {hasDrafts && (
        <div className="weekly-ai-drafts">
          {drafts.lines.map((draft) => {
            const target = matchLine(draft.name);
            const empty = emptyFieldsOf(target);
            const emptyCount = empty ? Object.keys(empty).length : 0;
            const label = !target
              ? "未匹配到业务线"
              : emptyCount === 0
                ? "这条三个维度都已填"
                : `填入空白项（${emptyCount} 处）`;
            return (
              <div key={draft.name} className="card weekly-ai-draft">
                <div className="page-header">
                  <h4>{draft.name}</h4>
                  <Button
                    variant="ghost"
                    onClick={() => {
                      if (!target || !empty) return;
                      const patch: Partial<Pick<WeekLineEntry, "focus" | "actions" | "knowledge">> = {};
                      if ("focus" in empty && draft.focus) patch.focus = draft.focus;
                      if ("actions" in empty && draft.actions) patch.actions = draft.actions;
                      if ("knowledge" in empty && draft.knowledge) patch.knowledge = draft.knowledge;
                      onApplyLine(target.line_id, patch);
                    }}
                    disabled={!target || emptyCount === 0}
                  >
                    {label}
                  </Button>
                </div>
                <dl className="weekly-ai-draft-fields">
                  {[
                    ["学习重点", draft.focus],
                    ["具体动作", draft.actions],
                    ["专业知识", draft.knowledge],
                  ].map(([label, value]) => (
                    <div key={label}>
                      <dt className="muted">{label}</dt>
                      <dd>{value || "（AI 没给）"}</dd>
                    </div>
                  ))}
                </dl>
              </div>
            );
          })}

          {drafts.insight && (
            <div className="card weekly-ai-draft">
              <div className="page-header">
                <h4>心得体会</h4>
                <Button
                  variant="ghost"
                  onClick={() => onApplyInsight(drafts.insight)}
                >
                  {payload.insight.trim() ? "覆盖「三」" : "填入「三」"}
                </Button>
              </div>
              <p className="ai-text" style={{ whiteSpace: "pre-wrap" }}>
                {drafts.insight}
              </p>
            </div>
          )}

          {drafts.nextPlan && (
            <div className="card weekly-ai-draft">
              <div className="page-header">
                <h4>下周动作</h4>
                <Button
                  variant="ghost"
                  onClick={() => onApplyNextPlan(drafts.nextPlan)}
                >
                  {payload.next_plan.trim() ? "覆盖「五」" : "填入「五」"}
                </Button>
              </div>
              <p className="ai-text" style={{ whiteSpace: "pre-wrap" }}>
                {drafts.nextPlan}
              </p>
            </div>
          )}
        </div>
      )}

      <div style={{ marginTop: "var(--space-4)" }}>
        <label className="muted" htmlFor="ai-week-question">
          问本周的一件事
        </label>
        <div className="weekly-inline-action">
          <input
            id="ai-week-question"
            className="input"
            value={question}
            onChange={(e) => setQuestion(e.target.value)}
            placeholder="例如：这周哪件事最该继续做？"
            onKeyDown={(e) => e.key === "Enter" && void submitQuestion()}
          />
          <Button onClick={() => void submitQuestion()} disabled={ask.busy || !question.trim()}>
            提问
          </Button>
        </div>
        <AiOutput
          busy={ask.busy}
          text={ask.text}
          error={ask.error}
          truncated={ask.truncated}
          onCancel={ask.cancel}
        />
      </div>
    </Card>
  );
}
