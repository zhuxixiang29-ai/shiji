import { useState } from "react";
import { Bell } from "lucide-react";
import { Button } from "../ui/Button";
import { notify } from "../../lib/notify";

/** 通知权限：申请权限并发送一条测试提醒；失败时明确提示降级为应用内提醒。 */
export function NotificationPermissionButton() {
  const [result, setResult] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const request = async () => {
    setBusy(true);
    const r = await notify("拾级 · 提醒测试", "桌面通知可用了，提醒到点会出现在这里");
    setResult(
      r === "sent"
        ? "通知已发送"
        : r === "denied"
          ? "系统未授权通知，将在应用内提醒"
          : "当前环境不支持桌面通知，将在应用内提醒"
    );
    setBusy(false);
  };

  return (
    <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
      <Button onClick={request} disabled={busy}>
        <Bell size={16} aria-hidden />
        发一条测试通知
      </Button>
      {result && (
        <span className={result === "通知已发送" ? "text-success" : "muted"} style={{ fontSize: "var(--font-size-sm)" }}>
          {result}
        </span>
      )}
    </div>
  );
}
