import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { Goal, Plan, planLinkGoal, planUnlinked } from "../../lib/ipc";
import { planRange } from "../../lib/date";

interface Props {
  open: boolean;
  goals: Goal[];
  /** 预设目标：从某个目标里点进来时直接选定 */
  presetGoalId?: number | null;
  onClose: () => void;
  onDone: () => void;
}

/**
 * 把没挂目标的计划批量挂到某个目标下。
 *
 * 不做「强制每条计划都挂目标」：录入的那一刻常常还没想清楚归属，
 * 硬拦只会让人随手建个垃圾目标。所以这里更像一张待办清单，随时能回来收拾。
 */
export function AttachPlansDialog({ open, goals, presetGoalId, onClose, onDone }: Props) {
  const [total, setTotal] = useState(0);
  const [plans, setPlans] = useState<Plan[]>([]);
  const [picked, setPicked] = useState<number[]>([]);
  const [goalId, setGoalId] = useState<number | "">("");
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setGoalId(presetGoalId ?? "");
    setPicked([]);
    setError(null);
    setLoading(true);
    planUnlinked(50)
      .then((r) => {
        setTotal(r.total);
        setPlans(r.plans);
        // 默认全选：这条提示的意义就是「批量收拾」，逐条勾太累
        setPicked(r.plans.map((p) => p.id));
      })
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, [open, presetGoalId]);

  const toggle = (id: number) =>
    setPicked((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));

  const submit = async () => {
    if (goalId === "" || picked.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      await planLinkGoal(picked, goalId);
      onDone();
      onClose();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      title="把计划挂到目标"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            以后再说
          </Button>
          <Button
            variant="primary"
            onClick={() => void submit()}
            disabled={busy || picked.length === 0 || goalId === ""}
          >
            挂到目标（{picked.length} 条）
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <p className="muted" style={{ margin: 0 }}>
          共 <span className="num">{total}</span> 条未完成的计划还没挂目标
          {total > plans.length && `（下面列出最近 ${plans.length} 条）`}
        </p>

        <label>
          <span className="muted plan-field-label">挂到哪个目标</span>
          <select
            className="select"
            value={goalId}
            onChange={(e) => setGoalId(e.target.value ? Number(e.target.value) : "")}
          >
            <option value="">选一个目标</option>
            {goals.map((g) => (
              <option key={g.id} value={g.id}>
                {g.domain_name ? `[${g.domain_name}] ` : ""}
                {g.title}
              </option>
            ))}
          </select>
        </label>

        {loading ? (
          <p className="muted">正在读计划…</p>
        ) : plans.length === 0 ? (
          <p className="muted">没有待挂的计划，都安排好了。</p>
        ) : (
          <div className="unlinked-list">
            {plans.map((p) => (
              <label key={p.id} className="unlinked-item">
                <input
                  type="checkbox"
                  checked={picked.includes(p.id)}
                  onChange={() => toggle(p.id)}
                />
                <span className="goal-plan-title">{p.title}</span>
                <span className="goal-plan-due">{planRange(p.start_date, p.end_date)}</span>
              </label>
            ))}
          </div>
        )}

        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
