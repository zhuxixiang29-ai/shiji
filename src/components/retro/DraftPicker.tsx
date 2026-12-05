import { useMemo, useState } from "react";
import { ArrowRight, CheckSquare, Square } from "lucide-react";
import { Button } from "../ui/Button";
import { RetroDraft, RetroDraftInput } from "../../lib/ipc";

interface Props {
  drafts: RetroDraft[];
  /** 下期的起点，只用于文案（如「加到 12 月 7 日那周」） */
  nextLabel: string;
  busy?: boolean;
  onApply: (items: RetroDraftInput[]) => void;
}

function priorityText(p: number): string {
  return p === 1 ? "高" : p === 2 ? "中" : "低";
}

/**
 * 下期调整：本期没做完的列出来，勾哪些就顺延哪些。
 *
 * 默认一条都不勾 —— 「自动把没做完的搬到下周」是让人下周继续逃避的最快办法，
 * 要不要继续做，得自己点一下。
 */
export function DraftPicker({ drafts, nextLabel, busy = false, onApply }: Props) {
  const [picked, setPicked] = useState<Set<number>>(new Set());

  const items = useMemo(() => drafts, [drafts]);

  if (items.length === 0) {
    return (
      <p className="muted retro-hint">
        本期没有未完成的任务，不需要顺延。想加新任务可以去「计划」页。
      </p>
    );
  }

  const toggle = (id: number) => {
    setPicked((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const submit = () => {
    const chosen = items.filter((d) => picked.has(d.plan_id));
    onApply(
      chosen.map((d) => ({
        plan_id: d.plan_id,
        priority: d.priority,
        goal_id: d.goal_id,
      }))
    );
    setPicked(new Set());
  };

  return (
    <div className="retro-drafts">
      <p className="muted retro-hint">
        勾选的会作为新任务加到 <strong>{nextLabel}</strong>，原任务的日期不变 ——
        这样「延了几次」还留在记录里。
      </p>
      <ul className="retro-draft-list">
        {items.map((d) => {
          const on = picked.has(d.plan_id);
          const Icon = on ? CheckSquare : Square;
          return (
            <li key={d.plan_id} className={on ? "is-picked" : ""}>
              <button
                type="button"
                className="retro-draft-toggle"
                onClick={() => toggle(d.plan_id)}
                aria-pressed={on}
                aria-label={on ? "取消选择" : "选择"}
              >
                <Icon size={16} aria-hidden />
              </button>
              <span className="retro-draft-main">
                <span className="retro-draft-title">{d.title}</span>
                <span className="muted retro-draft-meta">
                  {priorityText(d.priority)} ·{" "}
                  {d.overdue_days > 0 ? (
                    <span className="text-danger">逾期 {d.overdue_days} 天</span>
                  ) : (
                    <>截止 {d.end_date.slice(5)}</>
                  )}
                  {d.reason && <> · 上次延期：{d.reason}</>}
                </span>
              </span>
            </li>
          );
        })}
      </ul>
      <div className="retro-draft-foot">
        <span className="muted">
          已选 {picked.size} 条
        </span>
        <Button variant="primary" onClick={submit} disabled={busy || picked.size === 0}>
          <ArrowRight size={16} aria-hidden />
          加到下期
        </Button>
      </div>
    </div>
  );
}
