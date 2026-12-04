import { useCallback, useEffect, useState } from "react";
import { Bell, BellOff, Trash2 } from "lucide-react";
import { Button } from "../ui/Button";
import { NotificationPermissionButton } from "./NotificationPermissionButton";
import {
  Reminder,
  getSetting,
  reminderDelete,
  reminderList,
  reminderToggle,
  setSetting,
} from "../../lib/ipc";

/** 与后端 `reminder.rs` 里的 PAUSED_KEY 保持一致 */
const PAUSED_KEY = "reminder:paused";

/**
 * 提醒面板：总开关 + 每条提醒的开关 + 测试通知。
 *
 * 总开关走 Setting 而不是删提醒 —— 暂停是临时的，回来时要原样恢复。
 */
export function ReminderPanel() {
  const [paused, setPaused] = useState(false);
  const [items, setItems] = useState<Reminder[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const [v, list] = await Promise.all([
        getSetting(PAUSED_KEY).catch(() => null),
        reminderList().catch(() => [] as Reminder[]),
      ]);
      setPaused(v === "1");
      // 内置的排前面，其余按显示文案排，扫一眼就能对上号
      setItems(
        [...list].sort((a, b) =>
          a.builtin === b.builtin ? a.display.localeCompare(b.display) : a.builtin ? -1 : 1
        )
      );
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
      await reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const togglePaused = () =>
    run(async () => {
      const next = !paused;
      await setSetting(PAUSED_KEY, next ? "1" : "0");
      setPaused(next);
    });

  const toggleOne = (r: Reminder) =>
    run(async () => {
      await reminderToggle(r.id, !r.enabled);
    });

  const removeOne = (r: Reminder) =>
    run(async () => {
      await reminderDelete(r.id);
    });

  if (loading) {
    return (
      <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
        正在读取提醒…
      </p>
    );
  }

  return (
    <div className="section-stack">
      <div className="reminder-row-tight">
        <button
          role="switch"
          aria-checked={!paused}
          aria-label="提醒总开关"
          onClick={togglePaused}
          disabled={busy}
          className={paused ? "btn" : "btn btn-primary"}
        >
          {paused ? "已暂停" : "提醒开着"}
        </button>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          {paused
            ? "暂停期间不响铃，也不记为已发；恢复后仍会补最近 24 小时内的。"
            : "只在拾级开着时响；关掉应用期间错过的，下次打开合并补一条。"}
        </span>
      </div>

      <div className="reminder-list">
        {items.length === 0 ? (
          <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            还没有提醒。在计划编辑里给某条任务加上「提醒」，这里就会出现。
          </p>
        ) : (
          items.map((r) => (
            <div key={r.id} className={r.enabled ? "reminder-item" : "reminder-item is-off"}>
              <button
                type="button"
                role="switch"
                aria-checked={r.enabled}
                aria-label={`${r.plan_title ?? r.title ?? "提醒"}开关`}
                className="reminder-item-toggle"
                onClick={() => void toggleOne(r)}
                disabled={busy}
              >
                {r.enabled ? <Bell size={15} aria-hidden /> : <BellOff size={15} aria-hidden />}
              </button>
              <div className="reminder-item-main">
                <span className="reminder-item-title">
                  {r.plan_title ?? r.title ?? "未命名的提醒"}
                  {r.builtin && <span className="reminder-item-tag">内置</span>}
                </span>
                <span className="muted reminder-item-when">{r.display}</span>
              </div>
              {!r.builtin && (
                <Button
                  variant="ghost"
                  onClick={() => void removeOne(r)}
                  disabled={busy}
                  aria-label="删除这条提醒"
                >
                  <Trash2 size={15} aria-hidden />
                </Button>
              )}
            </div>
          ))
        )}
      </div>

      <div>
        <NotificationPermissionButton />
      </div>

      {error && <p className="text-danger">{error}</p>}
    </div>
  );
}
