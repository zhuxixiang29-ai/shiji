import { useMemo, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { AiOutput } from "../ai/AiOutput";
import { useAiReady, useAiRun } from "../ai/useAiRun";
import { parseWeeklyReview, weeklyContext } from "../../lib/ai";
import { WeeklyData } from "../../lib/ipc";

export interface ReportSections {
  completed: string;
  highlights: string;
  issues: string;
  next_plan: string;
}

interface Props {
  data: WeeklyData;
  minutes: number;
  sections: ReportSections;
  onApply: (key: keyof ReportSections, text: string) => void;
}

const REVIEW_PARTS: { key: keyof ReportSections; label: string }[] = [
  { key: "completed", label: "本周完成事项" },
  { key: "highlights", label: "本周收获 / 亮点" },
  { key: "issues", label: "本周问题与不足" },
  { key: "next_plan", label: "下周计划" },
];

/**
 * AI 复盘：把本周数据交给模型，按四段输出，逐段采纳。
 * 已有内容不会被自动覆盖；每段都要手动点一次。关闭 AI 时不发请求。
 */
export function AiInsightCard({ data, minutes, sections, onApply }: Props) {
  const [question, setQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const aiReady = useAiReady();
  const review = useAiRun();
  const ask = useAiRun();

  const context = useMemo(
    () =>
      weeklyContext({
        weekStart: data.week_start,
        weekEnd: data.week_end,
        diaries: data.diaries.map((d) => ({ date: d.date, content: d.content, tags: d.tags })),
        minutes,
        reviewCount: data.review_logs.length,
        milestones: data.completed_milestones.map((m) => ({
          title: m.title,
          path_title: m.path_title,
        })),
      }),
    [data, minutes]
  );

  const parts = useMemo(() => parseWeeklyReview(review.text), [review.text]);
  const emptyKeys = REVIEW_PARTS.filter((p) => !sections[p.key].trim()).map((p) => p.key);

  const runReview = async () => {
    await review.run("weekly-review", { text: context });
  };

  const submitQuestion = async () => {
    if (!question.trim()) return;
    setAnswer("");
    const text = await ask.run("ask", { question: question.trim(), context });
    setAnswer(text);
  };

  if (aiReady === false) {
    return (
      <Card>
        <h3>
          <Sparkles size={16} aria-hidden /> AI 复盘
        </h3>
        <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          AI 未开启或没有 Key。到设置页「AI 增强」打开并填入 Key 后，这里会按四段给出复盘建议；关闭状态下不会发起任何请求。
        </p>
      </Card>
    );
  }

  return (
    <Card>
      <div className="page-header">
        <h3>
          <Sparkles size={16} aria-hidden /> AI 复盘
        </h3>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          只发送本周文本，不发送 Key
        </span>
      </div>

      <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap", marginTop: "var(--space-3)" }}>
        <Button variant="primary" onClick={() => void runReview()} disabled={review.busy}>
          生成复盘
        </Button>
        {emptyKeys.length > 0 && Object.values(parts).some((v) => v.trim()) && !review.busy && (
          <Button
            variant="ghost"
            onClick={() => emptyKeys.forEach((k) => onApply(k, parts[k]))}
            title="只填补还空着的段落"
          >
            填入空白段（{emptyKeys.length}）
          </Button>
        )}
      </div>

      <AiOutput
        busy={review.busy}
        text={review.busy ? review.text : ""}
        error={review.error}
        truncated={review.truncated}
        onCancel={review.cancel}
        hint="会按「完成 / 收获 / 问题 / 下周」四段给建议，逐段确认后才会写进周报"
      />

      {Object.values(parts).some((v) => v.trim()) && (
        <div style={{ marginTop: "var(--space-3)" }}>
          {REVIEW_PARTS.map(({ key, label }) => {
            const text = parts[key].trim();
            if (!text) return null;
            const occupied = !!sections[key].trim();
            return (
              <div key={key} className="card" style={{ marginBottom: "var(--space-3)" }}>
                <div className="page-header">
                  <h4>{label}</h4>
                  <Button variant="ghost" onClick={() => onApply(key, text)}>
                    {occupied ? "覆盖这段" : "填入这段"}
                  </Button>
                </div>
                <p className="ai-text" style={{ whiteSpace: "pre-wrap" }}>
                  {text}
                </p>
                {occupied && (
                  <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    这段你已写过内容，点「覆盖这段」会用 AI 版本替换
                  </p>
                )}
              </div>
            );
          })}
        </div>
      )}

      <div style={{ marginTop: "var(--space-4)" }}>
        <label className="muted" htmlFor="ai-question">
          问本周的一件事
        </label>
        <div style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-2)", flexWrap: "wrap" }}>
          <input
            id="ai-question"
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
          text={answer || ask.text}
          error={ask.error}
          truncated={ask.truncated}
          onCancel={ask.cancel}
          hint={undefined}
        />
      </div>
    </Card>
  );
}
