import { useEffect, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import {
  AiConfig,
  aiCancel,
  aiStream,
  loadAiConfig,
  weeklyContext,
} from "../../lib/ai";
import { WeeklyData } from "../../lib/ipc";

interface Props {
  data: WeeklyData;
  minutes: number;
}

/**
 * AI 辅助（可选）：把本周数据交给模型做摘要或回答一个问题。
 * 关闭 AI 或没有 key 时只提示去设置，不发请求。
 */
export function AiInsightCard({ data, minutes }: Props) {
  const [cfg, setCfg] = useState<AiConfig | null>(null);
  const [summary, setSummary] = useState("");
  const [question, setQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const [busy, setBusy] = useState<"summary" | "ask" | null>(null);
  const [requestId, setRequestId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [truncated, setTruncated] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    loadAiConfig()
      .then(setCfg)
      .catch(() => setCfg(null));
  }, []);

  const context = weeklyContext({
    weekStart: data.week_start,
    weekEnd: data.week_end,
    diaries: data.diaries.map((d) => ({ date: d.date, content: d.content, tags: d.tags })),
    minutes,
    reviewCount: data.review_logs.length,
    milestones: data.completed_milestones.map((m) => ({
      title: m.title,
      path_title: m.path_title,
    })),
  });

  const run = async (kind: "summary" | "ask") => {
    setBusy(kind);
    setError(null);
    setTruncated(false);
    setCopied(false);
    if (kind === "summary") setSummary("");
    else setAnswer("");
    try {
      const result = await aiStream(
        kind === "summary" ? "summarize" : "ask",
        kind === "summary"
          ? { text: context }
          : { question: question.trim(), context },
        (chunk) => {
          if (kind === "summary") setSummary((prev) => prev + chunk);
          else setAnswer((prev) => prev + chunk);
        },
        setRequestId
      );
      setTruncated(result.truncated);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
      setRequestId(null);
    }
  };

  const stop = () => {
    if (requestId) void aiCancel(requestId);
  };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(summary || answer);
      setCopied(true);
    } catch {
      setError("复制失败，可手动选中文本");
    }
  };

  const ready = cfg?.enabled && cfg.has_key;

  return (
    <Card>
      <div className="page-header">
        <h3>AI 辅助</h3>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          只发送本周文本，不发送 Key
        </span>
      </div>

      {!ready ? (
        <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          AI 未开启或没有 Key。到设置页「AI 增强」填入 Key 后才可用，关闭状态下不会发起任何请求。
        </p>
      ) : (
        <>
          <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap", marginTop: "var(--space-3)" }}>
            <Button
              variant="primary"
              onClick={() => void run("summary")}
              disabled={busy !== null}
            >
              <Sparkles size={16} aria-hidden />
              生成本周摘要
            </Button>
            {busy && (
              <Button variant="ghost" onClick={stop}>
                取消生成
              </Button>
            )}
            {(summary || answer) && (
              <Button variant="ghost" onClick={copy}>
                复制内容
              </Button>
            )}
          </div>

          {summary && (
            <div style={{ marginTop: "var(--space-3)" }}>
              <div className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                摘要草稿（不会自动写入周报，可自行粘贴）
              </div>
              <p style={{ whiteSpace: "pre-wrap", marginTop: "var(--space-2)" }}>{summary}</p>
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
              />
              <Button
                onClick={() => void run("ask")}
                disabled={busy !== null || !question.trim()}
              >
                提问
              </Button>
            </div>
            {answer && (
              <p style={{ whiteSpace: "pre-wrap", marginTop: "var(--space-3)" }}>{answer}</p>
            )}
          </div>

          {truncated && (
            <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
              内容超过 4000 字，只发送了前面一部分
            </p>
          )}
          {copied && (
            <p className="text-success" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
              已复制到剪贴板
            </p>
          )}
          {error && (
            <p className="text-danger" style={{ marginTop: "var(--space-2)" }}>
              {error}
            </p>
          )}
        </>
      )}
    </Card>
  );
}
