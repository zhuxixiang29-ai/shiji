import { PathStatus } from "../../lib/ipc";

const TABS: { value: PathStatus | null; label: string }[] = [
  { value: null, label: "全部" },
  { value: "active", label: "进行中" },
  { value: "paused", label: "已暂停" },
  { value: "done", label: "已完成" },
];

interface Props {
  value: PathStatus | null;
  onChange: (v: PathStatus | null) => void;
}

/** 路径状态筛选页签。 */
export function PathFilterTabs({ value, onChange }: Props) {
  return (
    <div role="tablist" aria-label="按状态筛选路径" style={{ display: "flex", gap: "var(--space-2)" }}>
      {TABS.map((t) => (
        <button
          key={t.label}
          role="tab"
          aria-selected={value === t.value}
          className={value === t.value ? "btn btn-primary" : "btn btn-ghost"}
          onClick={() => onChange(t.value)}
        >
          {t.label}
        </button>
      ))}
    </div>
  );
}
