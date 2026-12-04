import { useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { pathCreate } from "../../lib/ipc";

interface Props {
  open: boolean;
  /** 建出来的项目挂到哪个目标 */
  goalId?: number | null;
  onClose: () => void;
  onCreated: () => void;
}

/**
 * 新建项目（原「新建路径」）。
 *
 * 0.10.0 起 Path 是目标下面的「项目」，kind 区分项目与阶段；
 * 里程碑仍然挂在项目上，不再单独占一个页面。
 */
export function PathFormDialog({ open, goalId, onClose, onCreated }: Props) {
  const [title, setTitle] = useState("");
  const [kind, setKind] = useState<"project" | "stage">("project");
  const [targetDate, setTargetDate] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    if (!title.trim()) {
      setError("请填写项目名称");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await pathCreate({
        title: title.trim(),
        // 目标下面的一律按项目算；type 只影响历史数据里的「课程/书籍」分类
        type: "project",
        kind,
        target_date: targetDate || null,
        goal_id: goalId ?? null,
      });
      setTitle("");
      setTargetDate("");
      onCreated();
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
      title="新建项目"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            创建项目
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <div style={{ marginBottom: "var(--space-1)" }}>名称</div>
          <input
            className="input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="例如：独立完成一版校责险方案书"
          />
        </label>
        <label>
          <div style={{ marginBottom: "var(--space-1)" }}>类型</div>
          <select
            className="select"
            value={kind}
            onChange={(e) => setKind(e.target.value as "project" | "stage")}
          >
            <option value="project">项目</option>
            <option value="stage">阶段</option>
          </select>
        </label>
        <label>
          <div style={{ marginBottom: "var(--space-1)" }}>目标日期（可选）</div>
          <input
            className="input"
            type="date"
            value={targetDate}
            onChange={(e) => setTargetDate(e.target.value)}
          />
        </label>
        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
