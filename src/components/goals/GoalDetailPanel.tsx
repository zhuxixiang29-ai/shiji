import { useState } from "react";
import { ChevronDown, ChevronRight, Pencil, Plus, Target, Trash2 } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { ProgressBar } from "../ui/ProgressBar";
import { MilestoneTimeline } from "../paths/MilestoneTimeline";
import {
  GOAL_PERIOD_LABEL,
  GOAL_STATUS_LABEL,
  GoalDetail as Detail,
  GoalMetric,
  GoalProject,
  GoalStatus,
  METRIC_SOURCE_LABEL,
  Milestone,
  Plan,
  milestoneCreate,
  pathGet,
} from "../../lib/ipc";
import { planRange, shortDate } from "../../lib/date";

interface Props {
  detail: Detail;
  busy: boolean;
  onEdit: () => void;
  onStatus: (status: GoalStatus) => void;
  onProgress: (progress: number) => void;
  onMetricAdd: () => void;
  onMetricEdit: (metric: GoalMetric) => void;
  onProjectAdd: () => void;
  /** 里程碑改完要让外面重算目标进度 */
  onMilestoneToggle: (id: number, done: boolean) => Promise<void>;
  onMilestoneDelete: (id: number) => Promise<void>;
  onPlansGoto: () => void;
  onDelete: () => void;
}

function hoursText(minutes: number): string {
  if (minutes < 60) return `${minutes} 分钟`;
  const h = Math.round((minutes / 60) * 10) / 10;
  return `${h} 小时`;
}

/** 进度来源的一句话解释：百分比必须说得清是怎么来的。 */
function progressSource(detail: Detail): string {
  const g = detail.goal;
  if (g.auto_progress === null) return "手填";
  if (g.metrics.some((m) => m.target > 0)) return "按量化指标算";
  if (g.rollup.task_total > 0) return "按任务完成率算";
  return "按里程碑完成率算";
}

/**
 * 目标详情：进度 → 量化指标 → 项目（可展开里程碑）→ 该目标下的任务。
 *
 * 顺序按「回答什么」排：这一期到哪了 → 靠什么衡量的 → 谁在做 → 具体在做哪几件。
 */
export function GoalDetailPanel({
  detail,
  busy,
  onEdit,
  onStatus,
  onProgress,
  onMetricAdd,
  onMetricEdit,
  onProjectAdd,
  onMilestoneToggle,
  onMilestoneDelete,
  onPlansGoto,
  onDelete,
}: Props) {
  const { goal } = detail;
  const progress = goal.auto_progress ?? goal.progress;
  const [manual, setManual] = useState<string | null>(null);

  const commitManual = () => {
    if (manual === null) return;
    const v = Number(manual);
    if (Number.isFinite(v) && v >= 0 && v <= 100) onProgress(Math.round(v));
    setManual(null);
  };

  return (
    <div className="section-stack">
      <Card>
        <div className="goal-detail-head">
          <div style={{ minWidth: 0 }}>
            <h3 className="goal-detail-title">{goal.title}</h3>
            <div className="goal-detail-tags">
              {goal.domain_name && (
                <span className="domain-chip" data-domain={goal.domain_key ?? undefined}>
                  <span className="domain-dot" aria-hidden />
                  {goal.domain_name}
                </span>
              )}
              <span>
                {GOAL_PERIOD_LABEL[goal.period]} ·{" "}
                <span className="num">{goal.period_start}</span> ~{" "}
                <span className="num">{goal.period_end}</span>
              </span>
              <span className="badge muted">{GOAL_STATUS_LABEL[goal.status]}</span>
              <span className="muted">优先级 {goal.priority === 1 ? "高" : goal.priority === 2 ? "中" : "低"}</span>
            </div>
          </div>
          <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
            <Button onClick={onEdit}>
              <Pencil size={15} aria-hidden />
              编辑
            </Button>
            {goal.status !== "done" && (
              <Button onClick={() => onStatus("done")} disabled={busy}>
                标记达成
              </Button>
            )}
            {goal.status === "active" && (
              <Button onClick={() => onStatus("paused")} disabled={busy}>
                暂停
              </Button>
            )}
            {(goal.status === "paused" || goal.status === "idea") && (
              <Button onClick={() => onStatus("active")} disabled={busy}>
                开始推进
              </Button>
            )}
            {goal.status === "done" && (
              <Button onClick={() => onStatus("active")} disabled={busy}>
                重新打开
              </Button>
            )}
          </div>
        </div>

        {goal.why && <p className="goal-why">{goal.why}</p>}

        <div style={{ marginTop: "var(--space-4)" }}>
          <div className="goal-progress-row">
            <span className="goal-progress-num">
              {progress}
              <span style={{ fontSize: "var(--font-size-sm)", marginLeft: 2 }}>%</span>
            </span>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              {progressSource(detail)}
              {goal.auto_progress !== null && (
                <>
                  {" · "}
                  <button
                    type="button"
                    className="btn btn-ghost"
                    style={{ padding: "2px var(--space-2)" }}
                    onClick={() => setManual(String(goal.progress))}
                  >
                    手填是 {goal.progress}%
                  </button>
                </>
              )}
            </span>
          </div>
          <ProgressBar value={progress} busy={goal.status === "active"} />
          {goal.auto_progress === null && (
            <div className="inline-form" style={{ marginTop: "var(--space-2)" }}>
              <input
                className="input"
                type="number"
                min={0}
                max={100}
                value={manual ?? String(goal.progress)}
                onChange={(e) => setManual(e.target.value)}
                onBlur={commitManual}
                onKeyDown={(e) => {
                  if (e.key === "Enter") commitManual();
                }}
                aria-label="手动进度"
              />
              <Button onClick={commitManual} disabled={busy}>
                更新进度
              </Button>
            </div>
          )}
          <div className="project-meta">
            <span>
              项目 <span className="num">{goal.rollup.project_count}</span>
            </span>
            <span>
              任务 <span className="num">{goal.rollup.task_done}</span>/
              <span className="num">{goal.rollup.task_total}</span>
            </span>
            <span>
              里程碑 <span className="num">{goal.rollup.milestone_done}</span>/
              <span className="num">{goal.rollup.milestone_total}</span>
            </span>
            <span>
              专注 <span className="num">{hoursText(goal.rollup.focus_minutes)}</span>
            </span>
          </div>
        </div>
      </Card>

      <Card>
        <div className="page-header">
          <h3>量化目标</h3>
          <Button variant="ghost" onClick={onMetricAdd} disabled={busy}>
            <Plus size={15} aria-hidden />
            添加指标
          </Button>
        </div>
        {goal.metrics.length === 0 ? (
          <p className="muted" style={{ marginTop: "var(--space-2)" }}>
            「读完 24 本」「跑步 500km」这类能数出来的目标，加个指标就能一直看到缺口
          </p>
        ) : (
          <div className="metric-list">
            {goal.metrics.map((m) => {
              const pct = m.target > 0 ? Math.min(100, Math.round((m.current / m.target) * 100)) : 0;
              return (
                <div className="metric-row" key={m.id}>
                  <div className="metric-head">
                    <span className="metric-name">{m.name}</span>
                    <span className="metric-value">
                      <span className="num">{m.current}</span> /{" "}
                      <span className="num">{m.target}</span>
                      {m.unit ? ` ${m.unit}` : ""}
                    </span>
                    <span className="metric-source">{METRIC_SOURCE_LABEL[m.source]}</span>
                  </div>
                  <div className="metric-actions">
                    <Button variant="ghost" onClick={() => onMetricEdit(m)} disabled={busy}>
                      <Pencil size={14} aria-hidden />
                      改
                    </Button>
                  </div>
                  <div className="metric-bar">
                    <ProgressBar value={pct} label={undefined} />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </Card>

      <Card>
        <div className="page-header">
          <h3>项目与里程碑</h3>
          <Button variant="ghost" onClick={onProjectAdd} disabled={busy}>
            <Plus size={15} aria-hidden />
            新建项目
          </Button>
        </div>
        {detail.projects.length === 0 ? (
          <p className="muted" style={{ marginTop: "var(--space-2)" }}>
            目标下面还没有项目。项目是「为了这个目标要做成的一件事」，里程碑是它路上的检查点
          </p>
        ) : (
          <div className="project-list">
            {detail.projects.map((p) => (
              <ProjectItem
                key={p.id}
                project={p}
                onMilestoneToggle={onMilestoneToggle}
                onMilestoneDelete={onMilestoneDelete}
              />
            ))}
          </div>
        )}
      </Card>

      <Card>
        <div className="page-header">
          <h3>任务</h3>
          <Button variant="ghost" onClick={onPlansGoto}>
            <Target size={15} aria-hidden />
            去计划页安排
          </Button>
        </div>
        {detail.plans.length === 0 ? (
          <p className="muted" style={{ marginTop: "var(--space-2)" }}>
            还没有挂到这个目标的任务。在计划里选「挂到目标」，任务就会出现在这里
          </p>
        ) : (
          <div className="goal-plan-list">
            {detail.plans.map((p) => (
              <PlanLine key={p.id} plan={p} />
            ))}
          </div>
        )}
      </Card>

      <div style={{ display: "flex", justifyContent: "flex-end" }}>
        <Button variant="ghost" onClick={onDelete} disabled={busy}>
          <Trash2 size={15} aria-hidden />
          删除目标
        </Button>
      </div>
    </div>
  );
}

function PlanLine({ plan }: { plan: Plan }) {
  return (
    <div className="goal-plan-item">
      <span className={plan.status === "done" ? "goal-plan-title is-done" : "goal-plan-title"}>
        {plan.title}
      </span>
      <span className="badge muted">
        {plan.status === "done" ? "已完成" : plan.status === "doing" ? "进行中" : "未开始"}
      </span>
      <span className="goal-plan-due">{planRange(plan.start_date, plan.end_date)}</span>
    </div>
  );
}

interface ProjectProps {
  project: GoalProject;
  onMilestoneToggle: (id: number, done: boolean) => Promise<void>;
  onMilestoneDelete: (id: number) => Promise<void>;
}

/** 项目条目：默认收起，展开时才去取里程碑（一个目标下的项目通常不多，但没必要全取）。 */
function ProjectItem({ project, onMilestoneToggle, onMilestoneDelete }: ProjectProps) {
  const [open, setOpen] = useState(false);
  const [milestones, setMilestones] = useState<Milestone[] | null>(null);
  const [title, setTitle] = useState("");
  const [due, setDue] = useState("");
  const [busy, setBusy] = useState(false);

  const load = async () => {
    const d = await pathGet(project.id);
    setMilestones(d.milestones);
  };

  const toggleOpen = async () => {
    const next = !open;
    setOpen(next);
    if (next && milestones === null) await load();
  };

  const add = async () => {
    if (!title.trim()) return;
    setBusy(true);
    try {
      await milestoneCreate({
        path_id: project.id,
        title: title.trim(),
        due_date: due || null,
      });
      setTitle("");
      setDue("");
      await load();
    } finally {
      setBusy(false);
    }
  };

  const pct =
    project.milestone_total > 0
      ? Math.round((project.milestone_done / project.milestone_total) * 100)
      : project.task_total > 0
        ? Math.round((project.task_done / project.task_total) * 100)
        : 0;

  return (
    <div className="project-item">
      <div className="project-head">
        <div style={{ minWidth: 0 }}>
          <p className="project-title">
            {project.title}
            {project.kind === "stage" && <span className="badge muted">阶段</span>}
          </p>
          <div className="project-meta">
            <span>
              里程碑 <span className="num">{project.milestone_done}</span>/
              <span className="num">{project.milestone_total}</span>
            </span>
            <span>
              任务 <span className="num">{project.task_done}</span>/
              <span className="num">{project.task_total}</span>
            </span>
            {project.target_date && (
              <span>
                目标日 <span className="num">{shortDate(project.target_date)}</span>
              </span>
            )}
            <span className="num">{pct}%</span>
          </div>
        </div>
        <Button variant="ghost" onClick={() => void toggleOpen()}>
          {open ? <ChevronDown size={15} aria-hidden /> : <ChevronRight size={15} aria-hidden />}
          {open ? "收起" : "里程碑"}
        </Button>
      </div>

      {open && (
        <div className="project-milestones">
          {milestones === null ? (
            <p className="muted">正在读里程碑…</p>
          ) : milestones.length === 0 ? (
            <p className="muted">还没有里程碑，加一个作为路上的检查点</p>
          ) : (
            <MilestoneTimeline
              milestones={milestones}
              onToggle={(id, done) => {
                void onMilestoneToggle(id, done).then(load);
              }}
              onDelete={(id) => {
                void onMilestoneDelete(id).then(load);
              }}
            />
          )}
          <div className="inline-form" style={{ marginTop: "var(--space-3)" }}>
            <input
              className="input"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="新里程碑"
              aria-label="新里程碑标题"
            />
            <input
              className="input"
              type="date"
              value={due}
              onChange={(e) => setDue(e.target.value)}
              aria-label="截止日期"
            />
            <Button onClick={() => void add()} disabled={busy}>
              添加
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
