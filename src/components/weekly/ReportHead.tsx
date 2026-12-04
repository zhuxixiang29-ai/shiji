import { useState } from "react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import { ReportProfile, WeekForm } from "../../lib/ipc";
import { shiftDate } from "../../lib/date";

/** 把 2026-11-30 写成「2026年11月30日」，不带星期，信息带要短。 */
function cnDate(date: string): string {
  const [y, m, d] = date.split("-");
  return `${y}年${Number(m)}月${Number(d)}日`;
}

function shortDate(date: string): string {
  const [, m, d] = date.split("-");
  return `${Number(m)}月${Number(d)}日`;
}

interface Props {
  form: WeekForm;
  disabled: boolean;
  onSave: (profile: ReportProfile) => Promise<void>;
}

/**
 * 信息带：模板第 1–3 行那八格。
 * 姓名、岗位、外派单位、导师、签字是「填一次就一直用」的，存在 ReportProfile 里，
 * 切到哪一周都带出来，只有周次与报告周期跟着当前周变。
 */
export function ReportHead({ form, disabled, onSave }: Props) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<ReportProfile>(form.profile);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const p = form.profile;
  const empty = !p.name.trim() && !p.mentor.trim();
  // 模板要求「每周五下班前报导师」，没提交时按本周五算计划上报日
  const friday = shiftDate(form.week_start, 4);
  const reportDate = form.submitted_at ? form.submitted_at.slice(0, 10) : friday;

  const openDialog = () => {
    setDraft(form.profile);
    setOpen(true);
  };

  const submit = async () => {
    setSaving(true);
    setError(null);
    try {
      await onSave(draft);
      setOpen(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  const cells: { label: string; value: string; alert?: boolean }[] = [
    { label: "姓名", value: p.name, alert: !p.name.trim() },
    { label: "岗位", value: p.post, alert: !p.post.trim() },
    { label: "外派单位", value: p.unit, alert: !p.unit.trim() },
    { label: "导师", value: p.mentor, alert: !p.mentor.trim() },
    { label: "周次", value: `第 ${form.week_no} 周` },
    { label: "报告周期", value: `${cnDate(form.week_start)} — ${shortDate(form.week_end)}` },
    { label: "上报日期", value: cnDate(reportDate) },
    { label: "上报人签字", value: p.signature || "——" },
  ];

  return (
    <div className="weekly-head">
      <div className="weekly-head-title">
        <h3>{p.title.trim() || "工作周报"}</h3>
        <Button variant="ghost" onClick={openDialog} disabled={disabled}>
          {empty ? "填写周报信息" : "编辑信息"}
        </Button>
      </div>

      {empty && (
        <p className="muted weekly-tip-line">
          姓名、岗位、外派单位、导师填一次，之后每周自动带出，不用重复填。
        </p>
      )}

      <dl className="weekly-meta">
        {cells.map((c) => (
          <div key={c.label} className="weekly-meta-cell">
            <dt>{c.label}</dt>
            <dd className={c.alert ? "weekly-meta-empty" : undefined}>{c.value || "待填写"}</dd>
          </div>
        ))}
      </dl>

      <Dialog
        open={open}
        title="周报信息"
        onClose={() => setOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setOpen(false)}>
              取消
            </Button>
            <Button variant="primary" onClick={() => void submit()} disabled={saving}>
              保存
            </Button>
          </>
        }
      >
        <div className="weekly-form-grid">
          {(
            [
              ["title", "周报标题", "如：工作周报（河南分公司外派学习）"],
              ["name", "姓名", "祝晞翔"],
              ["post", "岗位", "管培生"],
              ["unit", "外派单位", "河南分公司"],
              ["mentor", "导师", "胡桐、张宏"],
              ["signature", "上报人签字", "留空则显示 ——"],
            ] as const
          ).map(([key, label, placeholder]) => (
            <label key={key} className="weekly-field">
              <span className="muted weekly-label">{label}</span>
              <input
                className="input"
                value={draft[key]}
                placeholder={placeholder}
                onChange={(e) => setDraft((prev) => ({ ...prev, [key]: e.target.value }))}
              />
            </label>
          ))}
        </div>
        {error && <p className="weekly-hint">{error}</p>}
        <p className="muted weekly-tip-line">
          这些字段会带进每一周的周报，也会写进导出的 Excel 抬头。
        </p>
      </Dialog>
    </div>
  );
}
