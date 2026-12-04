import { useCallback, useEffect, useMemo, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { AiOutput } from "./AiOutput";
import { useAiReady, useAiRun } from "./useAiRun";
import { parseQuizCards } from "../../lib/ai";
import { NoteLink, noteLinks, noteRead, reviewCardCreate } from "../../lib/ipc";

interface Props {
  open: boolean;
  onClose: () => void;
  onCreated: (count: number) => void;
}

interface Draft {
  front: string;
  back: string;
  checked: boolean;
}

/**
 * 从笔记出卡：选一篇已关联的笔记 → 生成 3–5 张「正面||背面」→ 逐张可改可删 →
 * 勾选后写入复习队列。全程手动确认，不自动落库。
 */
export function NoteCardGenerator({ open, onClose, onCreated }: Props) {
  const [links, setLinks] = useState<NoteLink[] | null>(null);
  const [filter, setFilter] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const [pickedTitle, setPickedTitle] = useState("");
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [writing, setWriting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const ai = useAiRun();
  const aiReady = useAiReady();

  const loadLinks = useCallback(() => {
    noteLinks()
      .then(setLinks)
      .catch(() => {
        setLinks([]);
        setError("读取笔记关联失败，稍后再试一次");
      });
  }, []);

  useEffect(() => {
    if (open) {
      loadLinks();
      setPicked(null);
      setFilter("");
      setDrafts([]);
      setError(null);
      setNotice(null);
      ai.reset();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const shown = useMemo(() => {
    if (!links) return [];
    const kw = filter.trim().toLowerCase();
    const list = kw ? links.filter((l) => l.vault_rel_path.toLowerCase().includes(kw)) : links;
    return list.slice(0, 30);
  }, [links, filter]);

  const generate = async (relPath: string, title: string) => {
    setPicked(relPath);
    setPickedTitle(title);
    setDrafts([]);
    setError(null);
    setNotice(null);
    try {
      const note = await noteRead(relPath);
      const text = await ai.run("quiz", { text: `《${note.title}》\n${note.text}` });
      const cards = parseQuizCards(text);
      if (cards.length === 0) {
        setError("这次没有生成可用的卡片，换一篇或重试");
        return;
      }
      setDrafts(cards.map((c) => ({ ...c, checked: true })));
    } catch (e) {
      setError(String(e));
    }
  };

  const update = (index: number, patch: Partial<Draft>) => {
    setDrafts((prev) => prev.map((d, i) => (i === index ? { ...d, ...patch } : d)));
  };

  const write = async () => {
    const chosen = drafts.filter((d) => d.checked && d.front.trim() && d.back.trim());
    if (chosen.length === 0 || !picked) return;
    setWriting(true);
    setError(null);
    try {
      for (const card of chosen) {
        await reviewCardCreate({
          front: card.front.trim(),
          back: card.back.trim(),
          tags: ["AI 生成"],
          source_type: "note",
          source_ref: picked,
        });
      }
      setNotice(`已写入 ${chosen.length} 张卡片，按间隔重复安排复习`);
      setDrafts([]);
      onCreated(chosen.length);
    } catch (e) {
      setError(String(e));
    } finally {
      setWriting(false);
    }
  };

  const checkedCount = drafts.filter((d) => d.checked).length;

  return (
    <Dialog
      open={open}
      title="从笔记生成卡片"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            关闭
          </Button>
          <Button variant="primary" onClick={() => void write()} disabled={writing || checkedCount === 0}>
            {checkedCount > 0 ? `写入 ${checkedCount} 张卡片` : "写入卡片"}
          </Button>
        </>
      }
    >
      {aiReady === false && (
        <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          AI 未开启或没有 Key。到设置页「AI 增强」里打开后才能出题；现在仍可手工建卡。
        </p>
      )}

      {links === null ? (
        <p className="muted">正在读取笔记关联…</p>
      ) : links.length === 0 ? (
        <EmptyState
          title="还没有关联笔记"
          description="先到设置页连接 Obsidian 笔记目录并扫描，这里会列出可出题的笔记"
        />
      ) : (
        <>
          <label className="muted" htmlFor="note-filter">
            选择笔记（{links.length} 篇已关联）
          </label>
          <input
            id="note-filter"
            className="input"
            value={filter}
            onChange={(e) => setFilter(e.target.value)}
            placeholder="按路径筛选，例如 统计/贝叶斯"
            style={{ width: "100%", marginTop: "var(--space-2)" }}
          />
          <div className="note-pick-list">
            {shown.map((l) => (
              <button
                key={l.id}
                type="button"
                className={`note-pick${picked === l.vault_rel_path ? " is-active" : ""}`}
                onClick={() => void generate(l.vault_rel_path, l.vault_rel_path)}
                disabled={ai.busy}
                title={`${l.entity_type} #${l.entity_id}`}
              >
                {l.vault_rel_path}
              </button>
            ))}
          </div>
        </>
      )}

      {picked && (
        <AiOutput
          busy={ai.busy}
          text={ai.text}
          error={ai.error}
          truncated={ai.truncated}
          onCancel={ai.cancel}
          hint={undefined}
        />
      )}

      {drafts.length > 0 && (
        <div style={{ marginTop: "var(--space-3)" }}>
          <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            来自《{pickedTitle}》，逐张确认后再写入；不合适就取消勾选
          </p>
          {drafts.map((d, i) => (
            <div key={i} className="card" style={{ marginTop: "var(--space-3)" }}>
              <div className="page-header">
                <label style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
                  <input
                    type="checkbox"
                    checked={d.checked}
                    onChange={(e) => update(i, { checked: e.target.checked })}
                    aria-label={`采纳第 ${i + 1} 张卡片`}
                  />
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    第 <span className="num">{i + 1}</span> 张
                  </span>
                </label>
                <Button variant="ghost" onClick={() => setDrafts((prev) => prev.filter((_, k) => k !== i))}>
                  删掉这张
                </Button>
              </div>
              <input
                className="input"
                value={d.front}
                onChange={(e) => update(i, { front: e.target.value })}
                aria-label="卡片正面"
                style={{ width: "100%", marginTop: "var(--space-2)" }}
              />
              <textarea
                className="textarea"
                rows={2}
                value={d.back}
                onChange={(e) => update(i, { back: e.target.value })}
                aria-label="卡片背面"
                style={{ width: "100%", marginTop: "var(--space-2)" }}
              />
            </div>
          ))}
        </div>
      )}

      {notice && <p className="text-success">{notice}</p>}
      {error && !ai.busy && <p className="text-danger">{error}</p>}
      {!ai.busy && drafts.length === 0 && picked && !error && (
        <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          <Sparkles size={12} aria-hidden /> 生成完成后会列出卡片供你确认
        </p>
      )}
    </Dialog>
  );
}
