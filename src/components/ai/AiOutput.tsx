import { ReactNode } from "react";
import { Loader2, Sparkles } from "lucide-react";
import { Button } from "../ui/Button";

interface Props {
  busy: boolean;
  text: string;
  error: string | null;
  truncated?: boolean;
  onCancel?: () => void;
  /** 生成完成后可执行的动作，例如「写入这条日记」；只在有内容时显示 */
  actions?: ReactNode;
  hint?: string;
}

/** AI 输出块：流式文字 + 取消 + 截断提示 + 采纳动作。四处入口共用。 */
export function AiOutput({ busy, text, error, truncated, onCancel, actions, hint }: Props) {
  if (!busy && !text && !error) {
    return hint ? (
      <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
        {hint}
      </p>
    ) : null;
  }

  return (
    <div className="ai-panel">
      <div className="page-header">
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          <Sparkles size={14} aria-hidden /> {busy ? "正在生成…" : "AI 生成，确认后再采纳"}
        </span>
        {busy && onCancel && (
          <Button variant="ghost" onClick={onCancel}>
            停止生成
          </Button>
        )}
      </div>

      {(text || busy) && (
        <p className="ai-text" style={{ whiteSpace: "pre-wrap" }}>
          {text || "…"}
        </p>
      )}

      {truncated && (
        <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          输入超过 4000 字，只发送了前半部分
        </p>
      )}

      {error && (
        <p className="text-danger" style={{ marginTop: "var(--space-2)" }}>
          {error}
        </p>
      )}

      {!busy && actions && (
        <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap", marginTop: "var(--space-3)" }}>
          {actions}
        </div>
      )}

      {busy && (
        <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          <Loader2 size={12} className="spin" aria-hidden /> 输出中，可以继续浏览其它页面
        </p>
      )}
    </div>
  );
}
