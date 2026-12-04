import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { TagInput } from "./TagInput";
import {
  GOAL_PERIOD_LABEL,
  Goal,
  Path,
  PLAN_TRACK_LABEL,
  Plan,
  PlanInput,
  PlanPriority,
  PlanTag,
  PlanTrack,
} from "../../lib/ipc";
import { toDateString } from "../../lib/date";

interface Props {
  open: boolean;
  initial?: Plan | null;
  busy?: boolean;
  /** 全部标签，供输入时补全（记忆） */
  tags: PlanTag[];
  /** 可挂的目标 */
  goals: Goal[];
  /** 可挂的项目（Path） */
  projects: Path[];
  onTagsReload: () => Promise<void> | void;
  onClose: () => void;
  onSubmit: (value: PlanInput) => void;
}

const PRIORITIES: { value: PlanPriority; label: string; hint: string }[] = [
  { value: 1, label: "高", hint: "必须今天推进" },
  { value: 2, label: "中", hint: "按计划推进" },
  { value: 3, label: "低", hint: "有空再做" },
];

const TRACKS: PlanTrack[] = ["study", "work", "life"];

/** 新建 / 编辑计划：标题必填，方向必选，标签可留空。 */
export function PlanFormDialog({
  open,
  initial,
  busy,
  tags,
  goals,
  projects,
  onTagsReload,
  onClose,
  onSubmit,
}: Props) {
  const [title, setTitle] = useState("");
  const [content, setContent] = useState("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [priority, setPriority] = useState<PlanPriority>(2);
  const [note, setNote] = useState("");
  const [track, setTrack] = useState<PlanTrack>("study");
  const [tagIds, setTagIds] = useState<number[]>([]);
  const [goalId, setGoalId] = useState<number | "">("");
  const [projectId, setProjectId] = useState<number | "">("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const today = toDateString(new Date());
    setTitle(initial?.title ?? "");
    setContent(initial?.content ?? "");
    setStartDate(initial?.start_date ?? today);
    setEndDate(initial?.end_date ?? today);
    setPriority(((initial?.priority ?? 2) as PlanPriority) ?? 2);
    setNote(initial?.note ?? "");
    setTrack(initial?.track ?? "study");
    setTagIds(initial?.tags.map((t) => t.id) ?? []);
    setGoalId(initial?.goal_id ?? "");
    setProjectId(initial?.project_id ?? "");
    setError(null);
  }, [open, initial]);

  // 截止日期跟着开始日期走：只在用户没手动改过时联动
  const changeStart = (value: string) => {
    const autoFollow = endDate === startDate || !endDate;
    setStartDate(value);
    if (autoFollow) setEndDate(value);
  };

  const submit = () => {
    const name = title.trim();
    if (!name) {
      setError("计划名称不能为空");
      return;
    }
    if (!startDate || !endDate) {
      setError("起止日期都要填");
      return;
    }
    if (endDate < startDate) {
      setError("截止日期不能早于开始日期");
      return;
    }
    onSubmit({
      title: name,
      content: content.trim(),
      start_date: startDate,
      end_date: endDate,
      priority,
      note: note.trim(),
      track,
      tags: tagIds,
      // 0 是「摘掉」的信号；后端只存 NULL 或真 id
      goal_id: goalId === "" ? 0 : goalId,
      project_id: projectId === "" ? 0 : projectId,
    });
  };

  return (
    <Dialog
      open={open}
      title={initial ? "编辑计划" : "新建计划"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消编辑
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            {initial ? "保存修改" : "创建计划"}
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <span className="muted plan-field-label">计划名称</span>
          <input
            className="input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="例：读完《汇率的本质》第三章"
          />
        </label>

        <div>
          <span className="muted plan-field-label">方向</span>
          <div className="plan-track-pick" role="group" aria-label="计划方向">
            {TRACKS.map((t) => (
              <button
                key={t}
                type="button"
                data-track={t}
                className={track === t ? "plan-track-option is-active" : "plan-track-option"}
                onClick={() => setTrack(t)}
                aria-pressed={track === t}
              >
                <span className="plan-track-dot" aria-hidden />
                {PLAN_TRACK_LABEL[t]}
              </button>
            ))}
          </div>
        </div>

        <div className="plan-date-row">
          <label>
            <span className="muted plan-field-label">挂到目标（可留空）</span>
            <select
              className="select"
              value={goalId}
              onChange={(e) => {
                const v = e.target.value ? Number(e.target.value) : "";
                setGoalId(v);
                // 换目标时，原来选的项目往往已经不在这条链上了
                const keep = projects.find((p) => p.id === projectId);
                if (v !== "" && keep && keep.goal_id !== v) setProjectId("");
              }}
            >
              <option value="">不挂目标</option>
              {goals.map((g) => (
                <option key={g.id} value={g.id}>
                  {g.domain_name ? `[${g.domain_name}] ` : ""}
                  {g.title}（{GOAL_PERIOD_LABEL[g.period]}）
                </option>
              ))}
            </select>
          </label>
          <label>
            <span className="muted plan-field-label">挂到项目（可留空）</span>
            <select
              className="select"
              value={projectId}
              onChange={(e) => {
                const v = e.target.value ? Number(e.target.value) : "";
                setProjectId(v);
                // 选项目时顺带把目标补齐：项目本身已经挂在某个目标下
                if (v !== "") {
                  const p = projects.find((x) => x.id === v);
                  if (p?.goal_id) setGoalId(p.goal_id);
                }
              }}
            >
              <option value="">不挂项目</option>
              {projects
                .filter((p) => goalId === "" || p.goal_id === goalId)
                .map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.title}
                  </option>
                ))}
            </select>
          </label>
        </div>

        <div>
          <span className="muted plan-field-label">标签</span>
          <TagInput
            tags={tags}
            value={tagIds}
            onChange={setTagIds}
            onCreated={onTagsReload}
            placeholder="输入标签，回车添加；用 / 分层，如 保险/校责险"
          />
        </div>

        <label>
          <span className="muted plan-field-label">具体内容（可留空）</span>
          <textarea
            className="textarea"
            rows={3}
            value={content}
            onChange={(e) => setContent(e.target.value)}
            placeholder="例：第 3 章 + 课后题，整理一张汇率决定机制图"
          />
        </label>

        <div className="plan-date-row">
          <label>
            <span className="muted plan-field-label">开始日期</span>
            <input
              className="input"
              type="date"
              value={startDate}
              onChange={(e) => changeStart(e.target.value)}
            />
          </label>
          <label>
            <span className="muted plan-field-label">截止日期</span>
            <input
              className="input"
              type="date"
              value={endDate}
              onChange={(e) => setEndDate(e.target.value)}
            />
          </label>
        </div>

        <div>
          <span className="muted plan-field-label">优先级</span>
          <div className="plan-priority-pick">
            {PRIORITIES.map((p) => (
              <button
                key={p.value}
                type="button"
                className={priority === p.value ? "btn btn-primary" : "btn"}
                onClick={() => setPriority(p.value)}
                aria-pressed={priority === p.value}
                title={p.hint}
              >
                {p.label}
              </button>
            ))}
          </div>
        </div>

        <label>
          <span className="muted plan-field-label">备注（可留空）</span>
          <input
            className="input"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="例：周三前必须交作业"
          />
        </label>

        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
