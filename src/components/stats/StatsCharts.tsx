import {
  Bar,
  BarChart,
  CartesianGrid,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { ReviewStatsDay, StudyStatsDay } from "../../lib/ipc";

const axisTick = { fill: "var(--color-text-muted)", fontSize: "var(--font-size-xs)" };
const tooltipStyle = {
  background: "var(--color-bg-surface)",
  border: "1px solid var(--color-border-default)",
  borderRadius: "var(--radius-sm)",
  color: "var(--color-text-primary)",
  fontSize: "var(--font-size-sm)",
};

/** 复习统计：按 ReviewLog.reviewed_at 聚合的每日复习量与平均质量。 */
export function ReviewStatsChart({ data }: { data: ReviewStatsDay[] }) {
  return (
    <div style={{ height: 220 }}>
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={data} margin={{ top: 8, right: 8, bottom: 0, left: -20 }}>
          <CartesianGrid stroke="var(--color-border-default)" strokeOpacity={0.25} vertical={false} />
          <XAxis dataKey="date" tick={axisTick} tickFormatter={(d: string) => d.slice(5)} />
          <YAxis tick={axisTick} allowDecimals={false} />
          <Tooltip contentStyle={tooltipStyle} cursor={{ fill: "var(--color-bg-base)" }} />
          <Bar
            dataKey="count"
            name="复习次数"
            fill="var(--color-chart-series-1)"
            radius={[2, 2, 0, 0]}
            maxBarSize={18}
          />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}

/** 学习时长：按 StudySession.date 聚合。 */
export function StudyMinutesChart({ data }: { data: StudyStatsDay[] }) {
  return (
    <div style={{ height: 220 }}>
      <ResponsiveContainer width="100%" height="100%">
        <BarChart data={data} margin={{ top: 8, right: 8, bottom: 0, left: -20 }}>
          <CartesianGrid stroke="var(--color-border-default)" strokeOpacity={0.25} vertical={false} />
          <XAxis dataKey="date" tick={axisTick} tickFormatter={(d: string) => d.slice(5)} />
          <YAxis tick={axisTick} allowDecimals={false} />
          <Tooltip contentStyle={tooltipStyle} cursor={{ fill: "var(--color-bg-base)" }} />
          <Bar
            dataKey="minutes"
            name="分钟"
            fill="var(--color-chart-series-2)"
            radius={[2, 2, 0, 0]}
            maxBarSize={18}
          />
        </BarChart>
      </ResponsiveContainer>
    </div>
  );
}
