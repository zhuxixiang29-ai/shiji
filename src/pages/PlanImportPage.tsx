import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeft,
  CheckCircle2,
  ClipboardPaste,
  FileUp,
  Trash2,
  Undo2,
  XCircle,
} from "lucide-react";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { ErrorState } from "../components/ui/ErrorState";
import {
  ImportCommit,
  ImportParse,
  ImportRow,
  ImportRowStatus,
  PLAN_PRIORITY_LABEL,
  planImportCommit,
  planImportParse,
  planImportParseText,
  planImportUndo,
} from "../lib/ipc";

/** 预览表里的一行：后端结果 + 本地是否勾选。 */
interface DraftRow extends ImportRow {
  key: number;
  include: boolean;
}

const STEP_TITLE = ["选出条目", "预览修正", "导入结果"];

const STATUS_LABEL: Record<ImportRowStatus, string> = {
  ok: "可导入",
  warn: "疑似重复",
  error: "有错误",
};

const STATUS_COLOR: Record<ImportRowStatus, string> = {
  ok: "var(--color-success)",
  warn: "var(--color-chart-series-4)",
  error: "var(--color-danger)",
};

const TEXT_SAMPLE = `# 本周打算

- 读完《汇率的本质》第三章：汇率决定机制 12/1 ~ 12/7 [高]
- 整理保险法第 16 条案例 12/2 (中)
- [ ] 复盘上周复习错题 12/3 至 12/4
  只看错两遍以上的题
- 写一段周报小结 P2`;

const SAMPLE = `计划名称,学习内容,开始日期,截止日期,优先级,备注
读完《汇率的本质》,第三章 + 课后题,2026-12-01,2026-12-07,高,周三前交笔记
整理保险法第 16 条案例,如实告知义务的两个判例,2026-12-02,2026-12-02,中,
复盘上周复习错题,,2026-12-03,2026-12-04,低,只做错两遍以上的`;

/** 计划批量导入：选文件或粘贴清单 → 预览修正 → 单事务提交，10 秒内可整批撤销。 */
export default function PlanImportPage() {
  const navigate = useNavigate();
  const [step, setStep] = useState(0);
  const [mode, setMode] = useState<"file" | "text">("file");
  const [text, setText] = useState("");
  const [parsing, setParsing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [parsed, setParsed] = useState<ImportParse | null>(null);
  const [drafts, setDrafts] = useState<DraftRow[]>([]);
  const [result, setResult] = useState<ImportCommit | null>(null);
  const [undoLeft, setUndoLeft] = useState(0);
  const [undone, setUndone] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);
  // 解析时判定重复的 (标题|开始日) 组合：用户改动后仍按这套判定
  const dupKeys = useRef<Set<string>>(new Set());

  const applyParsed = useCallback((r: ImportParse) => {
    dupKeys.current = new Set(
      r.rows.filter((x) => x.status === "warn").map((x) => `${x.title}|${x.start_date}`)
    );
    setParsed(r);
    setDrafts(r.rows.map((x, i) => ({ ...x, key: i, include: x.status === "ok" })));
    setResult(null);
    setUndone(null);
    setStep(1);
  }, []);

  const parsePath = useCallback(
    async (path: string) => {
      setParsing(true);
      setError(null);
      try {
        applyParsed(await planImportParse(path));
      } catch (e) {
        setError(String(e));
        setStep(0);
      } finally {
        setParsing(false);
      }
    },
    [applyParsed]
  );

  const parsePasted = useCallback(async () => {
    setParsing(true);
    setError(null);
    try {
      applyParsed(await planImportParseText(text));
    } catch (e) {
      setError(String(e));
      setStep(0);
    } finally {
      setParsing(false);
    }
  }, [applyParsed, text]);

  // 拖拽入窗：只接第一个文件，路径交给后端解析
  const parseRef = useRef(parsePath);
  parseRef.current = parsePath;
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "over") {
          setDragOver(true);
        } else if (p.type === "drop") {
          setDragOver(false);
          const path = p.paths[0];
          if (path) {
            setMode("file");
            void parseRef.current(path);
          }
        } else {
          setDragOver(false);
        }
      })
      .then((f) => {
        unlisten = f;
      });
    return () => unlisten?.();
  }, []);

  const pick = async () => {
    const picked = await open({
      multiple: false,
      filters: [
        { name: "表格文件", extensions: ["csv", "tsv", "txt", "xlsx", "xls", "xlsm", "ods"] },
      ],
    });
    if (typeof picked === "string") void parsePath(picked);
  };

  /** 改一行就地重算状态：错误行不能提交，重复行默认不勾。 */
  const patchRow = (key: number, patch: Partial<DraftRow>) => {
    setDrafts((list) => {
      const seen = new Set<string>();
      return list.map((d) => {
        const next = d.key === key ? { ...d, ...patch } : d;
        let status: ImportRowStatus = "ok";
        let message: string | null = null;
        if (!next.title.trim()) {
          status = "error";
          message = "计划名称不能为空";
        } else if (!next.start_date) {
          status = "error";
          message = "填上开始日期";
        } else if (!next.end_date) {
          status = "error";
          message = "填上截止日期";
        } else if (next.end_date < next.start_date) {
          status = "error";
          message = "截止日期早于开始日期";
        } else {
          const k = `${next.title.trim()}|${next.start_date}`;
          if (dupKeys.current.has(k) || seen.has(k)) {
            status = "warn";
            message = "库里已有同名同起止日的计划";
          }
          seen.add(k);
        }
        // 错误行修好之后自动回到勾选状态，省得再点一次
        const include = d.status === "error" && status !== "error" ? true : next.include;
        return { ...next, status, message, include };
      });
    });
  };

  const removeRow = (key: number) => {
    setDrafts((list) => list.filter((d) => d.key !== key));
  };

  const submittable = useMemo(() => drafts.filter((d) => d.status !== "error"), [drafts]);
  const selected = useMemo(() => submittable.filter((d) => d.include), [submittable]);
  const allSelected = submittable.length > 0 && selected.length === submittable.length;
  const errorCount = drafts.length - submittable.length;
  const warnCount = drafts.filter((d) => d.status === "warn").length;

  const toggleAll = () => {
    const target = !allSelected;
    setDrafts((list) =>
      list.map((d) => (d.status === "error" ? d : { ...d, include: target }))
    );
  };

  const submit = async () => {
    if (!parsed || selected.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      const r = await planImportCommit({
        file: parsed.file,
        sheet: parsed.sheet,
        rows: selected.map((d) => ({
          title: d.title.trim(),
          content: d.content,
          start_date: d.start_date,
          end_date: d.end_date,
          priority: d.priority,
          note: d.note,
        })),
      });
      setResult(r);
      setStep(2);
      setUndoLeft(10);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const undo = async () => {
    if (!result) return;
    setBusy(true);
    try {
      const n = await planImportUndo(result.batch_id);
      setUndone(`已撤销 ${n} 条，计划在设置页「回收站」里，30 天内可恢复`);
      setUndoLeft(0);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  // 撤销窗口：10 秒，归零后按钮消失
  useEffect(() => {
    if (step !== 2 || undoLeft <= 0) return;
    const t = window.setTimeout(() => setUndoLeft((n) => n - 1), 1000);
    return () => window.clearTimeout(t);
  }, [step, undoLeft]);

  const restart = () => {
    setParsed(null);
    setDrafts([]);
    setResult(null);
    setUndone(null);
    setUndoLeft(0);
    setStep(0);
  };

  return (
    <div className="page">
      <header className="page-header">
        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
          <Button variant="ghost" onClick={() => navigate("/plans")}>
            <ArrowLeft size={16} aria-hidden />
            回到计划
          </Button>
          <h2 className="riso-title">批量导入</h2>
        </div>
        <span className="muted">CSV / Excel 或直接粘贴清单，导入前能逐行改</span>
      </header>

      <div style={{ display: "flex", gap: "var(--space-3)", flexWrap: "wrap" }}>
        {STEP_TITLE.map((label, i) => (
          <span
            key={label}
            className="badge"
            style={{
              color: i === step ? "var(--color-accent-text)" : "var(--color-text-muted)",
              borderColor:
                i === step ? "var(--color-accent)" : "var(--color-border-default)",
            }}
          >
            {i + 1}. {label}
          </span>
        ))}
      </div>

      {error && <ErrorState message={error} />}

      {step === 0 && (
        <>
          <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
            <Button
              variant={mode === "file" ? "primary" : "ghost"}
              onClick={() => setMode("file")}
            >
              <FileUp size={16} aria-hidden />
              从文件导入
            </Button>
            <Button
              variant={mode === "text" ? "primary" : "ghost"}
              onClick={() => setMode("text")}
            >
              <ClipboardPaste size={16} aria-hidden />
              粘贴清单
            </Button>
          </div>

          {mode === "file" ? (
            <>
              <Card
                style={{
                  borderStyle: dragOver ? "solid" : "dashed",
                  borderColor: dragOver ? "var(--color-accent)" : "var(--color-border-default)",
                  textAlign: "center",
                  padding: "var(--space-6)",
                }}
              >
                <FileUp size={32} aria-hidden />
                <h3 style={{ marginTop: "var(--space-3)" }}>
                  {parsing ? "正在读文件…" : "把表格拖进来，或者选一个文件"}
                </h3>
                <p className="muted" style={{ marginTop: "var(--space-2)" }}>
                  CSV / TSV / Excel（xlsx、xls、ods）· 单个文件不超过 5 MB · 最多 500 行
                </p>
                <div
                  style={{
                    marginTop: "var(--space-4)",
                    display: "flex",
                    gap: "var(--space-3)",
                    justifyContent: "center",
                  }}
                >
                  <Button variant="primary" onClick={() => void pick()} disabled={parsing}>
                    <FileUp size={16} aria-hidden />
                    选择文件
                  </Button>
                </div>
              </Card>

              <Card>
                <div className="page-header">
                  <h3>表格要有哪几列</h3>
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    列序可以换，认得中英文表头
                  </span>
                </div>
                <div
                  style={{
                    marginTop: "var(--space-3)",
                    display: "grid",
                    gap: "var(--space-2)",
                    fontSize: "var(--font-size-sm)",
                  }}
                >
                  {[
                    ["计划名称", "必填，映射到标题"],
                    ["学习内容", "选填，导入后可查看"],
                    ["开始日期", "选填，留空 = 今天"],
                    ["截止日期", "选填，留空 = 开始日期"],
                    ["优先级", "选填，高/中/低、1/2/3、P0/P1/P2 都认"],
                    ["备注", "选填"],
                  ].map(([name, desc]) => (
                    <div key={name} style={{ display: "flex", gap: "var(--space-3)" }}>
                      <strong style={{ minWidth: "6em" }}>{name}</strong>
                      <span className="muted">{desc}</span>
                    </div>
                  ))}
                </div>
                <p
                  className="muted"
                  style={{ marginTop: "var(--space-4)", fontSize: "var(--font-size-sm)" }}
                >
                  日期认 2026-12-01、2026/12/1、2026年12月1日、12/1/2026 和 Excel 日期单元格。
                  CSV 用 UTF-8 或 GBK 都行。
                </p>
                <pre
                  style={{
                    marginTop: "var(--space-3)",
                    padding: "var(--space-3)",
                    background: "var(--color-bg-base)",
                    border: "var(--border-width) solid var(--color-border-default)",
                    borderRadius: "var(--radius-sm)",
                    overflowX: "auto",
                    fontFamily: "var(--font-mono)",
                    fontSize: "var(--font-size-xs)",
                  }}
                >
                  {SAMPLE}
                </pre>
              </Card>
            </>
          ) : (
            <>
              <Card>
                <div className="page-header">
                  <h3>把清单粘进来</h3>
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    <span className="num">{text.length}</span> 字 · 最多 200 条
                  </span>
                </div>
                <textarea
                  className="textarea"
                  value={text}
                  onChange={(e) => setText(e.target.value)}
                  placeholder={TEXT_SAMPLE}
                  rows={12}
                  aria-label="粘贴计划清单"
                  style={{
                    marginTop: "var(--space-3)",
                    width: "100%",
                    fontFamily: "var(--font-mono)",
                    fontSize: "var(--font-size-sm)",
                    lineHeight: 1.7,
                    resize: "vertical",
                  }}
                />
                <div
                  style={{
                    marginTop: "var(--space-3)",
                    display: "flex",
                    gap: "var(--space-2)",
                    flexWrap: "wrap",
                  }}
                >
                  <Button
                    variant="primary"
                    onClick={() => void parsePasted()}
                    disabled={parsing || !text.trim()}
                  >
                    {parsing ? "正在解析…" : "解析这段文本"}
                  </Button>
                  <Button variant="ghost" onClick={() => setText(TEXT_SAMPLE)} disabled={parsing}>
                    填入示例
                  </Button>
                  <Button
                    variant="ghost"
                    onClick={() => setText("")}
                    disabled={parsing || text.length === 0}
                  >
                    清空粘贴框
                  </Button>
                </div>
              </Card>

              <Card>
                <div className="page-header">
                  <h3>怎么放才能认出来</h3>
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    一行一条，Markdown 列表直接粘
                  </span>
                </div>
                <ul
                  className="muted"
                  style={{
                    marginTop: "var(--space-3)",
                    paddingLeft: "var(--space-4)",
                    fontSize: "var(--font-size-sm)",
                    display: "grid",
                    gap: "var(--space-2)",
                  }}
                >
                  <li>行首的 - 、* 、1. 、[ ] 、&gt; 会被去掉，勾选过的不影响导入。</li>
                  <li>
                    行内日期认 2026-12-01、12/1、12月1日；两个日期用 ~ 、- 、至 连起来算一段起止。
                  </li>
                  <li>行尾写 [高]、(中)、P0 会变成优先级，没写的按「中」。</li>
                  <li>冒号前面作标题，后面作内容；缩进两格的行接到上一条内容里。</li>
                  <li># 标题、--- 分隔线、空行、代码块围栏都会跳过，不当成计划。</li>
                </ul>
              </Card>
            </>
          )}
        </>
      )}

      {step === 1 && parsed && (
        <>
          <Card>
            <div className="page-header">
              <div>
                <h3>{parsed.file}</h3>
                <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  {parsed.sheet ? `工作表「${parsed.sheet}」· ` : ""}
                  读到 <span className="num">{parsed.total}</span> 行 · 可导入{" "}
                  <span className="num">{submittable.length - warnCount}</span> 条 · 重复{" "}
                  <span className="num">{warnCount}</span> 条 · 错误{" "}
                  <span className="num">{errorCount}</span> 条
                </span>
              </div>
              <div style={{ display: "flex", gap: "var(--space-2)" }}>
                <Button
                  variant="ghost"
                  onClick={() => (mode === "text" ? restart() : void pick())}
                  disabled={busy || parsing}
                >
                  {mode === "text" ? "重新粘贴" : "换一个文件"}
                </Button>
                <Button
                  variant="primary"
                  onClick={() => void submit()}
                  disabled={busy || selected.length === 0}
                >
                  导入选中的 {selected.length} 条
                </Button>
              </div>
            </div>

            {parsed.warnings.length > 0 && (
              <ul
                className="muted"
                style={{
                  marginTop: "var(--space-3)",
                  paddingLeft: "var(--space-4)",
                  fontSize: "var(--font-size-sm)",
                }}
              >
                {parsed.warnings.map((w) => (
                  <li key={w}>{w}</li>
                ))}
              </ul>
            )}

            <div
              style={{
                marginTop: "var(--space-3)",
                display: "flex",
                gap: "var(--space-3)",
                alignItems: "center",
                flexWrap: "wrap",
              }}
            >
              <Button variant="ghost" onClick={toggleAll}>
                {allSelected ? "全不选" : "全选可导入行"}
              </Button>
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                已选 <span className="num">{selected.length}</span> 条
                {errorCount > 0 && " · 有错误的行改好才能导入"}
              </span>
            </div>
          </Card>

          {drafts.map((d) => (
            <Card key={d.key}>
              <div style={{ display: "flex", gap: "var(--space-3)", alignItems: "flex-start" }}>
                <input
                  type="checkbox"
                  checked={d.include}
                  disabled={d.status === "error"}
                  onChange={(e) => patchRow(d.key, { include: e.target.checked })}
                  aria-label={`选入第 ${d.row} 行`}
                  style={{ marginTop: "var(--space-2)" }}
                />
                <div style={{ flex: "1 1 auto", display: "grid", gap: "var(--space-2)" }}>
                  <div style={{ display: "flex", gap: "var(--space-3)", alignItems: "center" }}>
                    <input
                      className="input"
                      value={d.title}
                      onChange={(e) => patchRow(d.key, { title: e.target.value })}
                      aria-label={`第 ${d.row} 行计划名称`}
                      style={{ flex: "1 1 auto" }}
                    />
                    <span
                      className="badge"
                      style={{
                        color: STATUS_COLOR[d.status],
                        borderColor: STATUS_COLOR[d.status],
                        whiteSpace: "nowrap",
                      }}
                    >
                      {STATUS_LABEL[d.status]}
                    </span>
                  </div>

                  <div
                    style={{
                      display: "flex",
                      gap: "var(--space-2)",
                      flexWrap: "wrap",
                      alignItems: "center",
                    }}
                  >
                    <span className="muted" style={{ fontSize: "var(--font-size-xs)" }}>
                      第 {d.row} 行
                    </span>
                    <input
                      className="input"
                      type="date"
                      value={d.start_date}
                      onChange={(e) => patchRow(d.key, { start_date: e.target.value })}
                      aria-label={`第 ${d.row} 行开始日期`}
                    />
                    <span className="muted">~</span>
                    <input
                      className="input"
                      type="date"
                      value={d.end_date}
                      onChange={(e) => patchRow(d.key, { end_date: e.target.value })}
                      aria-label={`第 ${d.row} 行截止日期`}
                    />
                    <select
                      className="select"
                      value={d.priority}
                      onChange={(e) => patchRow(d.key, { priority: Number(e.target.value) })}
                      aria-label={`第 ${d.row} 行优先级`}
                    >
                      {[1, 2, 3].map((p) => (
                        <option key={p} value={p}>
                          {PLAN_PRIORITY_LABEL[p]}
                        </option>
                      ))}
                    </select>
                    <input
                      className="input"
                      value={d.note ?? ""}
                      onChange={(e) =>
                        patchRow(d.key, { note: e.target.value ? e.target.value : null })
                      }
                      placeholder="备注"
                      aria-label={`第 ${d.row} 行备注`}
                      style={{ flex: "1 1 12em" }}
                    />
                    <Button variant="ghost" onClick={() => removeRow(d.key)}>
                      <Trash2 size={16} aria-hidden />
                      移除这行
                    </Button>
                  </div>

                  {d.content && (
                    <p
                      className="muted"
                      style={{ fontSize: "var(--font-size-sm)", whiteSpace: "pre-wrap" }}
                    >
                      {d.content.length > 160 ? `${d.content.slice(0, 160)}…` : d.content}
                    </p>
                  )}
                  {d.message && (
                    <p style={{ fontSize: "var(--font-size-sm)", color: STATUS_COLOR[d.status] }}>
                      {d.message}
                    </p>
                  )}
                </div>
              </div>
            </Card>
          ))}

          {drafts.length === 0 && (
            <Card>
              <p className="muted">这一批的行都被移除了。换一个文件，或者回到计划页手写一条。</p>
            </Card>
          )}
        </>
      )}

      {step === 2 && result && (
        <Card>
          <div className="page-header">
            <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
              <CheckCircle2 size={24} aria-hidden style={{ color: "var(--color-success)" }} />
              <h3>
                导入 {result.imported} 条
                {result.skipped > 0 && `，跳过 ${result.skipped} 条`}
              </h3>
            </div>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              来自 {parsed?.file} · 今天起就在计划列表里
            </span>
          </div>

          {result.errors.length > 0 && (
            <div style={{ marginTop: "var(--space-3)" }}>
              <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                跳过的行：
              </p>
              <ul
                className="muted"
                style={{ paddingLeft: "var(--space-4)", fontSize: "var(--font-size-sm)" }}
              >
                {result.errors.map((e) => (
                  <li key={e}>{e}</li>
                ))}
              </ul>
            </div>
          )}

          {undone ? (
            <p className="muted" style={{ marginTop: "var(--space-4)" }}>
              {undone}
            </p>
          ) : (
            <div
              style={{
                marginTop: "var(--space-4)",
                display: "flex",
                gap: "var(--space-3)",
                alignItems: "center",
                flexWrap: "wrap",
              }}
            >
              {undoLeft > 0 ? (
                <>
                  <Button variant="danger" onClick={() => void undo()} disabled={busy}>
                    <Undo2 size={16} aria-hidden />
                    撤销这 {result.imported} 条
                  </Button>
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    <span className="num">{undoLeft}</span> 秒后不再提供撤销
                  </span>
                </>
              ) : (
                <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  撤销窗口已过；要撤回就去计划列表逐条删，或者回收站里恢复
                </span>
              )}
            </div>
          )}

          <div style={{ marginTop: "var(--space-5)", display: "flex", gap: "var(--space-3)" }}>
            <Button variant="primary" onClick={() => navigate("/plans")}>
              去计划列表
            </Button>
            <Button variant="ghost" onClick={restart}>
              再导一批
            </Button>
          </div>
        </Card>
      )}

      {step === 1 && (
        <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          <XCircle size={14} aria-hidden /> 红行改好之前不会提交；黄行是疑似重复，默认没勾。
        </p>
      )}
    </div>
  );
}
