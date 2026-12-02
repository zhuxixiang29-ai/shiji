import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { Plan, PlanInput, PlanPriority } from "../../lib/ipc";
import { toDateString } from "../../lib/date";

interface Props {
  open: boolean;
  initial?: Plan | null;
  busy?: boolean;
  onClose: () => void;
  onSubmit: (value: PlanInput) => void;
}

const PRIORITIES: { value: PlanPriority; label: string; hint: string }[] = [
  { value: 1, label: "高", hint: "必须今天推进" },
  { value: 2, label: "中", hint: "按计划推进" },
  { value: 3, label: "低", hint: "有空再做" },
];

/** 新建 / 编辑计划：只有标题必填，起止默认今天。 */
export function PlanFormDialog({ open, initial, busy, onClose, onSubmit }: Props) {
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [priority, setPriority] = useState<PlanPriority>(2);
  const [note, setNote] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const today = toDateString(new Date());
    setTitle(initial?.title ?? "");
    setContent(initial?.content ?? "");
    setStartDate(initial?.start_date ?? today);
    setEndDate(initial?.end_date ?? today);
    setPriority(((initial?.priority ?? 2) as PlanPriority) ?? 2);
    setNote(initial?.note ?? "");
    setError(null);
  }, [open, initial]);

  // 截止日期跟着开始日期走：只在用户没手动改过时联动
  const changeStart = (value: string) => {
    const autoFollow = endDate === startDate || !endDate;
    setStartDate(value);
    if (autoFollow) setEndDate(value);
  };

  const submit = () => {
    const name = title.trim();
    if (!name) {
      setError("计划名称不能为空");
      return;
    }
    if (!startDate || !endDate) {
      setError("起止日期都要填");
      return;
    }
    if (endDate < startDate) {
      setError("截止日期不能早于开始日期");
      return;
    }
    onSubmit({
      title: name,
      content: content.trim(),
      start_date: startDate,
      end_date: endDate,
      priority,
      note: note.trim(),
    });
  };

  return (
    <Dialog
      open={open}
      title={initial ? "编辑计划" : "新建计划"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消编辑
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            {initial ? "保存修改" : "创建计划"}
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            计划名称
          </span>
          <input
            className="input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="例：读完《汇率的本质》第三章"
            style={{ marginTop: "var(--space-1)" }}
            autoFocus
          />
        </label>

        <label>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            学习内容（可留空）
          </span>
          <textarea
            className="textarea"
            rows={3}
            value={content}
            onChange={(e) => setContent(e.target.value)}
            placeholder="例：第 3 章 + 课后题，整理一张汇率决定机制图"
            style={{ marginTop: "var(--space-1)" }}
          />
        </label>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "var(--space-3)" }}>
          <label>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              开始日期
            </span>
            <input
              className="input"
              type="date"
              value={startDate}
              onChange={(e) => changeStart(e.target.value)}
              style={{ marginTop: "var(--space-1)" }}
            />
          </label>
          <label>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              截止日期
            </span>
            <input
              className="input"
              type="date"
              value={endDate}
              onChange={(e) => setEndDate(e.target.value)}
              style={{ marginTop: "var(--space-1)" }}
            />
          </label>
        </div>

        <div>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            优先级
          </span>
          <div style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-2)" }}>
            {PRIORITIES.map((p) => (
              <button
                key={p.value}
                type="button"
                className={priority === p.value ? "btn btn-primary" : "btn"}
                onClick={() => setPriority(p.value)}
                aria-pressed={priority === p.value}
                title={p.hint}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        <label>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            备注（可留空）
          </span>
          <input
            className="input"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="例：周三前必须交作业"
            style={{ marginTop: "var(--space-1)" }}
          />
        </label>

        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
