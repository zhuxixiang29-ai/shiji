import { CheckCircle2, Circle, CircleDot, Square, Trash2 } from "lucide-react";
import { Button } from "../ui/Button";
import {
  PLAN_PRIORITY_LABEL,
  PLAN_STATUS_LABEL,
  Plan,
  PlanStatus,
} from "../../lib/ipc";
import { planRange, toDateString } from "../../lib/date";

const PRIORITY_COLOR: Record<number, string> = {
  1: "var(--color-danger)",
  2: "var(--color-chart-series-4)",
  3: "var(--color-text-muted)",
};

/** 状态循环：未开始 → 进行中 → 已完成 → 未开始。 */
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
  onToggleDone: (plan: Plan) => void;
  onCycleStatus: (plan: Plan) => void;
  onEdit: (plan: Plan) => void;
  onDelete: (plan: Plan) => void;
}

const SOURCE_LABEL: Record<string, string> = {
  manual: "手录",
  csv: "CSV 导入",
  xlsx: "Excel 导入",
  text: "文本导入",
};

/** 计划列表的一行：勾选完成、循环状态、编辑、删除。 */
export function PlanRow({
  plan,
  busy,
  index = 0,
  onToggleDone,
  onCycleStatus,
  onEdit,
  onDelete,
}: Props) {
  const done = plan.status === "done";
  const StatusIcon = done ? CheckCircle2 : plan.status === "doing" ? CircleDot : Circle;
  const overdue = !done && plan.end_date < toDateString(new Date());

  return (
    <div
      className="card stagger-item"
      style={{ animationDelay: `${Math.min(index, 6) * 40}ms` }}
    >
      <div className="page-header" style={{ alignItems: "flex-start" }}>
        <div style={{ display: "flex", gap: "var(--space-3)", alignItems: "flex-start" }}>
          <button
            type="button"
            className={`btn btn-ghost plan-check${done ? " is-done" : ""}`}
            onClick={() => onToggleDone(plan)}
            disabled={busy}
            aria-label={done ? "标记未完成" : "标记已完成"}
            aria-pressed={done}
            style={{ padding: "var(--space-1)" }}
          >
            {done ? <CheckCircle2 size={20} aria-hidden /> : <Square size={20} aria-hidden />}
          </button>
          <div>
            <h3
              style={{
                textDecoration: done ? "line-through" : "none",
                opacity: done ? 0.65 : 1,
              }}
            >
              {plan.title}
            </h3>
            <span
              className="muted"
              style={{ fontSize: "var(--font-size-sm)", display: "inline-flex", gap: "var(--space-2)" }}
            >
              <PriorityDot priority={plan.priority} />
              {planRange(plan.start_date, plan.end_date)}
              {overdue && <span className="text-danger">逾期</span>}
              <span>· {PLAN_STATUS_LABEL[plan.status]}</span>
              {plan.source !== "manual" && (
                <span>· {SOURCE_LABEL[plan.source] ?? plan.source}</span>
              )}
            </span>
          </div>
        </div>

        <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
          <Button variant="ghost" onClick={() => onCycleStatus(plan)} disabled={busy}>
            <StatusIcon size={16} aria-hidden />
            改为{PLAN_STATUS_LABEL[nextStatus(plan.status)]}
          </Button>
          <Button variant="ghost" onClick={() => onEdit(plan)}>
            编辑计划
          </Button>
          <Button variant="danger" onClick={() => onDelete(plan)}>
            <Trash2 size={16} aria-hidden />
            删除计划
          </Button>
        </div>
      </div>

      {plan.content && (
        <p
          className="muted"
          style={{ marginTop: "var(--space-2)", whiteSpace: "pre-wrap" }}
        >
          {plan.content}
        </p>
      )}
      {plan.note && (
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          备注：{plan.note}
        </p>
      )}
    </div>
  );
}
