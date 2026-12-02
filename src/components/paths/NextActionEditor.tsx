import { useState } from "react";
import { Milestone } from "../../lib/ipc";
import { Button } from "../ui/Button";
import { milestoneUpdate } from "../../lib/ipc";

/** 编辑里程碑的下一步行动。 */
export function NextActionEditor({ milestone }: { milestone: Milestone }) {
  const [editing, setEditing] = useState(false);
  const [value, setValue] = useState(milestone.next_action ?? "");
  const [busy, setBusy] = useState(false);

  const save = async () => {
    setBusy(true);
    try {
      await milestoneUpdate({ id: milestone.id, next_action: value });
      setEditing(false);
    } finally {
      setBusy(false);
    }
  };

  if (!editing) {
    return (
      <div className="page-header">
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          下一步：{milestone.next_action || "未填写"}
        </span>
        <Button variant="ghost" onClick={() => setEditing(true)}>
          编辑下一步
        </Button>
      </div>
    );
  }
  return (
    <div style={{ display: "flex", gap: "var(--space-2)" }}>
      <input
        className="input"
        value={value}
        onChange={(e) => setValue(e.target.value)}
        placeholder="写下具体动作"
        aria-label="下一步行动"
      />
      <Button onClick={save} disabled={busy}>
        保存下一步
      </Button>
      <Button variant="ghost" onClick={() => setEditing(false)}>
        取消编辑
      </Button>
    </div>
  );
}
