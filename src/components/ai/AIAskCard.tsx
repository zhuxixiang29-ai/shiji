import { useEffect, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { aiCancel, aiStream, loadAiConfig } from "../../lib/ai";

/** AI 问答卡：仅当 AI 开启且已保存 Key 时渲染，关闭时完全不挂载（零网络请求）。 */
export function AIAskCard() {
  const [enabled, setEnabled] = useState(false);
  const [q, setQ] = useState("");
  const [answer, setAnswer] = useState("");
  const [busy, setBusy] = useState(false);
  const [requestId, setRequestId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadAiConfig()
      .then((c) => setEnabled(c.enabled && c.has_key))
      .catch(() => setEnabled(false));
  }, []);

  if (!enabled) return null;

  const submit = async () => {
    if (!q.trim()) return;
    setBusy(true);
    setError(null);
    setAnswer("");
    try {
      await aiStream("ask", { question: q.trim(), context: "" }, (chunk) =>
        setAnswer((prev) => prev + chunk),
        setRequestId
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      setRequestId(null);
    }
  };

  return (
    <Card>
      <div className="page-header">
        <h3>
          <Sparkles size={16} aria-hidden /> AI 问答
        </h3>
        <span className="badge text-accent">已开启</span>
      </div>
      <div style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-3)", flexWrap: "wrap" }}>
        <input
          className="input"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="问一个与当前学习相关的问题"
          onKeyDown={(e) => e.key === "Enter" && void submit()}
          aria-label="AI 问题"
        />
        <Button variant="primary" onClick={() => void submit()} disabled={busy}>
          提问
        </Button>
        {busy && requestId !== null && (
          <Button variant="ghost" onClick={() => void aiCancel(requestId)}>
            取消提问
          </Button>
        )}
      </div>
      {error && <p className="text-danger" style={{ marginTop: "var(--space-2)" }}>{error}</p>}
      {answer && (
        <p style={{ marginTop: "var(--space-3)", whiteSpace: "pre-wrap" }}>{answer}</p>
      )}
    </Card>
  );
}
