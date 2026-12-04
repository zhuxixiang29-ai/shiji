import { useState } from "react";
import { FolderOpen, Loader2 } from "lucide-react";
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
    if (busy) return; // 连点只放行一次，避免叠加多个选择框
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
    <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)", flexWrap: "wrap" }}>
      <Button onClick={pick} disabled={busy}>
        {busy ? <Loader2 size={16} className="spin" aria-hidden /> : <FolderOpen size={16} aria-hidden />}
        {busy ? "正在扫描…" : "选择笔记目录"}
      </Button>
      {busy && (
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          笔记多的目录首次扫描会慢一些，期间可以继续用其它页面
        </span>
      )}
      {!busy && status.state === "connected" && (
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          {status.path}
        </span>
      )}
    </div>
  );
}
