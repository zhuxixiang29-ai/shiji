import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import {
  PLAN_EVENT_LABEL,
  PLAN_STATUS_LABEL,
  Plan,
  PlanEvent,
  PlanStatus,
  planEvents,
} from "../../lib/ipc";
import { shortDate } from "../../lib/date";

interface Props {
  open: boolean;
  plan: Plan | null;
  onClose: () => void;
}

/** `2026-12-04T22:19:02+08:00` → `12-04 22:19` */
function stamp(iso: string): string {
  const m = iso.match(/^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/);
  return m ? `${m[2]}-${m[3]} ${m[4]}:${m[5]}` : shortDate(iso);
}

function statusText(value: string | null): string {
  if (!value) return "—";
  return PLAN_STATUS_LABEL[value as PlanStatus] ?? value;
}

/** 变更流水：顺延、状态、进度。复盘要回答「为什么没按计划走」，答案都在这几条里。 */
export function PlanEventsDialog({ open, plan, onClose }: Props) {
  const [events, setEvents] = useState<PlanEvent[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !plan) return;
    let dead = false;
    setLoading(true);
    setError(null);
    planEvents(plan.id)
      .then((rows) => {
        if (!dead) setEvents(rows);
      })
      .catch((e) => {
        if (!dead) setError(String(e));
      })
      .finally(() => {
        if (!dead) setLoading(false);
      });
    return () => {
      dead = true;
    };
  }, [open, plan]);

  return (
    <Dialog
      open={open}
      title="变更记录"
      onClose={onClose}
      footer={
        <Button variant="ghost" onClick={onClose}>
          关闭
        </Button>
      }
    >
      {plan && (
        <p className="muted" style={{ marginTop: 0 }}>
          「{plan.title}」共 {events.length} 条记录
        </p>
      )}

      {loading && <p className="muted">读取中…</p>}
      {error && <p className="text-danger">{error}</p>}

      {!loading && !error && events.length === 0 && (
        <p className="muted">
          还没有记录。顺延截止日、改状态、调进度都会在这里留一条，方便以后回看当时卡在哪。
        </p>
      )}

      {events.length > 0 && (
        <ul className="plan-event-list">
          {events.map((e) => (
            <li key={e.id} className="plan-event">
              <span className="plan-event-time num">{stamp(e.created_at)}</span>
              <div className="plan-event-body">
                <span className="plan-event-kind">{PLAN_EVENT_LABEL[e.kind]}</span>
                <span className="muted">
                  {e.kind === "status"
                    ? `${statusText(e.from_value)} → ${statusText(e.to_value)}`
                    : e.kind === "postpone"
                      ? `${shortDate(e.from_value ?? "")} → ${shortDate(e.to_value ?? "")}`
                      : `${e.from_value ?? "0"}% → ${e.to_value ?? "0"}%`}
                </span>
                {e.reason && <span className="plan-event-reason">原因：{e.reason}</span>}
              </div>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}
