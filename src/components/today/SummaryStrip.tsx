import { TodaySummary } from "../../lib/ipc";
import { CountUp } from "../ui/CountUp";

interface Props {
  summary: TodaySummary | null;
}

/** 概览条：今日计划待办 / 待复习 / 今日已学 / 连续天数。第一块用章节色强调。 */
export function SummaryStrip({ summary }: Props) {
  const items = [
    { label: "今日计划待办", value: summary?.plan_today_pending ?? 0, unit: "条" },
    { label: "待复习", value: summary?.due_review_count ?? 0, unit: "张" },
    { label: "今日已学", value: summary?.planned_minutes ?? 0, unit: "分钟" },
    { label: "连续学习", value: summary?.streak_days ?? 0, unit: "天" },
  ];
  return (
    <div className="metric-grid" role="group" aria-label="今日概览">
      {items.map((it, i) => (
        <div key={it.label} className={i === 0 ? "metric-tile metric-tile-accent" : "metric-tile"}>
          <span className="metric-value">
            <CountUp value={it.value} />
          </span>
          <span className="metric-label">
            {it.label}（{it.unit}）
          </span>
        </div>
      ))}
    </div>
  );
}
