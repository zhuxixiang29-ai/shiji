import { useCallback, useEffect, useState } from "react";
import { RotateCcw, Trash } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { trashList, trashPurge, trashRestore, TrashItem } from "../../lib/ipc";

/** 回收站：软删除的条目保留 30 天，可逐条恢复或一次性清空。 */
export function TrashPanel() {
  const [items, setItems] = useState<TrashItem[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [confirmPurge, setConfirmPurge] = useState(false);

  const reload = useCallback(async () => {
    try {
      setItems(await trashList());
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const restore = async (item: TrashItem) => {
    setBusy(true);
    setError(null);
    try {
      await trashRestore(item.entity, item.id);
      setNotice(`已恢复：${item.title}`);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const purge = async () => {
    setBusy(true);
    setError(null);
    try {
      const n = await trashPurge(0);
      setNotice(`已清空 ${n} 项`);
      setConfirmPurge(false);
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="section-stack">
      <div style={{ display: "flex", gap: "var(--space-2)", alignItems: "center", flexWrap: "wrap" }}>
        <Button onClick={() => setConfirmPurge(true)} disabled={busy || items.length === 0}>
          <Trash size={16} aria-hidden />
          清空回收站
        </Button>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          共 <span className="num">{items.length}</span> 项，删除后保留 30 天
        </span>
      </div>

      {notice && <p className="text-success">{notice}</p>}
      {error && <p className="text-danger">{error}</p>}

      {items.length === 0 ? (
        <p className="muted">回收站是空的。</p>
      ) : (
        <ul style={{ listStyle: "none", padding: 0, margin: 0 }} className="section-stack">
          {items.map((item) => (
            <li
              key={`${item.entity}-${item.id}`}
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: "var(--space-3)",
                flexWrap: "wrap",
              }}
            >
              <span style={{ fontSize: "var(--font-size-sm)" }}>
                <span className="badge">{item.entity_label}</span> {item.title || "（无标题）"}
                <span className="muted">
                  {" · "}
                  {item.subtitle} · 剩余 <span className="num">{item.days_left}</span> 天
                </span>
              </span>
              <Button variant="ghost" onClick={() => restore(item)} disabled={busy}>
                <RotateCcw size={16} aria-hidden />
                恢复此项
              </Button>
            </li>
          ))}
        </ul>
      )}

      <Dialog
        open={confirmPurge}
        title="清空回收站"
        onClose={() => setConfirmPurge(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmPurge(false)}>
              取消清空
            </Button>
            <Button variant="danger" onClick={purge} disabled={busy}>
              彻底删除
            </Button>
          </>
        }
      >
        <p className="muted">
          回收站里的 <span className="num">{items.length}</span> 项将被彻底删除，无法恢复。
        </p>
      </Dialog>
    </div>
  );
}
