interface Props {
  value: number; // 0-100
  label?: string;
  /** 进行中：填充走一道流光。只用于「正在推进」的场景，完成态不要传。 */
  busy?: boolean;
}

/** 进度条：宽度动画走 --motion-base。 */
export function ProgressBar({ value, label, busy = false }: Props) {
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
        <div
          className={busy ? "progress-fill is-busy" : "progress-fill"}
          style={{ width: `${v}%` }}
        />
      </div>
    </div>
  );
}
