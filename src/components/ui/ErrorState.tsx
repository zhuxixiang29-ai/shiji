import { Button } from "./Button";

interface Props {
  message: string;
  onRetry?: () => void;
}

/** 错误态：说明问题 + 重试入口。 */
export function ErrorState({ message, onRetry }: Props) {
  return (
    <div className="card" role="alert" style={{ textAlign: "center" }}>
      <h3 className="text-danger">加载失败</h3>
      <p className="muted" style={{ marginTop: "var(--space-2)" }}>
        {message}
      </p>
      {onRetry && (
        <div style={{ marginTop: "var(--space-4)" }}>
          <Button onClick={onRetry}>重试加载</Button>
        </div>
      )}
    </div>
  );
}
