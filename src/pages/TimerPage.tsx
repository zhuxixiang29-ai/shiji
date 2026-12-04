import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { BellRing, Pause, Play, RotateCcw, Timer as TimerIcon, Trash2 } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { Dialog } from "../components/ui/Dialog";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import {
  FOCUS_RANGE,
  REST_RANGE,
  clampMinutes,
  usePomodoro,
} from "../components/timer/usePomodoro";
import { clockOf, mondayOf, shiftDate, toDateString } from "../lib/date";
import { fmtMinutes } from "../lib/format";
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
} from "../lib/ipc";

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

/**
 * 时长输入。编辑期间走本地草稿字符串，失焦或回车才校验提交。
 *
 * 直接绑 number 的话，「删掉 25 里的 1」会变成空串→0→被夹回最小值，
 * 「输入 0.5」在打到 0 的那一刻就被夹成 1，光标永远停在原地。
 * 所以这里允许草稿为空或形如 0. 的中间态，只拦非数字字符。
 */
function MinutesField({ which, label, value, disabled, onCommit }: MinutesFieldProps) {
  const range = which === "focus" ? FOCUS_RANGE : REST_RANGE;
  const [draft, setDraft] = useState(() => String(value));

  // 外部变化（切模式、重置、别处改设置）同步回草稿
  useEffect(() => {
    setDraft(String(value));
  }, [value]);

  const commit = () => {
    const n = Number(draft);
    if (draft.trim() === "" || !Number.isFinite(n) || n <= 0) {
      setDraft(String(value)); // 空或非法就退回原值，不改动用户的设置
      return;
    }
    const v = clampMinutes(which, n);
    setDraft(String(v));
    if (v !== value) onCommit(v);
  };

  return (
    <label style={{ display: "grid", gap: "var(--space-1)", width: "8em" }}>
      <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
        {label}
      </span>
      <input
        className="input num"
        type="text"
        inputMode="decimal"
        value={draft}
        disabled={disabled}
        onChange={(e) => {
          const next = e.target.value;
          if (/^\d*\.?\d?$/.test(next)) setDraft(next); // 数字 + 至多一位小数
        }}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            setDraft(String(value));
            e.currentTarget.blur();
          }
        }}
        aria-label={`${label}，${range.min} 到 ${range.max}，可填一位小数`}
        style={{ width: "100%" }}
      />
    </label>
  );
}

/**
 * 专注页：番茄计时 + 任务绑定 + 当日记录。
 * 只做单轮，不自动连播；一轮跑完落一条记录，中途重置或关闭应用不落。
 */
export default function TimerPage() {
  const navigate = useNavigate();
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

  useEffect(() => {
    planList({ filter: "all", limit: 100 })
      .then((list) => setPlans(list.filter((p) => p.status !== "done")))
      .catch(() => setPlans([]));
  }, []);

  useEffect(() => {
    refresh(date);
  }, [date, refresh]);

  // 计时可能在别的页面跑完，回来时按最新记录补刷一次
  const savedId = timer.lastSaved?.id ?? null;
  useEffect(() => {
    if (savedId === null) return;
    const d = toDateString(new Date());
    setDate(d);
    refresh(d);
  }, [savedId, refresh]);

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

  const statusText =
    timer.status === "running"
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
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">专注</h2>
        <span className="muted">
          今日 <span className="num">{stats?.focus_count ?? 0}</span> 个番茄 ·{" "}
          <span className="num">{fmtMinutes(stats?.focus_minutes)}</span> 分钟 · 一轮结束手动开下一轮
        </span>
      </header>

      {error && (
        <div style={{ marginBottom: "var(--space-4)" }}>
          <ErrorState
            message={error}
            onRetry={() => {
              setPageError(null);
              timer.clearError();
              refresh(date);
            }}
          />
        </div>
      )}

      <div className="section-stack">
        <Card>
          <div
            style={{
              display: "flex",
              gap: "var(--space-2)",
              justifyContent: "center",
              flexWrap: "wrap",
            }}
            role="group"
            aria-label="计时模式"
          >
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
          </div>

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

          <div
            style={{
              marginTop: "var(--space-4)",
              display: "flex",
              gap: "var(--space-3)",
              justifyContent: "center",
              flexWrap: "wrap",
            }}
          >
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
          </div>

          <div style={{ marginTop: "var(--space-5)", display: "grid", gap: "var(--space-3)" }}>
            <label style={{ display: "grid", gap: "var(--space-1)" }}>
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                绑定任务（只对专注轮生效，可不绑）
              </span>
              <select
                className="select"
                value={planId ?? ""}
                onChange={(e) => setPlanId(e.target.value ? Number(e.target.value) : null)}
                disabled={locked}
                aria-label="选择要绑定的计划"
              >
                <option value="">不绑定任务</option>
                {plans.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.title}
                  </option>
                ))}
              </select>
            </label>

            {plans.length === 0 && (
              <div
                style={{
                  display: "flex",
                  gap: "var(--space-3)",
                  alignItems: "center",
                  flexWrap: "wrap",
                }}
              >
                <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  还没有未完成的计划，写一条之后就能绑到这里。
                </span>
                <Button variant="ghost" onClick={() => navigate("/plans?new=1")}>
                  写一条计划
                </Button>
              </div>
            )}

            {selectedPlan && (
              <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                这一轮完成后，记录会挂到「{selectedPlan.title}」（截止 {selectedPlan.end_date}）。
              </p>
            )}

            <div style={{ display: "flex", gap: "var(--space-4)", flexWrap: "wrap" }}>
              <MinutesField
                which="focus"
                label="专注时长（分钟）"
                value={timer.focusMinutes}
                disabled={locked}
                onCommit={(v) => timer.setMinutes("focus", v)}
              />
              <MinutesField
                which="rest"
                label="休息时长（分钟）"
                value={timer.restMinutes}
                disabled={locked}
                onCommit={(v) => timer.setMinutes("rest", v)}
              />
            </div>

            <p className="muted" style={{ fontSize: "var(--font-size-xs)" }}>
              可以填小数：<span className="num">0.5</span> 就是 30 秒，跑短轮验证时不用等满一轮。
            </p>

            {locked && (
              <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                计时中不能改时长或换任务，先暂停或重置。
              </p>
            )}
          </div>
        </Card>

        {timer.lastSaved && (
          <Card>
            <div className="page-header">
              <h3>
                <BellRing size={16} aria-hidden /> 刚记下的这一轮
              </h3>
              <Button variant="ghost" onClick={timer.dismissSaved}>
                收起提示
              </Button>
            </div>
            <p style={{ marginTop: "var(--space-2)" }}>
              {clockOf(timer.lastSaved.start_time)} – {clockOf(timer.lastSaved.end_time)} ·{" "}
              <span className="num">{fmtMinutes(timer.lastSaved.duration)}</span> 分钟 ·{" "}
              {TIMER_MODE_LABEL[timer.lastSaved.mode]}
              {timer.lastSaved.plan_title ? ` · ${timer.lastSaved.plan_title}` : " · 没绑任务"}
            </p>
            <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              想补一句就写在下面的记录里。
            </p>
          </Card>
        )}

        <Card>
          <div className="page-header">
            <div>
              <h3>专注记录</h3>
              <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                本周 <span className="num">{fmtMinutes(weekStats?.focus_minutes)}</span> 分钟 ·{" "}
                <span className="num">{weekStats?.focus_count ?? 0}</span> 个番茄
              </span>
            </div>
            <div style={{ display: "flex", gap: "var(--space-2)", alignItems: "center" }}>
              <input
                className="input"
                type="date"
                value={date}
                onChange={(e) => setDate(e.target.value || today)}
                aria-label="按日期筛选记录"
                style={{ width: "auto" }}
              />
              <Button variant="ghost" onClick={() => setDate(today)} disabled={date === today}>
                看今天
              </Button>
            </div>
          </div>

          <div style={{ marginTop: "var(--space-4)" }}>
            {records.length === 0 ? (
              <EmptyState
                title={date === today ? "今天还没有专注记录" : `${date} 没有专注记录`}
                description="跑完一轮计时会自动记下来；中途重置的轮次不保存"
                action={
                  <Button variant="primary" onClick={() => timer.start(planId)}>
                    <TimerIcon size={16} aria-hidden />
                    开始第一个番茄
                  </Button>
                }
              />
            ) : (
              <>
                <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                  共 <span className="num">{records.length}</span> 条，按开始时间倒序
                </p>
                {records.map((r) => (
                  <div className="timer-record" key={r.id}>
                    <span className="num" style={{ fontSize: "var(--font-size-sm)" }}>
                      {clockOf(r.start_time)} – {clockOf(r.end_time)}
                    </span>
                    <span className="badge">{TIMER_MODE_LABEL[r.mode]}</span>
                    <span className="num" style={{ fontSize: "var(--font-size-sm)" }}>
                      {fmtMinutes(r.duration)} 分钟
                    </span>
                    <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                      {r.plan_title ?? "自由专注"}
                    </span>
                    <input
                      className="input"
                      defaultValue={r.note ?? ""}
                      placeholder="加一句备注"
                      aria-label={`${clockOf(r.start_time)} 这条记录的备注`}
                      onBlur={(e) => void commitNote(r, e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") e.currentTarget.blur();
                      }}
                      style={{ flex: 1, minWidth: "10em" }}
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
              </>
            )}
          </div>
        </Card>
      </div>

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
