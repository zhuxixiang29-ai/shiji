import { useEffect, useState } from "react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { BusinessLine } from "../../lib/ipc";

interface Props {
  open: boolean;
  lines: BusinessLine[];
  onClose: () => void;
  onCreate: (name: string, sub: string) => Promise<void>;
  onUpdate: (id: number, name: string, sub: string) => Promise<void>;
  onArchive: (id: number) => Promise<void>;
  onReorder: (ids: number[]) => Promise<void>;
}

/**
 * 业务线维护：模板允许「根据实际情况添加」，所以名称、括注、顺序、条数都放给用户。
 *
 * 「移出」只归档不删除——历史周报里那条记录还带着名称与内容，翻回去看不会变空白。
 */
export function BusinessLineDialog({
  open,
  lines,
  onClose,
  onCreate,
  onUpdate,
  onArchive,
  onReorder,
}: Props) {
  const [rows, setRows] = useState<BusinessLine[]>(lines);
  const [newName, setNewName] = useState("");
  const [newSub, setNewSub] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setRows(lines);
  }, [lines]);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const patch = (id: number, key: "name" | "sub", value: string) => {
    setRows((prev) => prev.map((r) => (r.id === id ? { ...r, [key]: value } : r)));
  };

  const commit = (row: BusinessLine) => {
    const original = lines.find((l) => l.id === row.id);
    if (!original) return;
    if (original.name === row.name && original.sub === row.sub) return;
    if (!row.name.trim()) {
      setRows(lines);
      return;
    }
    void run(() => onUpdate(row.id, row.name, row.sub));
  };

  const move = (index: number, delta: number) => {
    const target = index + delta;
    if (target < 0 || target >= rows.length) return;
    const next = [...rows];
    [next[index], next[target]] = [next[target], next[index]];
    setRows(next);
    void run(() => onReorder(next.map((r) => r.id)));
  };

  const add = () => {
    if (!newName.trim()) return;
    void run(async () => {
      await onCreate(newName, newSub);
      setNewName("");
      setNewSub("");
    });
  };

  return (
    <Dialog open={open} title="业务线" onClose={onClose}>
      <p className="muted weekly-tip-line">
        每条业务线每周都要填；本周没有实质进展的，在「本周学习重点」里写「无进展及原因」。
      </p>

      <div className="weekly-line-manage">
        {rows.map((row, i) => (
          <div key={row.id} className="weekly-line-manage-row">
            <div className="weekly-line-manage-inputs">
              <input
                className="input"
                value={row.name}
                aria-label={`第 ${i + 1} 条业务线名称`}
                onChange={(e) => patch(row.id, "name", e.target.value)}
                onBlur={() => commit(row)}
                disabled={busy}
              />
              <input
                className="input"
                value={row.sub}
                placeholder="括注，可留空"
                aria-label={`第 ${i + 1} 条业务线括注`}
                onChange={(e) => patch(row.id, "sub", e.target.value)}
                onBlur={() => commit(row)}
                disabled={busy}
              />
            </div>
            <div className="weekly-line-manage-actions">
              <Button variant="ghost" onClick={() => move(i, -1)} disabled={busy || i === 0}>
                上移
              </Button>
              <Button
                variant="ghost"
                onClick={() => move(i, 1)}
                disabled={busy || i === rows.length - 1}
              >
                下移
              </Button>
              <Button
                variant="ghost"
                onClick={() => void run(() => onArchive(row.id))}
                disabled={busy || rows.length <= 1}
              >
                移出
              </Button>
            </div>
          </div>
        ))}
      </div>

      <div className="weekly-line-add">
        <input
          className="input"
          value={newName}
          placeholder="新业务线名称"
          aria-label="新业务线名称"
          onChange={(e) => setNewName(e.target.value)}
        />
        <input
          className="input"
          value={newSub}
          placeholder="括注，可留空"
          aria-label="新业务线括注"
          onChange={(e) => setNewSub(e.target.value)}
        />
        <Button onClick={add} disabled={busy || !newName.trim()}>
          添加
        </Button>
      </div>

      <p className="muted weekly-tip-line">
        「移出」只是不再出现在新周报里，已经写过的历史周报保持原样。
      </p>

      {error && <p className="weekly-hint">{error}</p>}
    </Dialog>
  );
}
