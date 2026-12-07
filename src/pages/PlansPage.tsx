import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { FileUp, LayoutTemplate, Plus, Tags } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { CountUp } from "../components/ui/CountUp";
import { PlanRow, nextStatus } from "../components/plan/PlanRow";
import { PlanFormDialog } from "../components/plan/PlanFormDialog";
import { PostponeDialog } from "../components/plan/PostponeDialog";
import { PlanEventsDialog } from "../components/plan/PlanEventsDialog";
import { TagManagerDialog } from "../components/plan/TagManagerDialog";
import { TemplateDialog } from "../components/plan/TemplateDialog";
import { FocusWorkbench } from "../components/focus/FocusWorkbench";
import { AttachPlansDialog } from "../components/goals/AttachPlansDialog";
import {
  Goal,
  Path,
  PLAN_PRIORITY_LABEL,
  PLAN_TRACK_LABEL,
  Plan,
  PlanFilter,
  PlanInput,
  PlanReminderDraft,
  PlanStats,
  PlanTag,
  PlanTrack,
  Reminder,
  ApplyTemplateResult,
  CopyWeekResult,
  planCreate,
  planDelete,
  planList,
  planPostpone,
  planSetStatus,
  planStats,
  planUnlinked,
  planUpdate,
  goalList,
  pathList,
  reminderDelete,
  reminderList,
  reminderSave,
  tagList,
} from "../lib/ipc";
import { weekGroupLabel } from "../lib/date";

const FILTERS: { key: PlanFilter; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "today", label: "今日" },
  { key: "week", label: "本周" },
  { key: "overdue", label: "逾期" },
  { key: "done", label: "已完成" },
  { key: "cancelled", label: "已取消" },
];

const TRACKS: (PlanTrack | "all")[] = ["all", "study", "work", "life"];

/** 子任务不超过这个数就直接铺开，超过先收起 */
const CHILD_OPEN_LIMIT = 3;

/**
 * 计划与专注（0.9.0 合并）。
 *
 * 一页里三件事：上面专注台（番茄钟），中间按方向与标签筛，下面计划列表。
 * 计划行右侧「专注这条」把计划送进上面的台子并直接开始 —— 专注不再是独立页面，
 * 而是对某条计划的执行动作。
 */
export default function PlansPage() {
  const location = useLocation();
  const navigate = useNavigate();

  const [track, setTrack] = useState<PlanTrack | "all">("all");
  const [filter, setFilter] = useState<PlanFilter>("all");
  const [priority, setPriority] = useState<number | null>(null);
  const [tagId, setTagId] = useState<number | null>(null);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");

  const [plans, setPlans] = useState<Plan[]>([]);
  /** 各方向的条数：单独按「除方向外」的条件算，否则切到某个方向后其它数字会归零 */
  const [trackCounts, setTrackCounts] = useState<Record<string, number>>({});
  const [stats, setStats] = useState<PlanStats | null>(null);
  const [tags, setTags] = useState<PlanTag[]>([]);
  /** 目标与项目：计划表单里要能挂上去 */
  const [goals, setGoals] = useState<Goal[]>([]);
  const [projects, setProjects] = useState<Path[]>([]);
  const [unlinkedTotal, setUnlinkedTotal] = useState(0);
  /** plan_id → 提醒：列表行上要显示铃铛与提醒时间 */
  const [reminders, setReminders] = useState<Map<number, Reminder>>(new Map());
  const [attachOpen, setAttachOpen] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<Plan | null>(null);
  /** 正在给哪条任务加子任务 */
  const [parentForNew, setParentForNew] = useState<Plan | null>(null);
  const [postponing, setPostponing] = useState<Plan | null>(null);
  const [eventsPlan, setEventsPlan] = useState<Plan | null>(null);
  const [tagOpen, setTagOpen] = useState(false);
  const [templateOpen, setTemplateOpen] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<Plan | null>(null);
  const [busy, setBusy] = useState(false);
  const [focusTarget, setFocusTarget] = useState<{ planId: number; nonce: number } | null>(null);
  /** 从提醒条跳过来时要照亮的那一条任务 */
  const [highlightId, setHighlightId] = useState<number | null>(null);
  /**
   * 子任务展开状态：key 是父任务 id。
   * 没点过的父任务按条数决定默认值 —— 3 条及以内直接铺开，多了先收起，
   * 否则一条父任务能把整页占满。点过之后一律听用户的。
   */
  const [childOpen, setChildOpen] = useState<Record<number, boolean>>({});
  const dockRef = useRef<HTMLDivElement>(null);

  const reloadTags = useCallback(async () => {
    try {
      setTags(await tagList());
    } catch {
      setTags([]);
    }
  }, []);

  /** 目标/项目只为了表单下拉与「未挂目标」提示，取不到就空着，不挡住计划页本身 */
  const reloadLinks = useCallback(async () => {
    const [g, p, u] = await Promise.all([
      goalList({ status: "all" }).catch(() => [] as Goal[]),
      pathList().catch(() => [] as Path[]),
      planUnlinked(1).catch(() => ({ total: 0, plans: [] as Plan[] })),
    ]);
    setGoals(g.filter((x) => x.status !== "dropped"));
    setProjects(p);
    setUnlinkedTotal(u.total);
  }, []);

  /** 提醒取不到不该挡住计划页本身，静默降级成没有铃铛 */
  const reloadReminders = useCallback(async () => {
    try {
      const list = await reminderList();
      const map = new Map<number, Reminder>();
      for (const r of list) if (r.plan_id !== null) map.set(r.plan_id, r);
      setReminders(map);
    } catch {
      setReminders(new Map());
    }
  }, []);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [list, s, forCount] = await Promise.all([
        planList({
          filter,
          priority,
          from: from || null,
          to: to || null,
          track: track === "all" ? null : track,
          tagId,
        }),
        planStats(),
        planList({
          filter,
          priority,
          from: from || null,
          to: to || null,
          track: null,
          tagId,
        }),
      ]);
      setPlans(list);
      setStats(s);
      const counts: Record<string, number> = {};
      for (const p of forCount) counts[p.track] = (counts[p.track] ?? 0) + 1;
      counts.all = forCount.length;
      setTrackCounts(counts);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [filter, priority, from, to, track, tagId]);

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    void reloadTags();
    void reloadLinks();
    void reloadReminders();
  }, [reloadTags, reloadLinks, reloadReminders]);

  // 树：子任务挂到父任务下面。父任务被筛掉（或已删）时，子任务当顶层显示，
  // 不能因为筛选条件把一条任务藏起来 —— 看不见的待办最容易被忘掉。
  const tree = useMemo(() => {
    const ids = new Set(plans.map((p) => p.id));
    const children = new Map<number, Plan[]>();
    const roots: Plan[] = [];
    for (const p of plans) {
      if (p.parent_id !== null && ids.has(p.parent_id)) {
        const list = children.get(p.parent_id);
        if (list) list.push(p);
        else children.set(p.parent_id, [p]);
      } else {
        roots.push(p);
      }
    }
    return { roots, children };
  }, [plans]);

  // 周分组：按周次升序，组内保持后端排序（未完成 → 优先级 → 截止日期）
  const groups = useMemo(() => {
    const map = new Map<string, Plan[]>();
    for (const p of tree.roots) {
      const list = map.get(p.week_start);
      if (list) list.push(p);
      else map.set(p.week_start, [p]);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [tree]);

  /** 保存任务后同步它的提醒：null = 不要提醒（有就删掉） */
  const applyReminder = async (planId: number, draft: PlanReminderDraft | null) => {
    const existing = reminders.get(planId) ?? null;
    if (!draft) {
      if (existing) await reminderDelete(existing.id);
      return;
    }
    await reminderSave({
      id: draft.id ?? existing?.id ?? null,
      plan_id: planId,
      kind: draft.kind,
      at_time: draft.at_time,
      lead_min: draft.lead_min,
    });
  };

  const submit = async (value: PlanInput, draft: PlanReminderDraft | null) => {
    setBusy(true);
    try {
      const saved = editing
        ? await planUpdate({ ...value, id: editing.id })
        : await planCreate(value);
      await applyReminder(saved.id, draft);
      setFormOpen(false);
      setEditing(null);
      setParentForNew(null);
      await Promise.all([load(), reloadTags(), reloadLinks(), reloadReminders()]);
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
      await Promise.all([load(), reloadReminders()]);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const openCreate = () => {
    setEditing(null);
    setParentForNew(null);
    setFormOpen(true);
  };

  const openChild = (parent: Plan) => {
    setEditing(null);
    setParentForNew(parent);
    setFormOpen(true);
  };

  const confirmPostpone = async (endDate: string, reason: string) => {
    if (!postponing) return;
    setBusy(true);
    try {
      await planPostpone(postponing.id, endDate, reason || null);
      setPostponing(null);
      await load();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  /**
   * 模板排完或复制完：重新拉列表，并把第一条新任务照亮 ——
   * 生成的东西要立刻看得见，否则用户不知道刚才做了什么。
   */
  const afterBulkCreate = async (result: ApplyTemplateResult | CopyWeekResult) => {
    await load();
    const first = result.created[0];
    if (!first) return;
    setFilter("all");
    window.setTimeout(() => {
      const el = document.querySelector(`[data-plan-id="${first}"]`);
      if (!el) return;
      el.scrollIntoView({ behavior: "smooth", block: "center" });
      setHighlightId(first);
      window.setTimeout(() => setHighlightId(null), 3000);
    }, 120);
  };

  const sendToFocus = (plan: Plan) => {
    setFocusTarget({ planId: plan.id, nonce: Date.now() });
    dockRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
  };

  // 首页空态「新建计划」带 ?new=1 进来，直接开对话框
  useEffect(() => {
    if (new URLSearchParams(location.search).get("new") === "1") openCreate();
  }, [location.search]);

  // 今日看板点「专注」带 ?focus=<id> 进来：直接把这条任务送进专注台
  useEffect(() => {
    const raw = new URLSearchParams(location.search).get("focus");
    const id = Number(raw);
    if (!raw || !Number.isFinite(id) || id <= 0) return;
    setFocusTarget({ planId: id, nonce: Date.now() });
    dockRef.current?.scrollIntoView({ behavior: "smooth", block: "start" });
  }, [location.search]);

  // 应用内提醒条点「去看这条任务」带 ?plan=<id> 进来：滚到那一行并短暂照亮
  useEffect(() => {
    const raw = new URLSearchParams(location.search).get("plan");
    const id = Number(raw);
    if (!raw || !Number.isFinite(id) || id <= 0 || loading) return;
    // 目标可能是被折叠起来的子任务：先把父任务展开，下一拍再去找它
    const target = plans.find((p) => p.id === id);
    const parentId = target?.parent_id ?? null;
    if (parentId !== null) {
      setChildOpen((m) => (m[parentId] ? m : { ...m, [parentId]: true }));
    }
    const reveal = () => {
      const el = document.querySelector(`[data-plan-id="${id}"]`);
      if (!el) return;
      el.scrollIntoView({ behavior: "smooth", block: "center" });
      setHighlightId(id);
    };
    const t = window.setTimeout(reveal, parentId === null ? 0 : 80);
    const t2 = window.setTimeout(() => setHighlightId(null), 3080);
    return () => {
      window.clearTimeout(t);
      window.clearTimeout(t2);
    };
  }, [location.search, loading, plans]);

  const hasExtraFilter = from !== "" || to !== "" || priority !== null || tagId !== null;

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">计划与专注</h2>
        <span className="muted">
          计划行点「专注这条」就能直接开始一轮番茄；专注记录在台子下面
        </span>
      </header>

      <div ref={dockRef} id="focus-dock">
        <FocusWorkbench focusTarget={focusTarget} />
      </div>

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

      {/* 方向：学习 / 工作 / 生活，颜色一眼区分 */}
      <div className="plan-track-tabs" role="tablist" aria-label="按方向筛选">
        {TRACKS.map((t) => (
          <button
            key={t}
            type="button"
            role="tab"
            data-track={t === "all" ? undefined : t}
            aria-selected={track === t}
            className={track === t ? "plan-track-tab is-active" : "plan-track-tab"}
            onClick={() => setTrack(t)}
          >
            {t !== "all" && <span className="plan-track-dot" aria-hidden />}
            {t === "all" ? "全部方向" : PLAN_TRACK_LABEL[t]}
            <span className="num plan-track-count">
              {t === "all" ? (trackCounts.all ?? 0) : (trackCounts[t] ?? 0)}
            </span>
          </button>
        ))}
      </div>

      <div className="plan-filter-bar">
        <div className="plan-filter-group">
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
        </div>
        <div className="plan-filter-group">
          <select
            className="select"
            value={tagId ?? ""}
            onChange={(e) => setTagId(e.target.value ? Number(e.target.value) : null)}
            aria-label="按标签筛选"
          >
            <option value="">全部标签</option>
            {tags.map((t) => (
              <option key={t.id} value={t.id}>
                {t.parent_id ? `　${t.path}` : t.path}（{t.plan_count}）
              </option>
            ))}
          </select>
          <select
            className="select"
            value={priority ?? ""}
            onChange={(e) => setPriority(e.target.value ? Number(e.target.value) : null)}
            aria-label="按优先级筛选"
          >
            <option value="">全部优先级</option>
            {[1, 2, 3].map((p) => (
              <option key={p} value={p}>
                {PLAN_PRIORITY_LABEL[p]}
              </option>
            ))}
          </select>
          <input
            className="input plan-date-input"
            type="date"
            value={from}
            onChange={(e) => setFrom(e.target.value)}
            aria-label="日期范围开始"
          />
          <span className="muted">到</span>
          <input
            className="input plan-date-input"
            type="date"
            value={to}
            onChange={(e) => setTo(e.target.value)}
            aria-label="日期范围结束"
          />
          {hasExtraFilter && (
            <Button
              variant="ghost"
              onClick={() => {
                setFrom("");
                setTo("");
                setPriority(null);
                setTagId(null);
              }}
            >
              清空筛选
            </Button>
          )}
        </div>
        <div className="plan-filter-group plan-filter-actions">
          <Button variant="ghost" onClick={() => setTemplateOpen(true)}>
            <LayoutTemplate size={16} aria-hidden />
            模板与重复
          </Button>
          <Button variant="ghost" onClick={() => setTagOpen(true)}>
            <Tags size={15} aria-hidden />
            标签管理
          </Button>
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

      {unlinkedTotal > 0 && (
        <div className="unlinked-bar">
          <span>
            有 <span className="num">{unlinkedTotal}</span> 条计划还没挂到目标，进度统计里看不到它们
          </span>
          <Button variant="ghost" onClick={() => setAttachOpen(true)}>
            一键挂
          </Button>
        </div>
      )}

      {error && <ErrorState message={error} onRetry={() => void load()} />}

      {loading ? (
        <LoadingSkeleton rows={3} />
      ) : plans.length === 0 ? (
        <EmptyState
          title={
            track !== "all" || tagId !== null || filter !== "all"
              ? "这个筛选下没有计划"
              : "还没有计划"
          }
          description="一条计划属于学习、工作或生活，可以挂层级标签；写好后能直接开始专注"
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
              <span className="muted plan-group-count">
                <span className="num">{items.length}</span> 条
              </span>
            </div>
            {items.map((p, i) => {
              const kids = tree.children.get(p.id) ?? [];
              const open = childOpen[p.id] ?? kids.length <= CHILD_OPEN_LIMIT;
              return (
                <div className="plan-node" key={p.id} data-plan-id={p.id}>
                  <PlanRow
                    index={i}
                    plan={p}
                    busy={busy}
                    highlight={highlightId === p.id}
                    reminder={reminders.get(p.id) ?? null}
                    childCount={kids.length}
                    childrenOpen={open}
                    onToggleChildren={() =>
                      setChildOpen((m) => ({ ...m, [p.id]: !open }))
                    }
                    onToggleDone={(plan) =>
                      void setStatus(plan, plan.status === "done" ? "todo" : "done")
                    }
                    onCycleStatus={(plan) => void setStatus(plan, nextStatus(plan.status))}
                    onEdit={(plan) => {
                      setEditing(plan);
                      setParentForNew(null);
                      setFormOpen(true);
                    }}
                    onDelete={setPendingDelete}
                    onFocus={sendToFocus}
                    onPostpone={setPostponing}
                    onAddChild={openChild}
                    onShowEvents={setEventsPlan}
                  />
                  {open &&
                    kids.map((child, ci) => (
                      <PlanRow
                        key={child.id}
                        isChild
                        index={ci}
                        plan={child}
                        busy={busy}
                        highlight={highlightId === child.id}
                        reminder={reminders.get(child.id) ?? null}
                        onToggleDone={(plan) =>
                          void setStatus(plan, plan.status === "done" ? "todo" : "done")
                        }
                        onCycleStatus={(plan) => void setStatus(plan, nextStatus(plan.status))}
                        onEdit={(plan) => {
                          setEditing(plan);
                          setParentForNew(null);
                          setFormOpen(true);
                        }}
                        onDelete={setPendingDelete}
                        onFocus={sendToFocus}
                        onPostpone={setPostponing}
                        onAddChild={openChild}
                        onShowEvents={setEventsPlan}
                      />
                    ))}
                </div>
              );
            })}
          </section>
        ))
      )}

      <PlanFormDialog
        open={formOpen}
        initial={editing}
        busy={busy}
        tags={tags}
        goals={goals}
        projects={projects}
        parent={parentForNew}
        reminder={editing ? reminders.get(editing.id) ?? null : null}
        onTagsReload={reloadTags}
        onClose={() => {
          setFormOpen(false);
          setEditing(null);
          setParentForNew(null);
        }}
        onSubmit={(value, reminder) => void submit(value, reminder)}
      />

      <AttachPlansDialog
        open={attachOpen}
        goals={goals}
        onClose={() => setAttachOpen(false)}
        onDone={() => {
          void reloadLinks();
          void load();
        }}
      />

      <PostponeDialog
        open={postponing !== null}
        plan={postponing}
        busy={busy}
        onClose={() => setPostponing(null)}
        onSubmit={(endDate, reason) => void confirmPostpone(endDate, reason)}
      />

      <PlanEventsDialog
        open={eventsPlan !== null}
        plan={eventsPlan}
        onClose={() => setEventsPlan(null)}
      />

      <TemplateDialog
        open={templateOpen}
        onClose={() => setTemplateOpen(false)}
        onApplied={afterBulkCreate}
        defaultWeek={groups[0]?.[0] ?? undefined}
      />

      <TagManagerDialog
        open={tagOpen}
        tags={tags}
        onClose={() => setTagOpen(false)}
        onReload={async () => {
          await reloadTags();
          await load();
        }}
      />

      <Dialog
        open={pendingDelete !== null}
        title="删除这条计划"
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              留着
            </Button>
            <Button variant="danger" onClick={() => void confirmDelete()}>
              删除计划
            </Button>
          </>
        }
      >
        <p>
          {pendingDelete ? `「${pendingDelete.title}」会被移入回收站，30 天内可恢复。` : ""}
        </p>
      </Dialog>
    </div>
  );
}
