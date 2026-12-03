import { useEffect, useState } from "react";
import type { TimerMode, TimerRecord } from "../../lib/ipc";
import { timerRecordCreate } from "../../lib/ipc";
import { toLocalIsoString } from "../../lib/date";
import { playChime, unlockChime } from "./chime";

/**
 * 番茄计时放在模块级单例里，而不是组件 state：
 * 计时中可以切到别的页面，倒计时与到点落记录都不受影响。
 * 页面只是一个订阅者。
 */

export type TimerStatus = "idle" | "running" | "paused" | "done";

const PREF_FOCUS = "shiji.timer.focus";
const PREF_REST = "shiji.timer.rest";

function readPref(key: string, fallback: number, min: number, max: number): number {
  const raw = Number(localStorage.getItem(key));
  if (!Number.isFinite(raw) || raw <= 0) return fallback;
  return Math.min(max, Math.max(min, Math.round(raw)));
}

let focusMinutes = readPref(PREF_FOCUS, 25, 1, 120);
let restMinutes = readPref(PREF_REST, 5, 1, 60);

let mode: TimerMode = "focus";
let status: TimerStatus = "idle";
let remainingMs = focusMinutes * 60000;
let totalMs = focusMinutes * 60000;
let deadline = 0;
let startedAt: string | null = null;
let roundMinutes = focusMinutes;
let boundPlanId: number | null = null;
let ticker: number | null = null;

let lastSaved: TimerRecord | null = null;
let error: string | null = null;

export interface TimerSnapshot {
  mode: TimerMode;
  status: TimerStatus;
  remainingMs: number;
  totalMs: number;
  focusMinutes: number;
  restMinutes: number;
  lastSaved: TimerRecord | null;
  error: string | null;
}

const listeners = new Set<() => void>();

function build(): TimerSnapshot {
  return {
    mode,
    status,
    remainingMs,
    totalMs,
    focusMinutes,
    restMinutes,
    lastSaved,
    error,
  };
}

let snapshot = build();

function emit() {
  snapshot = build();
  for (const l of listeners) l();
}

function stopTicker() {
  if (ticker !== null) {
    window.clearInterval(ticker);
    ticker = null;
  }
}

async function finish() {
  stopTicker();
  deadline = 0;
  remainingMs = 0;
  status = "done";
  emit();
  playChime();

  const finishedMode = mode;
  const minutes = roundMinutes;
  const end = new Date();
  const start = startedAt ?? toLocalIsoString(new Date(end.getTime() - minutes * 60000));
  startedAt = null;
  try {
    const rec = await timerRecordCreate({
      start_time: start,
      end_time: toLocalIsoString(end),
      duration: minutes,
      mode: finishedMode,
      // 休息轮不绑任务
      plan_id: finishedMode === "focus" ? boundPlanId : null,
    });
    boundPlanId = null;
    lastSaved = rec;
    error = null;
  } catch (e) {
    error = String(e);
  }
  emit();
}

function ensureTicker() {
  if (ticker !== null) return;
  ticker = window.setInterval(() => {
    const left = deadline - Date.now();
    if (left > 0) {
      remainingMs = left;
      emit();
    } else {
      void finish();
    }
  }, 200);
}

export function startTimer(planId: number | null): void {
  unlockChime();
  if (status === "running") return;
  const now = Date.now();
  if (status === "idle" || status === "done") {
    roundMinutes = mode === "focus" ? focusMinutes : restMinutes;
    totalMs = roundMinutes * 60000;
    remainingMs = totalMs;
    startedAt = toLocalIsoString(new Date(now));
    boundPlanId = planId;
  }
  deadline = now + remainingMs;
  status = "running";
  emit();
  ensureTicker();
}

export function pauseTimer(): void {
  if (status !== "running") return;
  remainingMs = Math.max(0, deadline - Date.now());
  deadline = 0;
  stopTicker();
  status = "paused";
  emit();
}

/** 丢弃当前这一轮，不落记录。 */
export function resetTimer(): void {
  stopTicker();
  deadline = 0;
  startedAt = null;
  boundPlanId = null;
  const mins = mode === "focus" ? focusMinutes : restMinutes;
  totalMs = mins * 60000;
  remainingMs = totalMs;
  status = "idle";
  emit();
}

export function switchMode(next: TimerMode): void {
  if (status === "running" || next === mode) return;
  stopTicker();
  mode = next;
  deadline = 0;
  startedAt = null;
  boundPlanId = null;
  const mins = next === "focus" ? focusMinutes : restMinutes;
  totalMs = mins * 60000;
  remainingMs = totalMs;
  status = "idle";
  emit();
}

export function setMinutes(which: TimerMode, value: number): void {
  const v = which === "focus" ? Math.min(120, Math.max(1, value || 1)) : Math.min(60, Math.max(1, value || 1));
  if (which === "focus") {
    focusMinutes = v;
    localStorage.setItem(PREF_FOCUS, String(v));
  } else {
    restMinutes = v;
    localStorage.setItem(PREF_REST, String(v));
  }
  // 只在空闲时跟随，运行中改设置不打断这一轮
  if (status === "idle") {
    const mins = mode === "focus" ? focusMinutes : restMinutes;
    totalMs = mins * 60000;
    remainingMs = totalMs;
  }
  emit();
}

export function dismissSaved(): void {
  lastSaved = null;
  emit();
}

export function clearTimerError(): void {
  error = null;
  emit();
}

export function subscribeTimer(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function getTimerSnapshot(): TimerSnapshot {
  return snapshot;
}

/** 页面侧订阅；组件卸载不影响计时继续跑。 */
export function usePomodoro() {
  const [state, setState] = useState<TimerSnapshot>(snapshot);
  useEffect(() => {
    const sync = () => setState(getTimerSnapshot());
    sync();
    return subscribeTimer(sync);
  }, []);
  return {
    ...state,
    progress: totalMs > 0 ? Math.min(1, Math.max(0, 1 - state.remainingMs / state.totalMs)) : 0,
    start: startTimer,
    pause: pauseTimer,
    reset: resetTimer,
    switchMode,
    setMinutes,
    dismissSaved,
    clearError: clearTimerError,
  };
}
