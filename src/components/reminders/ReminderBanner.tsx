import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Bell, BellRing, X } from "lucide-react";
import { listen } from "@tauri-apps/api/event";
import { FiredReminder, ReminderTick } from "../../lib/ipc";

/** 收盘时间：20 秒后自己走，不逼人腾手去关 */
const AUTO_CLOSE_MS = 20000;
/** 一次最多列三条，再多就只说「还有 N 条」 */
const MAX_SHOWN = 3;

/** 同一条提醒的同一次目标时刻只留一份 —— 启动补发与下一轮 tick 可能重复送到 */
function merge(prev: FiredReminder[], incoming: FiredReminder[]): FiredReminder[] {
  const seen = new Set(prev.map((f) => `${f.reminder_id}@${f.target}`));
  const next = [...prev];
  for (const f of incoming) {
    const key = `${f.reminder_id}@${f.target}`;
    if (seen.has(key)) continue;
    seen.add(key);
    next.push(f);
  }
  return next.slice(0, MAX_SHOWN + 1);
}

/**
 * 应用内提醒条（0.12.0）：系统通知发不出去、或用户正在窗口里时，
 * 别让人只能靠系统通知中心回看。
 *
 * 只做展示，不做判重逻辑 —— 什么时候该响由 Rust 调度线程决定，
 * 这里收到的就是「已经响过并标记过」的那几条。
 */
export function ReminderBanner() {
  const navigate = useNavigate();
  const [items, setItems] = useState<FiredReminder[]>([]);
  const timer = useRef<number | null>(null);

  useEffect(() => {
    let un: (() => void) | undefined;
    listen<ReminderTick>("reminder://fired", (e) => {
      const incoming = [...(e.payload?.fired ?? []), ...(e.payload?.missed ?? [])];
      if (incoming.length === 0) return;
      setItems((prev) => merge(prev, incoming));
    })
      .then((f) => {
        un = f;
      })
      .catch(() => {
        // 事件系统不可用（比如纯浏览器里预览）就静默，不挡住应用
      });
    return () => un?.();
  }, []);

  // 每来一批就重置倒计时：连着响几条时不会刚显示就被关掉
  useEffect(() => {
    if (items.length === 0) return;
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setItems([]), AUTO_CLOSE_MS);
    return () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    };
  }, [items]);

  if (items.length === 0) return null;

  const shown = items.slice(0, MAX_SHOWN);
  const rest = items.length - shown.length;
  /** 挂任务的提醒直接带到计划页并把那一行照亮；每日汇总这类去今日 */
  const target = shown.find((f) => f.plan_id !== null)?.plan_id ?? null;

  const go = () => {
    navigate(target !== null ? `/plans?plan=${target}` : "/");
    setItems([]);
  };

  return (
    <div className="reminder-banner" role="status" aria-live="polite">
      <span className="reminder-banner-icon" aria-hidden>
        <BellRing size={18} />
      </span>
      <div className="reminder-banner-main">
        <span className="reminder-banner-head">
          提醒 · {items.length} 条
        </span>
        <ul className="reminder-banner-list">
          {shown.map((f) => (
            <li key={`${f.reminder_id}@${f.target}`}>
              <span className="reminder-banner-title">
                {/* 系统通知里的「拾级 ·」前缀进了应用内就多余了 */}
                {f.title.replace(/^拾级\s*·\s*/, "")}
              </span>
              <span className="muted">{f.body}</span>
            </li>
          ))}
          {rest > 0 && <li className="muted">还有 {rest} 条没列出来</li>}
        </ul>
      </div>
      <div className="reminder-banner-actions">
        <button type="button" className="btn btn-primary" onClick={go}>
          <Bell size={14} aria-hidden />
          {target !== null ? "去看这条任务" : "去今日"}
        </button>
        <button
          type="button"
          className="btn btn-ghost"
          onClick={() => setItems([])}
          aria-label="关掉提醒条"
        >
          <X size={16} aria-hidden />
        </button>
      </div>
    </div>
  );
}
