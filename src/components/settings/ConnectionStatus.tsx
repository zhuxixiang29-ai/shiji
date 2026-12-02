import { VaultStatus } from "../../lib/ipc";

const LABEL: Record<VaultStatus["state"], string> = {
  connected: "已连接",
  disconnected: "未配置",
  scanning: "扫描中",
  error: "连接失效",
};

/** vault 连接状态：connected / disconnected / scanning / error。 */
export function ConnectionStatus({ status }: { status: VaultStatus }) {
  return (
    <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
      <span
        className="badge"
        style={{
          color:
            status.state === "connected"
              ? "var(--color-success)"
              : status.state === "error"
                ? "var(--color-danger)"
                : "var(--color-text-muted)",
        }}
      >
        {LABEL[status.state]}
      </span>
      {status.state === "error" && (
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          {status.message}
        </span>
      )}
    </div>
  );
}
