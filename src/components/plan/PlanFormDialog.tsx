import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { TagInput } from "./TagInput";
import {
  GOAL_PERIOD_LABEL,
  Goal,
  Path,
  PLAN_STATUS_LABEL,
  PLAN_TRACK_LABEL,
  Plan,
  PlanInput,
  PlanPriority,
  PlanStatus,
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
  /** 正在给哪条任务加子任务；为空就是普通新建 */
  parent?: Plan | null;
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
  parent,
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
  const [estimate, setEstimate] = useState("");
  const [progress, setProgress] = useState(0);
  const [status, setStatus] = useState<PlanStatus>("todo");
  const [error, setError] = useState<string | null>(null);

  /** 有子任务时进度由子任务算，这里只展示不许改 */
  const progressLocked = (initial?.child_total ?? 0) > 0;
  const inherits = parent ?? null;

  useEffect(() => {
    if (!open) return;
    const today = toDateString(new Date());
    // 新建子任务时用父任务当默认值：方向/目标/项目/日期都跟着走，
    // 否则表单会把这些字段按「学习 + 不挂目标」发下去，反而把继承覆盖掉
    const seed = initial ?? parent ?? null;
    setTitle(initial?.title ?? "");
    setContent(initial?.content ?? "");
    setStartDate(seed?.start_date ?? today);
    setEndDate(seed?.end_date ?? today);
    setPriority(((seed?.priority ?? 2) as PlanPriority) ?? 2);
    setNote(initial?.note ?? "");
    setTrack(seed?.track ?? "study");
    setTagIds(initial?.tags.map((t) => t.id) ?? []);
    setGoalId(seed?.goal_id ?? "");
    setProjectId(seed?.project_id ?? "");
    setEstimate(initial?.estimate_minutes ? String(initial.estimate_minutes) : "");
    setProgress(initial?.progress ?? 0);
    setStatus(initial?.status ?? "todo");
    setError(null);
  }, [open, initial, parent]);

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
    const minutes = estimate.trim() === "" ? 0 : Number(estimate);
    if (!Number.isFinite(minutes) || minutes < 0) {
      setError("预计耗时填分钟数，留空表示不估");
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
      // 子任务：父任务固定，方向/目标/项目后端会跟着继承
      parent_id: parent?.id ?? null,
      estimate_minutes: minutes,
      progress: progressLocked ? null : progress,
      status,
    });
  };

  return (
    <Dialog
      open={open}
      title={initial ? "编辑计划" : parent ? "新建子任务" : "新建计划"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消编辑
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            {initial ? "保存修改" : parent ? "创建子任务" : "创建计划"}
          </Button>
        </>
      }
    >
      <div className="section-stack">
        {inherits && (
          <p className="plan-inherit-hint">
            作为「{inherits.title}」的子任务，方向、目标与项目会跟着父任务走；日期不填也沿用父任务。
          </p>
        )}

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

        <div className="plan-date-row">
          <label>
            <span className="muted plan-field-label">预计耗时（分钟，可留空）</span>
            <input
              className="input"
              type="number"
              min={0}
              step={5}
              value={estimate}
              onChange={(e) => setEstimate(e.target.value)}
              placeholder="例：90"
            />
          </label>
          <label>
            <span className="muted plan-field-label">状态</span>
            <select
              className="select"
              value={status}
              onChange={(e) => setStatus(e.target.value as PlanStatus)}
            >
              {(["todo", "doing", "done", "cancelled"] as PlanStatus[]).map((s) => (
                <option key={s} value={s}>
                  {PLAN_STATUS_LABEL[s]}
                </option>
              ))}
            </select>
          </label>
        </div>

        <label>
          <span className="muted plan-field-label">
            进度 {progress}%{progressLocked && "（由子任务完成度决定，这里不能改）"}
          </span>
          <input
            className="plan-range"
            type="range"
            min={0}
            max={100}
            step={5}
            value={progress}
            disabled={progressLocked || status === "done"}
            onChange={(e) => setProgress(Number(e.target.value))}
          />
        </label>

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
