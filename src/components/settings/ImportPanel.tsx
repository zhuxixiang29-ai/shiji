import { useEffect, useState } from "react";
import { FileUp } from "lucide-react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { Button } from "../ui/Button";
import {
  importCancel,
  importFiles,
  importRecords,
  ImportRecord,
  ImportResult,
} from "../../lib/ipc";
import { ImportProgress } from "./ImportProgress";

interface ProgressEvent {
  file: string;
  stage: string;
}

/** 文件导入：Markdown / JSON 初始化数据，分阶段进度 + 结果摘要。 */
export function ImportPanel() {
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [results, setResults] = useState<ImportResult[]>([]);
  const [records, setRecords] = useState<ImportRecord[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    importRecords().then(setRecords).catch(() => {});
    const un = listen<ProgressEvent>("import://progress", (e) => setProgress(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const pick = async () => {
    const picked = await open({
      multiple: true,
      filters: [{ name: "Markdown / JSON", extensions: ["md", "markdown", "json"] }],
    });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    setBusy(true);
    setError(null);
    setResults([]);
    try {
      const r = await importFiles(paths);
      setResults(r);
      setRecords(await importRecords());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
      setProgress(null);
    }
  };

  // 协作式取消：后端在阶段边界检查并回滚，已写入的文件不受影响。
  const cancel = async () => {
    try {
      await importCancel();
      setError("正在取消导入…");
    } catch (e) {
      setError(String(e));
    }
  };

  const total = results.reduce((n, r) => n + r.imported, 0);
  const skipped = results.reduce((n, r) => n + r.skipped, 0);
  const errors = results.flatMap((r) => r.errors);

  return (
    <div className="section-stack">
      <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
        <Button onClick={pick} disabled={busy}>
          <FileUp size={16} aria-hidden />
          导入笔记文件
        </Button>
        <Button variant="ghost" onClick={cancel} disabled={!busy}>
          取消导入
        </Button>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          支持带 frontmatter 的 Markdown 与结构化 JSON
        </span>
      </div>

      {progress && <ImportProgress file={progress.file} stage={progress.stage} />}

      {error && <p className="text-danger">{error}</p>}

      {results.length > 0 && (
        <div className="card">
          <div className="page-header">
            <h3>导入结果</h3>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              成功 <span className="num">{total}</span> · 跳过 <span className="num">{skipped}</span> · 错误{" "}
              <span className="num">{errors.length}</span>
            </span>
          </div>
          {errors.length > 0 && (
            <ul style={{ marginTop: "var(--space-2)", paddingLeft: "var(--space-4)" }}>
              {errors.slice(0, 5).map((e, i) => (
                <li key={i} className="text-danger" style={{ fontSize: "var(--font-size-sm)" }}>
                  {e}
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      {records.length > 0 && (
        <details>
          <summary className="muted" style={{ cursor: "pointer", fontSize: "var(--font-size-sm)" }}>
            历史导入记录（{records.length}）
          </summary>
          <ul style={{ marginTop: "var(--space-2)", paddingLeft: "var(--space-4)" }}>
            {records.slice(0, 10).map((r) => (
              <li key={r.id} className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                <span className="num">{r.at.slice(0, 19).replace("T", " ")}</span> · {r.file} · 导入{" "}
                <span className="num">{r.count}</span> 条
                {r.errors && <span className="text-danger"> · {r.errors.slice(0, 60)}</span>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
