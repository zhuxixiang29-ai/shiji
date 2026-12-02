interface Props {
  value: number;
  onChange: (level: number) => void;
}

/** 等级选择器：1-5 档。 */
export function LevelSelector({ value, onChange }: Props) {
  return (
    <div role="radiogroup" aria-label="技能等级" style={{ display: "flex", gap: "var(--space-1)" }}>
      {[1, 2, 3, 4, 5].map((n) => (
        <button
          key={n}
          role="radio"
          aria-checked={value === n}
          aria-label={`等级 ${n}`}
          className={n <= value ? "btn btn-primary" : "btn btn-ghost"}
          style={{ padding: "var(--space-1) var(--space-2)" }}
          onClick={() => onChange(n)}
        >
          <span className="num">{n}</span>
        </button>
      ))}
    </div>
  );
}
