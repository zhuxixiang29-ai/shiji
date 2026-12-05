import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { ChevronLeft, ChevronRight, RefreshCw } from "lucide-react";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { RetroStatsCard } from "../components/retro/RetroStatsCard";
import { DraftPicker } from "../components/retro/DraftPicker";
import { Heatmap } from "../components/retro/Heatmap";
import { GoalAheadList } from "../components/retro/GoalAheadList";
import {
  GoalAhead,
  HeatDay,
  RETRO_KIND_LABEL,
  Retro,
  RetroDraftInput,
  RetroKind,
  RetroPeriod,
  RetroStats,
  goalAchievements,
  retroApplyDrafts,
  retroGet,
  retroPeriod,
  retroSave,
  retroStats,
  statsHeatmap,
} from "../lib/ipc";
import { notify } from "../lib/notify";
import { shiftDate, toDateString } from "../lib/date";

const KINDS: RetroKind[] = ["day", "week", "month"];

const MOODS: { value: number; label: string }[] = [
  { value: 1, label: "很差" },
  { value: 2, label: "偏低" },
  { value: 3, label: "一般" },
  { value: 4, label: "不错" },
  { value: 5, label: "很好" },
];

const FIELDS: { key: "good" | "blockers" | "next_steps"; label: string; hint: string }[] = [
  { key: "good", label: "做得好的", hint: "哪件事推进得比预期顺？为什么顺？" },
  { key: "blockers", label: "卡点", hint: "卡在哪一步、卡在谁那里；写具体，别写“有点难”" },
  { key: "next_steps", label: "下一步", hint: "下期第一件要做的事，一句话能说清" },
];

type Draft = { good: string; blockers: string; next_steps: string; mood: number | null };

const EMPTY: Draft = { good: "", blockers: "", next_steps: "", mood: null };

/** 下期起点的人话：日 → `12 月 6 日`；周 → `12 月 7 日那周`；月 → `2027 年 1 月` */
function nextLabelOf(period: RetroPeriod): string {
  const next = shiftDate(period.end, 1);
  const [y, m, d] = next.split("-").map(Number);
  if (period.kind === "day") return `${m} 月 ${d} 日`;
  if (period.kind === "week") return `${m} 月 ${d} 日那周`;
  return `${y} 年 ${m} 月`;
}

/**
 * 复盘页（0.13）。
 *
 * 左边数据、右边反思、下面顺延：一屏之内完成「看清一周 → 写下判断 → 决定下周」。
 * 三段文字自动保存（停手 0.9 秒），不设保存按钮 —— 复盘是写着写着才成形的。
 */
export default function RetroPage() {
  const [kind, setKind] = useState<RetroKind>("week");
  const [anchor, setAnchor] = useState(() => toDateString(new Date()));
  const [period, setPeriod] = useState<RetroPeriod | null>(null);
  const [stats, setStats] = useState<RetroStats | null>(null);
  const [retro, setRetro] = useState<Retro | null>(null);
  const [form, setForm] = useState<Draft>(EMPTY);

  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState<"idle" | "saving" | "saved">("idle");
  const [applying, setApplying] = useState(false);

  const [heat, setHeat] = useState<HeatDay[]>([]);
  const [aheads, setAheads] = useState<GoalAhead[]>([]);

  /**
   * 从全局搜索点进来（?kind=week&start=2026-11-30）：直接落到那一期。
   * 只在首次挂载时读一次，之后用户自己翻页不再被 URL 拽回来。
   */
  const [params] = useSearchParams();
  const deepApplied = useRef(false);
  useEffect(() => {
    if (deepApplied.current) return;
    const k = params.get("kind");
    const start = params.get("start");
    if (!k && !start) return;
    deepApplied.current = true;
    if (k === "day" || k === "week" || k === "month") setKind(k);
    if (start) setAnchor(start);
  }, [params]);

  /** 只有用户改过才触发自动保存，避免载入时把空内容写成一份复盘 */
  const dirty = useRef(false);
  const [dirtyFlag, setDirtyFlag] = useState(0);

  // 周期先出来，后面的统计和记录都按它的首日取
  useEffect(() => {
    let alive = true;
    setLoading(true);
    retroPeriod(kind, anchor)
      .then((p) => {
        if (alive) setPeriod(p);
      })
      .catch((e) => {
        if (alive) setError(String(e));
      });
    return () => {
      alive = false;
    };
  }, [kind, anchor]);

  useEffect(() => {
    if (!period) return;
    let alive = true;
    setError(null);
    Promise.all([retroStats(period.kind, period.start), retroGet(period.kind, period.start)])
      .then(([s, r]) => {
        if (!alive) return;
        setStats(s);
        setRetro(r);
        dirty.current = false;
        setForm(
          r
            ? {
                good: r.good,
                blockers: r.blockers,
                next_steps: r.next_steps,
                mood: r.mood,
              }
            : EMPTY
        );
      })
      .catch((e) => {
        if (alive) setError(String(e));
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [period]);

  useEffect(() => {
    statsHeatmap(182).then(setHeat).catch(() => setHeat([]));
    goalAchievements().then(setAheads).catch(() => setAheads([]));
  }, []);

  const patch = useCallback((next: Partial<Draft>) => {
    dirty.current = true;
    setForm((prev) => ({ ...prev, ...next }));
    setDirtyFlag((n) => n + 1);
  }, []);

  // 自动保存：停手 0.9 秒后落库；换周期时旧的 timer 会被清掉
  useEffect(() => {
    if (!period || !dirty.current) return;
    const timer = window.setTimeout(async () => {
      setSaving("saving");
      try {
        const saved = await retroSave({
          kind: period.kind,
          period_start: period.start,
          ...form,
        });
        setRetro(saved);
        setSaving("saved");
        dirty.current = false;
      } catch (e) {
        setSaving("idle");
        setError(String(e));
      }
    }, 900);
    return () => window.clearTimeout(timer);
    // dirtyFlag 用来让每次输入都重置计时
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [form, period, dirtyFlag]);

  const recalc = async () => {
    if (!period) return;
    try {
      const saved = await retroSave({
        kind: period.kind,
        period_start: period.start,
        ...form,
        recalc: true,
      });
      setRetro(saved);
      setStats(await retroStats(period.kind, period.start));
      notify("拾级", "已按最新数据重算");
    } catch (e) {
      setError(String(e));
    }
  };

  const apply = async (items: RetroDraftInput[]) => {
    if (!period) return;
    setApplying(true);
    try {
      const n = await retroApplyDrafts(period.kind, period.start, items);
      notify("拾级", `已把 ${n} 条任务加到${nextLabelOf(period)}`);
      setStats(await retroStats(period.kind, period.start));
    } catch (e) {
      setError(String(e));
    } finally {
      setApplying(false);
    }
  };

  const nextLabel = useMemo(() => (period ? nextLabelOf(period) : ""), [period]);
  const savedHint =
    saving === "saving" ? "保存中…" : saving === "saved" ? "已保存" : "";

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">复盘</h2>
        <span className="muted">
          自动带入这一期的数据，写下判断，再决定下周怎么调
        </span>
      </header>

      <div className="retro-toolbar">
        <div className="plan-track-tabs" role="tablist" aria-label="复盘周期">
          {KINDS.map((k) => (
            <button
              key={k}
              role="tab"
              aria-selected={kind === k}
              className={kind === k ? "plan-track-tab is-active" : "plan-track-tab"}
              onClick={() => {
                setKind(k);
                setAnchor(toDateString(new Date()));
              }}
            >
              {RETRO_KIND_LABEL[k]}
            </button>
          ))}
        </div>

        <div className="retro-stepper">
          <button
            type="button"
            className="retro-step"
            aria-label="上一期"
            onClick={() => period && setAnchor(period.prev_anchor)}
          >
            <ChevronLeft size={16} aria-hidden />
          </button>
          <span className="retro-period-label">{period?.label ?? "…"}</span>
          <button
            type="button"
            className="retro-step"
            aria-label="下一期"
            onClick={() => period && setAnchor(period.next_anchor)}
          >
            <ChevronRight size={16} aria-hidden />
          </button>
          {period && !period.is_current && (
            <button
              type="button"
              className="retro-link"
              onClick={() => setAnchor(toDateString(new Date()))}
            >
              回到本期
            </button>
          )}
        </div>

        <span className="muted retro-save-hint">{savedHint}</span>
      </div>

      {error && <ErrorState message={error} />}

      {loading || !period ? (
        <LoadingSkeleton rows={4} />
      ) : (
        <>
          <div className="retro-layout">
            <div className="retro-column">
              {stats && <RetroStatsCard stats={stats} onRecalc={retro ? recalc : undefined} />}
            </div>

            <Card className="retro-write">
              <div className="page-header retro-card-head">
                <h3>写几句</h3>
                <span className="muted">
                  {retro ? "改哪句都行，停手就存" : "写下第一句就会自动存下来"}
                </span>
              </div>

              {FIELDS.map((f) => (
                <label key={f.key} className="retro-field">
                  <span className="retro-field-label">{f.label}</span>
                  <textarea
                    className="textarea"
                    rows={f.key === "next_steps" ? 3 : 4}
                    value={form[f.key]}
                    placeholder={f.hint}
                    onChange={(e) => patch({ [f.key]: e.target.value })}
                  />
                </label>
              ))}

              <div className="retro-mood">
                <span className="retro-field-label">这一期的心情</span>
                <div className="retro-mood-row">
                  {MOODS.map((m) => (
                    <button
                      key={m.value}
                      type="button"
                      className={`retro-mood-btn${form.mood === m.value ? " is-active" : ""}`}
                      aria-pressed={form.mood === m.value}
                      onClick={() =>
                        patch({ mood: form.mood === m.value ? null : m.value })
                      }
                    >
                      {m.label}
                    </button>
                  ))}
                </div>
              </div>
            </Card>
          </div>

          <Card>
            <div className="page-header retro-card-head">
              <h3>下期调整</h3>
              <span className="muted">
                {stats && stats.drafts.length > 0
                  ? `本期还有 ${stats.drafts.length} 条没做完`
                  : "本期任务都收尾了"}
              </span>
            </div>
            {stats && (
              <DraftPicker
                drafts={stats.drafts}
                nextLabel={nextLabel}
                busy={applying}
                onApply={apply}
              />
            )}
          </Card>

          <div className="retro-layout retro-layout-wide">
            <Card>
              <div className="page-header retro-card-head">
                <h3>近半年</h3>
                <span className="muted">每天专注多久、完成几条</span>
              </div>
              <Heatmap data={heat} />
            </Card>

            <Card>
              <div className="page-header retro-card-head">
                <h3>目标达成率</h3>
                <span className="muted">进度对照时间，差多少一眼看得出</span>
              </div>
              <GoalAheadList items={aheads} />
            </Card>
          </div>
        </>
      )}

      <div className="retro-foot">
        <Button
          variant="ghost"
          onClick={() => {
            void statsHeatmap(182).then(setHeat);
            void goalAchievements().then(setAheads);
          }}
        >
          <RefreshCw size={16} aria-hidden />
          刷新统计
        </Button>
      </div>
    </div>
  );
}
