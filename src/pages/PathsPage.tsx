import { useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { usePathStore } from "../store/path";
import { PathFilterTabs } from "../components/paths/PathFilterTabs";
import { PathList } from "../components/paths/PathList";
import { MilestoneTimeline } from "../components/paths/MilestoneTimeline";
import { NextActionEditor } from "../components/paths/NextActionEditor";
import { PathFormDialog } from "../components/paths/PathFormDialog";
import { ProgressBar } from "../components/ui/ProgressBar";
import { Button } from "../components/ui/Button";
import { EmptyState } from "../components/ui/EmptyState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { ErrorState } from "../components/ui/ErrorState";
import { Card } from "../components/ui/Card";
import { milestoneCreate, milestoneDelete, Milestone, PathStatus } from "../lib/ipc";

/**
 * 学习路径与进度页：左路径列表（status 筛选）→ 右详情（里程碑时间线 + 进度 + 下一步编辑）。
 */
export default function PathsPage() {
  const store = usePathStore();
  const [filter, setFilter] = useState<PathStatus | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [newMilestone, setNewMilestone] = useState("");
  const [dueDate, setDueDate] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    store.load(filter).then(() => {
      const state = usePathStore.getState();
      if (state.paths.length > 0 && !state.current) {
        state.loadDetail(state.paths[0].id);
      }
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filter]);

  const detail = store.current;
  const doneCount = detail?.milestones.filter((m) => m.done).length ?? 0;
  const total = detail?.milestones.length ?? 0;
  const progress = total === 0 ? 0 : Math.round((doneCount / total) * 100);
  const nextMilestone: Milestone | undefined = detail?.milestones.find((m) => !m.done);

  const addMilestone = async () => {
    if (!detail || !newMilestone.trim()) return;
    setBusy(true);
    try {
      await milestoneCreate({
        path_id: detail.path.id,
        title: newMilestone.trim(),
        due_date: dueDate || null,
      });
      setNewMilestone("");
      setDueDate("");
      await store.loadDetail(detail.path.id);
      await store.loadNextActions();
    } finally {
      setBusy(false);
    }
  };

  const removeMilestone = async (id: number) => {
    if (!detail) return;
    await milestoneDelete(id);
    await store.loadDetail(detail.path.id);
    await store.loadNextActions();
  };

  const refresh = () => {
    store.load(filter);
    if (detail) store.loadDetail(detail.path.id);
  };

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">学习路径</h2>
        <Button variant="primary" onClick={() => setDialogOpen(true)}>
          <Plus size={16} aria-hidden />
          新建路径
        </Button>
      </header>

      <PathFilterTabs value={filter} onChange={setFilter} />

      <div
        style={{ display: "grid", gridTemplateColumns: "minmax(240px, 1fr) 2fr", gap: "var(--space-5)" }}
      >
        <div>
          {store.loading ? (
            <LoadingSkeleton rows={3} />
          ) : store.error ? (
            <ErrorState message={store.error} onRetry={refresh} />
          ) : store.paths.length === 0 ? (
            <EmptyState title="没有路径" description="调整筛选条件，或新建一条学习路径" />
          ) : (
            <PathList
              paths={store.paths}
              selectedId={detail?.path.id ?? null}
              onSelect={(id) => store.loadDetail(id)}
            />
          )}
        </div>

        <div className="section-stack">
          {!detail ? (
            <EmptyState title="选择路径" description="从左侧选一条路径，查看里程碑与进度" />
          ) : (
            <>
              <Card>
                <div className="page-header">
                  <h3>{detail.path.title}</h3>
                  <span className="badge muted">{detail.path.status}</span>
                </div>
                <div style={{ marginTop: "var(--space-3)" }}>
                  <ProgressBar value={progress} label={`进度 ${doneCount} / ${total}`} />
                </div>
                {nextMilestone && (
                  <div style={{ marginTop: "var(--space-3)" }}>
                    <NextActionEditor key={nextMilestone.id} milestone={nextMilestone} />
                  </div>
                )}
              </Card>

              <Card>
                <h3>里程碑</h3>
                {total === 0 ? (
                  <p className="muted" style={{ marginTop: "var(--space-2)" }}>
                    还没有里程碑，添加一个开始推进
                  </p>
                ) : (
                  <div style={{ marginTop: "var(--space-3)" }}>
                    <MilestoneTimeline
                      milestones={detail.milestones}
                      onToggle={(id, done) => store.toggleMilestone(id, done)}
                      onDelete={removeMilestone}
                    />
                  </div>
                )}
                <div
                  style={{
                    marginTop: "var(--space-4)",
                    display: "flex",
                    gap: "var(--space-2)",
                  }}
                >
                  <input
                    className="input"
                    value={newMilestone}
                    onChange={(e) => setNewMilestone(e.target.value)}
                    placeholder="新里程碑的标题"
                    aria-label="新里程碑标题"
                  />
                  <input
                    className="input"
                    type="date"
                    value={dueDate}
                    onChange={(e) => setDueDate(e.target.value)}
                    aria-label="截止日期"
                    style={{ maxWidth: "180px" }}
                  />
                  <Button onClick={addMilestone} disabled={busy}>
                    添加里程碑
                  </Button>
                </div>
              </Card>
            </>
          )}
        </div>
      </div>

      <PathFormDialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        onCreated={() => store.load(filter)}
      />
    </div>
  );
}
