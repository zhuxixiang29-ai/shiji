import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { RefreshCw } from "lucide-react";
import { ThemeSwitcher } from "../components/settings/ThemeSwitcher";
import { VaultPicker } from "../components/settings/VaultPicker";
import { ConnectionStatus } from "../components/settings/ConnectionStatus";
import { ImportPanel } from "../components/settings/ImportPanel";
import { BackupPanel } from "../components/settings/BackupPanel";
import { TrashPanel } from "../components/settings/TrashPanel";
import { NoteLinkList } from "../components/settings/NoteLinkList";
import { VaultWatchPanel } from "../components/settings/VaultWatchPanel";
import { AIToggle } from "../components/settings/AIToggle";
import { NotificationPermissionButton } from "../components/settings/NotificationPermissionButton";
import { Card } from "../components/ui/Card";
import { Button } from "../components/ui/Button";
import { vaultRescan, vaultStatus, VaultStatus } from "../lib/ipc";

/**
 * 设置页：主题 → Obsidian 连接 → 文件导入 → AI 开关 → 通知权限。
 * 层级：连接状态 > 同步冲突 > 导入 > 偏好。
 */
export default function SettingsPage() {
  const [status, setStatus] = useState<VaultStatus>({ state: "disconnected" });
  const [scanning, setScanning] = useState(false);
  const [scanResult, setScanResult] = useState<string | null>(null);
  const [scanCount, setScanCount] = useState(0);

  useEffect(() => {
    vaultStatus()
      .then(setStatus)
      .catch(() => setStatus({ state: "disconnected" }));
    const un = listen<{ done: number }>("vault://scan", (e) => setScanCount(e.payload.done));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const rescan = async () => {
    setScanning(true);
    setScanResult(null);
    setScanCount(0);
    setStatus((s) =>
      s.state === "connected" ? { state: "scanning", path: s.path } : s
    );
    try {
      const r = await vaultRescan();
      setScanResult(`已扫描 ${r.scanned} 篇笔记 · 关联 ${r.links} 条`);
      setStatus(await vaultStatus());
    } catch (e) {
      setStatus({ state: "error", path: null, message: String(e) });
      setScanResult(null);
    } finally {
      setScanning(false);
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">设置</h2>
      </header>

      <Card>
        <h3>外观</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          「跟随系统」随 macOS 明暗自动切换，重启后保持你的选择
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <ThemeSwitcher />
        </div>
      </Card>

      <Card>
        <div className="page-header">
          <h3>Obsidian 笔记库</h3>
          <ConnectionStatus status={status} />
        </div>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          平台只保存笔记的相对路径与指针，正文始终在你的笔记目录里；写入前会做 hash 校验并生成 .bak 备份
        </p>
        <div
          style={{
            marginTop: "var(--space-3)",
            display: "flex",
            alignItems: "center",
            gap: "var(--space-3)",
            flexWrap: "wrap",
          }}
        >
          <VaultPicker status={status} onChange={setStatus} />
          <Button onClick={rescan} disabled={scanning || status.state === "disconnected"}>
            <RefreshCw size={16} aria-hidden />
            重新扫描
          </Button>
          {scanning && (
            <span className="text-accent" style={{ fontSize: "var(--font-size-sm)" }}>
              正在扫描 <span className="num">{scanCount}</span> 篇…
            </span>
          )}
          {scanResult && (
            <span className="text-success" style={{ fontSize: "var(--font-size-sm)" }}>
              {scanResult}
            </span>
          )}
        </div>
      </Card>

      <Card>
        <div className="page-header">
          <h3>双向同步</h3>
        </div>
        <div style={{ marginTop: "var(--space-2)" }}>
          <VaultWatchPanel />
        </div>
      </Card>

      <Card>
        <div className="page-header">
          <h3>笔记关联</h3>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            仅保存相对路径与 hash，不保存正文
          </span>
        </div>
        <div style={{ marginTop: "var(--space-3)" }}>
          <NoteLinkList />
        </div>
      </Card>

      <Card>
        <h3>备份与恢复</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          每天首次启动自动备份，保留最近 30 份；导出文件不含任何 API key
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <BackupPanel />
        </div>
      </Card>

      <Card>
        <h3>回收站</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          删除的路径、里程碑、技能、卡片、日记与周报都先放这里，30 天内可恢复
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <TrashPanel />
        </div>
      </Card>

      <Card>
        <h3>文件导入</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          一次性初始化数据；导入在事务中执行，出错不会留下半写入
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <ImportPanel />
        </div>
      </Card>

      <Card>
        <h3>AI 增强</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          可选的云端能力，默认关闭；核心功能不依赖它
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <AIToggle />
        </div>
      </Card>

      <Card>
        <h3>通知</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          到期复习会推送桌面提醒；未授权时在应用内提示
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <NotificationPermissionButton />
        </div>
      </Card>
    </div>
  );
}
