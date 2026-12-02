import { TodaySummary } from "../../lib/ipc";

interface Props {
  summary: TodaySummary | null;
}

/** 概览条：今日计划待办 / 待复习 / 今日已学 / 连续天数。 */
export function SummaryStrip({ summary }: Props) {
  const items = [
    { label: "今日计划待办", value: summary?.plan_today_pending ?? 0, unit: "条" },
    { label: "待复习", value: summary?.due_review_count ?? 0, unit: "张" },
    { label: "今日已学", value: summary?.planned_minutes ?? 0, unit: "分钟" },
    { label: "连续学习", value: summary?.streak_days ?? 0, unit: "天" },
  ];
  return (
    <div
      className="card"
      style={{
        display: "flex",
        gap: "var(--space-6)",
        justifyContent: "space-around",
      }}
      role="group"
      aria-label="今日概览"
    >
      {items.map((it) => (
        <div key={it.label} style={{ textAlign: "center" }}>
          <div className="num" style={{ fontSize: "var(--font-size-xxl)", fontWeight: 700 }}>
            {it.value}
          </div>
          <div className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            {it.label}（{it.unit}）
          </div>
        </div>
      ))}
    </div>
  );
}
