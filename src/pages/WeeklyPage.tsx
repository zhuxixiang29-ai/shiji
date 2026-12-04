import { useCallback, useEffect, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { CountUp } from "../components/ui/CountUp";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { AiInsightCard } from "../components/weekly/AiInsightCard";
import { mondayOf, prettyDate, prettyWeek, shiftDate, toDateString } from "../lib/date";
import { fmtMinutes } from "../lib/format";
import {
  PLAN_PRIORITY_LABEL,
  PlanWeekStats,
  ReportSections,
  TimerStats,
  timerStats,
  weekPlanStats,
  weekReportApplySuggestions,
  weeklyData,
  weeklyReportGenerate,
  weeklyReportGet,
  weeklyReportReset,
  weeklyReportSave,
  WeeklyData,
  WeeklyReport,
} from "../lib/ipc";

const EMPTY_SECTIONS: ReportSections = {
  completed: "",
  highlights: "",
  issues: "",
  next_plan: "",
};

const SECTION_FIELDS: { key: keyof ReportSections; label: string; rows: number }[] = [
  { key: "completed", label: "本周完成事项", rows: 6 },
  { key: "highlights", label: "本周收获 / 亮点", rows: 6 },
  { key: "issues", label: "本周问题与不足", rows: 6 },
  { key: "next_plan", label: "下周计划", rows: 6 },
];

/** 周报页：罗列本周数据，并按固定四段式生成可编辑初稿。 */
export default function WeeklyPage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const queryWeek = searchParams.get("week");
  const [weekStart, setWeekStart] = useState(() =>
    queryWeek && /^\d{4}-\d{2}-\d{2}$/.test(queryWeek)
      ? mondayOf(queryWeek)
      : mondayOf(toDateString(new Date())),
  );
  const [data, setData] = useState<WeeklyData | null>(null);
  const [planStats, setPlanStats] = useState<PlanWeekStats | null>(null);
  const [focus, setFocus] = useState<TimerStats | null>(null);
  const [report, setReport] = useState<WeeklyReport | null>(null);
  const [previousReport, setPreviousReport] = useState<WeeklyReport | null>(null);
  const [sections, setSections] = useState<ReportSections>(EMPTY_SECTIONS);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [reportError, setReportError] = useState<string | null>(null);
  const [resetOpen, setResetOpen] = useState(false);

  const load = useCallback(async (target: string) => {
    setLoading(true);
    setError(null);
    setReportError(null);
    try {
      const [next, saved, previous, plans, focusStats] = await Promise.all([
        weeklyData(target),
        weeklyReportGet(target).catch(() => null),
        weeklyReportGet(shiftDate(mondayOf(target), -7)).catch(() => null),
        weekPlanStats(target).catch(() => null),
        timerStats(target, shiftDate(target, 6)).catch(() => null),
      ]);
      setData(next);
      setPlanStats(plans);
      setFocus(focusStats);
      setWeekStart(next.week_start);
      setReport(saved);
      setPreviousReport(previous);
      setSections(
        saved
          ? {
              completed: saved.completed,
              highlights: saved.highlights,
              issues: saved.issues,
              next_plan: saved.next_plan,
            }
          : EMPTY_SECTIONS,
      );
    } catch (e) {
      setData(null);
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (queryWeek && /^\d{4}-\d{2}-\d{2}$/.test(queryWeek)) {
      const monday = mondayOf(queryWeek);
      if (monday !== weekStart) setWeekStart(monday);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queryWeek]);

  useEffect(() => {
    void load(weekStart);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [weekStart]);

  const switchWeek = (deltaDays: number | "today") => {
    if (deltaDays === "today") {
      const monday = mondayOf(toDateString(new Date()));
      if (monday !== weekStart) setWeekStart(monday);
      else void load(monday);
    } else {
      setWeekStart(shiftDate(weekStart, deltaDays));
    }
  };

  const applyReport = (saved: WeeklyReport) => {
    setReport(saved);
    setSections({
      completed: saved.completed,
      highlights: saved.highlights,
      issues: saved.issues,
      next_plan: saved.next_plan,
    });
  };

  const generate = async () => {
    setSaving(true);
    setReportError(null);
    try {
      applyReport(await weeklyReportGenerate(weekStart));
    } catch (e) {
      setReportError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const save = async () => {
    setSaving(true);
    setReportError(null);
    try {
      const saved = await weeklyReportSave(weekStart, sections);
      setReport(saved);
    } catch (e) {
      setReportError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const reset = async () => {
    setSaving(true);
    setReportError(null);
    try {
      applyReport(await weeklyReportReset(weekStart));
      setResetOpen(false);
    } catch (e) {
      setReportError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const applyNextPlan = async () => {
    setSaving(true);
    setReportError(null);
    try {
      applyReport(await weekReportApplySuggestions(weekStart, "next_plan"));
    } catch (e) {
      setReportError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const totalMinutes = data?.study_sessions.reduce((n, s) => n + s.minutes, 0) ?? 0;
  const focusMinutes = focus?.focus_minutes ?? 0;
  const focusCount = focus?.focus_count ?? 0;
  const focusDays = focus?.days ?? [];
  const focusPeak = focusDays.reduce((n, d) => Math.max(n, d.minutes), 0) || 1;
  const ratePercent =
    planStats?.rate === null || planStats?.rate === undefined
      ? null
      : Math.round(planStats.rate * 100);

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">周报</h2>
        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
          <span className="muted">{prettyWeek(weekStart)}</span>
          <Button variant="ghost" onClick={() => navigate("/history")}>
            查看历史周报
          </Button>
        </div>
      </header>

      <Card>
        <div className="page-header">
          <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
            <Button variant="ghost" onClick={() => switchWeek(-7)}>
              上一周
            </Button>
            <Button variant="ghost" onClick={() => switchWeek("today")}>
              本周
            </Button>
            <Button variant="ghost" onClick={() => switchWeek(7)}>
              下一周
            </Button>
          </div>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            四段式初稿按固定模板拼接，不接大模型
          </span>
        </div>

        <div
          style={{
            display: "flex",
            gap: "var(--space-4)",
            flexWrap: "wrap",
            marginTop: "var(--space-4)",
          }}
        >
          <span className="muted">
            日记 <span className="num">{data?.diaries.length ?? 0}</span> 篇
          </span>
          <span className="muted">
            学习打卡 <span className="num">{data?.study_sessions.length ?? 0}</span> 次 /{" "}
            <span className="num">{totalMinutes}</span> 分钟
          </span>
          <span className="muted">
            专注 <span className="num">{focusCount}</span> 个番茄 /{" "}
            <span className="num">{focusMinutes}</span> 分钟
          </span>
          <span className="muted">
            复习 <span className="num">{data?.review_logs.length ?? 0}</span> 次
          </span>
          <span className="muted">
            完成任务 <span className="num">{data?.completed_milestones.length ?? 0}</span> 项
          </span>
        </div>
      </Card>

      {loading ? (
        <LoadingSkeleton rows={6} />
      ) : error ? (
        <ErrorState message={error} onRetry={() => void load(weekStart)} />
      ) : (
        <div className="section-stack">
          {planStats && (
            <Card>
              <div className="page-header">
                <div>
                  <h3>本周计划</h3>
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    {planStats.total === 0
                      ? "这一周还没有排计划"
                      : `完成 ${planStats.done} / 共 ${planStats.total}`}
                  </span>
                </div>
                <Button variant="ghost" onClick={() => navigate("/plans")}>
                  查看计划
                </Button>
              </div>

              {planStats.total === 0 ? (
                <div style={{ marginTop: "var(--space-3)" }}>
                  <EmptyState
                    title="本周还没有计划"
                    description="到计划页写下要学的东西，完成率与未完成清单会进周报初稿"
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

                  {planStats.items.length > 0 && (
                    <div style={{ marginTop: "var(--space-4)" }}>
                      <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                        未完成 {planStats.items.length} 条，按优先级与截止日期排
                      </p>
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
                      <div
                        style={{
                          marginTop: "var(--space-3)",
                          display: "flex",
                          gap: "var(--space-3)",
                          alignItems: "center",
                          flexWrap: "wrap",
                        }}
                      >
                        <Button variant="ghost" onClick={() => void applyNextPlan()} disabled={saving}>
                          带入下周计划
                        </Button>
                        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                          写进「下周计划」段，你已写的文字保留，建议接在末尾
                        </span>
                      </div>
                    </div>
                  )}
                </>
              )}
            </Card>
          )}

          <Card data-chapter="focus">
            <div className="page-header">
              <div>
                <h3>本周专注</h3>
                <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  番茄钟跑完的轮次，休息不计入专注
                </span>
              </div>
              <Button variant="ghost" onClick={() => navigate("/timer")}>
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
                    <div
                      key={d.date}
                      style={{
                        display: "flex",
                        alignItems: "center",
                        gap: "var(--space-3)",
                        marginBottom: "var(--space-2)",
                      }}
                    >
                      <span className="muted num" style={{ minWidth: "4em" }}>
                        {d.date.slice(5).replace("-", "/")}
                      </span>
                      <div className="progress" style={{ flex: 1 }}>
                        <div
                          className="progress-fill"
                          style={{ width: `${Math.round((d.minutes / focusPeak) * 100)}%` }}
                        />
                      </div>
                      <span className="muted num" style={{ minWidth: "5em", textAlign: "right" }}>
                        {fmtMinutes(d.minutes)} 分钟
                      </span>
                    </div>
                  ))}
                </div>
              </>
            )}
          </Card>

          <Card>
            <div className="page-header">
              <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
                <Button variant="primary" onClick={() => void generate()} disabled={saving}>
                  生成周报初稿
                </Button>
                <Button onClick={() => void save()} disabled={saving}>
                  保存周报
                </Button>
                <Button variant="ghost" onClick={() => setResetOpen(true)} disabled={saving}>
                  重置为初稿
                </Button>
              </div>
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                {report ? `更新于 ${report.updated_at.slice(0, 16).replace("T", " ")}` : "本周尚未生成周报"}
              </span>
            </div>
            <p className="muted" style={{ marginTop: "var(--space-3)", fontSize: "var(--font-size-sm)" }}>
              重新生成只填补空白段落，不覆盖你手动写的内容；需要覆盖时请用「重置为初稿」。
            </p>
            {reportError && (
              <p className="text-danger" style={{ marginTop: "var(--space-2)" }}>
                {reportError}
              </p>
            )}
            <div style={{ marginTop: "var(--space-4)" }}>
              {SECTION_FIELDS.map((field) => (
                <div key={field.key} style={{ marginBottom: "var(--space-4)" }}>
                  <label className="muted" htmlFor={`report-${field.key}`}>
                    {field.label}
                  </label>
                  <textarea
                    id={`report-${field.key}`}
                    className="textarea"
                    rows={field.rows}
                    value={sections[field.key]}
                    onChange={(e) =>
                      setSections((prev) => ({ ...prev, [field.key]: e.target.value }))
                    }
                    placeholder={`填写${field.label}…`}
                    style={{ width: "100%", marginTop: "var(--space-2)" }}
                  />
                </div>
              ))}
            </div>
          </Card>

          {data && (
            <AiInsightCard
              data={data}
              minutes={totalMinutes}
              sections={sections}
              onApply={(key, text) => setSections((prev) => ({ ...prev, [key]: text }))}
            />
          )}

          <Card>
            <div className="page-header">
              <h3>上一周对比</h3>
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                {previousReport ? prettyWeek(previousReport.week_start) : "上一周暂无周报"}
              </span>
            </div>
            <div style={{ marginTop: "var(--space-3)" }}>
              {previousReport ? (
                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "1fr 1fr",
                    gap: "var(--space-4)",
                  }}
                >
                  <div>
                    <h4>本周</h4>
                    {SECTION_FIELDS.map((field) => (
                      <div key={field.key} style={{ marginTop: "var(--space-3)" }}>
                        <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                          {field.label}
                        </p>
                        <p style={{ whiteSpace: "pre-wrap", marginTop: "var(--space-1)" }}>
                          {sections[field.key] || "（空）"}
                        </p>
                      </div>
                    ))}
                  </div>
                  <div>
                    <h4>上一周</h4>
                    {SECTION_FIELDS.map((field) => (
                      <div key={field.key} style={{ marginTop: "var(--space-3)" }}>
                        <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                          {field.label}
                        </p>
                        <p style={{ whiteSpace: "pre-wrap", marginTop: "var(--space-1)" }}>
                          {previousReport[field.key] || "（空）"}
                        </p>
                      </div>
                    ))}
                  </div>
                </div>
              ) : (
                <EmptyState
                  title="暂无上一周周报"
                  description="切换到上一周生成周报后，回到本周即可并排对比"
                />
              )}
            </div>
          </Card>

          <Card>
            <h3>本周日记</h3>
            <div style={{ marginTop: "var(--space-3)" }}>
              {data?.diaries.length === 0 ? (
                <EmptyState title="本周暂无日记" description="到日记页写下本周记录后会显示在这里" />
              ) : (
                data?.diaries.map((d) => (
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
              {data?.study_sessions.length === 0 ? (
                <EmptyState title="本周暂无学习打卡" description="在今日页记录学习时长后会显示在这里" />
              ) : (
                data?.study_sessions.map((s) => (
                  <p key={s.id} style={{ marginBottom: "var(--space-2)" }}>
                    <span className="num">{s.date}</span> · 学习 <span className="num">{s.minutes}</span> 分钟
                  </p>
                ))
              )}
            </div>
          </Card>

          <Card>
            <h3>复习记录</h3>
            <div style={{ marginTop: "var(--space-3)" }}>
              {data?.review_logs.length === 0 ? (
                <EmptyState title="本周暂无复习记录" description="完成到期复习后会显示在这里" />
              ) : (
                data?.review_logs.map((r) => (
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
              {data?.completed_milestones.length === 0 ? (
                <EmptyState title="本周暂无完成任务" description="在路径页完成里程碑后会显示在这里" />
              ) : (
                data?.completed_milestones.map((m) => (
                  <p key={m.id} style={{ marginBottom: "var(--space-2)" }}>
                    <span className="num">{m.done_at.slice(0, 16).replace("T", " ")}</span> · 完成【
                    {m.path_title}】里程碑：{m.title}
                  </p>
                ))
              )}
            </div>
          </Card>
        </div>
      )}

      <Dialog
        open={resetOpen}
        title="重置周报初稿"
        onClose={() => setResetOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setResetOpen(false)}>
              取消重置
            </Button>
            <Button variant="danger" onClick={() => void reset()} disabled={saving}>
              确认重置
            </Button>
          </>
        }
      >
        <p>会用当前数据重新生成四段内容，并覆盖你手动写的内容。</p>
      </Dialog>
    </div>
  );
}
