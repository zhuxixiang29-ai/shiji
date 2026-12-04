import { Button } from "../ui/Button";
import { WeekForm } from "../../lib/ipc";
import { shiftDate } from "../../lib/date";

interface Props {
  form: WeekForm;
  hardCount: number;
  softCount: number;
  dirty: boolean;
  saving: boolean;
  error: string | null;
  onSave: () => void;
  onSubmit: () => void;
  onReopen: () => void;
}

/** 距离本周五 18:00 还有多久；模板要求「每周五下班前报导师」。 */
function deadlineText(weekStart: string): { text: string; late: boolean } {
  const friday = shiftDate(weekStart, 4);
  const deadline = new Date(`${friday}T18:00:00`);
  const diff = deadline.getTime() - Date.now();
  if (diff <= 0) {
    const days = Math.floor(-diff / 86_400_000);
    return { text: days >= 1 ? `已过提交时间 ${days} 天` : "已过周五 18:00", late: true };
  }
  const hours = Math.ceil(diff / 3_600_000);
  if (hours <= 36) return { text: `距周五 18:00 还有 ${hours} 小时`, late: false };
  return { text: `距周五 18:00 还有 ${Math.floor(hours / 24)} 天`, late: false };
}

/**
 * 状态条：草稿/已提交、提交倒计时、缺项统计与三个动作。
 * 缺项与软提示都由后端算，前端只负责显示与禁用提交按钮。
 */
export function WeekStatusBar({
  form,
  hardCount,
  softCount,
  dirty,
  saving,
  error,
  onSave,
  onSubmit,
  onReopen,
}: Props) {
  const submitted = form.status === "submitted";
  const due = deadlineText(form.week_start);
  const missing = hardCount + softCount;

  return (
    <div className={submitted ? "weekly-status weekly-status-done" : "weekly-status"}>
      <div className="weekly-status-main">
        <span className={submitted ? "badge" : "badge weekly-badge-draft"}>
          {submitted ? "已提交" : "草稿"}
        </span>
        {submitted ? (
          <span className="muted">
            提交于 {form.submitted_at?.slice(0, 16).replace("T", " ")}
          </span>
        ) : (
          <span className={due.late ? "weekly-hint" : "muted"}>{due.text}</span>
        )}
        {dirty && !submitted && <span className="weekly-tip">有未保存的修改</span>}
        {missing > 0 && !submitted && (
          <span className="muted">
            待补 <span className="num">{hardCount}</span> 项必填
            {softCount > 0 && (
              <>
                ，<span className="num">{softCount}</span> 条建议
              </>
            )}
          </span>
        )}
      </div>

      <div className="weekly-status-actions">
        {submitted ? (
          <Button variant="ghost" onClick={onReopen} disabled={saving}>
            解锁修改
          </Button>
        ) : (
          <>
            <Button variant="ghost" onClick={onSave} disabled={saving}>
              保存草稿
            </Button>
            <Button variant="primary" onClick={onSubmit} disabled={saving || hardCount > 0}>
              提交周报
            </Button>
          </>
        )}
      </div>

      {error && <p className="weekly-hint weekly-status-error">{error}</p>}

      {!submitted && hardCount > 0 && (
        <p className="muted weekly-status-note">
          必填项没填完不能提交。本周确实没有进展的，写「无进展及原因」也算填过。
        </p>
      )}
    </div>
  );
}
