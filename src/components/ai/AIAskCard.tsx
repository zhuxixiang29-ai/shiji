import { useCallback, useEffect, useMemo, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { AiOutput } from "./AiOutput";
import { useAiReady, useAiRun } from "./useAiRun";
import { dailyContext, splitCitations } from "../../lib/ai";
import {
  diaryList,
  noteLinks,
  noteRead,
  planList,
  reviewDueList,
  timerStats,
  todaySummary,
} from "../../lib/ipc";
import { toDateString } from "../../lib/date";

interface Source {
  label: string;
  count: number;
}

/**
 * 今日问答：只带今天真正在用的数据（今日待办、最近三天日记、关联笔记），
 * 回答后标注引用了哪几条。AI 关闭时整个组件不挂载，零网络请求。
 */
export function AIAskCard() {
  const [ready, setReady] = useState(false);
  const [context, setContext] = useState("");
  const [sources, setSources] = useState<Source[]>([]);
  const [loadingCtx, setLoadingCtx] = useState(true);
  const [question, setQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const ai = useAiRun();
  const aiReady = useAiReady();

  const buildContext = useCallback(async () => {
    setLoadingCtx(true);
    try {
      const today = toDateString(new Date());
      const from = toDateString(new Date(Date.now() - 2 * 86_400_000));
      const [summary, plans, diaries, focus, due, links] = await Promise.all([
        todaySummary().catch(() => null),
        planList({ from: today, to: today, limit: 20 }).catch(() => []),
        diaryList({ start_date: from, end_date: today }).catch(() => []),
        timerStats(today, today).catch(() => null),
        reviewDueList().catch(() => []),
        noteLinks().catch(() => []),
      ]);

      // 关联笔记只取最近更新的两篇，避免上下文过长
      const notePicks = await Promise.all(
        links
          .slice(0, 2)
          .map((l) =>
            noteRead(l.vault_rel_path)
              .then((n) => ({ title: n.title, text: n.text }))
              .catch(() => null)
          )
      );
      const notes = notePicks.filter((n): n is { title: string; text: string } => n !== null);

      const text = dailyContext({
        date: today,
        plans: plans.map((p) => ({ title: p.title, status: p.status, priority: p.priority })),
        diaries: diaries.map((d) => ({ date: d.date, tags: d.tags, content: d.content })),
        focusMinutes: focus?.focus_minutes ?? 0,
        reviewDue: summary?.due_review_count ?? due.length,
        notes,
      });
      setContext(text);
      setSources(
        [
          { label: "今日待办", count: plans.length },
          { label: "最近日记", count: diaries.length },
          { label: "关联笔记", count: notes.length },
        ].filter((s) => s.count > 0)
      );
    } catch {
      setContext("");
      setSources([]);
    } finally {
      setLoadingCtx(false);
    }
  }, []);

  useEffect(() => {
    if (aiReady !== true) {
      setReady(false);
      return;
    }
    setReady(true);
    void buildContext();
  }, [aiReady, buildContext]);

  const citations = useMemo(() => splitCitations(answer).citations, [answer]);
  const body = useMemo(() => splitCitations(answer).body, [answer]);

  if (!ready) return null;

  const submit = async () => {
    if (!question.trim() || ai.busy) return;
    setAnswer("");
    const text = await ai.run("daily", { question: question.trim(), context });
    setAnswer(text);
  };

  return (
    <Card>
      <div className="page-header">
        <h3>
          <Sparkles size={16} aria-hidden /> 问今天
        </h3>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          只发送这里列出的内容，不发送 Key
        </span>
      </div>

      <div className="ai-cites">
        {loadingCtx ? (
          <span className="badge">正在整理上下文…</span>
        ) : sources.length === 0 ? (
          <span className="badge">今天还没有可用的记录</span>
        ) : (
          sources.map((s) => (
            <span key={s.label} className="badge">
              {s.label} <span className="num">{s.count}</span>
            </span>
          ))
        )}
      </div>

      <div style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-3)", flexWrap: "wrap" }}>
        <input
          className="input"
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
          placeholder="例如：今天的安排里哪件最该先做？"
          onKeyDown={(e) => e.key === "Enter" && void submit()}
          aria-label="关于今天的问题"
        />
        <Button variant="primary" onClick={() => void submit()} disabled={ai.busy || !question.trim()}>
          提问
        </Button>
        <Button variant="ghost" onClick={() => void buildContext()} disabled={loadingCtx || ai.busy}>
          刷新上下文
        </Button>
      </div>

      <AiOutput
        busy={ai.busy}
        text={ai.busy ? ai.text : body}
        error={ai.error}
        truncated={ai.truncated}
        onCancel={ai.cancel}
        hint={
          sources.length > 0
            ? "回答会基于上面这些记录；没有依据的地方会直接说不知道"
            : "先写下今天的待办或日记，回答才有数据可依"
        }
      />

      {!ai.busy && citations.length > 0 && (
        <div className="ai-cites">
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            依据：
          </span>
          {citations.map((c) => (
            <span key={c} className="badge">
              {c}
            </span>
          ))}
        </div>
      )}
    </Card>
  );
}
