import { useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { useSkillStore } from "../store/skill";
import { SkillRadarChart } from "../components/skills/SkillRadarChart";
import { SkillTree } from "../components/skills/SkillTree";
import { LevelSelector } from "../components/skills/LevelSelector";
import { SkillFormDialog } from "../components/skills/SkillFormDialog";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { EmptyState } from "../components/ui/EmptyState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { ErrorState } from "../components/ui/ErrorState";
import { skillDelete, skillUpdate } from "../lib/ipc";
import { SyncConflictDialog } from "../components/settings/SyncConflictDialog";
import { vaultSyncSkillLevel, PendingConflict } from "../lib/vaultSync";

/**
 * 技能树与雷达图页：上方雷达（按 radar_group 聚合）→ 下方技能树 → 右侧详情编辑。
 * 树节点选中与雷达轴双向高亮。
 */
export default function SkillsPage() {
  const store = useSkillStore();
  const [collapsed, setCollapsed] = useState<Set<number>>(new Set());
  const [activeGroup, setActiveGroup] = useState<string | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);
  const [parentForNew, setParentForNew] = useState<number | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [conflict, setConflict] = useState<PendingConflict | null>(null);

  useEffect(() => {
    store.load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selected = store.skills.find((s) => s.id === store.selectedId) ?? null;

  useEffect(() => {
    setRenameValue(selected?.name ?? "");
  }, [selected?.id, selected?.name]);

  const toggle = (id: number) =>
    setCollapsed((prev) => {
      const next = new Set(prev);
      next.has(id) ? next.delete(id) : next.add(id);
      return next;
    });

  const selectNode = (id: number) => {
    store.select(id);
    const s = store.skills.find((x) => x.id === id);
    setActiveGroup(s?.radar_group ?? null);
  };

  const changeLevel = async (level: number) => {
    if (!selected) return;
    await store.setLevel(selected.id, level);
    // 平台改 pg_level 后同步 vault frontmatter（阶段 5）
    const c = await vaultSyncSkillLevel(selected.id, level);
    if (c) setConflict(c);
  };

  const rename = async () => {
    if (!selected || !renameValue.trim()) return;
    await skillUpdate({ id: selected.id, name: renameValue.trim() });
    store.load();
  };

  const remove = async () => {
    if (!selected) return;
    await skillDelete(selected.id);
    store.select(null);
    store.load();
  };

  const refresh = () => store.load();

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">技能树</h2>
        <Button
          variant="primary"
          onClick={() => {
            setParentForNew(null);
            setDialogOpen(true);
          }}
        >
          <Plus size={16} aria-hidden />
          新建技能
        </Button>
      </header>

      {store.loading ? (
        <LoadingSkeleton rows={4} />
      ) : store.error ? (
        <ErrorState message={store.error} onRetry={refresh} />
      ) : store.skills.length === 0 ? (
        <EmptyState
          title="还没有技能"
          description="建立技能分组后，雷达图会按分组展示等级均值"
          action={
            <Button
              variant="primary"
              onClick={() => {
                setParentForNew(null);
                setDialogOpen(true);
              }}
            >
              新建第一个技能
            </Button>
          }
        />
      ) : (
        <>
          <SkillRadarChart
            axes={store.radar}
            activeGroup={activeGroup}
            onAxisClick={(g) => setActiveGroup((cur) => (cur === g ? null : g))}
          />

          <div
            style={{
              display: "grid",
              gridTemplateColumns: "2fr minmax(260px, 1fr)",
              gap: "var(--space-5)",
            }}
          >
            <Card>
              <h3 style={{ marginBottom: "var(--space-3)" }}>技能树</h3>
              <SkillTree
                skills={store.skills}
                collapsed={collapsed}
                selectedId={store.selectedId}
                activeGroup={activeGroup}
                onToggle={toggle}
                onSelect={selectNode}
                onAddChild={(id) => {
                  setParentForNew(id);
                  setDialogOpen(true);
                }}
              />
            </Card>

            <Card>
              <h3>技能详情</h3>
              {!selected ? (
                <p className="muted" style={{ marginTop: "var(--space-2)" }}>
                  从左侧选择一个技能进行编辑
                </p>
              ) : (
                <div className="section-stack" style={{ marginTop: "var(--space-3)" }}>
                  <label>
                    <div style={{ marginBottom: "var(--space-1)" }}>名称</div>
                    <input
                      className="input"
                      value={renameValue}
                      onChange={(e) => setRenameValue(e.target.value)}
                      aria-label="技能名称"
                    />
                  </label>
                  <div>
                    <div style={{ marginBottom: "var(--space-1)" }}>等级</div>
                    <LevelSelector value={selected.level} onChange={changeLevel} />
                  </div>
                  <div>
                    <div style={{ marginBottom: "var(--space-1)" }}>雷达分组</div>
                    <span className="badge muted">{selected.radar_group ?? "未分组"}</span>
                  </div>
                  <div style={{ display: "flex", gap: "var(--space-2)" }}>
                    <Button onClick={rename}>保存名称</Button>
                    <Button variant="danger" onClick={remove}>
                      <Trash2 size={14} aria-hidden />
                      删除技能
                    </Button>
                  </div>
                </div>
              )}
            </Card>
          </div>
        </>
      )}

      <SkillFormDialog
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        onCreated={refresh}
        parentId={parentForNew}
        parentName={
          parentForNew
            ? store.skills.find((s) => s.id === parentForNew)?.name
            : undefined
        }
      />

      <SyncConflictDialog
        conflict={conflict}
        onResolved={() => {
          setConflict(null);
          store.load();
        }}
        onCancel={() => setConflict(null)}
      />
    </div>
  );
}
