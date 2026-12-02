import { useEffect, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { askAI, AIError, loadAIConfig, prompts } from "../../lib/ai";

/** AI 问答卡：仅当 AI 开启时渲染，关闭时完全不挂载（零网络请求）。 */
export function AIAskCard() {
  const [enabled, setEnabled] = useState(false);
  const [q, setQ] = useState("");
  const [answer, setAnswer] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadAIConfig()
      .then((c) => setEnabled(c.enabled && !!c.apiKey))
      .catch(() => setEnabled(false));
  }, []);

  if (!enabled) return null;

  const submit = async () => {
    if (!q.trim()) return;
    setBusy(true);
    setError(null);
    setAnswer(null);
    try {
      setAnswer(await askAI(prompts.ask(q.trim())));
    } catch (e) {
      const err = e as AIError;
      setError(err.message ?? String(e));
    } finally {
      setBusy(false);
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
      <div style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-3)" }}>
        <input
          className="input"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder="问一个与当前学习相关的问题"
          onKeyDown={(e) => e.key === "Enter" && submit()}
          aria-label="AI 问题"
        />
        <Button variant="primary" onClick={submit} disabled={busy}>
          提问
        </Button>
      </div>
      {error && <p className="text-danger" style={{ marginTop: "var(--space-2)" }}>{error}</p>}
      {answer && (
        <p style={{ marginTop: "var(--space-3)", whiteSpace: "pre-wrap" }}>{answer}</p>
      )}
    </Card>
  );
}
