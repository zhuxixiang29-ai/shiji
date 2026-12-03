import { useCallback, useEffect, useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { FileUp, Plus } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { PlanRow, nextStatus } from "../components/plan/PlanRow";
import { CountUp } from "../components/ui/CountUp";
import { PlanFormDialog } from "../components/plan/PlanFormDialog";
import {
  PLAN_PRIORITY_LABEL,
  Plan,
  PlanFilter,
  PlanInput,
  PlanStats,
  planCreate,
  planDelete,
  planList,
  planSetStatus,
  planStats,
  planUpdate,
} from "../lib/ipc";
import { weekGroupLabel } from "../lib/date";

const FILTERS: { key: PlanFilter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "today", label: "今日" },
  { key: "week", label: "本周" },
  { key: "overdue", label: "逾期" },
  { key: "done", label: "已完成" },
];

/** 计划中心：按周分组浏览，行内改状态，对话框增改。 */
export default function PlansPage() {
  const location = useLocation();
  const navigate = useNavigate();
  const [filter, setFilter] = useState<PlanFilter>("all");
  const [priority, setPriority] = useState<number | null>(null);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [plans, setPlans] = useState<Plan[]>([]);
  const [stats, setStats] = useState<PlanStats | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<Plan | null>(null);
  const [pendingDelete, setPendingDelete] = useState<Plan | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [list, s] = await Promise.all([
        planList({
          filter,
          priority,
          from: from || null,
          to: to || null,
        }),
        planStats(),
      ]);
      setPlans(list);
      setStats(s);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [filter, priority, from, to]);

  useEffect(() => {
    void load();
  }, [load]);

  // 周分组：按周次升序，组内保持后端排序（未完成 → 优先级 → 截止日期）
  const groups = useMemo(() => {
    const map = new Map<string, Plan[]>();
    for (const p of plans) {
      const list = map.get(p.week_start);
      if (list) list.push(p);
      else map.set(p.week_start, [p]);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [plans]);

  const submit = async (value: PlanInput) => {
    setBusy(true);
    try {
      if (editing) await planUpdate({ ...value, id: editing.id });
      else await planCreate(value);
      setFormOpen(false);
      setEditing(null);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const setStatus = async (plan: Plan, status: Plan["status"]) => {
    setBusy(true);
    try {
      await planSetStatus(plan.id, status);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const confirmDelete = async () => {
    if (!pendingDelete) return;
    setBusy(true);
    try {
      await planDelete(pendingDelete.id);
      setPendingDelete(null);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const openCreate = () => {
    setEditing(null);
    setFormOpen(true);
  };

  // 首页空态「新建计划」带 ?new=1 进来，直接开对话框
  useEffect(() => {
    if (new URLSearchParams(location.search).get("new") === "1") openCreate();
  }, [location.search]);

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">计划</h2>
        <span className="muted">按周分组，行内可改状态</span>
      </header>

      <div className="metric-grid">
        {[
          { label: "待办", value: stats?.todo ?? 0 },
          { label: "进行中", value: stats?.doing ?? 0 },
          { label: "本周待完成", value: stats?.week_pending ?? 0 },
          { label: "已逾期", value: stats?.overdue ?? 0 },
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

      <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
        {FILTERS.map((f) => (
          <Button
            key={f.key}
            variant={filter === f.key ? "primary" : "default"}
            onClick={() => setFilter(f.key)}
            aria-pressed={filter === f.key}
          >
            {f.label}
          </Button>
        ))}
        <div style={{ marginLeft: "auto", display: "flex", gap: "var(--space-2)" }}>
          <Button variant="ghost" onClick={() => navigate("/plans/import")}>
            <FileUp size={16} aria-hidden />
            批量导入
          </Button>
          <Button variant="primary" onClick={openCreate}>
            <Plus size={16} aria-hidden />
            新建计划
          </Button>
        </div>
      </div>

      <div style={{ display: "flex", gap: "var(--space-3)", flexWrap: "wrap" }}>
        <label style={{ display: "flex", alignItems: "center", gap: "var(--space-2)", flexShrink: 0 }}>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)", whiteSpace: "nowrap" }}>
            优先级
          </span>
          <select
            className="select"
            value={priority ?? ""}
            onChange={(e) => setPriority(e.target.value ? Number(e.target.value) : null)}
          >
            <option value="">全部</option>
            {[1, 2, 3].map((p) => (
              <option key={p} value={p}>
                {PLAN_PRIORITY_LABEL[p]}
              </option>
            ))}
          </select>
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "var(--space-2)", flexShrink: 0 }}>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)", whiteSpace: "nowrap" }}>
            日期从
          </span>
          <input
            className="input"
            type="date"
            style={{ width: "auto" }}
            value={from}
            onChange={(e) => setFrom(e.target.value)}
            aria-label="日期范围开始"
          />
        </label>
        <label style={{ display: "flex", alignItems: "center", gap: "var(--space-2)", flexShrink: 0 }}>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            到
          </span>
          <input
            className="input"
            type="date"
            style={{ width: "auto" }}
            value={to}
            onChange={(e) => setTo(e.target.value)}
            aria-label="日期范围结束"
          />
        </label>
        {(from || to || priority !== null) && (
          <Button
            variant="ghost"
            onClick={() => {
              setFrom("");
              setTo("");
              setPriority(null);
            }}
          >
            清空筛选
          </Button>
        )}
      </div>

      {error && <ErrorState message={error} onRetry={() => void load()} />}

      {loading ? (
        <LoadingSkeleton rows={3} />
      ) : plans.length === 0 ? (
        <EmptyState
          title={filter === "all" ? "还没有计划" : "这个筛选下没有计划"}
          description="把要学的东西写进计划，首页的今日计划会跟着变"
          action={
            <Button variant="primary" onClick={openCreate}>
              <Plus size={16} aria-hidden />
              新建计划
            </Button>
          }
        />
      ) : (
        groups.map(([weekStart, items]) => (
          <section className="section-stack" key={weekStart} aria-label={weekGroupLabel(weekStart)}>
            <div className="page-header">
              <h3>{weekGroupLabel(weekStart)}</h3>
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                <span className="num">{items.length}</span> 条
              </span>
            </div>
            {items.map((p, i) => (
              <PlanRow
                key={p.id}
                index={i}
                plan={p}
                busy={busy}
                onToggleDone={(plan) =>
                  void setStatus(plan, plan.status === "done" ? "todo" : "done")
                }
                onCycleStatus={(plan) => void setStatus(plan, nextStatus(plan.status))}
                onEdit={(plan) => {
                  setEditing(plan);
                  setFormOpen(true);
                }}
                onDelete={setPendingDelete}
              />
            ))}
          </section>
        ))
      )}

      <PlanFormDialog
        open={formOpen}
        initial={editing}
        busy={busy}
        onClose={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={(value) => void submit(value)}
      />

      <Dialog
        open={!!pendingDelete}
        title="删除计划"
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              保留计划
            </Button>
            <Button variant="danger" onClick={() => void confirmDelete()} disabled={busy}>
              删除进回收站
            </Button>
          </>
        }
      >
        <p className="muted">
          删除后这条计划不再出现在列表与今日计划里，可在设置页「回收站」30
          天内恢复。
        </p>
      </Dialog>
    </div>
  );
}
