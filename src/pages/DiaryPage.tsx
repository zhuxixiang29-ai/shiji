import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { DiaryEntryEditor } from "../components/diary/DiaryEntryEditor";
import { diaryCreate, diaryDelete, diaryList, Diary } from "../lib/ipc";
import { prettyDate, shiftDate, toDateString } from "../lib/date";

const SECTIONS = ["学习", "工作", "生活"] as const;
type Section = (typeof SECTIONS)[number];

/** 日记编辑页：一天多条，按学习 / 工作 / 生活分区，每条独立自动保存。 */
export default function DiaryPage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const queryDate = searchParams.get("date");
  const [date, setDate] = useState(() =>
    queryDate && /^\d{4}-\d{2}-\d{2}$/.test(queryDate) ? queryDate : toDateString(new Date()),
  );
  const [entries, setEntries] = useState<Diary[]>([]);
  const [loading, setLoading] = useState(true);
  const [creating, setCreating] = useState<Section | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<Diary | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async (target: string) => {
    setLoading(true);
    setError(null);
    try {
      setEntries(await diaryList({ start_date: target, end_date: target }));
    } catch (e) {
      setEntries([]);
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(date);
  }, [date, load]);

  useEffect(() => {
    if (queryDate && /^\d{4}-\d{2}-\d{2}$/.test(queryDate) && queryDate !== date) {
      setDate(queryDate);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queryDate]);

  const grouped = useMemo(() => {
    const map: Record<Section, Diary[]> = { 学习: [], 工作: [], 生活: [] };
    for (const entry of entries) {
      const tag = SECTIONS.find((s) => entry.tags.includes(s)) ?? "生活";
      map[tag].push(entry);
    }
    return map;
  }, [entries]);

  const createEntry = async (tag: Section) => {
    setCreating(tag);
    setError(null);
    try {
      const created = await diaryCreate(date, "", [tag]);
      setEntries((prev) => [created, ...prev]);
    } catch (e) {
      setError(String(e));
    } finally {
      setCreating(null);
    }
  };

  const confirmDelete = async () => {
    if (!deleteTarget) return;
    setError(null);
    try {
      await diaryDelete(deleteTarget.id);
      setEntries((prev) => prev.filter((e) => e.id !== deleteTarget.id));
      setDeleteTarget(null);
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">日记</h2>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "var(--space-3)",
            flexWrap: "wrap",
          }}
        >
          <span className="muted">{prettyDate(date)}</span>
          <Button variant="ghost" onClick={() => setDate(shiftDate(date, -1))}>
            上一天
          </Button>
          <Button variant="ghost" onClick={() => setDate(toDateString(new Date()))}>
            回到今天
          </Button>
          <Button variant="ghost" onClick={() => setDate(shiftDate(date, 1))}>
            下一天
          </Button>
          <Button variant="ghost" onClick={() => navigate("/history")}>
            查看历史日记
          </Button>
        </div>
      </header>

      <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
        同一天可写多条，按学习 / 工作 / 生活分开保存；周报会纳入全部条目。
      </p>

      {error && (
        <div style={{ marginTop: "var(--space-3)" }}>
          <ErrorState message={error} onRetry={() => void load(date)} />
        </div>
      )}
      {loading ? (
        <LoadingSkeleton rows={6} />
      ) : (
        <div className="section-stack">
          {SECTIONS.map((tag) => (
            <Card key={tag}>
              <div className="page-header">
                <h3>{tag}</h3>
                <Button
                  variant="primary"
                  onClick={() => void createEntry(tag)}
                  disabled={creating === tag}
                >
                  新增{tag}条目
                </Button>
              </div>
              <div style={{ marginTop: "var(--space-3)" }}>
                {grouped[tag].length === 0 ? (
                  <EmptyState
                    title={`这一天还没有${tag}条目`}
                    description="点「新增条目」写下一条，内容按日期归档"
                  />
                ) : (
                  grouped[tag].map((entry) => (
                    <DiaryEntryEditor
                      key={entry.id}
                      entry={entry}
                      tag={tag}
                      onDelete={() => setDeleteTarget(entry)}
                    />
                  ))
                )}
              </div>
            </Card>
          ))}
        </div>
      )}

      <Dialog
        open={deleteTarget !== null}
        title="删除日记条目"
        onClose={() => setDeleteTarget(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setDeleteTarget(null)}>
              取消删除
            </Button>
            <Button variant="danger" onClick={() => void confirmDelete()}>
              确认删除
            </Button>
          </>
        }
      >
        <p>删除后这条日记无法恢复。</p>
      </Dialog>
    </div>
  );
}
