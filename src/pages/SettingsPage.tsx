import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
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
import { ReminderPanel } from "../components/settings/ReminderPanel";
import { ExportPanel } from "../components/settings/ExportPanel";
import { Card } from "../components/ui/Card";
import { Button } from "../components/ui/Button";
import { vaultRescan, vaultStatus, VaultStatus, learningGuideImport } from "../lib/ipc";

/**
 * 设置页：主题 → Obsidian 连接 → 文件导入 → AI 开关 → 通知权限。
 * 层级：连接状态 > 同步冲突 > 导入 > 偏好。
 */
export default function SettingsPage() {
  const [status, setStatus] = useState<VaultStatus>({ state: "disconnected" });
  const [scanning, setScanning] = useState(false);
  const [scanResult, setScanResult] = useState<string | null>(null);
  const [scanCount, setScanCount] = useState(0);
  const [guideBusy, setGuideBusy] = useState(false);
  const [guideResult, setGuideResult] = useState<string | null>(null);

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

  const importGuide = async () => {
    setGuideBusy(true);
    setGuideResult(null);
    try {
      const rel = await learningGuideImport();
      setGuideResult(`已写入 ${rel}`);
    } catch (e) {
      setGuideResult(String(e));
    } finally {
      setGuideBusy(false);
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
        <div
          style={{
            marginTop: "var(--space-3)",
            display: "flex",
            alignItems: "center",
            gap: "var(--space-3)",
            flexWrap: "wrap",
          }}
        >
          <Button onClick={() => void importGuide()} disabled={guideBusy || status.state === "disconnected"}>
            导入外派学习指引
          </Button>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            模板第二张表的六条要点（教育保险 3 条、燃气 3 条），写进「导入」目录；已存在则不覆盖
          </span>
          {guideResult && (
            <span className="text-success" style={{ fontSize: "var(--font-size-sm)" }}>
              {guideResult}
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
            笔记的整体浏览与阅读在左侧「笔记」页；这里只列挂了实体的那些
          </span>
        </div>
        <p style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          <Link to="/notes">打开「笔记」页 →</Link>
        </p>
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
        <h3>导出表格</h3>
        <ExportPanel />
      </Card>

      <Card>
        <h3>回收站</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          删除的目标、项目、里程碑、技能、卡片、日记与周报都先放这里，30 天内可恢复
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <TrashPanel />
        </div>
      </Card>

      <Card>
        <h3>文件导入</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          Markdown 会复制进笔记库并建索引（无 frontmatter 也收）；JSON 用于初始化技能 / 路径 / 复习卡。导入在事务中执行，出错不会留下半写入
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <ImportPanel />
        </div>
      </Card>

      <Card>
        <h3>AI 增强</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          可选的云端能力，默认关闭；不开也能用全部核心功能，开启后才会联网
        </p>

        <div style={{ marginTop: "var(--space-3)" }}>
          <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            开启后有四个入口：
          </p>
          <ul className="ai-capability-list">
            <li>
              <strong>总结日记</strong>
              <span className="muted">日记条目旁的「总结这条」，压成「做了什么 / 收获 / 待解决」，确认后追加到那条日记</span>
            </li>
            <li>
              <strong>笔记出卡</strong>
              <span className="muted">复习页「从笔记出卡」，读一篇关联笔记生成 3–5 张卡片，逐张改完再写入队列</span>
            </li>
            <li>
              <strong>问今天</strong>
              <span className="muted">今日页带上今日待办、最近三天日记、最多两篇关联笔记，回答末尾标注依据</span>
            </li>
            <li>
              <strong>周报复盘</strong>
              <span className="muted">周报页按「完成 / 收获 / 问题 / 下周」四段给建议，逐段填入，不覆盖你写过的内容</span>
            </li>
          </ul>
        </div>

        <div style={{ marginTop: "var(--space-3)" }}>
          <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            发送范围：只有上面点名的那几段文本，单次不超过 4000 字，超出部分截断并提示。API Key 存在系统钥匙串，不进数据库、不进导出文件、不进日志。关闭开关后所有入口消失，不会发起任何请求。
          </p>
        </div>

        <div style={{ marginTop: "var(--space-3)" }}>
          <AIToggle />
        </div>
      </Card>

      <Card>
        <h3>提醒</h3>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          任务到期提醒、每天固定的「今日清单」，以及桌面通知权限都在这里管
        </p>
        <div style={{ marginTop: "var(--space-3)" }}>
          <ReminderPanel />
        </div>
      </Card>
    </div>
  );
}
