import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import {
  GoalMetric,
  METRIC_SOURCE_LABEL,
  MetricInput,
  MetricSource,
} from "../../lib/ipc";

interface Props {
  open: boolean;
  goalId: number;
  initial?: GoalMetric | null;
  busy?: boolean;
  onClose: () => void;
  onSubmit: (value: MetricInput) => void;
  onDelete?: (id: number) => void;
}

const SOURCES: MetricSource[] = ["manual", "tasks", "focus_minutes", "milestones"];

/**
 * 量化指标：阅读 24 本 / 跑步 500km。
 *
 * 来源决定「当前值」从哪来——手填、已完成任务数、累计专注分钟、已完成里程碑数。
 * 选了自动来源就不再显示手填输入框，避免让人以为填了会生效。
 */
export function MetricDialog({
  open,
  goalId,
  initial,
  busy,
  onClose,
  onSubmit,
  onDelete,
}: Props) {
  const [name, setName] = useState("");
  const [unit, setUnit] = useState("");
  const [target, setTarget] = useState("");
  const [current, setCurrent] = useState("");
  const [source, setSource] = useState<MetricSource>("manual");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setName(initial?.name ?? "");
    setUnit(initial?.unit ?? "");
    setTarget(initial ? String(initial.target) : "");
    setCurrent(initial ? String(initial.current) : "");
    setSource(initial?.source ?? "manual");
    setError(null);
  }, [open, initial]);

  const submit = () => {
    const n = name.trim();
    if (!n) {
      setError("指标名称不能为空");
      return;
    }
    const t = Number(target);
    if (!Number.isFinite(t) || t <= 0) {
      setError("目标值要填一个大于 0 的数");
      return;
    }
    const c = source === "manual" ? Number(current) : undefined;
    if (c !== undefined && (!Number.isFinite(c) || c < 0)) {
      setError("当前值不能是负数");
      return;
    }
    onSubmit({
      id: initial?.id,
      goal_id: goalId,
      name: n,
      unit: unit.trim(),
      target: t,
      current: c ?? null,
      source,
    });
  };

  return (
    <Dialog
      open={open}
      title={initial ? "编辑指标" : "添加指标"}
      onClose={onClose}
      footer={
        <>
          {initial && onDelete && (
            <Button
              variant="ghost"
              onClick={() => onDelete(initial.id)}
              disabled={busy}
            >
              删除指标
            </Button>
          )}
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            {initial ? "保存" : "添加"}
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <span className="muted plan-field-label">指标</span>
          <input
            className="input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="例：读完的书 / 跑步里程"
          />
        </label>

        <div className="plan-date-row">
          <label>
            <span className="muted plan-field-label">目标值</span>
            <input
              className="input"
              type="number"
              min={0}
              value={target}
              onChange={(e) => setTarget(e.target.value)}
              placeholder="24"
            />
          </label>
          <label>
            <span className="muted plan-field-label">单位（可留空）</span>
            <input
              className="input"
              value={unit}
              onChange={(e) => setUnit(e.target.value)}
              placeholder="本 / km / 次"
            />
          </label>
        </div>

        <label>
          <span className="muted plan-field-label">当前值从哪来</span>
          <select
            className="select"
            value={source}
            onChange={(e) => setSource(e.target.value as MetricSource)}
          >
            {SOURCES.map((s) => (
              <option key={s} value={s}>
                {METRIC_SOURCE_LABEL[s]}
              </option>
            ))}
          </select>
          <span className="muted" style={{ fontSize: "var(--font-size-xs)" }}>
            {source === "manual"
              ? "自己填数，适合书、体重这类系统里没有记录的事"
              : "每次打开目标时按系统里的记录现算，不用手改"}
          </span>
        </label>

        {source === "manual" && (
          <label>
            <span className="muted plan-field-label">当前值</span>
            <input
              className="input"
              type="number"
              min={0}
              value={current}
              onChange={(e) => setCurrent(e.target.value)}
              placeholder="0"
            />
          </label>
        )}

        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
