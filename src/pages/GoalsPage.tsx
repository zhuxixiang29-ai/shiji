import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Plus, Target, Trash2 } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { ProgressBar } from "../components/ui/ProgressBar";
import { GoalFormDialog } from "../components/goals/GoalFormDialog";
import { GoalDetailPanel } from "../components/goals/GoalDetailPanel";
import { MetricDialog } from "../components/goals/MetricDialog";
import { AttachPlansDialog } from "../components/goals/AttachPlansDialog";
import { DomainManagerDialog } from "../components/goals/DomainManagerDialog";
import { PathFormDialog } from "../components/paths/PathFormDialog";
import {
  Domain,
  GOAL_PERIOD_LABEL,
  GOAL_STATUS_LABEL,
  Goal,
  GoalDetail,
  GoalInput,
  GoalMetric,
  GoalPeriod,
  GoalStatus,
  MetricInput,
  Plan,
  domainList,
  goalDelete,
  goalGet,
  goalList,
  goalMetricDelete,
  goalMetricSave,
  goalSave,
  goalSetProgress,
  goalSetStatus,
  milestoneDelete,
  milestoneToggle,
  planUnlinked,
} from "../lib/ipc";

const PERIOD_TABS: (GoalPeriod | "all")[] = ["all", "year", "quarter", "month", "week"];
const STATUS_TABS: { key: "open" | "closed" | "all"; label: string }[] = [
  { key: "open", label: "在办" },
  { key: "closed", label: "已收尾" },
  { key: "all", label: "全部" },
];

/**
 * 目标页（原「路径」页升级，0.10.0）。
 *
 * 一页回答三件事：这一期定了什么目标、每个目标推到哪、具体靠哪些项目和任务推。
 * 左侧按周期筛目标，右侧是选中目标的全部上下文；项目（Path）与里程碑在原位展开，
 * 不再单独占一个页面。
 */
export default function GoalsPage() {
  const navigate = useNavigate();

  const [period, setPeriod] = useState<GoalPeriod | "all">("all");
  const [statusTab, setStatusTab] = useState<"open" | "closed" | "all">("open");
  const [domainId, setDomainId] = useState<number | null>(null);

  const [domains, setDomains] = useState<Domain[]>([]);
  const [goals, setGoals] = useState<Goal[]>([]);
  const [current, setCurrent] = useState<GoalDetail | null>(null);
  const [unlinked, setUnlinked] = useState<{ total: number; plans: Plan[] }>({ total: 0, plans: [] });

  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const [goalFormOpen, setGoalFormOpen] = useState(false);
  const [editing, setEditing] = useState<Goal | null>(null);
  const [metricOpen, setMetricOpen] = useState(false);
  const [editingMetric, setEditingMetric] = useState<GoalMetric | null>(null);
  const [projectOpen, setProjectOpen] = useState(false);
  const [attachOpen, setAttachOpen] = useState(false);
  const [domainOpen, setDomainOpen] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<Goal | null>(null);

  const loadDomains = useCallback(async () => {
    try {
      setDomains(await domainList());
    } catch {
      setDomains([]);
    }
  }, []);

  const loadUnlinked = useCallback(async () => {
    try {
      setUnlinked(await planUnlinked(50));
    } catch {
      setUnlinked({ total: 0, plans: [] });
    }
  }, []);

  const loadList = useCallback(async () => {
    const list = await goalList({ period, status: statusTab, domainId });
    setGoals(list);
    return list;
  }, [period, statusTab, domainId]);

  const loadDetail = useCallback(async (id: number) => {
    setCurrent(await goalGet(id));
  }, []);

  /**
   * 从全局搜索点进来（?goal=<id>）：先清掉筛选，再让 reload 优先选中这一条。
   * 不清筛选的话，搜到的目标可能正好被「进行中 / 某个领域」滤掉，
   * 用户点进来会看到一个不相干的页面。
   */
  const [params] = useSearchParams();
  const deepGoal = Number(params.get("goal")) || null;
  const pendingGoal = useRef<number | null>(deepGoal);
  const deepApplied = useRef(false);
  useEffect(() => {
    if (!deepGoal || deepApplied.current) return;
    deepApplied.current = true;
    pendingGoal.current = deepGoal;
    setPeriod("all");
    setStatusTab("all");
    setDomainId(null);
  }, [deepGoal]);

  const reload = useCallback(
    async (keepId?: number) => {
      setError(null);
      try {
        const list = await loadList();
        const want = keepId ?? pendingGoal.current ?? current?.goal.id ?? list[0]?.id;
        pendingGoal.current = null;
        if (want && list.some((g) => g.id === want)) await loadDetail(want);
        else if (list.length > 0) await loadDetail(list[0].id);
        else setCurrent(null);
        await Promise.all([loadDomains(), loadUnlinked()]);
      } catch (e) {
        setError(String(e));
      }
    },
    [loadList, loadDetail, loadDomains, loadUnlinked, current?.goal.id]
  );

  useEffect(() => {
    setLoading(true);
    void reload().finally(() => setLoading(false));
    // 只在筛选条件变化时整页重载
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [period, statusTab, domainId]);

  /** 详情里改完东西：列表与详情一起刷，保持左卡数字与右侧一致 */
  const refreshCurrent = useCallback(async () => {
    if (!current) return;
    await reload(current.goal.id);
  }, [current, reload]);

  const submitGoal = async (value: GoalInput) => {
    setBusy(true);
    try {
      const saved = await goalSave(value);
      setGoalFormOpen(false);
      setEditing(null);
      await reload(saved.id);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const submitMetric = async (value: MetricInput) => {
    setBusy(true);
    try {
      await goalMetricSave(value);
      setMetricOpen(false);
      setEditingMetric(null);
      await refreshCurrent();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const removeMetric = async (id: number) => {
    setBusy(true);
    try {
      await goalMetricDelete(id);
      setMetricOpen(false);
      setEditingMetric(null);
      await refreshCurrent();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const changeStatus = async (status: GoalStatus) => {
    if (!current) return;
    setBusy(true);
    try {
      await goalSetStatus(current.goal.id, status);
      await refreshCurrent();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const changeProgress = async (progress: number) => {
    if (!current) return;
    setBusy(true);
    try {
      await goalSetProgress(current.goal.id, progress);
      await refreshCurrent();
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
      await goalDelete(pendingDelete.id);
      setPendingDelete(null);
      setCurrent(null);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const milestoneToggleAndRefresh = async (id: number, done: boolean) => {
    await milestoneToggle(id, done);
    await refreshCurrent();
  };

  const milestoneDeleteAndRefresh = async (id: number) => {
    await milestoneDelete(id);
    await refreshCurrent();
  };

  const totalActive = useMemo(
    () => goals.filter((g) => g.status === "active" || g.status === "idea" || g.status === "paused").length,
    [goals]
  );

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">目标</h2>
        <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
          <Button variant="ghost" onClick={() => setDomainOpen(true)}>
            管理领域
          </Button>
          <Button variant="ghost" onClick={() => setAttachOpen(true)}>
            <Target size={16} aria-hidden />
            未挂目标的计划
            {unlinked.total > 0 && <span className="num">（{unlinked.total}）</span>}
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              setEditing(null);
              setGoalFormOpen(true);
            }}
          >
            <Plus size={16} aria-hidden />
            新建目标
          </Button>
        </div>
      </header>

      {/* 周期：年度 / 季度 / 月度 / 周，一眼看出这一页在说哪段时间 */}
      <div className="plan-track-tabs" role="tablist" aria-label="按周期筛选">
        {PERIOD_TABS.map((p) => (
          <button
            key={p}
            type="button"
            role="tab"
            aria-selected={period === p}
            className={period === p ? "plan-track-tab is-active" : "plan-track-tab"}
            onClick={() => setPeriod(p)}
          >
            {p === "all" ? "全部周期" : GOAL_PERIOD_LABEL[p]}
          </button>
        ))}
        <span style={{ width: 1, background: "var(--color-border-default)", margin: "0 var(--space-1)" }} />
        {STATUS_TABS.map((s) => (
          <button
            key={s.key}
            type="button"
            aria-selected={statusTab === s.key}
            className={statusTab === s.key ? "plan-track-tab is-active" : "plan-track-tab"}
            onClick={() => setStatusTab(s.key)}
          >
            {s.label}
          </button>
        ))}
      </div>

      {/* 领域：只做筛选，颜色与目标卡左侧细条一致 */}
      <div className="plan-track-tabs" role="group" aria-label="按领域筛选">
        <button
          type="button"
          className={domainId === null ? "plan-track-tab is-active" : "plan-track-tab"}
          onClick={() => setDomainId(null)}
        >
          全部领域
        </button>
        {domains.map((d) => (
          <button
            key={d.id}
            type="button"
            data-domain={d.color_key}
            className={domainId === d.id ? "plan-track-tab is-active" : "plan-track-tab"}
            onClick={() => setDomainId(domainId === d.id ? null : d.id)}
          >
            <span className="plan-track-dot" aria-hidden />
            {d.name}
            <span className="num plan-track-count">{d.goal_count}</span>
          </button>
        ))}
      </div>

      {unlinked.total > 0 && (
        <div className="unlinked-bar">
          <span>
            有 <span className="num">{unlinked.total}</span> 条计划还没挂到任何目标，所以它们不计入任何进度
          </span>
          <Button variant="ghost" onClick={() => setAttachOpen(true)}>
            一键挂
          </Button>
        </div>
      )}

      {error && <ErrorState message={error} onRetry={() => void reload()} />}

      {loading ? (
        <LoadingSkeleton rows={3} />
      ) : goals.length === 0 && !current ? (
        <EmptyState
          title="这一期还没有目标"
          description={
            totalActive === 0
              ? "目标回答「这一季要做成什么」，计划回答「今天做什么」。先定一个目标，再往下拆项目"
              : "换个周期或领域看看"
          }
          action={
            <Button
              variant="primary"
              onClick={() => {
                setEditing(null);
                setGoalFormOpen(true);
              }}
            >
              <Plus size={16} aria-hidden />
              新建目标
            </Button>
          }
        />
      ) : (
        <div className="goal-layout">
          <div className="goal-list" role="list" aria-label="目标列表">
            {goals.map((g) => (
              <GoalCard
                key={g.id}
                goal={g}
                active={current?.goal.id === g.id}
                onClick={() => void loadDetail(g.id)}
              />
            ))}
            {goals.length === 0 && (
              <p className="muted">这个筛选下没有目标，换一个周期或领域看看。</p>
            )}
          </div>

          <div>
            {current ? (
              <GoalDetailPanel
                detail={current}
                busy={busy}
                onEdit={() => {
                  setEditing(current.goal);
                  setGoalFormOpen(true);
                }}
                onStatus={(s) => void changeStatus(s)}
                onProgress={(p) => void changeProgress(p)}
                onMetricAdd={() => {
                  setEditingMetric(null);
                  setMetricOpen(true);
                }}
                onMetricEdit={(m) => {
                  setEditingMetric(m);
                  setMetricOpen(true);
                }}
                onProjectAdd={() => setProjectOpen(true)}
                onMilestoneToggle={milestoneToggleAndRefresh}
                onMilestoneDelete={milestoneDeleteAndRefresh}
                onPlansGoto={() => navigate("/plans")}
                onDelete={() => setPendingDelete(current.goal)}
              />
            ) : (
              <EmptyState title="选择一个目标" description="从左侧选一个目标，看它的指标、项目与任务" />
            )}
          </div>
        </div>
      )}

      <GoalFormDialog
        open={goalFormOpen}
        initial={editing}
        presetDomainId={domainId}
        domains={domains}
        busy={busy}
        onClose={() => {
          setGoalFormOpen(false);
          setEditing(null);
        }}
        onSubmit={(v) => void submitGoal(v)}
      />

      {current && (
        <MetricDialog
          open={metricOpen}
          goalId={current.goal.id}
          initial={editingMetric}
          busy={busy}
          onClose={() => {
            setMetricOpen(false);
            setEditingMetric(null);
          }}
          onSubmit={(v) => void submitMetric(v)}
          onDelete={(id) => void removeMetric(id)}
        />
      )}

      {current && (
        <PathFormDialog
          open={projectOpen}
          goalId={current.goal.id}
          onClose={() => setProjectOpen(false)}
          onCreated={() => void refreshCurrent()}
        />
      )}

      <DomainManagerDialog
        open={domainOpen}
        domains={domains}
        onClose={() => setDomainOpen(false)}
        onReload={loadDomains}
        onChanged={() => {
          // 删掉的领域如果正在筛选，筛选要跟着失效，否则列表会空空如也
          if (domainId !== null && !domains.some((d) => d.id === domainId)) setDomainId(null);
          void refreshCurrent();
        }}
      />

      <AttachPlansDialog
        open={attachOpen}
        goals={goals}
        onClose={() => setAttachOpen(false)}
        onDone={() => {
          void loadUnlinked();
          void refreshCurrent();
        }}
      />

      <Dialog
        open={pendingDelete !== null}
        title="删除这个目标？"
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              留着
            </Button>
            <Button variant="primary" onClick={() => void confirmDelete()} disabled={busy}>
              <Trash2 size={15} aria-hidden />
              删除目标
            </Button>
          </>
        }
      >
        <p style={{ margin: 0 }}>
          「{pendingDelete?.title}」会进回收站。它下面的项目和任务**不会被删**，
          只是回到「未挂目标」，之后还能重新挂到别的目标上。
        </p>
      </Dialog>
    </div>
  );
}

interface CardProps {
  goal: Goal;
  active: boolean;
  onClick: () => void;
}

function GoalCard({ goal, active, onClick }: CardProps) {
  const progress = goal.auto_progress ?? goal.progress;
  return (
    <button
      type="button"
      role="listitem"
      className={active ? "goal-card is-active" : "goal-card"}
      data-domain={goal.domain_key ?? undefined}
      onClick={onClick}
    >
      <div className="goal-card-meta">
        {goal.domain_name && (
          <span className="domain-chip" data-domain={goal.domain_key ?? undefined}>
            <span className="domain-dot" aria-hidden />
            {goal.domain_name}
          </span>
        )}
        <span>
          {GOAL_PERIOD_LABEL[goal.period]} · {goal.period_end.slice(5)}
        </span>
        <span className="badge muted">{GOAL_STATUS_LABEL[goal.status]}</span>
      </div>
      <h3 className="goal-card-title">{goal.title}</h3>
      <ProgressBar value={progress} />
      <div className="goal-card-meta">
        {/* 只有指标的目标没有任务/里程碑，别写一排 0/0 占位置 */}
        {goal.rollup.task_total > 0 && (
          <span>
            任务 <span className="num">{goal.rollup.task_done}</span>/
            <span className="num">{goal.rollup.task_total}</span>
          </span>
        )}
        {goal.rollup.milestone_total > 0 && (
          <span>
            里程碑 <span className="num">{goal.rollup.milestone_done}</span>/
            <span className="num">{goal.rollup.milestone_total}</span>
          </span>
        )}
        {goal.rollup.task_total === 0 && goal.rollup.milestone_total === 0 && (
          <span>
            {goal.metrics.length > 0 ? `指标 ${goal.metrics.length} 项` : "还没拆出项目"}
          </span>
        )}
        <span className="num">{progress}%</span>
      </div>
    </button>
  );
}
