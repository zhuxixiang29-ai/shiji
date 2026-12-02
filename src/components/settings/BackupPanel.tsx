import { useCallback, useEffect, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { DatabaseZap, Download, HardDriveDownload, Upload } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import {
  backupCreate,
  backupList,
  backupRestore,
  exportAll,
  importAll,
  importInspect,
  BackupEntry,
  ImportPreview,
} from "../../lib/ipc";

function prettySize(bytes: number): string {
  if (bytes > 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/** 备份与恢复：自动备份每日一次，手动可随时落地；导出/导入是全量 JSON。 */
export function BackupPanel() {
  const [list, setList] = useState<BackupEntry[]>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pendingRestore, setPendingRestore] = useState<BackupEntry | null>(null);
  const [preview, setPreview] = useState<{ path: string; data: ImportPreview } | null>(null);

  const reload = useCallback(async () => {
    try {
      setList(await backupList());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const create = async () => {
    setBusy(true);
    setError(null);
    try {
      const entry = await backupCreate();
      setNotice(`已备份：${entry.created_at}`);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const restore = async () => {
    if (!pendingRestore) return;
    setBusy(true);
    setError(null);
    try {
      const outcome = await backupRestore(pendingRestore.name);
      setPendingRestore(null);
      setNotice(`已恢复 ${outcome.from}，恢复前副本：${outcome.safety}`);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const doExport = async () => {
    const stamp = new Date().toISOString().slice(0, 10);
    const path = await save({
      defaultPath: `拾级导出-${stamp}.json`,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!path) return;
    setBusy(true);
    setError(null);
    try {
      const out = await exportAll(path);
      setNotice(`已导出 ${out.tables.reduce((n, t) => n + t.rows, 0)} 条记录到 ${out.path}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const pickImport = async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!picked || Array.isArray(picked)) return;
    setBusy(true);
    setError(null);
    try {
      const data = await importInspect(picked);
      setPreview({ path: picked, data });
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const applyImport = async () => {
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      const out = await importAll(preview.path);
      setPreview(null);
      setNotice(`导入完成，导入前副本：${out.safety}`);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="section-stack">
      <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
        <Button onClick={create} disabled={busy}>
          <DatabaseZap size={16} aria-hidden />
          立即备份
        </Button>
        <Button onClick={doExport} disabled={busy}>
          <Download size={16} aria-hidden />
          导出全部数据
        </Button>
        <Button onClick={pickImport} disabled={busy}>
          <Upload size={16} aria-hidden />
          从文件导入
        </Button>
        {busy && <span className="muted">处理中…</span>}
      </div>

      {notice && <p className="text-success">{notice}</p>}
      {error && <p className="text-danger">{error}</p>}

      {list.length === 0 ? (
        <p className="muted">还没有备份；每天首次启动会自动备份一份。</p>
      ) : (
        <ul style={{ listStyle: "none", padding: 0, margin: 0 }} className="section-stack">
          {list.slice(0, 10).map((b) => (
            <li
              key={b.name}
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: "var(--space-3)",
                flexWrap: "wrap",
              }}
            >
              <span style={{ fontSize: "var(--font-size-sm)" }}>
                <span className="num">{b.created_at}</span> · {prettySize(b.size)}
                {b.kind === "safety" && <span className="badge">恢复前副本</span>}
              </span>
              <Button variant="ghost" onClick={() => setPendingRestore(b)}>
                <HardDriveDownload size={16} aria-hidden />
                恢复此备份
              </Button>
            </li>
          ))}
        </ul>
      )}

      <Dialog
        open={!!pendingRestore}
        title="恢复备份"
        onClose={() => setPendingRestore(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingRestore(null)}>
              取消恢复
            </Button>
            <Button variant="danger" onClick={restore} disabled={busy}>
              覆盖当前数据
            </Button>
          </>
        }
      >
        <p className="muted">
          将用 <span className="num">{pendingRestore?.created_at}</span> 的备份覆盖当前数据。
          覆盖前会自动留一份「恢复前副本」，出问题可以再切回来。
        </p>
      </Dialog>

      <Dialog
        open={!!preview}
        title="导入数据"
        onClose={() => setPreview(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPreview(null)}>
              取消导入
            </Button>
            <Button variant="danger" onClick={applyImport} disabled={busy}>
              覆盖当前数据
            </Button>
          </>
        }
      >
        {preview && (
          <div className="section-stack">
            <p className="muted">
              导出时间 <span className="num">{preview.data.exported_at.slice(0, 19).replace("T", " ")}</span>，
              数据版本 v{preview.data.schema_version}
            </p>
            <ul style={{ listStyle: "none", padding: 0 }}>
              {preview.data.tables
                .filter((t) => t.current > 0 || t.incoming > 0)
                .map((t) => (
                  <li key={t.name} style={{ fontSize: "var(--font-size-sm)" }}>
                    {t.name}：现有 <span className="num">{t.current}</span> 条 → 导入{" "}
                    <span className="num">{t.incoming}</span> 条
                  </li>
                ))}
            </ul>
          </div>
        )}
      </Dialog>
    </div>
  );
}
