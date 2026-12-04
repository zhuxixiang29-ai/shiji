import { useState } from "react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { PlanTag, tagCreate, tagDelete, tagMerge, tagRename } from "../../lib/ipc";

interface Props {
  open: boolean;
  tags: PlanTag[];
  onClose: () => void;
  onReload: () => Promise<void> | void;
}

/**
 * 标签管理：改名、删除、合并、新建。
 *
 * 这里不做拖拽排序 —— 标签的顺序按名字排就够了，
 * 真正决定计划怎么排的是方向、优先级和截止日期。
 */
export function TagManagerDialog({ open, tags, onClose, onReload }: Props) {
  const [editing, setEditing] = useState<number | null>(null);
  const [draft, setDraft] = useState("");
  const [newName, setNewName] = useState("");
  const [newParent, setNewParent] = useState<number | "">("");
  const [merging, setMerging] = useState<number | null>(null);
  const [mergeInto, setMergeInto] = useState<number | "">("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      await onReload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const roots = tags.filter((t) => t.parent_id === null);
  const childrenOf = (id: number) => tags.filter((t) => t.parent_id === id);

  const saveRename = (t: PlanTag) =>
    run(async () => {
      await tagRename(t.id, draft);
      setEditing(null);
      setDraft("");
    });

  return (
    <Dialog
      open={open}
      title="标签管理"
      onClose={onClose}
      footer={
        <Button variant="ghost" onClick={onClose}>
          关闭
        </Button>
      }
    >
      <p className="muted weekly-tip-line">
        标签最多两级。改个名字，所有挂着它的计划会一起变；不想留了可以删，也可以把两条合成一条。
      </p>

      {error && <p className="weekly-hint">{error}</p>}

      {tags.length === 0 ? (
        <p className="muted" style={{ marginTop: "var(--space-3)" }}>
          还没有标签。在下面建一个，之后写计划时就能直接选。
        </p>
      ) : (
        <ul className="tag-manage">
          {roots.map((root) => {
            const kids = childrenOf(root.id);
            const rows: { tag: PlanTag; child: boolean }[] = [
              { tag: root, child: false },
              ...kids.map((k) => ({ tag: k, child: true })),
            ];
            return rows.map(({ tag, child }) => {
              const siblings = tags.filter((t) => t.parent_id === tag.parent_id && t.id !== tag.id);
              return (
                <li
                  key={tag.id}
                  className={child ? "tag-manage-row is-child" : "tag-manage-row"}
                >
                  {editing === tag.id ? (
                    <div className="tag-manage-edit">
                      <input
                        className="input"
                        value={draft}
                        autoFocus
                        onChange={(e) => setDraft(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.nativeEvent.isComposing) return;
                          if (e.key === "Enter") void saveRename(tag);
                          if (e.key === "Escape") setEditing(null);
                        }}
                        aria-label={`重命名标签 ${tag.path}`}
                      />
                      <Button variant="primary" onClick={() => void saveRename(tag)} disabled={busy}>
                        保存
                      </Button>
                      <Button variant="ghost" onClick={() => setEditing(null)}>
                        取消
                      </Button>
                    </div>
                  ) : merging === tag.id ? (
                    <div className="tag-manage-edit">
                      <select
                        className="select"
                        value={mergeInto}
                        onChange={(e) => setMergeInto(e.target.value ? Number(e.target.value) : "")}
                        aria-label={`选择要合并到的标签`}
                      >
                        <option value="">选一个同级标签</option>
                        {siblings.map((s) => (
                          <option key={s.id} value={s.id}>
                            {s.path}
                          </option>
                        ))}
                      </select>
                      <Button
                        variant="primary"
                        disabled={busy || mergeInto === ""}
                        onClick={() =>
                          run(async () => {
                            if (mergeInto === "") return;
                            await tagMerge(tag.id, Number(mergeInto));
                            setMerging(null);
                            setMergeInto("");
                          })
                        }
                      >
                        合并
                      </Button>
                      <Button variant="ghost" onClick={() => setMerging(null)}>
                        取消
                      </Button>
                    </div>
                  ) : (
                    <>
                      <span className="tag-manage-name">
                        {tag.name}
                        <span className="muted tag-manage-count">{tag.plan_count} 条计划</span>
                      </span>
                      <div className="tag-manage-actions">
                        <Button
                          variant="ghost"
                          onClick={() => {
                            setEditing(tag.id);
                            setDraft(tag.name);
                          }}
                        >
                          改名
                        </Button>
                        {siblings.length > 0 && (
                          <Button
                            variant="ghost"
                            onClick={() => {
                              setMerging(tag.id);
                              setMergeInto("");
                            }}
                          >
                            合并
                          </Button>
                        )}
                        <Button
                          variant="ghost"
                          disabled={busy}
                          onClick={() => run(async () => void (await tagDelete(tag.id)))}
                        >
                          <span className="text-danger">删除</span>
                        </Button>
                      </div>
                    </>
                  )}
                </li>
              );
            });
          })}
        </ul>
      )}

      <div className="tag-manage-add">
        <input
          className="input"
          value={newName}
          placeholder="新标签名"
          aria-label="新标签名"
          onChange={(e) => setNewName(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Enter" && newName.trim()) {
              void run(async () => {
                await tagCreate(newName, newParent === "" ? null : Number(newParent));
                setNewName("");
              });
            }
          }}
        />
        <select
          className="select"
          value={newParent}
          onChange={(e) => setNewParent(e.target.value ? Number(e.target.value) : "")}
          aria-label="挂到哪个父标签下"
        >
          <option value="">作为一级标签</option>
          {roots.map((r) => (
            <option key={r.id} value={r.id}>
              挂在「{r.name}」下
            </option>
          ))}
        </select>
        <Button
          variant="primary"
          disabled={busy || !newName.trim()}
          onClick={() =>
            run(async () => {
              await tagCreate(newName, newParent === "" ? null : Number(newParent));
              setNewName("");
            })
          }
        >
          新建
        </Button>
      </div>
    </Dialog>
  );
}
