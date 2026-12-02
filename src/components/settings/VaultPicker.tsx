import { useState } from "react";
import { FolderOpen } from "lucide-react";
import { Button } from "../ui/Button";
import { vaultPick, VaultStatus } from "../../lib/ipc";

interface Props {
  status: VaultStatus;
  onChange: (s: VaultStatus) => void;
}

/** vault 目录选择：只允许 Tauri 目录选择框，不允许手输路径。 */
export function VaultPicker({ status, onChange }: Props) {
  const [busy, setBusy] = useState(false);

  const pick = async () => {
    setBusy(true);
    try {
      onChange(await vaultPick());
    } catch (e) {
      onChange({ state: "error", path: null, message: String(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
      <Button onClick={pick} disabled={busy}>
        <FolderOpen size={16} aria-hidden />
        选择笔记目录
      </Button>
      {status.state === "connected" && (
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          {status.path}
        </span>
      )}
    </div>
  );
}
