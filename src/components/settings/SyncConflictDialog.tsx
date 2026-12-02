import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { invoke } from "@tauri-apps/api/core";
import { PendingConflict } from "../../lib/vaultSync";

interface Props {
  conflict: PendingConflict | null;
  onResolved: () => void;
  onCancel: () => void;
}

/**
 * 同步冲突对话框：保留平台 / 保留 vault / 取消，禁止静默覆盖。
 */
export function SyncConflictDialog({ conflict, onResolved, onCancel }: Props) {
  if (!conflict) return null;

  const resolve = async (choice: "keep-platform" | "keep-vault" | "cancel") => {
    if (choice === "cancel") {
      onCancel();
      return;
    }
    await invoke("vault_resolve_conflict", {
      relPath: conflict.rel_path,
      choice,
      pendingFields: choice === "keep-platform" ? conflict.fields : null,
    });
    onResolved();
  };

  return (
    <Dialog open title="笔记冲突" onClose={onCancel}>
      <p>
        笔记 <span className="num">{conflict.rel_path}</span> 在平台外被修改了。
      </p>
      <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
        平台不会自动覆盖：请选择以哪一侧为准。
      </p>
      <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-2)", marginTop: "var(--space-4)" }}>
        <Button variant="primary" onClick={() => resolve("keep-platform")}>
          保留平台版本
        </Button>
        <Button onClick={() => resolve("keep-vault")}>保留笔记版本</Button>
        <Button variant="ghost" onClick={() => resolve("cancel")}>
          取消同步
        </Button>
      </div>
    </Dialog>
  );
}
