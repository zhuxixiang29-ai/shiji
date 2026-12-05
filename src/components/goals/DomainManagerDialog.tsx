import { useState } from "react";
import { ArrowDown, ArrowUp, Trash2 } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { Domain, domainDelete, domainReorder, domainSave } from "../../lib/ipc";

interface Props {
  open: boolean;
  domains: Domain[];
  onClose: () => void;
  onReload: () => Promise<void> | void;
  /** 改完领域后，上层如果正按某个领域筛选，可能需要清掉筛选 */
  onChanged?: () => void;
}

/** 主题色只能从这六个挂点里挑：颜色值存在主题里，库里只存 key */
const COLORS: { key: string; label: string }[] = [
  { key: "health", label: "青" },
  { key: "study", label: "蓝" },
  { key: "career", label: "橙" },
  { key: "relation", label: "玫" },
  { key: "finance", label: "紫" },
  { key: "interest", label: "绿" },
];

/**
 * 领域管理（0.14.0）：改名、换色、调序、新增、删除。
 *
 * 删除有硬约束：底下还有目标就不让删。这是后端定的规矩 ——
 * 目标失去领域之后，达成率那一列的「领域」就永久空白了，
 * 与其让用户事后自己发现，不如当场拦住、告诉他先挪走。
 */
export function DomainManagerDialog({ open, domains, onClose, onReload, onChanged }: Props) {
  const [editing, setEditing] = useState<number | null>(null);
  const [draft, setDraft] = useState("");
  const [draftColor, setDraftColor] = useState("study");
  const [newName, setNewName] = useState("");
  const [newColor, setNewColor] = useState("health");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      await onReload();
      onChanged?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const move = (index: number, delta: number) =>
    run(async () => {
      const ids = domains.map((d) => d.id);
      const to = index + delta;
      if (to < 0 || to >= ids.length) return;
      [ids[index], ids[to]] = [ids[to], ids[index]];
      await domainReorder(ids);
    });

  return (
    <Dialog
      open={open}
      title="领域"
      onClose={onClose}
      footer={
        <Button variant="ghost" onClick={onClose}>
          关闭
        </Button>
      }
    >
      <p className="muted weekly-tip-line">
        领域是目标的第一层分类，只影响筛选与配色，不改变任何统计口径。
        改名会沿用原有颜色与排序；底下还挂着目标的领域不能删。
      </p>

      {error && <p className="weekly-hint">{error}</p>}

      <ul className="tag-manage">
        {domains.map((d, i) => (
          <li key={d.id} className="tag-manage-row">
            {editing === d.id ? (
              <div className="tag-manage-edit">
                <input
                  className="input"
                  value={draft}
                  autoFocus
                  onChange={(e) => setDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing) return;
                    if (e.key === "Escape") setEditing(null);
                    if (e.key === "Enter") {
                      void run(async () => {
                        await domainSave({ id: d.id, name: draft, colorKey: draftColor });
                        setEditing(null);
                      });
                    }
                  }}
                  aria-label={`重命名领域 ${d.name}`}
                />
                <select
                  className="select"
                  value={draftColor}
                  onChange={(e) => setDraftColor(e.target.value)}
                  aria-label="领域颜色"
                >
                  {COLORS.map((c) => (
                    <option key={c.key} value={c.key}>
                      {c.label}
                    </option>
                  ))}
                </select>
                <Button
                  variant="primary"
                  disabled={busy || !draft.trim()}
                  onClick={() =>
                    run(async () => {
                      await domainSave({ id: d.id, name: draft, colorKey: draftColor });
                      setEditing(null);
                    })
                  }
                >
                  保存
                </Button>
                <Button variant="ghost" onClick={() => setEditing(null)}>
                  取消
                </Button>
              </div>
            ) : (
              <>
                <div className="domain-manage-row" style={{ flex: 1 }}>
                  <span className="domain-swatch" data-domain={d.color_key} aria-hidden />
                  <span className="tag-manage-name">
                    {d.name}
                    <span className="muted tag-manage-count">
                      {d.goal_count > 0 ? `${d.goal_count} 个目标` : "还没有目标"}
                    </span>
                  </span>
                </div>
                <div className="tag-manage-actions">
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() => {
                      setEditing(d.id);
                      setDraft(d.name);
                      setDraftColor(d.color_key);
                    }}
                  >
                    改名
                  </Button>
                  <div className="domain-order">
                    <Button
                      variant="ghost"
                      disabled={busy || i === 0}
                      onClick={() => void move(i, -1)}
                      aria-label={`把 ${d.name} 往前挪`}
                    >
                      <ArrowUp size={15} aria-hidden />
                    </Button>
                    <Button
                      variant="ghost"
                      disabled={busy || i === domains.length - 1}
                      onClick={() => void move(i, 1)}
                      aria-label={`把 ${d.name} 往后挪`}
                    >
                      <ArrowDown size={15} aria-hidden />
                    </Button>
                  </div>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() => run(async () => void (await domainDelete(d.id)))}
                    aria-label={`删除领域 ${d.name}`}
                  >
                    <Trash2 size={15} aria-hidden />
                    删除
                  </Button>
                </div>
              </>
            )}
          </li>
        ))}
      </ul>

      <div className="tag-manage-add">
        <input
          className="input"
          value={newName}
          placeholder="新领域名"
          aria-label="新领域名"
          onChange={(e) => setNewName(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Enter" && newName.trim()) {
              void run(async () => {
                await domainSave({ name: newName.trim(), colorKey: newColor });
                setNewName("");
              });
            }
          }}
        />
        <select
          className="select"
          value={newColor}
          onChange={(e) => setNewColor(e.target.value)}
          aria-label="新领域颜色"
        >
          {COLORS.map((c) => (
            <option key={c.key} value={c.key}>
              {c.label}
            </option>
          ))}
        </select>
        <Button
          variant="primary"
          disabled={busy || !newName.trim()}
          onClick={() =>
            run(async () => {
              await domainSave({ name: newName.trim(), colorKey: newColor });
              setNewName("");
            })
          }
        >
          新建领域
        </Button>
      </div>
    </Dialog>
  );
}
