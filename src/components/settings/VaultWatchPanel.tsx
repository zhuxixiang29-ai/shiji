import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Radio, Square } from "lucide-react";
import { Button } from "../ui/Button";
import {
  vaultWatchStart,
  vaultWatchStatus,
  vaultWatchStop,
  WatchStatus,
} from "../../lib/ipc";

interface VaultChange {
  rel_path: string;
  kind: string;
}

function shortPath(p: string, keep = 2): string {
  const parts = p.split(/[\\/]/).filter(Boolean);
  return parts.length <= keep ? p : `…/${parts.slice(-keep).join("/")}`;
}

/**
 * 双向同步：notify 监听 vault，外部改动防抖后回流平台。
 * 面板只负责开关与最近事件，写回逻辑在 vault 模块。
 */
export function VaultWatchPanel() {
  const [status, setStatus] = useState<WatchStatus>({ watching: false, path: null });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [recent, setRecent] = useState<VaultChange[]>([]);

  useEffect(() => {
    vaultWatchStatus()
      .then(setStatus)
      .catch(() => setStatus({ watching: false, path: null }));
    const un = listen<VaultChange>("vault://changed", (e) => {
      setRecent((prev) => [e.payload, ...prev].slice(0, 5));
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  const run = async (fn: () => Promise<WatchStatus>) => {
    setBusy(true);
    setError(null);
    try {
      setStatus(await fn());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div>
      <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
        {status.watching
          ? "正在监听笔记目录：外部改动会在 3 秒内回流平台"
          : "未监听：在 Obsidian 里的修改不会自动同步，可手动重新扫描"}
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
        {status.watching ? (
          <Button onClick={() => run(vaultWatchStop)} disabled={busy}>
            <Square size={16} aria-hidden />
            停止监听
          </Button>
        ) : (
          <Button variant="primary" onClick={() => run(vaultWatchStart)} disabled={busy}>
            <Radio size={16} aria-hidden />
            开始监听
          </Button>
        )}
        <span
          className={status.watching ? "text-success" : "muted"}
          style={{ fontSize: "var(--font-size-sm)" }}
        >
          {status.watching ? `监听中 · ${shortPath(status.path ?? "")}` : "已停止"}
        </span>
        {error && (
          <span className="text-danger" style={{ fontSize: "var(--font-size-sm)" }}>
            {error}
          </span>
        )}
      </div>

      {recent.length > 0 && (
        <ul
          style={{
            marginTop: "var(--space-3)",
            display: "flex",
            flexDirection: "column",
            gap: "var(--space-1)",
            listStyle: "none",
          }}
        >
          {recent.map((c, i) => (
            <li key={`${c.rel_path}-${i}`} className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              已同步 <span className="num">{c.rel_path}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
