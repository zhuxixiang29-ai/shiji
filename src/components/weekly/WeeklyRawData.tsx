import { useNavigate } from "react-router-dom";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { CountUp } from "../ui/CountUp";
import { EmptyState } from "../ui/EmptyState";
import { NextPlanPreview, PLAN_PRIORITY_LABEL, PlanWeekStats, TimerStats, WeeklyData } from "../../lib/ipc";
import { prettyDate } from "../../lib/date";
import { fmtMinutes } from "../../lib/format";

interface Props {
  data: WeeklyData;
  planStats: PlanWeekStats | null;
  /** 「下周工作计划」该带的那一段：优先下周已排，下周没排则退回本周未完成 */
  nextPlan: NextPlanPreview | null;
  focus: TimerStats | null;
  onTakePlanSuggestions: () => void;
}

/**
 * 本周原始数据：计划、专注、日记、打卡、复习、完成任务。
 *
 * 这些是填周报时的参考材料，不是模板要求的正文。收进折叠区，
 * 打开周报先看到的是要交给导师的那张表，而不是六张统计卡。
 */
export function WeeklyRawData({ data, planStats, nextPlan, focus, onTakePlanSuggestions }: Props) {
  const navigate = useNavigate();
  const totalMinutes = data.study_sessions.reduce((n, s) => n + s.minutes, 0);
  const focusMinutes = focus?.focus_minutes ?? 0;
  const focusCount = focus?.focus_count ?? 0;
  const focusDays = focus?.days ?? [];
  const focusPeak = focusDays.reduce((n, d) => Math.max(n, d.minutes), 0) || 1;
  const ratePercent =
    planStats?.rate === null || planStats?.rate === undefined
      ? null
      : Math.round(planStats.rate * 100);

  const go = (path: string) => () => navigate(path);

  return (
    <div className="section-stack">
      <Card>
        <div className="page-header">
          <h3>本周计划</h3>
          <Button variant="ghost" onClick={go("/plans")}>
            查看计划
          </Button>
        </div>
        {!planStats || planStats.total === 0 ? (
          <div style={{ marginTop: "var(--space-3)" }}>
            <EmptyState
              title="本周还没有计划"
              description="到计划页写下要做的事，未完成的条目可以一键带进「下周工作计划」"
            />
          </div>
        ) : (
          <>
            <div className="metric-grid" style={{ marginTop: "var(--space-4)" }}>
              {[
                { label: "总数", value: planStats.total },
                { label: "完成", value: planStats.done },
                { label: "完成率", value: ratePercent ?? 0, suffix: "%" },
                { label: "逾期", value: planStats.overdue },
              ].map((it, i) => (
                <div
                  key={it.label}
                  className={i === 0 ? "metric-tile metric-tile-accent" : "metric-tile"}
                >
                  <span className="metric-value">
                    <CountUp value={it.value} suffix={it.suffix} />
                  </span>
                  <span className="metric-label">{it.label}</span>
                </div>
              ))}
            </div>

            {nextPlan && nextPlan.count > 0 && (
              <div className="weekly-inline-action">
                <Button variant="ghost" onClick={onTakePlanSuggestions}>
                  {nextPlan.from_next_week ? "带入下周计划" : "带入本周未完成"}
                </Button>
                <span className="muted">
                  {nextPlan.from_next_week
                    ? `把下周已排的 ${nextPlan.count} 条写进「五、下周工作计划」，已有的字保留`
                    : `下周还没排计划，先把本周没做完的 ${nextPlan.count} 条带进去，已有的字保留`}
                </span>
              </div>
            )}

            {planStats.items.length > 0 && (
              <div style={{ marginTop: "var(--space-3)" }}>
                <p className="muted">未完成 {planStats.items.length} 条，按优先级与截止日期排</p>
                {planStats.items.map((item) => (
                  <p key={item.id} style={{ marginTop: "var(--space-2)" }}>
                    <span className="badge" style={{ marginRight: "var(--space-2)" }}>
                      {PLAN_PRIORITY_LABEL[item.priority] ?? "中"}
                    </span>
                    {item.title}
                    <span className="muted"> · {prettyDate(item.end_date)} 截止</span>
                    {item.overdue && <span className="text-danger"> · 已逾期</span>}
                  </p>
                ))}
              </div>
            )}
          </>
        )}
      </Card>

      <Card data-chapter="focus">
        <div className="page-header">
          <div>
            <h3>本周专注</h3>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              番茄钟跑完的轮次，休息不计入专注
            </span>
          </div>
          <Button variant="ghost" onClick={go("/plans")}>
            去专注
          </Button>
        </div>
        {focusCount === 0 ? (
          <div style={{ marginTop: "var(--space-3)" }}>
            <EmptyState
              title="本周还没有专注记录"
              description="到专注页开一轮番茄，跑完自动记下分钟数与绑定的计划"
            />
          </div>
        ) : (
          <>
            <div className="metric-grid" style={{ marginTop: "var(--space-4)" }}>
              {[
                { label: "专注时长（分钟）", value: focusMinutes },
                { label: "番茄（个）", value: focusCount },
                { label: "有记录（天）", value: focusDays.length },
                { label: "休息（分钟）", value: focus?.rest_minutes ?? 0 },
              ].map((it, i) => (
                <div
                  key={it.label}
                  className={i === 0 ? "metric-tile metric-tile-accent" : "metric-tile"}
                >
                  <span className="metric-value">
                    <CountUp value={it.value} />
                  </span>
                  <span className="metric-label">{it.label}</span>
                </div>
              ))}
            </div>
            <div style={{ marginTop: "var(--space-4)" }}>
              {focusDays.map((d) => (
                <div key={d.date} className="weekly-focus-row">
                  <span className="muted num weekly-focus-date">{d.date.slice(5).replace("-", "/")}</span>
                  <div className="progress" style={{ flex: 1 }}>
                    <div
                      className="progress-fill"
                      style={{ width: `${Math.round((d.minutes / focusPeak) * 100)}%` }}
                    />
                  </div>
                  <span className="muted num weekly-focus-minutes">{fmtMinutes(d.minutes)} 分钟</span>
                </div>
              ))}
            </div>
          </>
        )}
      </Card>

      <Card>
        <h3>本周日记</h3>
        <div style={{ marginTop: "var(--space-3)" }}>
          {data.diaries.length === 0 ? (
            <EmptyState title="本周暂无日记" description="到日记页写下本周记录后会显示在这里" />
          ) : (
            data.diaries.map((d) => (
              <div key={d.id} style={{ marginBottom: "var(--space-4)" }}>
                <div className="page-header">
                  <h4>{prettyDate(d.date)}</h4>
                  {d.tags.length > 0 && (
                    <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                      {d.tags.join(" / ")}
                    </span>
                  )}
                </div>
                <p style={{ whiteSpace: "pre-wrap", marginTop: "var(--space-2)" }}>{d.content}</p>
              </div>
            ))
          )}
        </div>
      </Card>

      <Card>
        <h3>学习打卡</h3>
        <div style={{ marginTop: "var(--space-3)" }}>
          {data.study_sessions.length === 0 ? (
            <EmptyState title="本周暂无学习打卡" description="在今日页记录学习时长后会显示在这里" />
          ) : (
            data.study_sessions.map((s) => (
              <p key={s.id} style={{ marginBottom: "var(--space-2)" }}>
                <span className="num">{s.date}</span> · 学习 <span className="num">{s.minutes}</span>{" "}
                分钟
              </p>
            ))
          )}
        </div>
      </Card>

      <Card>
        <h3>复习记录</h3>
        <div style={{ marginTop: "var(--space-3)" }}>
          {data.review_logs.length === 0 ? (
            <EmptyState title="本周暂无复习记录" description="完成到期复习后会显示在这里" />
          ) : (
            data.review_logs.map((r) => (
              <p key={r.id} style={{ marginBottom: "var(--space-2)" }}>
                <span className="num">{r.reviewed_at.slice(0, 16).replace("T", " ")}</span> · 质量{" "}
                <span className="num">{r.quality}</span> · 下次间隔{" "}
                <span className="num">{r.interval_after}</span> 天
              </p>
            ))
          )}
        </div>
      </Card>

      <Card>
        <h3>完成任务</h3>
        <div style={{ marginTop: "var(--space-3)" }}>
          {data.completed_milestones.length === 0 ? (
            <EmptyState title="本周暂无完成任务" description="在目标页完成里程碑后会显示在这里" />
          ) : (
            data.completed_milestones.map((m) => (
              <p key={m.id} style={{ marginBottom: "var(--space-2)" }}>
                <span className="num">{m.done_at.slice(0, 16).replace("T", " ")}</span> · 完成【
                {m.path_title}】里程碑：{m.title}
              </p>
            ))
          )}
        </div>
      </Card>

      <p className="muted weekly-tip-line">
        本周学习打卡合计 <span className="num">{totalMinutes}</span> 分钟，专注{" "}
        <span className="num">{focusMinutes}</span> 分钟。
      </p>
    </div>
  );
}
