import { useCallback, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { diaryList, Diary, weeklyReportList, WeeklyReport } from "../lib/ipc";
import { prettyDate, prettyWeek } from "../lib/date";

type Tab = "diary" | "weekly";
const TAGS = ["学习", "工作", "生活"];

/** 历史列表页：按关键词、日期/周、标签检索日记与周报。 */
export default function HistoryPage() {
  const navigate = useNavigate();
  const [tab, setTab] = useState<Tab>("diary");

  const [diaryKeyword, setDiaryKeyword] = useState("");
  const [diaryTag, setDiaryTag] = useState("");
  const [diaryStart, setDiaryStart] = useState("");
  const [diaryEnd, setDiaryEnd] = useState("");
  const [diaries, setDiaries] = useState<Diary[]>([]);

  const [weekKeyword, setWeekKeyword] = useState("");
  const [weekStart, setWeekStart] = useState("");
  const [weekEnd, setWeekEnd] = useState("");
  const [reports, setReports] = useState<WeeklyReport[]>([]);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const searchDiaries = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setDiaries(
        await diaryList({
          keyword: diaryKeyword,
          tag: diaryTag || null,
          start_date: diaryStart || null,
          end_date: diaryEnd || null,
        }),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [diaryKeyword, diaryTag, diaryStart, diaryEnd]);

  const searchReports = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const all = await weeklyReportList(weekKeyword);
      setReports(
        all.filter(
          (r) => (!weekStart || r.week_start >= weekStart) && (!weekEnd || r.week_start <= weekEnd),
        ),
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [weekKeyword, weekStart, weekEnd]);

  const switchTab = (next: Tab) => {
    setTab(next);
    setError(null);
    if (next === "diary") void searchDiaries();
    else void searchReports();
  };

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">历史</h2>
        <span className="muted">日记与周报都只保存在本机</span>
      </header>

      <div style={{ display: "flex", gap: "var(--space-2)" }}>
        <Button
          variant={tab === "diary" ? "primary" : "ghost"}
          onClick={() => switchTab("diary")}
        >
          查看日记
        </Button>
        <Button
          variant={tab === "weekly" ? "primary" : "ghost"}
          onClick={() => switchTab("weekly")}
        >
          查看周报
        </Button>
      </div>

      {tab === "diary" ? (
        <Card>
          <h3>检索日记</h3>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(4, minmax(0, 1fr))",
              gap: "var(--space-3)",
              marginTop: "var(--space-3)",
            }}
          >
            <input
              className="input"
              value={diaryKeyword}
              onChange={(e) => setDiaryKeyword(e.target.value)}
              placeholder="正文关键词"
              aria-label="日记正文关键词"
            />
            <select
              className="input"
              value={diaryTag}
              onChange={(e) => setDiaryTag(e.target.value)}
              aria-label="日记标签"
            >
              <option value="">全部标签</option>
              {TAGS.map((t) => (
                <option key={t} value={t}>
                  {t}
                </option>
              ))}
            </select>
            <input
              className="input"
              type="date"
              value={diaryStart}
              onChange={(e) => setDiaryStart(e.target.value)}
              aria-label="起始日期"
            />
            <input
              className="input"
              type="date"
              value={diaryEnd}
              onChange={(e) => setDiaryEnd(e.target.value)}
              aria-label="结束日期"
            />
          </div>
          <div style={{ marginTop: "var(--space-3)" }}>
            <Button variant="primary" onClick={() => void searchDiaries()}>
              查询日记
            </Button>
          </div>
        </Card>
      ) : (
        <Card>
          <h3>检索周报</h3>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(3, minmax(0, 1fr))",
              gap: "var(--space-3)",
              marginTop: "var(--space-3)",
            }}
          >
            <input
              className="input"
              value={weekKeyword}
              onChange={(e) => setWeekKeyword(e.target.value)}
              placeholder="四段内容关键词"
              aria-label="周报关键词"
            />
            <input
              className="input"
              type="date"
              value={weekStart}
              onChange={(e) => setWeekStart(e.target.value)}
              aria-label="起始周"
            />
            <input
              className="input"
              type="date"
              value={weekEnd}
              onChange={(e) => setWeekEnd(e.target.value)}
              aria-label="结束周"
            />
          </div>
          <div style={{ marginTop: "var(--space-3)" }}>
            <Button variant="primary" onClick={() => void searchReports()}>
              查询周报
            </Button>
          </div>
        </Card>
      )}

      {loading ? (
        <LoadingSkeleton rows={5} />
      ) : error ? (
        <ErrorState message={error} onRetry={() => void (tab === "diary" ? searchDiaries() : searchReports())} />
      ) : tab === "diary" ? (
        diaries.length === 0 ? (
          <EmptyState title="没有匹配的日记" description="调整关键词、标签或日期范围后再查" />
        ) : (
          <div className="section-stack">
            {diaries.map((d) => (
              <Card key={d.id}>
                <div className="page-header">
                  <h3>{prettyDate(d.date)}</h3>
                  {d.tags.length > 0 && (
                    <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                      {d.tags.join(" / ")}
                    </span>
                  )}
                </div>
                <p style={{ whiteSpace: "pre-wrap", marginTop: "var(--space-2)" }}>
                  {d.content.length > 160 ? `${d.content.slice(0, 160)}…` : d.content}
                </p>
                <div style={{ marginTop: "var(--space-3)" }}>
                  <Button variant="ghost" onClick={() => navigate(`/diary?date=${d.date}`)}>
                    查看日记
                  </Button>
                </div>
              </Card>
            ))}
          </div>
        )
      ) : reports.length === 0 ? (
        <EmptyState title="没有匹配的周报" description="调整关键词或周范围后再查" />
      ) : (
        <div className="section-stack">
          {reports.map((r) => (
            <Card key={r.week_start}>
              <div className="page-header">
                <h3>{prettyWeek(r.week_start)}</h3>
                <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  {r.status === "submitted" ? "已提交 · " : "草稿 · "}
                  更新于 {r.updated_at.slice(0, 16).replace("T", " ")}
                </span>
              </div>
              <p style={{ marginTop: "var(--space-2)", whiteSpace: "pre-wrap" }}>
                {r.completed.length > 160 ? `${r.completed.slice(0, 160)}…` : r.completed}
              </p>
              <div style={{ marginTop: "var(--space-3)" }}>
                <Button variant="ghost" onClick={() => navigate(`/weekly?week=${r.week_start}`)}>
                  查看周报
                </Button>
              </div>
            </Card>
          ))}
        </div>
      )}
    </div>
  );
}
