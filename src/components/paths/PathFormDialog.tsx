import { useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { pathCreate, PathType } from "../../lib/ipc";

interface Props {
  open: boolean;
  onClose: () => void;
  onCreated: () => void;
}

/** 新建路径表单对话框。 */
export function PathFormDialog({ open, onClose, onCreated }: Props) {
  const [title, setTitle] = useState("");
  const [type, setType] = useState<PathType>("course");
  const [targetDate, setTargetDate] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    if (!title.trim()) {
      setError("请填写路径名称");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await pathCreate({
        title: title.trim(),
        type,
        target_date: targetDate || null,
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
      title="新建路径"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消新建
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            创建路径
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
            placeholder="例如：系统学习统计学"
          />
        </label>
        <label>
          <div style={{ marginBottom: "var(--space-1)" }}>类型</div>
          <select
            className="select"
            value={type}
            onChange={(e) => setType(e.target.value as PathType)}
          >
            <option value="course">课程</option>
            <option value="book">书籍</option>
            <option value="project">项目</option>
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
