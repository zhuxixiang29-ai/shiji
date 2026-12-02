import { useCallback, useEffect, useState } from "react";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { mondayOf, prettyDate, prettyWeek, shiftDate, toDateString } from "../lib/date";
import { weeklyData, WeeklyData } from "../lib/ipc";

/** 周报页：第 2 步只做本周数据罗列，不做智能提炼。 */
export default function WeeklyPage() {
  const [weekStart, setWeekStart] = useState(() => mondayOf(toDateString(new Date())));
  const [data, setData] = useState<WeeklyData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async (target: string) => {
    setLoading(true);
    setError(null);
    try {
      const next = await weeklyData(target);
      setData(next);
      setWeekStart(next.week_start);
    } catch (e) {
      setData(null);
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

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

  const totalMinutes = data?.study_sessions.reduce((n, s) => n + s.minutes, 0) ?? 0;

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">周报</h2>
        <span className="muted">{prettyWeek(weekStart)}</span>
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
            第 2 步：只罗列数据，周报初稿将在下一步生成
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
    </div>
  );
}
