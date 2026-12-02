import {
  PolarAngleAxis,
  PolarGrid,
  PolarRadiusAxis,
  Radar,
  RadarChart,
  ResponsiveContainer,
} from "recharts";
import { RadarAxis } from "../../lib/ipc";
import { ChartEmptyState } from "./ChartEmptyState";

interface Props {
  axes: RadarAxis[];
  activeGroup: string | null;
  onAxisClick: (group: string) => void;
}

/** 自定义轴标签：点击雷达轴 → 高亮对应技能树分组（双向高亮之一）。 */
function AxisTick({
  payload,
  x,
  y,
  textAnchor,
  active,
  onClick,
}: {
  payload: { value: string };
  x: number;
  y: number;
  textAnchor: string;
  active: boolean;
  onClick: (g: string) => void;
}) {
  return (
    <text
      x={x}
      y={y}
      textAnchor={textAnchor as "start" | "middle" | "end"}
      dominantBaseline="middle"
      fill={active ? "var(--color-accent)" : "var(--color-text-muted)"}
      fontSize="var(--font-size-sm)"
      fontWeight={active ? 700 : 400}
      style={{ cursor: "pointer" }}
      onClick={() => onClick(payload.value)}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => e.key === "Enter" && onClick(payload.value)}
    >
      {payload.value}
    </text>
  );
}

/**
 * 技能雷达图：各轴 = radar_group 分组的 level 均值（映射写死）。
 * 系列色引用 CSS Token，不硬编码色值。
 */
export function SkillRadarChart({ axes, activeGroup, onAxisClick }: Props) {
  if (axes.length === 0) return <ChartEmptyState />;
  return (
    <div className="card animate-enter" style={{ height: 320 }}>
      <ResponsiveContainer width="100%" height="100%">
        <RadarChart data={axes} outerRadius="88%">
          <PolarGrid stroke="var(--color-border-default)" strokeOpacity={0.35} />
          <PolarAngleAxis
            dataKey="group"
            tick={(p) => (
              <AxisTick
                {...p}
                active={p.payload.value === activeGroup}
                onClick={onAxisClick}
              />
            )}
          />
          <PolarRadiusAxis
            domain={[0, 5]}
            tickCount={6}
            stroke="var(--color-border-default)"
            tick={{ fill: "var(--color-text-muted)", fontSize: "var(--font-size-xs)" }}
          />
          <Radar
            name="平均等级"
            dataKey="avg_level"
            stroke="var(--color-chart-series-1)"
            fill="var(--color-chart-series-1)"
            fillOpacity={0.18}
            strokeWidth={2}
            dot={{ r: 3, fill: "var(--color-chart-series-2)" }}
            animationDuration={250}
          />
        </RadarChart>
      </ResponsiveContainer>
    </div>
  );
}
