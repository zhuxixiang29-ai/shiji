interface Props {
  rows?: number;
}

/** 加载骨架屏：reduced-motion 下静止。 */
export function LoadingSkeleton({ rows = 3 }: Props) {
  return (
    <div className="card section-stack" aria-busy="true" aria-label="加载中">
      {Array.from({ length: rows }, (_, i) => (
        <div
          key={i}
          className="skeleton"
          style={{ width: `${85 - i * 15}%` }}
        />
      ))}
    </div>
  );
}
