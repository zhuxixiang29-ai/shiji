import { useNavigate } from "react-router-dom";
import { CheckCircle2, Plus, Square } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { Plan, planSetStatus } from "../../lib/ipc";
import { planRange } from "../../lib/date";
import { PriorityDot } from "../plan/PlanRow";

interface Props {
  plans: Plan[];
  onChanged: () => void;
}

/** 首页今日计划：最多 5 条，勾选即完成，其余去计划页。 */
export function TodayPlansCard({ plans, onChanged }: Props) {
  const navigate = useNavigate();
  const pending = plans.filter((p) => p.status !== "done").length;

  const toggle = async (plan: Plan) => {
    try {
      await planSetStatus(plan.id, plan.status === "done" ? "todo" : "done");
    } finally {
      onChanged();
    }
  };

  return (
    <Card>
      <div className="page-header">
        <h3>今日计划</h3>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          <span className="num">{pending}</span> 条待完成
        </span>
      </div>

      {plans.length === 0 ? (
        <div style={{ marginTop: "var(--space-3)" }}>
          <p className="muted">
            今天没有待完成的计划。写一条要学的东西，首页与周报就都有据可查。
          </p>
          <div style={{ marginTop: "var(--space-3)", display: "flex", gap: "var(--space-2)" }}>
            <Button variant="primary" onClick={() => navigate("/plans?new=1")}>
              <Plus size={16} aria-hidden />
              新建计划
            </Button>
            <Button variant="ghost" onClick={() => navigate("/plans")}>
              查看计划列表
            </Button>
          </div>
        </div>
      ) : (
        <>
          <div style={{ marginTop: "var(--space-2)" }}>
            {plans.map((plan) => {
              const done = plan.status === "done";
              return (
                <div
                  key={plan.id}
                  style={{
                    display: "flex",
                    alignItems: "flex-start",
                    gap: "var(--space-2)",
                    padding: "var(--space-2) 0",
                  }}
                >
                  <button
                    type="button"
                    className="btn btn-ghost"
                    onClick={() => void toggle(plan)}
                    aria-label={done ? "标记未完成" : "标记已完成"}
                    aria-pressed={done}
                    style={{ padding: "var(--space-1)" }}
                  >
                    {done ? (
                      <CheckCircle2 size={18} aria-hidden />
                    ) : (
                      <Square size={18} aria-hidden />
                    )}
                  </button>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div
                      style={{
                        textDecoration: done ? "line-through" : "none",
                        opacity: done ? 0.65 : 1,
                      }}
                    >
                      {plan.title}
                    </div>
                    <span
                      className="muted"
                      style={{
                        fontSize: "var(--font-size-sm)",
                        display: "inline-flex",
                        alignItems: "center",
                        gap: "var(--space-2)",
                      }}
                    >
                      <PriorityDot priority={plan.priority} />
                      {planRange(plan.start_date, plan.end_date)}
                      {plan.status === "doing" && <span className="text-accent">进行中</span>}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
          <div style={{ marginTop: "var(--space-3)" }}>
            <Button variant="ghost" onClick={() => navigate("/plans")}>
              查看全部计划
            </Button>
          </div>
        </>
      )}
    </Card>
  );
}
