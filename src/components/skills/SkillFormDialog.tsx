import { useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { skillCreate } from "../../lib/ipc";

interface Props {
  open: boolean;
  onClose: () => void;
  onCreated: () => void;
  parentId: number | null;
  parentName?: string;
}

/** 新建技能对话框（可作为子技能挂到父节点下）。 */
export function SkillFormDialog({ open, onClose, onCreated, parentId, parentName }: Props) {
  const [name, setName] = useState("");
  const [radarGroup, setRadarGroup] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async () => {
    if (!name.trim()) {
      setError("请填写技能名称");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await skillCreate({
        name: name.trim(),
        parent_id: parentId,
        radar_group: radarGroup.trim() || null,
      });
      setName("");
      setRadarGroup("");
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
      title={parentName ? `在「${parentName}」下新建技能` : "新建技能"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消新建
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            创建技能
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <div style={{ marginBottom: "var(--space-1)" }}>名称</div>
          <input
            className="input"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="例如：统计学"
          />
        </label>
        <label>
          <div style={{ marginBottom: "var(--space-1)" }}>雷达分组（可选）</div>
          <input
            className="input"
            value={radarGroup}
            onChange={(e) => setRadarGroup(e.target.value)}
            placeholder="例如：基础学科"
          />
        </label>
        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
