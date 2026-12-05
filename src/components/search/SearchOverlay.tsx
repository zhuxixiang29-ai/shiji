import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  BookOpen,
  CalendarCheck,
  ClipboardCheck,
  CornerDownLeft,
  ListTodo,
  Search,
  Target,
} from "lucide-react";
import { SearchHit, SearchKind, SearchOmitted, globalSearch } from "../../lib/ipc";

const KIND_LABEL: Record<SearchKind, string> = {
  plan: "任务",
  note: "笔记",
  diary: "日记",
  retro: "复盘",
  goal: "目标",
};

const KIND_ICON = {
  plan: ListTodo,
  note: BookOpen,
  diary: CalendarCheck,
  retro: ClipboardCheck,
  goal: Target,
} as const;

/** 命中之后去哪儿：每一条都落到能直接看见它的页面 */
function hrefOf(hit: SearchHit): string {
  switch (hit.kind) {
    case "plan":
      return `/plans?plan=${hit.id}`;
    case "note":
      return `/notes?note=${encodeURIComponent(hit.id)}`;
    case "diary":
      return `/diary?date=${hit.date}`;
    case "retro":
      return `/retro?kind=${hit.sub ?? "week"}&start=${hit.date}`;
    case "goal":
      return `/goals?goal=${hit.id}`;
  }
}

/**
 * 全局搜索浮层（0.14.0）。
 *
 * 只搜「标题与少量正文」：任务的书名号、标题、备注，笔记的标题与路径，
 * 日记和复盘的正文，目标的标题与初衷。笔记全文在磁盘上，打开后再读 ——
 * 搜索阶段去逐篇读文件，一次按键就要扫几百个文件，得不偿失。
 *
 * 快捷键 Cmd/Ctrl + K；侧栏的「搜索」按钮走同一个入口。
 */
export function SearchOverlay() {
  const navigate = useNavigate();
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  /** 每类被名额截掉多少条：用来在分组标题上标「显示 11 / 83 条」 */
  const [omitted, setOmitted] = useState<SearchOmitted[]>([]);
  const [active, setActive] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  /** 每次请求带一个序号：慢的那次回来不能盖掉新结果 */
  const seq = useRef(0);

  const show = useCallback(() => {
    setOpen(true);
    setQ("");
    setHits([]);
    setOmitted([]);
    setActive(0);
    setError(null);
    window.setTimeout(() => inputRef.current?.focus(), 0);
  }, []);

  const hide = useCallback(() => setOpen(false), []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen((v) => {
          if (v) return false;
          window.setTimeout(() => inputRef.current?.focus(), 0);
          return true;
        });
        setQ("");
      }
      if (e.key === "Escape") setOpen(false);
    };
    const onAsk = () => show();
    window.addEventListener("keydown", onKey);
    window.addEventListener("shiji:open-search", onAsk);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("shiji:open-search", onAsk);
    };
  }, [show]);

  useEffect(() => {
    if (!open) return;
    const term = q.trim();
    if (term.length === 0) {
      setHits([]);
      setOmitted([]);
      setLoading(false);
      return;
    }
    setLoading(true);
    const mine = ++seq.current;
    // 输入停下来再查：每敲一个字都查一遍，结果会在眼前跳
    const timer = window.setTimeout(() => {
      globalSearch(term, 20)
        .then((res) => {
          if (seq.current !== mine) return;
          setHits(res.hits);
          setOmitted(res.omitted);
          setActive(0);
          setError(null);
        })
        .catch((e) => {
          if (seq.current !== mine) return;
          setError(String(e));
          setHits([]);
          setOmitted([]);
        })
        .finally(() => {
          if (seq.current === mine) setLoading(false);
        });
    }, 180);
    return () => window.clearTimeout(timer);
  }, [q, open]);

  const go = useCallback(
    (hit: SearchHit) => {
      setOpen(false);
      navigate(hrefOf(hit));
    },
    [navigate]
  );

  const onInputKey = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => Math.min(i + 1, Math.max(hits.length - 1, 0)));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter") {
      const hit = hits[active];
      if (hit) go(hit);
    }
  };

  const grouped = useMemo(() => {
    const order: SearchKind[] = ["plan", "note", "diary", "retro", "goal"];
    return order
      .map((kind) => ({ kind, rows: hits.filter((h) => h.kind === kind) }))
      .filter((g) => g.rows.length > 0);
  }, [hits]);

  /** 每类被截掉的条数：组标题上标「显示 11 / 83 条」，别让人以为只有这些 */
  const restOf = useMemo(() => {
    const m = new Map<SearchKind, number>();
    for (const o of omitted) m.set(o.kind, o.remaining);
    return m;
  }, [omitted]);

  const total = hits.length + omitted.reduce((n, o) => n + o.remaining, 0);

  if (!open) return null;

  let index = -1;
  return (
    <div
      className="search-backdrop"
      onClick={(e) => e.target === e.currentTarget && hide()}
    >
      <div className="card search-panel" role="dialog" aria-modal="true" aria-label="全局搜索">
        <div className="search-head">
          <Search size={18} aria-hidden />
          <input
            ref={inputRef}
            className="search-input"
            value={q}
            placeholder="搜任务、笔记、日记、复盘、目标"
            aria-label="搜索内容"
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={onInputKey}
          />
          <kbd className="search-kbd">Esc</kbd>
        </div>

        <div className="search-body">
          {error && <p className="weekly-hint">{error}</p>}
          {!error && q.trim() === "" && (
            <p className="muted search-tip">输入关键词。标题里有的会排在前面。</p>
          )}
          {!error && q.trim() !== "" && !loading && hits.length === 0 && (
            <p className="muted search-tip">
              没有找到「{q.trim()}」。换个词，或者少输几个字试试。
            </p>
          )}
          {grouped.map((g) => {
            const Icon = KIND_ICON[g.kind];
            const rest = restOf.get(g.kind) ?? 0;
            return (
              <div key={g.kind} className="search-group">
                <p className="search-group-title">
                  <span>{KIND_LABEL[g.kind]}</span>
                  {rest > 0 && (
                    <span className="muted">
                      显示 {g.rows.length} / {g.rows.length + rest} 条
                    </span>
                  )}
                </p>
                {g.rows.map((hit) => {
                  index += 1;
                  const i = index;
                  return (
                    <button
                      key={`${hit.kind}-${hit.id}`}
                      type="button"
                      className={i === active ? "search-item is-active" : "search-item"}
                      onMouseEnter={() => setActive(i)}
                      onClick={() => go(hit)}
                    >
                      <Icon size={16} aria-hidden />
                      <span className="search-item-main">
                        <span className="search-item-title">{hit.title}</span>
                        {hit.snippet && (
                          <span className="search-item-snippet">{hit.snippet}</span>
                        )}
                      </span>
                      <span className="search-item-meta">
                        {hit.extra && <span className="muted">{hit.extra}</span>}
                        <span className="muted num">{hit.date.slice(5)}</span>
                      </span>
                    </button>
                  );
                })}
              </div>
            );
          })}
        </div>

        <div className="search-foot">
          <span className="muted">
            <CornerDownLeft size={13} aria-hidden /> 打开
          </span>
          <span className="muted">↑ ↓ 选择</span>
          <span className="muted search-foot-count">
            {hits.length === 0
              ? " "
              : total > hits.length
                ? `显示 ${hits.length} / ${total} 条`
                : `${hits.length} 条结果`}
          </span>
        </div>
      </div>
    </div>
  );
}
