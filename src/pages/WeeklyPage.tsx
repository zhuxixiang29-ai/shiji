import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { save } from "@tauri-apps/plugin-dialog";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { EmptyState } from "../components/ui/EmptyState";
import { ErrorState } from "../components/ui/ErrorState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { AiInsightCard } from "../components/weekly/AiInsightCard";
import { BusinessLineCard } from "../components/weekly/BusinessLineCard";
import { BusinessLineDialog } from "../components/weekly/BusinessLineDialog";
import { NumberField } from "../components/weekly/NumberField";
import { ReportHead } from "../components/weekly/ReportHead";
import { WeekStatusBar } from "../components/weekly/WeekStatusBar";
import { WeeklyRawData } from "../components/weekly/WeeklyRawData";
import { mondayOf, prettyWeek, shiftDate, toDateString } from "../lib/date";
import {
  BusinessLine,
  NextPlanPreview,
  PlanWeekStats,
  ReportProfile,
  TimerStats,
  WeekForm,
  WeekLineEntry,
  WeekPayload,
  WeeklyData,
  businessLineArchive,
  businessLineCreate,
  businessLineList,
  businessLineReorder,
  businessLineUpdate,
  reportProfileSave,
  timerStats,
  weekFormGet,
  weekFormReopen,
  weekFormSave,
  weekFormSubmit,
  weekNextPlanPreview,
  weekPlanStats,
  weekReportExport,
  weeklyData,
} from "../lib/ipc";
import { computeHints, mergePlanBlock } from "../lib/weeklyForm";

/** 二、量化统计的七项数字 + 一项文本，顺序与模板表头一致 */
const METRIC_FIELDS: { key: keyof WeekPayload["metrics"]; label: string }[] = [
  { key: "visits", label: "客户拜访数" },
  { key: "messages", label: "电话／微信沟通" },
  { key: "quotes", label: "报价份数" },
  { key: "following", label: "待跟进客户（保险公司）数量" },
  { key: "meetings", label: "参会／培训次数" },
  { key: "materials", label: "报告／材料产出" },
];

function SectionCard({
  no,
  title,
  note,
  extra,
  children,
}: {
  no: string;
  title: string;
  note?: string;
  extra?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <Card>
      <div className="page-header">
        <div>
          <h3>
            <span className="weekly-section-no">{no}</span>
            {title}
          </h3>
          {note && <span className="muted weekly-tip-line">{note}</span>}
        </div>
        {extra}
      </div>
      {children}
    </Card>
  );
}

/** 周报页：按外派工作汇报单的六段填报，自动汇总本周数据作为参考。 */
export default function WeeklyPage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const queryWeek = searchParams.get("week");
  const [weekStart, setWeekStart] = useState(() =>
    queryWeek && /^\d{4}-\d{2}-\d{2}$/.test(queryWeek)
      ? mondayOf(queryWeek)
      : mondayOf(toDateString(new Date())),
  );

  const [form, setForm] = useState<WeekForm | null>(null);
  const [payload, setPayload] = useState<WeekPayload | null>(null);
  const [baseline, setBaseline] = useState("");
  const [data, setData] = useState<WeeklyData | null>(null);
  const [planStats, setPlanStats] = useState<PlanWeekStats | null>(null);
  // 「下周工作计划」这一段该写什么，由后端统一生成，前端只负责插入
  const [nextPlan, setNextPlan] = useState<NextPlanPreview | null>(null);
  const [focus, setFocus] = useState<TimerStats | null>(null);
  const [activeLines, setActiveLines] = useState<BusinessLine[]>([]);

  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [linesOpen, setLinesOpen] = useState(false);
  const [exporting, setExporting] = useState(false);

  const load = useCallback(async (target: string) => {
    setLoading(true);
    setError(null);
    setActionError(null);
    try {
      const [nextForm, weekData, plans, nextPlans, focusStats, lines] = await Promise.all([
        weekFormGet(target),
        weeklyData(target).catch(() => null),
        weekPlanStats(target).catch(() => null),
        weekNextPlanPreview(target).catch(() => null),
        timerStats(target, shiftDate(target, 6)).catch(() => null),
        businessLineList().catch(() => [] as BusinessLine[]),
      ]);
      setActiveLines(lines);
      setForm(nextForm);
      setPayload(nextForm.payload);
      setBaseline(JSON.stringify(nextForm.payload));
      setWeekStart(nextForm.week_start);
      setData(weekData);
      setPlanStats(plans);
      setNextPlan(nextPlans);
      setFocus(focusStats);
    } catch (e) {
      setForm(null);
      setPayload(null);
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (queryWeek && /^\d{4}-\d{2}-\d{2}$/.test(queryWeek)) {
      const monday = mondayOf(queryWeek);
      if (monday !== weekStart) setWeekStart(monday);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queryWeek]);

  useEffect(() => {
    void load(weekStart);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [weekStart]);

  const switchWeek = (deltaDays: number | "today") => {
    if (deltaDays === "today") {
      const monday = mondayOf(toDateString(new Date()));
      if (monday !== weekStart) setWeekStart(monday);
      else void load(monday);
    } else {
      setWeekStart(shiftDate(weekStart, deltaDays));
    }
  };

  const hints = useMemo(() => (payload ? computeHints(payload) : []), [payload]);
  const hardCount = hints.filter((h) => !h.soft).length;
  const softCount = hints.filter((h) => h.soft).length;
  const dirty = !!payload && JSON.stringify(payload) !== baseline;
  const submitted = form?.status === "submitted";
  const locked = submitted || saving;

  const applyForm = (next: WeekForm) => {
    setForm(next);
    setPayload(next.payload);
    setBaseline(JSON.stringify(next.payload));
  };

  const guard = async (fn: () => Promise<void>) => {
    setSaving(true);
    setActionError(null);
    try {
      await fn();
    } catch (e) {
      setActionError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const saveDraft = () =>
    guard(async () => {
      if (!payload) return;
      applyForm(await weekFormSave(weekStart, payload));
    });

  const submitReport = () =>
    guard(async () => {
      if (!payload) return;
      applyForm(await weekFormSubmit(weekStart, payload));
    });

  const reopenReport = () =>
    guard(async () => {
      applyForm(await weekFormReopen(weekStart));
    });

  const saveProfile = async (profile: ReportProfile) => {
    const next = await reportProfileSave(profile);
    setForm((prev) => (prev ? { ...prev, profile: next } : prev));
  };

  const patchLine = (index: number, field: keyof WeekLineEntry, value: string | number) => {
    setPayload((prev) =>
      prev
        ? {
            ...prev,
            lines: prev.lines.map((l, i) => (i === index ? { ...l, [field]: value } : l)),
          }
        : prev,
    );
  };

  const patchSection = (key: "insight" | "support" | "next_plan" | "mentor", value: string) => {
    setPayload((prev) => (prev ? { ...prev, [key]: value } : prev));
  };

  const patchMetric = (key: keyof WeekPayload["metrics"], value: string | number) => {
    setPayload((prev) =>
      prev ? { ...prev, metrics: { ...prev.metrics, [key]: value } } : prev,
    );
  };

  /** 业务线增删改后，把新清单并回草稿，已写的内容不丢（与服务端 normalize 同规则） */
  const syncLines = (lines: BusinessLine[]) => {
    setActiveLines(lines);
    setPayload((prev) => {
      if (!prev) return prev;
      const kept = lines.map((line) => {
        const found = prev.lines.find((e) => e.line_id === line.id);
        return found
          ? { ...found, name: line.name, sub: line.sub }
          : {
              line_id: line.id,
              name: line.name,
              sub: line.sub,
              focus: "",
              actions: "",
              touches: 0,
              knowledge: "",
              blockers: "",
              next: "",
            };
      });
      const extras = prev.lines.filter(
        (e) =>
          !lines.some((l) => l.id === e.line_id) &&
          (e.touches !== 0 ||
            [e.focus, e.actions, e.knowledge, e.blockers, e.next].some((t) => t.trim() !== "")),
      );
      return { ...prev, lines: [...kept, ...extras] };
    });
    setForm((prev) => (prev ? { ...prev, payload: { ...prev.payload } } : prev));
  };

  const onCreateLine = async (name: string, sub: string) => {
    syncLines(await businessLineCreate(name, sub));
  };
  const onUpdateLine = async (id: number, name: string, sub: string) => {
    syncLines(await businessLineUpdate(id, name, sub));
  };
  const onArchiveLine = async (id: number) => {
    syncLines(await businessLineArchive(id));
  };
  const onReorderLines = async (ids: number[]) => {
    syncLines(await businessLineReorder(ids));
  };

  const applyPlanSuggestions = () => {
    if (!nextPlan || nextPlan.count === 0) return;
    setPayload((prev) =>
      prev ? { ...prev, next_plan: mergePlanBlock(prev.next_plan, nextPlan.text) } : prev,
    );
  };

  const exportXlsx = async () => {
    if (!form) return;
    setExporting(true);
    setActionError(null);
    try {
      const target = await save({
        title: "导出周报",
        defaultPath: `工作周报_第${form.week_no}周_${form.week_start}.xlsx`,
        filters: [{ name: "Excel 工作簿", extensions: ["xlsx"] }],
      });
      if (!target) return;
      // 导出前先落一份草稿，保证文件内容与界面一致
      if (dirty && !submitted && payload) {
        applyForm(await weekFormSave(weekStart, payload));
      }
      await weekReportExport(weekStart, target);
    } catch (e) {
      setActionError(String(e));
    } finally {
      setExporting(false);
    }
  };

  // 汇总数据取不到时也要给一份空上下文：AI 卡是填表的主力，
  // 不能因为这一周的统计为空就整张消失（那样连「按记录起草」都点不到）。
  const aiContext = useMemo(() => {
    if (!data) {
      return {
        weekStart,
        weekEnd: shiftDate(weekStart, 6),
        diaries: [],
        minutes: 0,
        reviewCount: 0,
        milestones: [],
      };
    }
    return {
      weekStart: data.week_start,
      weekEnd: data.week_end,
      diaries: data.diaries.map((d) => ({ date: d.date, content: d.content, tags: d.tags })),
      minutes: data.study_sessions.reduce((n, s) => n + s.minutes, 0),
      reviewCount: data.review_logs.length,
      milestones: data.completed_milestones.map((m) => ({
        title: m.title,
        path_title: m.path_title,
      })),
    };
  }, [data, weekStart]);

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">周报</h2>
        <div className="weekly-head-actions">
          <span className="muted">{prettyWeek(weekStart)}</span>
          <Button variant="ghost" onClick={() => void exportXlsx()} disabled={!form || exporting}>
            {exporting ? "正在导出…" : "导出 Excel"}
          </Button>
          <Button variant="ghost" onClick={() => navigate("/history")}>
            历史周报
          </Button>
        </div>
      </header>

      <Card>
        <div className="page-header">
          <div className="weekly-week-switch">
            <Button variant="ghost" onClick={() => switchWeek(-7)}>
              上一周
            </Button>
            <Button variant="ghost" onClick={() => switchWeek("today")}>
              本周
            </Button>
            <Button variant="ghost" onClick={() => switchWeek(7)}>
              下一周
            </Button>
          </div>
          <span className="muted weekly-tip-line">
            一周按周一至周日算，周五下班前提交给导师
          </span>
        </div>
      </Card>

      {loading ? (
        <LoadingSkeleton rows={6} />
      ) : error || !form || !payload ? (
        <ErrorState message={error ?? "周报加载失败"} onRetry={() => void load(weekStart)} />
      ) : (
        <div className="section-stack">
          <Card>
            <ReportHead form={form} disabled={locked} onSave={saveProfile} />
            <WeekStatusBar
              form={form}
              hardCount={hardCount}
              softCount={softCount}
              dirty={dirty}
              saving={saving}
              error={actionError}
              onSave={() => void saveDraft()}
              onSubmit={() => void submitReport()}
              onReopen={() => void reopenReport()}
            />
          </Card>

          {form.legacy && (
            <Card>
              <div className="page-header">
                <h3>旧版周报（只读）</h3>
                <span className="muted weekly-tip-line">0.7.0 之前生成的四段内容，已归档保留</span>
              </div>
              <dl className="weekly-legacy">
                {[
                  ["本周完成事项", form.legacy.completed],
                  ["本周收获 / 亮点", form.legacy.highlights],
                  ["本周问题与不足", form.legacy.issues],
                  ["下周计划", form.legacy.next_plan],
                ].map(([label, value]) => (
                  <div key={label}>
                    <dt className="muted">{label}</dt>
                    <dd>{value || "（空）"}</dd>
                  </div>
                ))}
              </dl>
            </Card>
          )}

          <SectionCard
            no="一"
            title="本周业务线与学习／拓展记录"
            note="每条业务线每周都要填；没有实质进展的写「无进展及原因」"
            extra={
              <Button variant="ghost" onClick={() => setLinesOpen(true)} disabled={locked}>
                管理业务线
              </Button>
            }
          >
            <div className="weekly-lines">
              {payload.lines.map((entry, i) => (
                <BusinessLineCard
                  key={entry.line_id}
                  entry={entry}
                  index={i}
                  disabled={locked}
                  hints={hints.filter((h) => h.line_id === entry.line_id)}
                  onChange={(field, value) => patchLine(i, field, value)}
                />
              ))}
            </div>
          </SectionCard>

          <SectionCard no="二" title="本周量化统计" note="按实际发生数填；没有数据的填 0">
            <div className="weekly-metrics">
              {METRIC_FIELDS.map((m) => (
                <NumberField
                  key={m.key}
                  label={m.label}
                  value={payload.metrics[m.key] as number}
                  disabled={locked}
                  onCommit={(v) => patchMetric(m.key, v)}
                />
              ))}
              <label className="weekly-num">
                <span className="muted weekly-label">其他</span>
                <input
                  className="input"
                  value={payload.metrics.other}
                  disabled={locked}
                  placeholder="没有就留空"
                  onChange={(e) => patchMetric("other", e.target.value)}
                />
              </label>
            </div>
          </SectionCard>

          <SectionCard
            no="三"
            title="本周心得体会"
            note="学到的业务打法、专业知识点、对河南市场的认识"
          >
            <textarea
              className="textarea"
              rows={6}
              value={payload.insight}
              disabled={locked}
              placeholder={"业务打法：…\n专业知识：…\n河南市场：…"}
              onChange={(e) => patchSection("insight", e.target.value)}
            />
          </SectionCard>

          <SectionCard no="四" title="遇到的问题与需要的支持" note="卡点 + 希望谁给什么支持">
            <textarea
              className="textarea"
              rows={4}
              value={payload.support}
              disabled={locked}
              placeholder="没有就写「无」"
              onChange={(e) => patchSection("support", e.target.value)}
            />
          </SectionCard>

          <SectionCard
            no="五"
            title="下周工作计划"
            note="带数量或时间，能落到动作上"
            extra={
              nextPlan && nextPlan.count > 0 ? (
                <Button variant="ghost" onClick={applyPlanSuggestions} disabled={locked}>
                  {nextPlan.from_next_week
                    ? `带入下周计划（${nextPlan.count}）`
                    : `带入本周未完成（${nextPlan.count}）`}
                </Button>
              ) : undefined
            }
          >
            <textarea
              className="textarea"
              rows={4}
              value={payload.next_plan}
              disabled={locked}
              placeholder={"1. …\n2. …"}
              onChange={(e) => patchSection("next_plan", e.target.value)}
            />
          </SectionCard>

          <SectionCard no="六" title="导师评语" note="由导师填写，留空即可">
            <textarea
              className="textarea"
              rows={3}
              value={payload.mentor}
              disabled={locked}
              placeholder="导师看完后的意见"
              onChange={(e) => patchSection("mentor", e.target.value)}
            />
          </SectionCard>

          {aiContext && (
            <AiInsightCard
              payload={payload}
              contextInput={aiContext}
              onApplyLine={(lineId, fields) =>
                setPayload((prev) =>
                  prev
                    ? {
                        ...prev,
                        lines: prev.lines.map((l) =>
                          l.line_id === lineId ? { ...l, ...fields } : l,
                        ),
                      }
                    : prev,
                )
              }
              onApplyInsight={(text) => patchSection("insight", text)}
              onApplyNextPlan={(text) => patchSection("next_plan", text)}
            />
          )}

          <details className="weekly-raw" open={false}>
            <summary>本周原始数据（填表时参考）</summary>
            {data ? (
              <WeeklyRawData
                data={data}
                planStats={planStats}
                nextPlan={nextPlan}
                focus={focus}
                onTakePlanSuggestions={applyPlanSuggestions}
              />
            ) : (
              <EmptyState title="没有读到本周数据" description="稍后重试，或先手动填写上面的表格" />
            )}
          </details>
        </div>
      )}

      {form && (
        <BusinessLineDialog
          open={linesOpen}
          lines={activeLines}
          onClose={() => setLinesOpen(false)}
          onCreate={onCreateLine}
          onUpdate={onUpdateLine}
          onArchive={onArchiveLine}
          onReorder={onReorderLines}
        />
      )}
    </div>
  );
}
