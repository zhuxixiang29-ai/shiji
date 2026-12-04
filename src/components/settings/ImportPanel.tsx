import { useEffect, useRef, useState } from "react";
import { FileUp, Loader2 } from "lucide-react";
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

type Phase = "idle" | "picking" | "importing";

/**
 * 文件导入：Markdown / JSON 初始化数据，分阶段进度 + 结果摘要。
 *
 * 两个按钮各只允许一个在途：选文件与导入都不轻，
 * 连点会叠出多个系统面板，看起来就像卡死，所以用 phase 统一上锁。
 */
export function ImportPanel() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [progress, setProgress] = useState<ProgressEvent | null>(null);
  const [results, setResults] = useState<ImportResult[]>([]);
  const [records, setRecords] = useState<ImportRecord[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [elapsed, setElapsed] = useState(0);
  const pickedCount = useRef(0);

  useEffect(() => {
    importRecords().then(setRecords).catch(() => {});
    const un = listen<ProgressEvent>("import://progress", (e) => setProgress(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  // 导入中显示已用时：超过 3 秒就说明在处理，不是没反应
  useEffect(() => {
    if (phase !== "importing") {
      setElapsed(0);
      return;
    }
    const started = Date.now();
    const timer = window.setInterval(() => setElapsed(Math.floor((Date.now() - started) / 1000)), 500);
    return () => window.clearInterval(timer);
  }, [phase]);

  const busy = phase !== "idle";

  const pick = async () => {
    if (busy) return;
    setPhase("picking");
    setError(null);
    setResults([]);
    setProgress(null);
    try {
      const picked = await open({
        multiple: true,
        filters: [{ name: "Markdown / JSON", extensions: ["md", "markdown", "json"] }],
      });
      if (!picked) {
        setPhase("idle"); // 用户取消：退回原位
        return;
      }
      const paths = Array.isArray(picked) ? picked : [picked];
      pickedCount.current = paths.length;
      setPhase("importing");
      const r = await importFiles(paths);
      setResults(r);
      setRecords(await importRecords());
    } catch (e) {
      setError(String(e));
    } finally {
      setPhase("idle");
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
  const hints = results.flatMap((r) => r.hints);

  return (
    <div className="section-stack">
      <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)", flexWrap: "wrap" }}>
        <Button onClick={pick} disabled={busy}>
          {busy ? <Loader2 size={16} className="spin" aria-hidden /> : <FileUp size={16} aria-hidden />}
          {phase === "picking" ? "选择文件中…" : phase === "importing" ? "正在导入…" : "导入笔记文件"}
        </Button>
        <Button variant="ghost" onClick={cancel} disabled={phase !== "importing"}>
          取消导入
        </Button>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          Markdown 会进笔记库并索引；frontmatter 里的 title / skill / path 额外建复习卡与关联
        </span>
      </div>

      {phase === "importing" && (
        <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          正在处理 <span className="num">{pickedCount.current}</span> 个文件 · 已用{" "}
          <span className="num">{elapsed}</span> 秒
          {elapsed >= 3 && " · 大笔记库会久一些，可以继续浏览其它页面"}
        </p>
      )}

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

          {/* 逐文件给出结论：哪一个文件写进去了、写到了哪里、为什么没写 */}
          <ul style={{ marginTop: "var(--space-3)", paddingLeft: "var(--space-4)" }}>
            {results.map((r, i) => (
              <li key={`${r.file}-${i}`} style={{ marginBottom: "var(--space-2)" }}>
                <span>{r.file}</span>
                <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  {" "}· 导入 <span className="num">{r.imported}</span> 条
                  {r.skipped > 0 && (
                    <>
                      {" "}· 跳过 <span className="num">{r.skipped}</span> 条
                    </>
                  )}
                  {r.imported === 0 && r.errors.length === 0 && "（这次没有可写入的内容）"}
                </span>
                {r.hints.map((h, k) => (
                  <p key={k} className="muted" style={{ fontSize: "var(--font-size-sm)", margin: "2px 0 0" }}>
                    {h}
                  </p>
                ))}
              </li>
            ))}
          </ul>

          {errors.length > 0 && (
            <ul style={{ marginTop: "var(--space-2)", paddingLeft: "var(--space-4)" }}>
              {errors.slice(0, 5).map((e, i) => (
                <li key={i} className="text-danger" style={{ fontSize: "var(--font-size-sm)" }}>
                  {e}
                </li>
              ))}
            </ul>
          )}

          {results.some((r) => r.note_path) && (
            <p className="muted" style={{ marginTop: "var(--space-3)", fontSize: "var(--font-size-sm)" }}>
              Markdown 已进笔记库，去「笔记」页可以读到正文；{hints.length > 0 && "上面写了具体落在哪一篇。"}
            </p>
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
