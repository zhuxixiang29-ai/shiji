import { useEffect, useMemo, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import {
  Domain,
  GOAL_PERIOD_LABEL,
  GOAL_STATUS_LABEL,
  Goal,
  GoalInput,
  GoalPeriod,
  GoalStatus,
} from "../../lib/ipc";
import { periodRange, toDateString } from "../../lib/date";

interface Props {
  open: boolean;
  /** 编辑时传入；新建为 null */
  initial?: Goal | null;
  /** 新建时预设领域（从领域筛选里点「新建」） */
  presetDomainId?: number | null;
  domains: Domain[];
  busy?: boolean;
  onClose: () => void;
  onSubmit: (value: GoalInput) => void;
}

const PERIODS: GoalPeriod[] = ["year", "quarter", "month", "week"];
const STATUSES: GoalStatus[] = ["idea", "active", "paused", "done", "dropped"];
const PRIORITIES = [
  { value: 1, label: "高" },
  { value: 2, label: "中" },
  { value: 3, label: "低" },
];

/**
 * 新建 / 编辑目标。
 *
 * 周期只让用户选「哪一类 + 哪一天」，具体起止由周期取整算出来并当场显示，
 * 免得填出「11-17 ~ 12-30 的季度目标」这种和复盘口径对不上的区间。
 */
export function GoalFormDialog({
  open,
  initial,
  presetDomainId,
  domains,
  busy,
  onClose,
  onSubmit,
}: Props) {
  const [title, setTitle] = useState("");
  const [why, setWhy] = useState("");
  const [period, setPeriod] = useState<GoalPeriod>("quarter");
  const [startDate, setStartDate] = useState("");
  const [domainId, setDomainId] = useState<number | "">("");
  const [priority, setPriority] = useState(2);
  const [status, setStatus] = useState<GoalStatus>("active");
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setTitle(initial?.title ?? "");
    setWhy(initial?.why ?? "");
    setPeriod(initial?.period ?? "quarter");
    setStartDate(initial?.period_start ?? toDateString(new Date()));
    setDomainId(initial?.domain_id ?? presetDomainId ?? "");
    setPriority(initial?.priority ?? 2);
    setStatus(initial?.status ?? "active");
    setNote(initial?.note ?? "");
    setError(null);
  }, [open, initial, presetDomainId]);

  const range = useMemo(
    () => (startDate ? periodRange(period, startDate) : null),
    [period, startDate]
  );

  const submit = () => {
    const name = title.trim();
    if (!name) {
      setError("目标名称不能为空");
      return;
    }
    if (!startDate) {
      setError("选一个日期，用来确定这一期的范围");
      return;
    }
    onSubmit({
      id: initial?.id,
      title: name,
      why: why.trim(),
      period,
      // 后端会贴到本期首日；这里传用户选的那天，意思是「哪一期」
      period_start: startDate,
      domain_id: domainId === "" ? 0 : domainId,
      priority,
      status,
      note: note.trim(),
    });
  };

  return (
    <Dialog
      open={open}
      title={initial ? "编辑目标" : "新建目标"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            {initial ? "保存目标" : "创建目标"}
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <span className="muted plan-field-label">目标</span>
          <input
            className="input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="例：读完 24 本书 / 独立做完一版校责险方案书"
          />
        </label>

        <label>
          <span className="muted plan-field-label">为什么做（复盘时最该回看的一栏，可留空）</span>
          <textarea
            className="textarea"
            rows={2}
            value={why}
            onChange={(e) => setWhy(e.target.value)}
            placeholder="例：外派期要把校园险的业务逻辑摸透，回来能独立接项目"
          />
        </label>

        <div>
          <span className="muted plan-field-label">周期</span>
          <div className="plan-track-pick" role="group" aria-label="目标周期">
            {PERIODS.map((p) => (
              <button
                key={p}
                type="button"
                className={period === p ? "plan-track-option is-active" : "plan-track-option"}
                onClick={() => setPeriod(p)}
                aria-pressed={period === p}
              >
                {GOAL_PERIOD_LABEL[p]}
              </button>
            ))}
          </div>
        </div>

        <label>
          <span className="muted plan-field-label">属于哪一期</span>
          <input
            className="input"
            type="date"
            value={startDate}
            onChange={(e) => setStartDate(e.target.value)}
          />
          {range && (
            <span className="muted" style={{ fontSize: "var(--font-size-xs)" }}>
              这一期是 <span className="num">{range.start}</span> 到{" "}
              <span className="num">{range.end}</span>
            </span>
          )}
        </label>

        <div className="plan-date-row">
          <label>
            <span className="muted plan-field-label">领域</span>
            <select
              className="select"
              value={domainId}
              onChange={(e) => setDomainId(e.target.value ? Number(e.target.value) : "")}
            >
              <option value="">不归领域</option>
              {domains.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            <span className="muted plan-field-label">状态</span>
            <select
              className="select"
              value={status}
              onChange={(e) => setStatus(e.target.value as GoalStatus)}
            >
              {STATUSES.map((s) => (
                <option key={s} value={s}>
                  {GOAL_STATUS_LABEL[s]}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div>
          <span className="muted plan-field-label">优先级</span>
          <div className="plan-priority-pick">
            {PRIORITIES.map((p) => (
              <button
                key={p.value}
                type="button"
                className={priority === p.value ? "btn btn-primary" : "btn"}
                onClick={() => setPriority(p.value)}
                aria-pressed={priority === p.value}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        <label>
          <span className="muted plan-field-label">备注（可留空）</span>
          <input
            className="input"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="例：按周推进，每周至少两章"
          />
        </label>

        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
