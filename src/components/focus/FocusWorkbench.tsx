import { useCallback, useEffect, useMemo, useState } from "react";
import { BellRing, Pause, Play, RotateCcw, Trash2 } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { EmptyState } from "../ui/EmptyState";
import { FOCUS_RANGE, REST_RANGE, clampMinutes, usePomodoro } from "../timer/usePomodoro";
import { clockOf, mondayOf, shiftDate, toDateString } from "../../lib/date";
import { fmtMinutes } from "../../lib/format";
import {
  Plan,
  TIMER_MODE_LABEL,
  TimerMode,
  TimerRecord,
  TimerStats,
  planList,
  timerRecordDelete,
  timerRecordList,
  timerRecordSetNote,
  timerStats,
} from "../../lib/ipc";

const RING_LENGTH = Math.round(2 * Math.PI * 96);

function mmss(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${`${m}`.padStart(2, "0")}:${`${s}`.padStart(2, "0")}`;
}

interface MinutesFieldProps {
  which: TimerMode;
  label: string;
  value: number;
  disabled: boolean;
  onCommit: (value: number) => void;
}

/** 时长输入走草稿字符串，失焦或回车才提交，否则删不掉也打不进 0.5。 */
function MinutesField({ which, label, value, disabled, onCommit }: MinutesFieldProps) {
  const range = which === "focus" ? FOCUS_RANGE : REST_RANGE;
  const [draft, setDraft] = useState(() => String(value));

  useEffect(() => {
    setDraft(String(value));
  }, [value]);

  const commit = () => {
    const n = Number(draft);
    const next = Number.isFinite(n) && draft.trim() !== "" ? clampMinutes(which, n) : value;
    setDraft(String(next));
    if (next !== value) onCommit(next);
  };

  return (
    <label className="focus-minutes">
      <span className="muted focus-minutes-label">{label}</span>
      <input
        className="input"
        inputMode="decimal"
        value={draft}
        disabled={disabled}
        onChange={(e) => {
          if (/^\d*\.?\d?$/.test(e.target.value)) setDraft(e.target.value);
        }}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === "Enter") {
            e.currentTarget.blur();
          } else if (e.key === "Escape") {
            setDraft(String(value));
            e.currentTarget.blur();
          }
        }}
        aria-label={label}
      />
      <span className="muted focus-minutes-range">
        {range.min}–{range.max} 分钟
      </span>
    </label>
  );
}

interface Props {
  /** 计划行点「专注这条」时塞进来；nonce 变化即绑定并开始 */
  focusTarget: { planId: number; nonce: number } | null;
}

/**
 * 专注台：合并进计划页后的番茄钟。
 *
 * 还是原来那套计时与记录，只是版式收紧成一张卡：
 * 左边环，右边选任务/定时长/开始，记录收进折叠区，不抢计划列表的位置。
 */
export function FocusWorkbench({ focusTarget }: Props) {
  const today = toDateString(new Date());

  const [plans, setPlans] = useState<Plan[]>([]);
  const [planId, setPlanId] = useState<number | null>(null);
  const [date, setDate] = useState(today);
  const [records, setRecords] = useState<TimerRecord[]>([]);
  const [stats, setStats] = useState<TimerStats | null>(null);
  const [weekStats, setWeekStats] = useState<TimerStats | null>(null);
  const [pageError, setPageError] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<TimerRecord | null>(null);

  const timer = usePomodoro();

  const loadRecords = useCallback(async (d: string) => {
    try {
      setRecords(await timerRecordList({ date: d }));
      setPageError(null);
    } catch (e) {
      setPageError(String(e));
    }
  }, []);

  const loadStats = useCallback(async (d: string) => {
    const monday = mondayOf(d);
    try {
      const [day, week] = await Promise.all([
        timerStats(d, d),
        timerStats(monday, shiftDate(monday, 6)),
      ]);
      setStats(day);
      setWeekStats(week);
    } catch {
      setStats(null);
      setWeekStats(null);
    }
  }, []);

  const refresh = useCallback(
    (d: string) => {
      void loadRecords(d);
      void loadStats(d);
    },
    [loadRecords, loadStats]
  );

  const reloadPlans = useCallback(() => {
    planList({ filter: "all", limit: 100 })
      .then((list) => setPlans(list.filter((p) => p.status !== "done")))
      .catch(() => setPlans([]));
  }, []);

  useEffect(() => {
    reloadPlans();
  }, [reloadPlans]);

  useEffect(() => {
    refresh(date);
  }, [date, refresh]);

  // 一轮跑完会写记录，回来按最新数据补刷
  const savedId = timer.lastSaved?.id ?? null;
  useEffect(() => {
    if (savedId === null) return;
    const d = toDateString(new Date());
    setDate(d);
    refresh(d);
  }, [savedId, refresh]);

  // 计划行点「专注这条」：绑上，没在跑就直接开
  const nonce = focusTarget?.nonce ?? 0;
  useEffect(() => {
    if (!focusTarget) return;
    setPlanId(focusTarget.planId);
    if (timer.status !== "running") timer.start(focusTarget.planId);
    // timer.start 的引用每次渲染都会变，这里只认 nonce
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nonce]);

  const selectedPlan = useMemo(
    () => plans.find((p) => p.id === planId) ?? null,
    [plans, planId]
  );

  const running = timer.status === "running";
  const locked = running;

  const commitNote = async (rec: TimerRecord, value: string) => {
    if ((rec.note ?? "") === value.trim()) return;
    try {
      const next = await timerRecordSetNote(rec.id, value.trim() || null);
      setRecords((list) => list.map((r) => (r.id === next.id ? next : r)));
    } catch (e) {
      setPageError(String(e));
    }
  };

  const confirmDelete = async () => {
    if (!pendingDelete) return;
    try {
      await timerRecordDelete(pendingDelete.id);
      setPendingDelete(null);
      refresh(date);
    } catch (e) {
      setPageError(String(e));
    }
  };

  const statusText = running
    ? timer.mode === "focus"
      ? "专注中，别切走太远"
      : "休息一下，站起来走走"
    : timer.status === "paused"
      ? "已暂停，接着来"
      : timer.status === "done"
        ? "这一轮完成，记录已存下"
        : timer.mode === "focus"
          ? "选好任务就可以开始"
          : "休息准备好了就点开始";

  const error = pageError ?? timer.error;

  return (
    <div className="focus-dock">
      <div className="focus-dock-main">
        <div className="focus-dock-ring">
          <div className="timer-ring-wrap">
            {running && <div className="timer-halo" aria-hidden />}
            <svg className="timer-ring" viewBox="0 0 216 216" aria-hidden>
              <circle className="track" cx="108" cy="108" r="96" />
              <circle
                className="bar"
                cx="108"
                cy="108"
                r="96"
                strokeDasharray={RING_LENGTH}
                strokeDashoffset={RING_LENGTH * (1 - timer.progress)}
              />
            </svg>
            <div className="timer-ring-center">
              <div
                className={`timer-display${running ? " neu-pulse" : ""}`}
                role="timer"
                aria-label={`${TIMER_MODE_LABEL[timer.mode]}剩余时间`}
                aria-live="off"
              >
                {mmss(timer.remainingMs)}
              </div>
              <p className="timer-status">{statusText}</p>
              <span className="timer-percent num" aria-label="本轮进度">
                {Math.round(timer.progress * 100)}%
              </span>
            </div>
          </div>
        </div>

        <div className="focus-dock-side">
          <div className="focus-mode" role="group" aria-label="计时模式">
            {(["focus", "rest"] as const).map((m) => (
              <Button
                key={m}
                variant={timer.mode === m ? "primary" : "ghost"}
                onClick={() => timer.switchMode(m)}
                disabled={locked}
              >
                {TIMER_MODE_LABEL[m]}
              </Button>
            ))}
            <span className="muted focus-today">
              今日 <span className="num">{stats?.focus_count ?? 0}</span> 个 ·{" "}
              <span className="num">{fmtMinutes(stats?.focus_minutes)}</span> 分钟
            </span>
          </div>

          <label className="focus-bind">
            <span className="muted focus-minutes-label">绑定计划（只对专注轮生效，可不绑）</span>
            <select
              className="select"
              value={planId ?? ""}
              onChange={(e) => setPlanId(e.target.value ? Number(e.target.value) : null)}
              disabled={locked}
              aria-label="选择要绑定的计划"
            >
              <option value="">不绑定计划</option>
              {plans.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.title}
                </option>
              ))}
            </select>
          </label>

          {selectedPlan && (
            <p className="muted focus-note">
              这一轮完成后，记录会挂到「{selectedPlan.title}」（截止 {selectedPlan.end_date}）。
            </p>
          )}

          <div className="focus-controls">
            {running ? (
              <Button variant="primary" onClick={timer.pause}>
                <Pause size={16} aria-hidden />
                暂停计时
              </Button>
            ) : (
              <Button variant="primary" onClick={() => timer.start(planId)}>
                <Play size={16} aria-hidden />
                {timer.status === "paused"
                  ? "继续计时"
                  : timer.status === "done"
                    ? "开始下一轮"
                    : "开始计时"}
              </Button>
            )}
            <Button variant="ghost" onClick={timer.reset} disabled={timer.status === "idle"}>
              <RotateCcw size={16} aria-hidden />
              重置这一轮
            </Button>
            <MinutesField
              which="focus"
              label="专注时长"
              value={timer.focusMinutes}
              disabled={locked}
              onCommit={(v) => timer.setMinutes("focus", v)}
            />
            <MinutesField
              which="rest"
              label="休息时长"
              value={timer.restMinutes}
              disabled={locked}
              onCommit={(v) => timer.setMinutes("rest", v)}
            />
          </div>

          {locked && (
            <p className="muted focus-note">计时中不能改时长或换计划，先暂停或重置。</p>
          )}

          {timer.lastSaved && (
            <div className="focus-saved">
              <BellRing size={14} aria-hidden />
              <span>
                {clockOf(timer.lastSaved.start_time)} – {clockOf(timer.lastSaved.end_time)} ·{" "}
                <span className="num">{fmtMinutes(timer.lastSaved.duration)}</span> 分钟 ·{" "}
                {TIMER_MODE_LABEL[timer.lastSaved.mode]}
                {timer.lastSaved.plan_title ? ` · ${timer.lastSaved.plan_title}` : " · 没绑计划"}
              </span>
              <Button variant="ghost" onClick={timer.dismissSaved}>
                收起
              </Button>
            </div>
          )}

          {error && <p className="weekly-hint">{error}</p>}
        </div>
      </div>

      <details className="focus-log">
        <summary>
          专注记录 · 本周 <span className="num">{fmtMinutes(weekStats?.focus_minutes)}</span> 分钟 ·{" "}
          <span className="num">{weekStats?.focus_count ?? 0}</span> 个番茄
        </summary>

        <div className="focus-log-tools">
          <input
            className="input"
            type="date"
            value={date}
            onChange={(e) => setDate(e.target.value || today)}
            aria-label="按日期筛选记录"
          />
          <Button variant="ghost" onClick={() => setDate(today)} disabled={date === today}>
            看今天
          </Button>
        </div>

        {records.length === 0 ? (
          <EmptyState
            title={date === today ? "今天还没有专注记录" : `${date} 没有专注记录`}
            description="跑完一轮计时会自动记下来；中途重置的轮次不保存"
          />
        ) : (
          <div className="focus-log-list">
            {records.map((r) => (
              <div className="timer-record" key={r.id}>
                <span className="num focus-log-time">
                  {clockOf(r.start_time)} – {clockOf(r.end_time)}
                </span>
                <span className="badge">{TIMER_MODE_LABEL[r.mode]}</span>
                <span className="num">{fmtMinutes(r.duration)} 分钟</span>
                <span className="muted focus-log-plan">{r.plan_title ?? "自由专注"}</span>
                <input
                  className="input"
                  defaultValue={r.note ?? ""}
                  placeholder="加一句备注"
                  aria-label={`${clockOf(r.start_time)} 这条记录的备注`}
                  onBlur={(e) => void commitNote(r, e.target.value)}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing) return;
                    if (e.key === "Enter") e.currentTarget.blur();
                  }}
                />
                <Button
                  variant="ghost"
                  onClick={() => setPendingDelete(r)}
                  aria-label={`删除 ${clockOf(r.start_time)} 的记录`}
                >
                  <Trash2 size={14} aria-hidden />
                </Button>
              </div>
            ))}
          </div>
        )}
      </details>

      <Dialog
        open={pendingDelete !== null}
        title="删除这条专注记录"
        onClose={() => setPendingDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPendingDelete(null)}>
              保留记录
            </Button>
            <Button variant="danger" onClick={() => void confirmDelete()}>
              删除记录
            </Button>
          </>
        }
      >
        <p>
          {pendingDelete
            ? `${clockOf(pendingDelete.start_time)} 开始的 ${fmtMinutes(pendingDelete.duration)} 分钟${
                TIMER_MODE_LABEL[pendingDelete.mode]
              }会被移入回收站，30 天内可恢复。`
            : ""}
        </p>
      </Dialog>
    </div>
  );
}
