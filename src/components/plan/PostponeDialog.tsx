import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { Plan } from "../../lib/ipc";
import { shiftDate, shortDate, toDateString } from "../../lib/date";

interface Props {
  open: boolean;
  /** 只用到这四样，今日看板可以传自己的行数据，不必拼一个完整 Plan */
  plan: Pick<Plan, "id" | "title" | "start_date" | "end_date"> | null;
  busy?: boolean;
  onClose: () => void;
  onSubmit: (endDate: string, reason: string) => void;
}

/** 顺延的几个常用落点：明天、三天后、下周一、原截止日 +7 天 */
function quickPicks(plan: Pick<Plan, "end_date">): { label: string; value: string }[] {
  const today = toDateString(new Date());
  return [
    { label: "明天", value: shiftDate(today, 1) },
    { label: "三天后", value: shiftDate(today, 3) },
    { label: "下周", value: shiftDate(today, 7) },
    { label: "原定 +7 天", value: shiftDate(plan.end_date, 7) },
  ];
}

/**
 * 顺延截止日：必须选日期，原因可留空但会记进流水。
 *
 * 为什么不直接改截止日：延期要留「为什么」，否则复盘时只看到一堆红字，
 * 不知道是估时不准、被别的任务挤了，还是在等别人。
 */
export function PostponeDialog({ open, plan, busy, onClose, onSubmit }: Props) {
  const [endDate, setEndDate] = useState("");
  const [reason, setReason] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !plan) return;
    // 默认给「明天」，顺手一点就能确认
    setEndDate(shiftDate(toDateString(new Date()), 1));
    setReason("");
    setError(null);
  }, [open, plan]);

  if (!plan) return null;

  const submit = () => {
    if (!endDate) {
      setError("请选一个新的截止日期");
      return;
    }
    if (endDate < plan.start_date) {
      setError("新截止日不能早于开始日");
      return;
    }
    if (endDate === plan.end_date) {
      setError("新截止日和原来一样，不用顺延");
      return;
    }
    onSubmit(endDate, reason.trim());
  };

  return (
    <Dialog
      open={open}
      title="顺延这条任务"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            取消
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            确认顺延
          </Button>
        </>
      }
    >
      <p className="muted" style={{ marginTop: 0 }}>
        「{plan.title}」原定 {shortDate(plan.end_date)} 截止。
      </p>

      <label>
        <span className="muted plan-field-label">新的截止日期</span>
        <input
          className="input"
          type="date"
          value={endDate}
          min={plan.start_date}
          onChange={(e) => setEndDate(e.target.value)}
        />
      </label>

      {/* 快捷落点单独一行：和日期框挤在同一行时，窄一点就折成两截，看着像坏了 */}
      <div className="plan-quick-picks">
        <span className="muted">常用：</span>
        {quickPicks(plan).map((q) => (
          <button
            key={q.label}
            type="button"
            className={endDate === q.value ? "tag-chip is-active" : "tag-chip"}
            onClick={() => setEndDate(q.value)}
          >
            {q.label}
          </button>
        ))}
      </div>

      <label style={{ display: "block", marginTop: "var(--space-4)" }}>
        <span className="muted plan-field-label">为什么推迟（可留空，但复盘时很有用）</span>
        <textarea
          className="input"
          rows={3}
          value={reason}
          onChange={(e) => setReason(e.target.value)}
          placeholder="比如：客户资料没齐、被临时任务挤掉、估时少了半天"
        />
      </label>

      {error && <p className="text-danger">{error}</p>}
    </Dialog>
  );
}
