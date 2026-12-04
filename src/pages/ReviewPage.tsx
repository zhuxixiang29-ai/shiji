import { useCallback, useEffect, useMemo, useState } from "react";
import { Plus, Eye, Pause, Play, Sparkles, Trash2, Undo2 } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { RatingButtons } from "../components/review/RatingButtons";
import { CardFormDialog, CardFormValue } from "../components/review/CardFormDialog";
import { NoteCardGenerator } from "../components/ai/NoteCardGenerator";
import {
  ReviewCard,
  cardFront,
  reviewCardCreate,
  reviewCardDelete,
  reviewCardList,
  reviewCardSuspend,
  reviewCardUpdate,
  reviewGrade,
  reviewQueue,
  reviewUndo,
} from "../lib/ipc";

type Tab = "queue" | "all" | "suspended";

const TABS: { key: Tab; label: string }[] = [
  { key: "queue", label: "今日队列" },
  { key: "all", label: "全部卡片" },
  { key: "suspended", label: "已暂停" },
];

const GRADE_LABEL: Record<number, string> = {
  0: "忘记",
  2: "困难",
  4: "良好",
  5: "简单",
};

const UNDO_MS = 10_000;

/** 复习中心：队列评分、卡片管理、撤销上一次评分。 */
export default function ReviewPage() {
  const [tab, setTab] = useState<Tab>("queue");
  const [queue, setQueue] = useState<ReviewCard[]>([]);
  const [index, setIndex] = useState(0);
  const [revealed, setRevealed] = useState(false);
  const [cards, setCards] = useState<ReviewCard[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [grading, setGrading] = useState(false);
  const [undo, setUndo] = useState<{ cardId: number; label: string } | null>(null);
  const [formOpen, setFormOpen] = useState(false);
  const [editing, setEditing] = useState<ReviewCard | null>(null);
  const [pendingDelete, setPendingDelete] = useState<ReviewCard | null>(null);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [generatorOpen, setGeneratorOpen] = useState(false);

  const loadQueue = useCallback(async () => {
    const next = await reviewQueue(20);
    setQueue(next);
    setIndex(0);
    setRevealed(false);
  }, []);

  const loadCards = useCallback(async (which: Tab) => {
    const next = await reviewCardList(which === "queue" ? "due" : which);
    setCards(next);
  }, []);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      await Promise.all([loadQueue(), loadCards(tab)]);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [loadQueue, loadCards, tab]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // 撤销窗口 10 秒，过期自动收起
  useEffect(() => {
    if (!undo) return;
    const timer = setTimeout(() => setUndo(null), UNDO_MS);
    return () => clearTimeout(timer);
  }, [undo]);

  const current = queue[index] ?? null;
  const doneCount = useMemo(() => Math.min(index, queue.length), [index, queue.length]);

  const grade = async (quality: number) => {
    if (!current || grading) return;
    setGrading(true);
    const cardId = current.id;
    try {
      const updated = await reviewGrade(cardId, quality);
      setIndex((n) => n + 1);
      setRevealed(false);
      setUndo({ cardId, label: GRADE_LABEL[quality] ?? "已评分" });
      setNotice(
        updated.leech_count >= 4
          ? `这张卡已连续遗忘 ${updated.leech_count} 次，建议重写正面`
          : null
      );
      await loadCards(tab);
    } catch (e) {
      setError(String(e));
    } finally {
      setGrading(false);
    }
  };

  const doUndo = async () => {
    if (!undo) return;
    try {
      await reviewUndo(undo.cardId);
      setUndo(null);
      setNotice("已撤销上一次评分");
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  };

  const submitCard = async (value: CardFormValue) => {
    setBusy(true);
    try {
      if (editing) {
        await reviewCardUpdate({
          id: editing.id,
          front: value.front,
          back: value.back,
          tags: value.tags,
        });
      } else {
        await reviewCardCreate({
          source_type: value.source_type,
          source_ref: value.source_ref || value.front,
          front: value.front,
          back: value.back,
          tags: value.tags,
        });
      }
      setFormOpen(false);
      setEditing(null);
      await refresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const toggleSuspend = async (card: ReviewCard) => {
    try {
      await reviewCardSuspend(card.id, !card.suspended);
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  };

  const confirmDelete = async () => {
    if (!pendingDelete) return;
    try {
      await reviewCardDelete(pendingDelete.id);
      setPendingDelete(null);
      await refresh();
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">复习</h2>
        <span className="muted">
          队列 <span className="num">{Math.max(queue.length - doneCount, 0)}</span> 张待评 · 今日已评{" "}
          <span className="num">{doneCount}</span> 张
        </span>
      </header>

      <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
        {TABS.map((t) => (
          <Button
            key={t.key}
            variant={tab === t.key ? "primary" : "default"}
            onClick={() => setTab(t.key)}
            aria-pressed={tab === t.key}
          >
            {t.label}
          </Button>
        ))}
        <Button
          variant="ghost"
          onClick={() => {
            setEditing(null);
            setFormOpen(true);
          }}
        >
          <Plus size={16} aria-hidden />
          新建卡片
        </Button>
        <Button variant="ghost" onClick={() => setGeneratorOpen(true)}>
          <Sparkles size={16} aria-hidden />
          从笔记出卡
        </Button>
      </div>

      {error && <ErrorState message={error} />}
      {notice && <p className="text-accent">{notice}</p>}

      {loading ? (
        <LoadingSkeleton rows={3} />
      ) : tab === "queue" ? (
        current ? (
          <Card className="animate-enter">
            <div className="page-header">
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                第 <span className="num">{doneCount + 1}</span> / <span className="num">{queue.length}</span> 张 ·
                来源 {current.source_type}
              </span>
              {current.leech_count >= 4 && <span className="badge">难卡</span>}
            </div>
            <h3 style={{ marginTop: "var(--space-2)" }}>{cardFront(current)}</h3>
            {revealed ? (
              <p style={{ marginTop: "var(--space-3)", whiteSpace: "pre-wrap" }} className="muted">
                {(current.back ?? "").trim() || "（这张卡没有背面）"}
              </p>
            ) : (
              <p className="muted" style={{ marginTop: "var(--space-3)" }}>
                先自己回想，再揭晓答案
              </p>
            )}

            <div style={{ marginTop: "var(--space-4)" }}>
              {revealed ? (
                <RatingButtons disabled={grading} onGrade={grade} />
              ) : (
                <Button variant="primary" onClick={() => setRevealed(true)}>
                  <Eye size={16} aria-hidden />
                  显示答案
                </Button>
              )}
            </div>
          </Card>
        ) : (
          <EmptyState
            title="今天没有待复习的卡片"
            description="队列已清空；新建卡片后会按间隔重复安排复习"
            action={
              <Button
                variant="primary"
                onClick={() => {
                  setEditing(null);
                  setFormOpen(true);
                }}
              >
                <Plus size={16} aria-hidden />
                新建卡片
              </Button>
            }
          />
        )
      ) : cards.length === 0 ? (
        <EmptyState
          title={tab === "suspended" ? "没有已暂停的卡片" : "还没有卡片"}
          description={
            tab === "suspended"
              ? "暂停的卡片不进入队列，可随时恢复"
              : "手工建卡，或从笔记导入生成卡片"
          }
        />
      ) : (
        <div className="section-stack">
          {cards.map((card) => (
            <div className="card" key={card.id}>
              <div className="page-header">
                <div>
                  <h3>{cardFront(card)}</h3>
                  <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                    到期 <span className="num">{card.due_date}</span> · 间隔{" "}
                    <span className="num">{card.interval}</span> 天 · 已复习{" "}
                    <span className="num">{card.reps}</span> 次
                    {card.leech_count > 0 && (
                      <>
                        {" · "}遗忘 <span className="num">{card.leech_count}</span> 次
                      </>
                    )}
                  </span>
                </div>
                <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
                  <Button
                    variant="ghost"
                    onClick={() => {
                      setEditing(card);
                      setFormOpen(true);
                    }}
                  >
                    编辑卡片
                  </Button>
                  <Button variant="ghost" onClick={() => toggleSuspend(card)}>
                    {card.suspended ? (
                      <>
                        <Play size={16} aria-hidden />
                        恢复复习
                      </>
                    ) : (
                      <>
                        <Pause size={16} aria-hidden />
                        暂停复习
                      </>
                    )}
                  </Button>
                  <Button variant="danger" onClick={() => setPendingDelete(card)}>
                    <Trash2 size={16} aria-hidden />
                    删除卡片
                  </Button>
                </div>
              </div>
              {card.back && (
                <p className="muted" style={{ marginTop: "var(--space-2)", whiteSpace: "pre-wrap" }}>
                  {card.back}
                </p>
              )}
            </div>
          ))}
        </div>
      )}

      {undo && (
        <div
          className="card animate-enter"
          style={{
            position: "fixed",
            right: "var(--space-5)",
            bottom: "var(--space-5)",
            display: "flex",
            alignItems: "center",
            gap: "var(--space-3)",
            zIndex: 20,
          }}
          role="status"
        >
          <span style={{ fontSize: "var(--font-size-sm)" }}>已记录「{undo.label}」</span>
          <Button variant="ghost" onClick={doUndo}>
            <Undo2 size={16} aria-hidden />
            撤销评分
          </Button>
        </div>
      )}

      <CardFormDialog
        open={formOpen}
        initial={editing}
        busy={busy}
        onClose={() => {
          setFormOpen(false);
          setEditing(null);
        }}
        onSubmit={submitCard}
      />

      <Dialog
        open={!!pendingDelete}
        title="删除卡片"
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              保留卡片
            </Button>
            <Button variant="danger" onClick={confirmDelete}>
              删除进回收站
            </Button>
          </>
        }
      >
        <p className="muted">
          删除后这张卡不再进入队列，可在设置页「回收站」30 天内恢复。
        </p>
      </Dialog>

      <NoteCardGenerator
        open={generatorOpen}
        onClose={() => setGeneratorOpen(false)}
        onCreated={(count) => {
          setNotice(`已从笔记写入 ${count} 张卡片`);
          void refresh();
        }}
      />
    </div>
  );
}
