import { Card } from "../ui/Card";
import { EmptyState } from "../ui/EmptyState";
import { RetroStats } from "../../lib/ipc";

interface Props {
  stats: RetroStats;
  /** 快照是旧的：给一个“按最新数据重算”的入口 */
  onRecalc?: () => void;
}

function durationText(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return `${m} 分`;
  return m === 0 ? `${h} 小时` : `${h} 小时 ${m} 分`;
}

function pct(v: number | null): string {
  if (v === null) return "—";
  return Number.isInteger(v) ? `${v}%` : `${v.toFixed(1)}%`;
}

/**
 * 本期数据：一张卡里把「完成 / 逾期 / 延期 / 专注 / 领域 / 目标」看全。
 *
 * 数字只做陈述：完成率旁边一定给分母，否则 100% 可能只是“计划了 1 条”。
 */
export function RetroStatsCard({ stats, onRecalc }: Props) {
  const empty = stats.planned === 0 && stats.focus_minutes === 0;

  return (
    <Card>
      <div className="page-header retro-card-head">
        <h3>本期数据</h3>
        {onRecalc && (
          <button className="retro-link" onClick={onRecalc} type="button">
            按最新重算
          </button>
        )}
      </div>

      {empty ? (
        <EmptyState
          title="这一期没有任务"
          description="没有计划也不影响写复盘，想到什么写什么"
        />
      ) : (
        <>
          <div className="retro-figure-grid">
            <div className="retro-figure">
              <span className="muted">完成率</span>
              <strong className="num">{pct(stats.rate)}</strong>
              <span className="muted retro-figure-sub">
                {stats.done} / {stats.planned} 条
              </span>
            </div>
            <div className="retro-figure">
              <span className="muted">逾期</span>
              <strong className={`num${stats.overdue > 0 ? " text-danger" : ""}`}>
                {stats.overdue}
              </strong>
              <span className="muted retro-figure-sub">
                {stats.cancelled > 0 ? `另有 ${stats.cancelled} 条已取消` : "条到期未完成"}
              </span>
            </div>
            <div className="retro-figure">
              <span className="muted">延期</span>
              <strong className="num">{stats.postpone_tasks}</strong>
              <span className="muted retro-figure-sub">
                {stats.postpone_times > stats.postpone_tasks
                  ? `共 ${stats.postpone_times} 次`
                  : pct(stats.postpone_rate)}
              </span>
            </div>
            {/* 时长比百分比长，独占一行横着放，免得「4 小时 20 分」被折成两行 */}
            <div className="retro-figure is-wide">
              <span className="muted">专注</span>
              <strong className="num">{durationText(stats.focus_minutes)}</strong>
              <span className="muted retro-figure-sub">番茄钟累计</span>
            </div>
          </div>

          {stats.domains.length > 0 && (
            <div className="retro-block">
              <h4 className="retro-block-title">领域分布</h4>
              <ul className="retro-bars">
                {stats.domains.map((d) => (
                  <li key={d.key || "none"} data-domain={d.key || undefined}>
                    <span className="retro-bar-label">
                      <i className="domain-dot" aria-hidden />
                      {d.name}
                    </span>
                    <span className="retro-bar-track">
                      <span
                        className="retro-bar-fill"
                        style={{ width: `${(d.total / stats.planned) * 100}%` }}
                      />
                    </span>
                    <span className="muted num retro-bar-num">
                      {d.done}/{d.total}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          )}

          {stats.goals.length > 0 && (
            <div className="retro-block">
              <h4 className="retro-block-title">目标推进</h4>
              <ul className="retro-goal-list">
                {stats.goals.map((g) => (
                  <li key={g.goal_id}>
                    <span className="retro-goal-title">{g.title}</span>
                    <span className="muted num">
                      完成 {g.done}/{g.total}
                      {g.focus_minutes > 0 && ` · 专注 ${durationText(g.focus_minutes)}`}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          )}
        </>
      )}
    </Card>
  );
}
