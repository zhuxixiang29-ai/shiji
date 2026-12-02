interface Props {
  value: number; // 0-100
  label?: string;
}

/** 进度条：宽度动画走 --motion-base。 */
export function ProgressBar({ value, label }: Props) {
  const v = Math.max(0, Math.min(100, value));
  return (
    <div
      role="progressbar"
      aria-valuenow={v}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-label={label ?? "进度"}
    >
      {label && (
        <div
          className="muted"
          style={{
            fontSize: "var(--font-size-sm)",
            marginBottom: "var(--space-1)",
          }}
        >
          {label} <span className="num">{v}%</span>
        </div>
      )}
      <div className="progress">
        <div className="progress-fill" style={{ width: `${v}%` }} />
      </div>
    </div>
  );
}
