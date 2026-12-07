import {
  Bell,
  BellOff,
  CalendarClock,
  CheckCircle2,
  ChevronDown,
  Circle,
  CircleDot,
  History,
  ListPlus,
  Play,
  Square,
  Trash2,
  XCircle,
} from "lucide-react";
import { Button } from "../ui/Button";
import {
  PLAN_PRIORITY_LABEL,
  PLAN_STATUS_LABEL,
  PLAN_TRACK_LABEL,
  Plan,
  PlanStatus,
  Reminder,
} from "../../lib/ipc";
import { planRange, toDateString } from "../../lib/date";
import { durationText } from "../../lib/format";

const PRIORITY_COLOR: Record<number, string> = {
  1: "var(--color-danger)",
  2: "var(--color-chart-series-4)",
  3: "var(--color-text-muted)",
};

/** 状态循环：未开始 → 进行中 → 已完成 → 未开始。取消不在循环里，只能在表单里显式选。 */
export function nextStatus(status: PlanStatus): PlanStatus {
  if (status === "todo") return "doing";
  if (status === "doing") return "done";
  return "todo";
}

export function PriorityDot({ priority }: { priority: number }) {
  return (
    <span
      aria-label={`优先级${PLAN_PRIORITY_LABEL[priority] ?? "中"}`}
      title={`优先级：${PLAN_PRIORITY_LABEL[priority] ?? "中"}`}
      style={{
        display: "inline-block",
        width: "var(--space-2)",
        height: "var(--space-2)",
        borderRadius: "50%",
        background: PRIORITY_COLOR[priority] ?? PRIORITY_COLOR[2],
        flex: "0 0 auto",
      }}
    />
  );
}

interface Props {
  plan: Plan;
  busy?: boolean;
  /** 列表里的序号，用于错峰入场；超过 6 行不再累加延迟。 */
  index?: number;
  /** 子任务：缩进一级，不再提供「加子任务」 */
  isChild?: boolean;
  /** 这条任务的提醒；没有就不显示铃铛 */
  reminder?: Reminder | null;
  /** 从提醒条跳过来：短暂加一圈描边，帮人找到它 */
  highlight?: boolean;
  onToggleDone: (plan: Plan) => void;
  onCycleStatus: (plan: Plan) => void;
  onEdit: (plan: Plan) => void;
  onDelete: (plan: Plan) => void;
  /** 把这条计划送进专注台并开始 */
  onFocus: (plan: Plan) => void;
  /** 顺延截止日并记原因 */
  onPostpone: (plan: Plan) => void;
  /** 在这条任务下加一条子任务 */
  onAddChild: (plan: Plan) => void;
  /** 看这条任务的变更流水 */
  onShowEvents: (plan: Plan) => void;
  /** 列表里实际渲染的子任务条数；0 或省略表示没有子任务 */
  childCount?: number;
  /** 子任务当前是否展开 */
  childrenOpen?: boolean;
  /** 展开/收起子任务 */
  onToggleChildren?: () => void;
}

const SOURCE_LABEL: Record<string, string> = {
  manual: "手录",
  csv: "CSV 导入",
  xlsx: "Excel 导入",
  text: "文本导入",
};

/**
 * 分钟转人话：90 → 1 小时 30 分
 *
 * 实现搬到 lib/format 统一维护（复盘页曾各写一版，一处取整一处不取）。
 * 这里保留导出，是因为今日页从 PlanRow 拿这个函数。
 */
export { durationText };

/** 计划列表的一行：方向色条、进度、标签、勾选完成、专注、顺延、编辑、删除。 */
export function PlanRow({
  plan,
  busy,
  index = 0,
  isChild = false,
  reminder,
  highlight = false,
  onToggleDone,
  onCycleStatus,
  onEdit,
  onDelete,
  onFocus,
  onPostpone,
  onAddChild,
  onShowEvents,
  childCount = 0,
  childrenOpen = false,
  onToggleChildren,
}: Props) {
  const done = plan.status === "done";
  const cancelled = plan.status === "cancelled";
  const finished = done || cancelled;
  const StatusIcon = done
    ? CheckCircle2
    : cancelled
      ? XCircle
      : plan.status === "doing"
        ? CircleDot
        : Circle;
  const today = toDateString(new Date());
  const overdue = !finished && plan.end_date < today;
  /** 逾期多少天：让数字说话，别让人自己数日历 */
  const overdueDays = overdue
    ? Math.round((new Date(today).getTime() - new Date(plan.end_date).getTime()) / 86400000)
    : 0;
  /** 进度：有子任务就看子任务完成度，没有就看自己填的 */
  const progress =
    plan.child_total > 0
      ? Math.round((plan.child_done * 100) / plan.child_total)
      : plan.progress;
  const showProgress = !finished && (progress > 0 || plan.child_total > 0);

  return (
    <div
      className={`card stagger-item plan-row${isChild ? " is-child" : ""}${
        cancelled ? " is-cancelled" : ""
      }${highlight ? " is-highlight" : ""}`}
      data-track={plan.track}
      data-plan-id={plan.id}
      style={{ animationDelay: `${Math.min(index, 6) * 40}ms` }}
    >
      <span className="plan-track-bar" aria-hidden />

      <div className="plan-row-head">
        <div className="plan-row-main">
          <button
            type="button"
            className={`btn btn-ghost plan-check${done ? " is-done" : ""}`}
            onClick={() => onToggleDone(plan)}
            disabled={busy}
            aria-label={done ? "标记未完成" : "标记已完成"}
            aria-pressed={done}
          >
            {done ? <CheckCircle2 size={20} aria-hidden /> : <Square size={20} aria-hidden />}
          </button>

          <div className="plan-row-body">
            <h3
              style={{
                textDecoration: finished ? "line-through" : "none",
                opacity: finished ? 0.65 : 1,
              }}
            >
              {!isChild && <span className="plan-track-badge">{PLAN_TRACK_LABEL[plan.track]}</span>}
              {plan.title}
              {plan.child_total > 0 && (
                <span className="muted plan-child-count">
                  {plan.child_done}/{plan.child_total}
                </span>
              )}
            </h3>

            <span className="muted plan-row-meta">
              <PriorityDot priority={plan.priority} />
              {planRange(plan.start_date, plan.end_date)}
              {overdue && (
                <span className="text-danger">
                  逾期 {overdueDays > 0 ? `${overdueDays} 天` : "今天到期"}
                </span>
              )}
              <span>· {PLAN_STATUS_LABEL[plan.status]}</span>
              {plan.estimate_minutes !== null && (
                <span>· 预计 {durationText(plan.estimate_minutes)}</span>
              )}
              {plan.focus_minutes > 0 && (
                <span>· 已专注 {durationText(plan.focus_minutes)}</span>
              )}
              {!finished && reminder && (
                <button
                  type="button"
                  className={
                    reminder.enabled ? "plan-meta-link reminder-meta" : "plan-meta-link reminder-meta is-off"
                  }
                  onClick={() => onEdit(plan)}
                  title={reminder.enabled ? "改这条提醒" : "这条提醒已关闭，点开可改"}
                >
                  {reminder.enabled ? (
                    <Bell size={13} aria-hidden />
                  ) : (
                    <BellOff size={13} aria-hidden />
                  )}
                  {reminder.display}
                </button>
              )}
              {plan.postpone_count > 0 && (
                <button
                  type="button"
                  className="plan-meta-link"
                  onClick={() => onShowEvents(plan)}
                  title="看顺延记录与原因"
                >
                  顺延 {plan.postpone_count} 次
                </button>
              )}
              {plan.source !== "manual" && (
                <span>· {SOURCE_LABEL[plan.source] ?? plan.source}</span>
              )}
            </span>

            {showProgress && (
              <div
                className="plan-progress"
                role="progressbar"
                aria-valuenow={progress}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-label="完成进度"
              >
                <span className="plan-progress-fill" style={{ width: `${progress}%` }} />
                <span className="plan-progress-num num">{progress}%</span>
              </div>
            )}

            {plan.tags.length > 0 && (
              <div className="plan-row-tags">
                {plan.tags.map((t) => (
                  <span key={t.id} className="tag-chip is-static" title={t.path}>
                    {t.path}
                  </span>
                ))}
              </div>
            )}

            <div className="plan-row-actions">
              {!finished && (
                <Button variant="primary" onClick={() => onFocus(plan)} disabled={busy}>
                  <Play size={15} aria-hidden />
                  专注这条
                </Button>
              )}
              {overdue && (
                <Button variant="ghost" onClick={() => onPostpone(plan)} disabled={busy}>
                  <CalendarClock size={16} aria-hidden />
                  顺延
                </Button>
              )}
              {!isChild && (
                <Button variant="ghost" onClick={() => onAddChild(plan)} disabled={busy}>
                  <ListPlus size={16} aria-hidden />
                  子任务
                </Button>
              )}
              {(plan.postpone_count > 0 || done) && (
                <Button variant="ghost" onClick={() => onShowEvents(plan)} aria-label="变更记录">
                  <History size={16} aria-hidden />
                </Button>
              )}
              <Button variant="ghost" onClick={() => onCycleStatus(plan)} disabled={busy}>
                <StatusIcon size={16} aria-hidden />
                {cancelled ? "恢复" : `改为${PLAN_STATUS_LABEL[nextStatus(plan.status)]}`}
              </Button>
              <Button variant="ghost" onClick={() => onEdit(plan)}>
                编辑
              </Button>
              <Button variant="danger" onClick={() => onDelete(plan)}>
                <Trash2 size={16} aria-hidden />
                删除
              </Button>
            </div>
          </div>
        </div>
      </div>

      {plan.content && <p className="muted plan-row-content">{plan.content}</p>}
      {plan.note && (
        <p className="muted plan-row-content" style={{ fontSize: "var(--font-size-sm)" }}>
          备注：{plan.note}
        </p>
      )}

      {childCount > 0 && onToggleChildren && (
        <button
          type="button"
          className="plan-children-toggle"
          onClick={onToggleChildren}
          aria-expanded={childrenOpen}
        >
          <ChevronDown size={14} aria-hidden className={childrenOpen ? "is-open" : undefined} />
          {childrenOpen ? "收起子任务" : `展开 ${childCount} 条子任务`}
        </button>
      )}
    </div>
  );
}
