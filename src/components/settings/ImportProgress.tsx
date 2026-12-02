const STAGES = ["读取", "解析", "校验", "写库", "关联"];

interface Props {
  file: string;
  stage: string;
}

/** 导入进度：五阶段反馈（读取 / 解析 / 校验 / 写库 / 关联）。 */
export function ImportProgress({ file, stage }: Props) {
  const current = STAGES.indexOf(stage);
  return (
    <div className="card" role="status" aria-live="polite">
      <div className="page-header">
        <span className="num">{file}</span>
        <span className="badge text-accent">{stage}</span>
      </div>
      <ol style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-2)", listStyle: "none" }}>
        {STAGES.map((s, i) => (
          <li
            key={s}
            className="muted"
            style={{
              fontSize: "var(--font-size-xs)",
              fontWeight: i === current ? 700 : 400,
              color: i === current ? "var(--color-accent-text)" : undefined,
            }}
          >
            {i + 1}. {s}
          </li>
        ))}
      </ol>
    </div>
  );
}
