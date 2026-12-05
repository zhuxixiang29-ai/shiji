import { useCallback, useEffect, useMemo, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { FileText, FolderOpen, Loader2, RefreshCw, Search, Sparkles } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { MarkdownView } from "../components/notes/MarkdownView";
import { NoteCardGenerator } from "../components/ai/NoteCardGenerator";
import {
  NoteDetail,
  NoteRow,
  NoteStats,
  noteBody,
  noteList,
  noteReindex,
  noteStats,
  vaultPick,
  vaultScan,
} from "../lib/ipc";

const ENTITY_LABEL: Record<string, string> = {
  skill: "技能",
  path: "路径",
  review_card: "复习卡",
  note: "笔记",
};

function fmtDate(iso: string | null): string {
  if (!iso) return "还没同步过";
  return iso.slice(0, 16).replace("T", " ");
}

/**
 * 笔记页：左侧按目录分组的笔记列表（可搜索），右侧阅读正文。
 * 笔记本身是俯视全部内容的入口 —— 不依赖 frontmatter，
 * 正文留在 vault，这里只读不写。
 */
export default function NotesPage() {
  const [stats, setStats] = useState<NoteStats | null>(null);
  const [rows, setRows] = useState<NoteRow[] | null>(null);
  const [query, setQuery] = useState("");
  const [active, setActive] = useState<string | null>(null);
  const [detail, setDetail] = useState<NoteDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<"idle" | "scanning" | "picking">("idle");
  const [notice, setNotice] = useState<string | null>(null);
  const [generatorOpen, setGeneratorOpen] = useState(false);

  const loadStats = useCallback(async () => {
    const s = await noteStats();
    setStats(s);
    return s;
  }, []);

  const loadRows = useCallback(async (kw: string) => {
    const list = await noteList(kw);
    setRows(list);
    return list;
  }, []);

  // 首次进入：概览 + 列表；有笔记就默认打开第一篇
  useEffect(() => {
    (async () => {
      try {
        const [s, list] = await Promise.all([loadStats(), loadRows("")]);
        if (s.total > 0 && list.length > 0) setActive((cur) => cur ?? list[0].rel_path);
      } catch (e) {
        setError(String(e));
      }
    })();
  }, [loadStats, loadRows]);

  /**
   * 从全局搜索点进来（?note=<相对路径>）：直接打开那一篇。
   * 路径可能不在当前搜索范围里，所以不做「在列表里才打开」的限制 ——
   * noteBody 找不到会自己报错，比静默停在第一篇更诚实。
   */
  const [params] = useSearchParams();
  const deepNote = params.get("note");
  useEffect(() => {
    if (!deepNote) return;
    setActive(deepNote);
  }, [deepNote]);

  // 搜索防抖：300ms 后再查，输入过程中不打断
  useEffect(() => {
    const t = window.setTimeout(() => {
      loadRows(query).catch((e) => setError(String(e)));
    }, 300);
    return () => window.clearTimeout(t);
  }, [query, loadRows]);

  // 选中即读正文
  useEffect(() => {
    if (!active) {
      setDetail(null);
      return;
    }
    let alive = true;
    setLoadingDetail(true);
    setError(null);
    noteBody(active)
      .then((d) => {
        if (alive) setDetail(d);
      })
      .catch((e) => {
        if (alive) {
          setDetail(null);
          setError(String(e));
        }
      })
      .finally(() => {
        if (alive) setLoadingDetail(false);
      });
    return () => {
      alive = false;
    };
  }, [active]);

  const groups = useMemo(() => {
    const map = new Map<string, NoteRow[]>();
    for (const r of rows ?? []) {
      const key = r.dir || "（笔记库根目录）";
      const arr = map.get(key);
      if (arr) arr.push(r);
      else map.set(key, [r]);
    }
    return [...map.entries()];
  }, [rows]);

  const scan = async () => {
    setBusy("scanning");
    setError(null);
    setNotice(null);
    try {
      const n = await vaultScan();
      await loadStats();
      const list = await loadRows(query);
      if (!active && list.length > 0) setActive(list[0].rel_path);
      setNotice(`扫描完成，索引到 ${n} 篇笔记`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("idle");
    }
  };

  const pickVault = async () => {
    setBusy("picking");
    setError(null);
    try {
      const status = await vaultPick();
      await loadStats();
      const list = await loadRows(query);
      if (list.length > 0) setActive((cur) => cur ?? list[0].rel_path);
      if (status.state === "error") setError(status.message);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("idle");
    }
  };

  const reindex = async () => {
    if (!active) return;
    setBusy("scanning");
    setError(null);
    try {
      const title = await noteReindex(active);
      setNotice(`已重新索引「${title}」`);
      await loadRows(query);
      setDetail(await noteBody(active));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("idle");
    }
  };

  const connected = Boolean(stats?.vault_path);

  return (
    <div className="page" data-chapter="note">
      <header className="page-header">
        <h2 className="riso-title">笔记</h2>
        <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
          {connected ? (
            <Button onClick={scan} disabled={busy !== "idle"}>
              {busy === "scanning" ? (
                <Loader2 size={16} className="spin" aria-hidden />
              ) : (
                <RefreshCw size={16} aria-hidden />
              )}
              {busy === "scanning" ? "正在扫描…" : "重新扫描"}
            </Button>
          ) : (
            <Button variant="primary" onClick={pickVault} disabled={busy !== "idle"}>
              {busy === "picking" ? (
                <Loader2 size={16} className="spin" aria-hidden />
              ) : (
                <FolderOpen size={16} aria-hidden />
              )}
              {busy === "picking" ? "选择中…" : "选择笔记库"}
            </Button>
          )}
        </div>
      </header>

      {stats && (
        <p className="muted" style={{ fontSize: "var(--font-size-sm)", marginBottom: "var(--space-4)" }}>
          共 <span className="num">{stats.total}</span> 篇 · 已关联{" "}
          <span className="num">{stats.linked}</span> 篇 · <span className="num">{stats.dirs}</span>{" "}
          个目录 · 上次同步 <span className="num">{fmtDate(stats.last_scan)}</span>
          {stats.vault_path && <> · {stats.vault_path}</>}
        </p>
      )}

      {error && <p className="text-danger">{error}</p>}
      {notice && <p className="text-success">{notice}</p>}

      {stats === null || rows === null ? (
        <LoadingSkeleton rows={4} />
      ) : !connected ? (
        <EmptyState
          title="还没有连接笔记库"
          description="拾级 只读你的 Markdown，不改动原文。选一个目录后，所有笔记会出现在这里，也能被 AI 引用、出复习卡。"
          action={
            <div style={{ display: "flex", gap: "var(--space-2)" }}>
              <Button variant="primary" onClick={pickVault}>
                <FolderOpen size={16} aria-hidden />
                选择笔记库目录
              </Button>
              <Link to="/settings">
                <Button variant="ghost">去设置页</Button>
              </Link>
            </div>
          }
        />
      ) : stats.total === 0 ? (
        <EmptyState
          title="笔记库是空的"
          description={`目录 ${stats.vault_path} 里还没有 .md 文件，或者还没扫描过。`}
          action={
            <Button variant="primary" onClick={scan}>
              <RefreshCw size={16} aria-hidden />
              现在扫描
            </Button>
          }
        />
      ) : (
        <div className="notes-layout">
          <Card>
            <label style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
              <Search size={16} aria-hidden />
              <input
                className="input"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="搜索标题或路径"
                aria-label="搜索笔记"
                style={{ width: "100%" }}
              />
            </label>

            <div className="notes-list" style={{ marginTop: "var(--space-4)" }}>
              {rows.length === 0 ? (
                <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  没有匹配「{query}」的笔记
                </p>
              ) : (
                groups.map(([dir, items]) => (
                  <div key={dir} className="notes-group">
                    <div className="notes-group-title">
                      <span>{dir}</span>
                      <span className="num">{items.length}</span>
                    </div>
                    {items.map((r) => (
                      <button
                        key={r.rel_path}
                        type="button"
                        className={`note-item${active === r.rel_path ? " is-active" : ""}`}
                        onClick={() => setActive(r.rel_path)}
                        title={r.rel_path}
                      >
                        <span className="note-item-row">
                          <span>{r.title}</span>
                          <span className="note-item-meta num">
                            {r.entity_type ? ENTITY_LABEL[r.entity_type] ?? r.entity_type : ""}
                          </span>
                        </span>
                      </button>
                    ))}
                  </div>
                ))
              )}
            </div>
          </Card>

          <Card>
            {!active ? (
              <p className="muted">从左侧选一篇笔记开始读</p>
            ) : loadingDetail ? (
              <LoadingSkeleton rows={3} />
            ) : !detail ? (
              <ErrorState message="这篇笔记读不出来，可能已被移动或删除" onRetry={reindex} />
            ) : (
              <>
                <div className="page-header">
                  <div style={{ minWidth: 0 }}>
                    <h3 className="note-reader-title">{detail.title}</h3>
                    <p className="muted" style={{ fontSize: "var(--font-size-sm)", marginTop: "var(--space-1)" }}>
                      {detail.rel_path} · <span className="num">{detail.chars}</span> 字
                      {detail.entity_type && (
                        <>
                          {" · 关联"}
                          {ENTITY_LABEL[detail.entity_type] ?? detail.entity_type} #
                          <span className="num">{detail.entity_id}</span>
                        </>
                      )}
                    </p>
                  </div>
                  <div style={{ display: "flex", gap: "var(--space-2)" }}>
                    <Button variant="ghost" onClick={reindex} disabled={busy !== "idle"}>
                      <RefreshCw size={14} aria-hidden />
                      重新索引
                    </Button>
                    <Button variant="ghost" onClick={() => setGeneratorOpen(true)}>
                      <Sparkles size={14} aria-hidden />
                      从这篇出卡
                    </Button>
                  </div>
                </div>

                {detail.truncated && (
                  <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    正文超过 20 万字，这里只显示前半部分；原文完整保留在文件里。
                  </p>
                )}

                {detail.body.trim() ? (
                  <MarkdownView text={detail.body} />
                ) : (
                  <p className="muted" style={{ marginTop: "var(--space-4)" }}>
                    这篇笔记除了 frontmatter 没有正文。
                  </p>
                )}
              </>
            )}
          </Card>
        </div>
      )}

      {detail && (
        <NoteCardGenerator
          open={generatorOpen}
          onClose={() => setGeneratorOpen(false)}
          preset={{ relPath: detail.rel_path, title: detail.title }}
          onCreated={(count) => setNotice(`已写入 ${count} 张复习卡，可在「复习」里看到`)}
        />
      )}

      {!connected && (
        <p className="muted" style={{ marginTop: "var(--space-4)", fontSize: "var(--font-size-sm)" }}>
          <FileText size={12} aria-hidden /> 笔记正文始终留在你的磁盘上，拾级 只建立索引（标题、路径、字数），不改写、不上传。
        </p>
      )}
    </div>
  );
}
