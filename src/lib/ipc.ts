/**
 * ipc.ts — 前端调用 Tauri 后端的唯一入口（类型安全封装）。
 * 组件与 store 一律从这里导入，不直接调 @tauri-apps/api 的 invoke。
 */
import { invoke } from "@tauri-apps/api/core";

// ============ 实体类型（与 SQLite schema 对齐） ============

export interface Skill {
  id: number;
  name: string;
  parent_id: number | null;
  level: number; // 1-5
  radar_group: string | null;
}

export type PathType = "course" | "book" | "project";
export type PathStatus = "active" | "paused" | "done" | "archived";

export interface Path {
  id: number;
  title: string;
  type: PathType;
  status: PathStatus;
  target_date: string | null;
  /** 所属目标；null = 还没挂目标 */
  goal_id: number | null;
  /** project（项目）| stage（阶段） */
  kind: "project" | "stage";
}

export interface Milestone {
  id: number;
  path_id: number;
  title: string;
  ord: number;
  done: boolean;
  due_date: string | null;
  next_action: string | null;
}

export interface ReviewCard {
  id: number;
  source_type: string;
  source_ref: string;
  front: string | null;
  back: string | null;
  ease: number;
  interval: number;
  reps: number;
  due_date: string;
  last_reviewed: string | null;
  suspended: boolean;
  tags: string[];
  leech_count: number;
  created_at: string | null;
}

/** 卡片正面：手工卡用 front，笔记卡回退到 source_ref。 */
export const cardFront = (card: ReviewCard) =>
  (card.front ?? "").trim() || card.source_ref;

export interface StudySession {
  id: number;
  date: string;
  minutes: number;
  path_id: number | null;
}

// ============ 聚合视图类型 ============

export interface RadarAxis {
  group: string;
  avg_level: number;
}

export interface ReviewStatsDay {
  date: string;
  count: number;
  avg_quality: number;
  avg_interval: number;
}

export interface StudyStatsDay {
  date: string;
  minutes: number;
}

export interface PathNextAction {
  path: Path;
  milestone: Milestone | null;
}

export interface TodaySummary {
  due_review_count: number;
  planned_minutes: number;
  streak_days: number;
  plan_today_pending: number;
}

/** 今日看板的一行；只含叶子任务（有子任务的父任务不重复出现） */
export interface TodayItem {
  id: number;
  title: string;
  status: PlanStatus;
  priority: number;
  start_date: string;
  end_date: string;
  estimate_minutes: number | null;
  progress: number;
  focus_minutes: number;
  goal_id: number | null;
  goal_title: string | null;
  domain_key: string | null;
  domain_name: string | null;
  /** 逾期天数；0 = 今天到期或还没到期 */
  overdue_days: number;
}

export interface TodayBoard {
  overdue: TodayItem[];
  due_today: TodayItem[];
  doing: TodayItem[];
  planned: TodayItem[];
  total_minutes: number;
  done_today: number;
  focus_minutes: number;
  overdue_count: number;
}

// ============ vault / 设置 ============

export type VaultStatus =
  | { state: "disconnected" }
  | { state: "connected"; path: string }
  | { state: "scanning"; path: string }
  | { state: "error"; path: string | null; message: string };

export type ConflictChoice = "keep-platform" | "keep-vault" | "cancel";

export type VaultWriteResult =
  | { kind: "ok" }
  | { kind: "conflict"; rel_path: string }
  | { kind: "error"; message: string };

export interface ImportResult {
  file: string;
  imported: number;
  skipped: number;
  errors: string[];
  /** 不算错误但需要知道的事：复制到了哪里、为什么没入库 */
  hints: string[];
  /** Markdown 入库后的笔记库相对路径 */
  note_path: string | null;
}

export interface ImportRecord {
  id: number;
  file: string;
  at: string;
  count: number;
  errors: string | null;
}

export interface NoteLink {
  id: number;
  vault_rel_path: string;
  entity_type: string;
  entity_id: number;
  hash: string;
  updated_at: string;
}

export interface Diary {
  id: number;
  date: string;
  content: string;
  tags: string[];
  created_at: string;
  updated_at: string;
}

export interface StudySessionRow {
  id: number;
  date: string;
  minutes: number;
  path_id: number | null;
}

export interface ReviewLogRow {
  id: number;
  card_id: number;
  reviewed_at: string;
  quality: number;
  interval_after: number;
}

export interface CompletedMilestoneRow {
  id: number;
  title: string;
  path_title: string;
  done_at: string;
}

export interface WeeklyData {
  week_start: string;
  week_end: string;
  diaries: Diary[];
  study_sessions: StudySessionRow[];
  review_logs: ReviewLogRow[];
  completed_milestones: CompletedMilestoneRow[];
}

export interface WeeklyReport {
  week_start: string;
  week_end: string;
  completed: string;
  highlights: string;
  issues: string;
  next_plan: string;
  source_snapshot: string;
  generated_at: string;
  updated_at: string;
  /** draft / submitted：六段填报后的提交状态 */
  status: string;
}

/** 与本周有交集但未完成的计划，用于「下周计划」建议 */
export interface PlanWeekItem {
  id: number;
  title: string;
  priority: number;
  start_date: string;
  end_date: string;
  status: PlanStatus;
  overdue: boolean;
}

/** 「下周工作计划」现成的一段文本：优先下周已排，下周没排则退回本周未完成 */
export interface NextPlanPreview {
  text: string;
  count: number;
  /** true：来自下周已排的计划；false：下周还没排，退回本周没做完的 */
  from_next_week: boolean;
  /** from_next_week 为 true 时是下周区间，否则是本周区间 */
  week_start: string;
  week_end: string;
  /** 本周还有几条没完成 */
  pending_this_week: number;
}

export interface PlanWeekStats {
  week_start: string;
  week_end: string;
  total: number;
  done: number;
  pending: number;
  overdue: number;
  /** 完成数 / 总数；本周没有计划时为 null（显示空态，不是 0%） */
  rate: number | null;
  items: PlanWeekItem[];
}

export interface ReportSections {
  completed: string;
  highlights: string;
  issues: string;
  next_plan: string;
}

// ============ 学习计划（0.3.0） ============

/** 四个「人决定的」状态；「延期」不在这里 —— 它是截止日与今天比出来的 */
export type PlanStatus = "todo" | "doing" | "done" | "cancelled";
/** 1 高 / 2 中 / 3 低 */
export type PlanPriority = 1 | 2 | 3;
/** manual 手录；csv / xlsx / text 来自批量导入 */
export type PlanSource = "manual" | "csv" | "xlsx" | "text";

export interface Plan {
  id: number;
  title: string;
  content: string | null;
  start_date: string;
  end_date: string;
  status: PlanStatus;
  priority: number;
  note: string | null;
  /** 开始日期所在周的周一，后端写入时算好 */
  week_start: string;
  source: PlanSource;
  source_batch: string | null;
  done_at: string | null;
  ord: number;
  created_at: string;
  updated_at: string | null;
  /** 学习 / 工作 / 生活 */
  track: PlanTrack;
  /** 挂到的目标；也可以经由 project_id 间接挂在目标下 */
  goal_id: number | null;
  /** 挂到的项目（Path） */
  project_id: number | null;
  /** 父任务；null = 顶层任务。只允许两级 */
  parent_id: number | null;
  /** 进度 0–100；有子任务时由子任务完成度决定 */
  progress: number;
  /** 预计耗时（分钟） */
  estimate_minutes: number | null;
  /** 累计专注分钟（只读） */
  focus_minutes: number;
  /** 子任务数 / 已完成子任务数（只读） */
  child_total: number;
  child_done: number;
  /** 延期次数（只读） */
  postpone_count: number;
  /** 挂着的标签，父在前子紧随 */
  tags: PlanTag[];
}

/** 一条任务的变更流水：延期 / 状态 / 进度 */
export interface PlanEvent {
  id: number;
  plan_id: number;
  kind: "postpone" | "status" | "progress";
  from_value: string | null;
  to_value: string | null;
  reason: string | null;
  created_at: string;
}

export const PLAN_EVENT_LABEL: Record<PlanEvent["kind"], string> = {
  postpone: "顺延截止日",
  status: "状态变化",
  progress: "调整进度",
};

/** 三个方向：配色在令牌里，这里只定义取值 */
export type PlanTrack = "study" | "work" | "life";

/** 标签：两级，独立于方向，可跨方向复用 */
export interface PlanTag {
  id: number;
  name: string;
  parent_id: number | null;
  /** 展示路径，如「保险 / 校责险」 */
  path: string;
  ord: number;
  plan_count: number;
}

export const PLAN_TRACK_LABEL: Record<PlanTrack, string> = {
  study: "学习",
  work: "工作",
  life: "生活",
};

export interface PlanStats {
  total: number;
  todo: number;
  doing: number;
  done: number;
  cancelled: number;
  overdue: number;
  today_pending: number;
  week_pending: number;
}

/** all / today / week / overdue / done / cancelled / todo / doing */
export type PlanFilter =
  | "all"
  | "today"
  | "week"
  | "overdue"
  | "done"
  | "cancelled"
  | "todo"
  | "doing";

export interface PlanInput {
  title: string;
  content?: string | null;
  start_date?: string | null;
  end_date?: string | null;
  priority?: number | null;
  note?: string | null;
  track?: PlanTrack | null;
  /** 标签 id；传了就是覆盖式写入 */
  tags?: number[] | null;
  /** 目标 id；0 表示摘掉，不传表示不改 */
  goal_id?: number | null;
  /** 项目 id；0 表示摘掉，不传表示不改 */
  project_id?: number | null;
  /** 父任务 id；挂了就是子任务（只允许两级） */
  parent_id?: number | null;
  /** 预计耗时（分钟）；0 表示清空 */
  estimate_minutes?: number | null;
  /** 进度 0–100；有子任务时后端会忽略 */
  progress?: number | null;
  /** 直接改状态 */
  status?: PlanStatus | null;
}

export const PLAN_PRIORITY_LABEL: Record<number, string> = {
  1: "高",
  2: "中",
  3: "低",
};

export const PLAN_STATUS_LABEL: Record<PlanStatus, string> = {
  todo: "未开始",
  doing: "进行中",
  done: "已完成",
  cancelled: "已取消",
};

// ============ 数据安全（0.2.0） ============

export interface BackupEntry {
  name: string;
  size: number;
  created_at: string;
  /** auto = 自动/手动备份；safety = 恢复或导入前的安全副本 */
  kind: "auto" | "safety";
}

export interface TableCount {
  name: string;
  rows: number;
}

export interface RestoreOutcome {
  from: string;
  safety: string;
  tables: TableCount[];
}

export interface ExportOutcome {
  path: string;
  bytes: number;
  tables: TableCount[];
  schema_version: number;
}

export interface TableDiff {
  name: string;
  current: number;
  incoming: number;
}

export interface ImportPreview {
  schema_version: number;
  current_version: number;
  exported_at: string;
  tables: TableDiff[];
}

export interface ImportOutcome {
  tables: TableCount[];
  safety: string;
}

export type TrashEntity =
  | "path"
  | "milestone"
  | "skill"
  | "review"
  | "diary"
  | "weekly"
  | "plan"
  | "timer";

export interface TrashItem {
  entity: TrashEntity;
  entity_label: string;
  id: number;
  title: string;
  subtitle: string;
  deleted_at: string;
  days_left: number;
}

// ============ settings ============

export const getSetting = (key: string) =>
  invoke<string | null>("setting_get", { key });

export const setSetting = (key: string, value: string) =>
  invoke<void>("setting_set", { key, value });

// ============ skill ============

export const skillTree = () => invoke<Skill[]>("skill_tree");
export const skillCreate = (input: {
  name: string;
  parent_id?: number | null;
  level?: number;
  radar_group?: string | null;
}) => invoke<number>("skill_create", { input });
export const skillUpdate = (input: {
  id: number;
  name?: string;
  parent_id?: number | null;
  level?: number;
  radar_group?: string | null;
}) => invoke<void>("skill_update", { input });
export const skillDelete = (id: number) => invoke<void>("skill_delete", { id });
export const skillRadar = () => invoke<RadarAxis[]>("skill_radar");

// ============ path / milestone ============

export const pathList = (status?: PathStatus) =>
  invoke<Path[]>("path_list", { status: status ?? null });
export const pathGet = (id: number) =>
  invoke<{ path: Path; milestones: Milestone[] }>("path_get", { id });
export const pathCreate = (input: {
  title: string;
  type: PathType;
  status?: PathStatus;
  target_date?: string | null;
  goal_id?: number | null;
  kind?: "project" | "stage";
}) => invoke<number>("path_create", { input });
export const pathUpdate = (input: {
  id: number;
  title?: string;
  type?: PathType;
  status?: PathStatus;
  target_date?: string | null;
  /** 0 表示摘掉目标 */
  goal_id?: number | null;
  kind?: "project" | "stage";
}) => invoke<void>("path_update", { input });
export const pathDelete = (id: number) => invoke<void>("path_delete", { id });

export const milestoneCreate = (input: {
  path_id: number;
  title: string;
  due_date?: string | null;
  next_action?: string | null;
}) => invoke<number>("milestone_create", { input });
export const milestoneUpdate = (input: {
  id: number;
  title?: string;
  due_date?: string | null;
  next_action?: string | null;
}) => invoke<void>("milestone_update", { input });
export const milestoneToggle = (id: number, done: boolean) =>
  invoke<void>("milestone_toggle_done", { id, done });
export const milestoneDelete = (id: number) =>
  invoke<void>("milestone_delete", { id });
export const pathNextActions = () =>
  invoke<PathNextAction[]>("path_next_actions");

// ============ 目标层（0.10.0） ============

/** 成长领域：预置 6 个，可自定义 */
export interface Domain {
  id: number;
  name: string;
  /** 主题色的挂点（health / study / career / relation / finance / interest） */
  key: string;
  color_key: string;
  ord: number;
  /** 该领域下未归档的目标数 */
  goal_count: number;
}

export type GoalPeriod = "year" | "quarter" | "month" | "week";
export type GoalStatus = "idea" | "active" | "paused" | "done" | "dropped";

/** 指标来源：手填 / 已完成任务数 / 累计专注分钟 / 已完成里程碑数 */
export type MetricSource = "manual" | "tasks" | "focus_minutes" | "milestones";

export interface GoalMetric {
  id: number;
  goal_id: number;
  name: string;
  unit: string | null;
  target: number;
  current: number;
  source: MetricSource;
  ord: number;
}

export interface GoalRollup {
  project_count: number;
  task_total: number;
  task_done: number;
  milestone_total: number;
  milestone_done: number;
  focus_minutes: number;
}

export interface Goal {
  id: number;
  title: string;
  why: string | null;
  period: GoalPeriod;
  period_start: string;
  period_end: string;
  domain_id: number | null;
  domain_name: string | null;
  domain_key: string | null;
  priority: number;
  status: GoalStatus;
  /** 手填进度 0–100 */
  progress: number;
  /** 从指标/任务/里程碑算出来的进度；null 表示只能看手填值 */
  auto_progress: number | null;
  note: string | null;
  metrics: GoalMetric[];
  rollup: GoalRollup;
  created_at: string;
  updated_at: string | null;
}

/** 目标下的项目（Path 升级后的视图） */
export interface GoalProject {
  id: number;
  title: string;
  kind: "project" | "stage";
  type: PathType;
  status: PathStatus;
  target_date: string | null;
  milestone_total: number;
  milestone_done: number;
  task_total: number;
  task_done: number;
}

export interface GoalDetail {
  goal: Goal;
  projects: GoalProject[];
  plans: Plan[];
}

export interface GoalInput {
  id?: number;
  title: string;
  why?: string | null;
  period: GoalPeriod;
  /** 只当「选哪一期」用，后端会贴到本期首日 */
  period_start?: string | null;
  /** 自定义期末；不传按周期类型算 */
  period_end?: string | null;
  /** 0 表示摘掉领域 */
  domain_id?: number | null;
  priority?: number | null;
  status?: GoalStatus | null;
  progress?: number | null;
  note?: string | null;
}

export interface MetricInput {
  id?: number;
  goal_id: number;
  name: string;
  unit?: string | null;
  target?: number | null;
  current?: number | null;
  source?: MetricSource | null;
}

export const GOAL_PERIOD_LABEL: Record<GoalPeriod, string> = {
  year: "年度",
  quarter: "季度",
  month: "月度",
  week: "周",
};

export const GOAL_STATUS_LABEL: Record<GoalStatus, string> = {
  idea: "想法",
  active: "推进中",
  paused: "暂停",
  done: "已达成",
  dropped: "已放弃",
};

export const METRIC_SOURCE_LABEL: Record<MetricSource, string> = {
  manual: "手填",
  tasks: "按已完成任务",
  focus_minutes: "按专注分钟",
  milestones: "按已完成里程碑",
};

export const domainList = () => invoke<Domain[]>("domain_list");
export const domainSave = (input: {
  id?: number;
  name: string;
  key?: string | null;
  colorKey?: string | null;
}) =>
  invoke<Domain>("domain_save", {
    input: { ...input, color_key: input.colorKey ?? null },
  });
export const domainDelete = (id: number) => invoke<void>("domain_delete", { id });

export const goalList = (args: {
  period?: GoalPeriod | "all" | null;
  status?: "open" | "closed" | "all" | GoalStatus;
  domainId?: number | null;
} = {}) =>
  invoke<Goal[]>("goal_list", {
    period: args.period ?? null,
    status: args.status ?? null,
    domainId: args.domainId ?? null,
  });

export const goalGet = (id: number) => invoke<GoalDetail>("goal_get", { id });
export const goalSave = (input: GoalInput) => invoke<Goal>("goal_save", { input });
export const goalSetStatus = (id: number, status: GoalStatus) =>
  invoke<Goal>("goal_set_status", { id, status });
export const goalSetProgress = (id: number, progress: number) =>
  invoke<Goal>("goal_set_progress", { id, progress });
export const goalDelete = (id: number) => invoke<void>("goal_delete", { id });

export const goalMetricSave = (input: MetricInput) =>
  invoke<GoalMetric>("goal_metric_save", { input });
export const goalMetricDelete = (id: number) =>
  invoke<void>("goal_metric_delete", { id });
export const goalMetricRefresh = (goalId: number) =>
  invoke<GoalMetric[]>("goal_metric_refresh", { goalId });

export const planUnlinked = (limit = 20) =>
  invoke<{ total: number; plans: Plan[] }>("plan_unlinked", { limit });
export const planLinkGoal = (ids: number[], goalId: number) =>
  invoke<number>("plan_link_goal", { ids, goalId });

// ============ review ============

export const reviewDueList = () => invoke<ReviewCard[]>("review_due_list");
export const reviewCardList = (filter: "all" | "due" | "suspended" | "new" = "all") =>
  invoke<ReviewCard[]>("review_card_list", { filter });
export const reviewQueue = (limit = 20) =>
  invoke<ReviewCard[]>("review_queue", { limit });
export const reviewGrade = (cardId: number, quality: number) =>
  invoke<ReviewCard>("review_grade", { cardId, quality });
export const reviewUndo = (cardId: number) =>
  invoke<ReviewCard>("review_undo", { cardId });
export const reviewCardCreate = (input: {
  source_type?: string;
  source_ref?: string | null;
  front?: string | null;
  back?: string | null;
  tags?: string[];
  due_date?: string | null;
}) => invoke<ReviewCard>("review_card_create", { input });
export const reviewCardUpdate = (input: {
  id: number;
  front?: string;
  back?: string;
  tags?: string[];
  due_date?: string;
}) => invoke<ReviewCard>("review_card_update", { input });
export const reviewCardSuspend = (id: number, suspended: boolean) =>
  invoke<ReviewCard>("review_card_suspend", { id, suspended });
export const reviewCardDelete = (id: number) =>
  invoke<void>("review_card_delete", { id });
export const reviewStats = (days: number) =>
  invoke<ReviewStatsDay[]>("review_stats", { days });

// ============ 备份 / 导出 / 回收站 ============

export const backupCreate = () => invoke<BackupEntry>("backup_create");
export const backupList = () => invoke<BackupEntry[]>("backup_list");
export const backupRestore = (name: string) =>
  invoke<RestoreOutcome>("backup_restore", { name });
export const exportAll = (path: string) =>
  invoke<ExportOutcome>("export_all", { path });
export const importInspect = (path: string) =>
  invoke<ImportPreview>("import_inspect", { path });
export const importAll = (path: string) =>
  invoke<ImportOutcome>("import_all", { path });
export const trashList = () => invoke<TrashItem[]>("trash_list");
export const trashRestore = (entity: TrashEntity, id: number) =>
  invoke<void>("trash_restore", { entity, id });
export const trashPurge = (days?: number) =>
  invoke<number>("trash_purge", { days: days ?? null });

// ============ study ============

export const sessionAdd = (input: {
  date: string;
  minutes: number;
  path_id?: number | null;
}) => invoke<number>("session_add", { input });
export const sessionStats = (days: number) =>
  invoke<StudyStatsDay[]>("session_stats", { days });

// ============ today 聚合 ============

export const todaySummary = () => invoke<TodaySummary>("today_summary");
/** 「今天该做什么」四组：逾期 / 今天到期 / 进行中 / 今天可做 */
export const todayBoard = () => invoke<TodayBoard>("today_board");

// ============ diary ============

export const diaryCreate = (date: string, content: string, tags: string[]) =>
  invoke<Diary>("diary_create", { date, content, tags });
export const diaryUpdate = (id: number, content: string, tags: string[]) =>
  invoke<Diary>("diary_update", { id, content, tags });
export const diaryDelete = (id: number) => invoke<void>("diary_delete", { id });
export const diaryList = (query: {
  start_date?: string | null;
  end_date?: string | null;
  tag?: string | null;
  keyword?: string | null;
}) =>
  invoke<Diary[]>("diary_list", {
    startDate: query.start_date ?? null,
    endDate: query.end_date ?? null,
    tag: query.tag ?? null,
    keyword: query.keyword ?? null,
  });

// ============ weekly ============

export const weeklyData = (weekStart: string) =>
  invoke<WeeklyData>("weekly_data", { weekStart });

export const weeklyReportGet = (weekStart: string) =>
  invoke<WeeklyReport | null>("weekly_report_get", { weekStart });
export const weeklyReportGenerate = (weekStart: string) =>
  invoke<WeeklyReport>("weekly_report_generate", { weekStart });
export const weeklyReportReset = (weekStart: string) =>
  invoke<WeeklyReport>("weekly_report_reset", { weekStart });
export const weeklyReportSave = (weekStart: string, sections: ReportSections) =>
  invoke<WeeklyReport>("weekly_report_save", {
    weekStart,
    completed: sections.completed,
    highlights: sections.highlights,
    issues: sections.issues,
    nextPlan: sections.next_plan,
  });
/** 把计划完成率与未完成清单写进周报；target 默认 all */
export const weekReportApplySuggestions = (
  weekStart: string,
  target: "all" | "issues" | "next_plan" = "all",
) => invoke<WeeklyReport>("week_report_apply_suggestions", { weekStart, target });

export const weekPlanStats = (weekStart: string) =>
  invoke<PlanWeekStats>("week_plan_stats", { weekStart });

export const weekNextPlanPreview = (weekStart: string) =>
  invoke<NextPlanPreview>("week_next_plan_preview", { weekStart });

export const weeklyReportList = (keyword?: string) =>
  invoke<WeeklyReport[]>("weekly_report_list", { keyword: keyword ?? null });

// ============ 周报（工作汇报单，0.8.0） ============

/** 一条业务线本周的六个维度。字段名与 Rust 侧一致，走 payload JSON。 */
export interface WeekLineEntry {
  line_id: number;
  name: string;
  sub: string;
  focus: string;
  actions: string;
  /** 客户（保险公司）沟通数 */
  touches: number;
  knowledge: string;
  blockers: string;
  next: string;
}

/** 二、本周量化统计；没有就存 0，不留空 */
export interface WeekMetrics {
  visits: number;
  messages: number;
  quotes: number;
  following: number;
  meetings: number;
  materials: number;
  other: string;
}

export interface WeekPayload {
  lines: WeekLineEntry[];
  metrics: WeekMetrics;
  insight: string;
  support: string;
  next_plan: string;
  mentor: string;
}

export interface ReportProfile {
  name: string;
  post: string;
  unit: string;
  mentor: string;
  signature: string;
  title: string;
}

export interface BusinessLine {
  id: number;
  name: string;
  sub: string;
  ord: number;
}

/** 缺项或软提示；soft 为 true 时只是建议，不拦提交 */
export interface FieldHint {
  line_id: number;
  line_name: string;
  field: "focus" | "actions" | "knowledge" | "next";
  label: string;
  soft: boolean;
  message: string;
}

/** 0.7.0 之前的四段式周报，只读展示 */
export interface LegacySections {
  completed: string;
  highlights: string;
  issues: string;
  next_plan: string;
}

export interface WeekForm {
  week_start: string;
  week_end: string;
  week_no: number;
  profile: ReportProfile;
  payload: WeekPayload;
  status: "draft" | "submitted";
  submitted_at: string | null;
  updated_at: string | null;
  hints: FieldHint[];
  legacy: LegacySections | null;
}

export const weekFormGet = (weekStart: string) =>
  invoke<WeekForm>("week_form_get", { weekStart });

export const weekFormSave = (weekStart: string, payload: WeekPayload) =>
  invoke<WeekForm>("week_form_save", { weekStart, payload });

export const weekFormSubmit = (weekStart: string, payload: WeekPayload) =>
  invoke<WeekForm>("week_form_submit", { weekStart, payload });

export const weekFormReopen = (weekStart: string) =>
  invoke<WeekForm>("week_form_reopen", { weekStart });

export const reportProfileGet = () => invoke<ReportProfile>("report_profile_get");

export const reportProfileSave = (profile: ReportProfile) =>
  invoke<ReportProfile>("report_profile_save", { profile });

export const businessLineList = () => invoke<BusinessLine[]>("business_line_list");

export const businessLineCreate = (name: string, sub: string) =>
  invoke<BusinessLine[]>("business_line_create", { name, sub });

export const businessLineUpdate = (id: number, name: string, sub: string) =>
  invoke<BusinessLine[]>("business_line_update", { id, name, sub });

export const businessLineArchive = (id: number) =>
  invoke<BusinessLine[]>("business_line_archive", { id });

export const businessLineReorder = (ids: number[]) =>
  invoke<BusinessLine[]>("business_line_reorder", { ids });

/** 按模板版式导出 xlsx；path 由调用方先用保存对话框取到，避免主线程等面板 */
export const weekReportExport = (weekStart: string, path: string) =>
  invoke<{ path: string; lines: number }>("week_report_export", { weekStart, path });

/** 把模板第二张表「业务学习指引」写进笔记库（已存在则不覆盖），返回相对路径 */
export const learningGuideImport = () => invoke<string>("learning_guide_import");

// ============ plan ============

export const planList = (query: {
  filter?: PlanFilter;
  priority?: number | null;
  from?: string | null;
  to?: string | null;
  limit?: number | null;
  track?: PlanTrack | null;
  tagId?: number | null;
} = {}) =>
  invoke<Plan[]>("plan_list", {
    filter: query.filter ?? null,
    priority: query.priority ?? null,
    from: query.from ?? null,
    to: query.to ?? null,
    limit: query.limit ?? null,
    track: query.track ?? null,
    tagId: query.tagId ?? null,
  });

export const planCreate = (input: PlanInput) =>
  invoke<Plan>("plan_create", { input });
export const planUpdate = (input: PlanInput & { id: number }) =>
  invoke<Plan>("plan_update", { input });
export const planSetStatus = (id: number, status: PlanStatus) =>
  invoke<Plan>("plan_set_status", { id, status });
export const planDelete = (id: number) => invoke<void>("plan_delete", { id });
/** 顺延（或提前）截止日，顺便记一条带原因的流水 */
export const planPostpone = (id: number, endDate: string, reason?: string | null) =>
  invoke<Plan>("plan_postpone", { id, endDate, reason: reason ?? null });
/** 手改进度；有子任务时会报错，因为进度由子任务决定 */
export const planSetProgress = (id: number, progress: number) =>
  invoke<Plan>("plan_set_progress", { id, progress });
export const planEvents = (planId: number) =>
  invoke<PlanEvent[]>("plan_events", { planId });
export const planStats = () => invoke<PlanStats>("plan_stats");

// ============ 提醒（0.12.0） ============

/** due = 到期前（按截止日 + 提前量）；daily = 每天；weekly = 每周几 */
export type ReminderKind = "due" | "daily" | "weekly";

export interface Reminder {
  id: number;
  plan_id: number | null;
  goal_id: number | null;
  /** 挂的任务标题；任务删了就为空 */
  plan_title: string | null;
  kind: ReminderKind;
  /** HH:MM */
  at_time: string;
  /** '1,3,5'（1 = 周一）；null = 每天 */
  weekdays: string | null;
  /** 提前多少分钟，只对 due 有意义 */
  lead_min: number;
  title: string | null;
  /** 后端拼好的一句话，前端直接显示 */
  display: string;
  enabled: boolean;
  /** 内置「今日清单」：可关闭、不可删 */
  builtin: boolean;
  last_fired_at: string | null;
  created_at: string;
}

export interface ReminderInput {
  id?: number | null;
  plan_id?: number | null;
  goal_id?: number | null;
  kind?: ReminderKind;
  at_time?: string;
  weekdays?: string | null;
  lead_min?: number;
  title?: string | null;
  enabled?: boolean;
}

/** 计划表单里编辑的那一小块：只关心「什么时候叫我」 */
export interface PlanReminderDraft {
  /** 已有提醒的 id；新建时为 null */
  id: number | null;
  kind: ReminderKind;
  at_time: string;
  lead_min: number;
}

export const reminderList = (planId?: number | null) =>
  invoke<Reminder[]>("reminder_list", { planId: planId ?? null });
export const reminderSave = (input: ReminderInput) =>
  invoke<Reminder>("reminder_save", { input });
export const reminderToggle = (id: number, enabled: boolean) =>
  invoke<Reminder>("reminder_toggle", { id, enabled });
export const reminderDelete = (id: number) => invoke<void>("reminder_delete", { id });

/** 一条已经响过的提醒（`reminder://fired` 事件的载荷元素） */
export interface FiredReminder {
  reminder_id: number;
  plan_id: number | null;
  /** 通知标题 */
  title: string;
  /** 通知正文 */
  body: string;
  /** 本次目标时刻，同时是去重键 */
  target: string;
  /** true = 过了宽限期才响，属于补发 */
  late: boolean;
}

/** 一轮 tick 的结果：正常响的 + 启动补发的 */
export interface ReminderTick {
  fired: FiredReminder[];
  missed: FiredReminder[];
}

// ============ 计划标签（0.9.0） ============

export const tagList = () => invoke<PlanTag[]>("tag_list");
/** 同层同名不会重复建，直接返回已有那条，所以可以放心在输入时调用 */
export const tagCreate = (name: string, parentId: number | null = null) =>
  invoke<PlanTag>("tag_create", { name, parentId });
export const tagRename = (id: number, name: string) =>
  invoke<PlanTag>("tag_rename", { id, name });
export const tagDelete = (id: number) => invoke<void>("tag_delete", { id });
export const tagMerge = (from: number, into: number) =>
  invoke<PlanTag>("tag_merge", { from, into });
export const planSetTags = (planId: number, tagIds: number[]) =>
  invoke<void>("plan_set_tags", { planId, tagIds });

// ============ 番茄钟（0.4.0） ============

/** focus 专注 / rest 休息 */
export type TimerMode = "focus" | "rest";

export interface TimerRecord {
  id: number;
  plan_id: number | null;
  /** 绑定计划时的标题快照，计划删了也能看懂这条记录做了什么 */
  plan_title: string | null;
  start_time: string;
  end_time: string;
  /** 分钟 */
  duration: number;
  mode: TimerMode;
  note: string | null;
  created_at: string;
}

export interface TimerInput {
  start_time: string;
  end_time: string;
  duration: number;
  mode: TimerMode;
  plan_id?: number | null;
  note?: string | null;
}

export interface TimerDay {
  date: string;
  minutes: number;
  count: number;
}

export interface TimerStats {
  from: string;
  to: string;
  focus_count: number;
  focus_minutes: number;
  rest_count: number;
  rest_minutes: number;
  days: TimerDay[];
}

export const TIMER_MODE_LABEL: Record<TimerMode, string> = {
  focus: "专注",
  rest: "休息",
};

export const timerRecordCreate = (input: TimerInput) =>
  invoke<TimerRecord>("timer_record_create", { input });

export const timerRecordList = (query: { date?: string | null; limit?: number | null } = {}) =>
  invoke<TimerRecord[]>("timer_record_list", {
    date: query.date ?? null,
    limit: query.limit ?? null,
  });

export const timerRecordSetNote = (id: number, note: string | null) =>
  invoke<TimerRecord>("timer_record_set_note", { id, note });

export const timerRecordDelete = (id: number) => invoke<void>("timer_record_delete", { id });

/** 闭区间统计，供专注页与周报共用 */
export const timerStats = (from: string, to: string) =>
  invoke<TimerStats>("timer_stats", { from, to });

// ============ 计划批量导入（0.3.0 P2） ============

/** ok 可导入；warn 默认不勾选（疑似重复）；error 不可提交 */
export type ImportRowStatus = "ok" | "warn" | "error";

export interface ImportRow {
  /** 源文件行号，1 基 */
  row: number;
  title: string;
  content: string | null;
  start_date: string;
  end_date: string;
  priority: number;
  note: string | null;
  status: ImportRowStatus;
  message: string | null;
}

export interface ImportParse {
  file: string;
  sheet: string | null;
  /** 读到的数据行数（不含表头与空行），可能大于 rows 长度 */
  total: number;
  rows: ImportRow[];
  warnings: string[];
}

export interface ImportRowInput {
  title: string;
  content: string | null;
  start_date: string | null;
  end_date: string | null;
  priority: number | null;
  note: string | null;
}

export interface ImportCommit {
  batch_id: string;
  imported: number;
  skipped: number;
  errors: string[];
  source: PlanSource;
}

export const planImportParse = (path: string) =>
  invoke<ImportParse>("plan_import_parse", { path });

/** 粘贴文本解析：一行一条，去掉列表标记与行内日期，之后与文件导入走同一套预览与提交 */
export const planImportParseText = (text: string) =>
  invoke<ImportParse>("plan_import_parse_text", { text });

export const planImportCommit = (input: {
  file: string;
  sheet: string | null;
  rows: ImportRowInput[];
}) =>
  invoke<ImportCommit>("plan_import_commit", {
    file: input.file,
    sheet: input.sheet,
    rows: input.rows,
  });

export const planImportUndo = (batchId: string) =>
  invoke<number>("plan_import_undo", { batchId });

// ============ import ============

export const importFiles = (paths: string[]) =>
  invoke<ImportResult[]>("import_files", { paths });
export const importCancel = () => invoke<void>("import_cancel");
export const importRecords = () => invoke<ImportRecord[]>("import_records");

// ============ vault ============

export const vaultPick = () => invoke<VaultStatus>("vault_pick");
export const vaultScan = () => invoke<number>("vault_scan");
export const vaultStatus = () => invoke<VaultStatus>("vault_status");
export const noteLinks = () => invoke<NoteLink[]>("note_links");

// ============ 笔记库（Note 索引）============

export interface NoteRow {
  rel_path: string;
  title: string;
  dir: string;
  chars: number;
  updated_at: string;
  entity_type: string | null;
  entity_id: number | null;
}

export interface NoteDetail {
  rel_path: string;
  title: string;
  dir: string;
  body: string;
  chars: number;
  truncated: boolean;
  updated_at: string;
  entity_type: string | null;
  entity_id: number | null;
}

export interface NoteStats {
  total: number;
  linked: number;
  dirs: number;
  last_scan: string | null;
  vault_path: string | null;
}

/** 笔记列表；query 为空即全部，dir 传了只看该目录。 */
export const noteList = (query = "", dir = "") =>
  invoke<NoteRow[]>("note_list", { query, dir });
export const noteStats = () => invoke<NoteStats>("note_stats");
/** 阅读用正文：不截断到 4000 字（上限 20 万字）。 */
export const noteBody = (relPath: string) => invoke<NoteDetail>("note_body", { relPath });
export const noteReindex = (relPath: string) => invoke<string>("note_reindex", { relPath });

/** 读一篇笔记的正文（只读，不含 frontmatter，超过 4000 字会截断）。 */
export interface NoteContent {
  rel_path: string;
  title: string;
  text: string;
  chars: number;
  truncated: boolean;
}

export const noteRead = (relPath: string) =>
  invoke<NoteContent>("note_read", { relPath });
export const vaultWrite = (relPath: string, fields: Record<string, unknown>) =>
  invoke<VaultWriteResult>("vault_write", { relPath, fields });
export const vaultResolveConflict = (relPath: string, choice: ConflictChoice) =>
  invoke<void>("vault_resolve_conflict", { relPath, choice });

export interface WatchStatus {
  watching: boolean;
  path: string | null;
}

export interface RescanOutcome {
  scanned: number;
  links: number;
  watching: boolean;
  path: string;
}

export const vaultRescan = () => invoke<RescanOutcome>("vault_rescan");
export const vaultWatchStart = () => invoke<WatchStatus>("vault_watch_start");
export const vaultWatchStop = () => invoke<WatchStatus>("vault_watch_stop");
export const vaultWatchStatus = () => invoke<WatchStatus>("vault_watch_status");

// ============ 复盘与统计（0.13） ============

export type RetroKind = "day" | "week" | "month";

export const RETRO_KIND_LABEL: Record<RetroKind, string> = {
  day: "日",
  week: "周",
  month: "月",
};

export interface RetroPeriod {
  kind: RetroKind;
  start: string;
  end: string;
  /** 已拼好的标题：`12 月 5 日 周六` / `12 月 1 日 – 12 月 7 日` / `2026 年 12 月` */
  label: string;
  /** 上一期 / 下一期里任意一天，再请求一次就是相邻周期 */
  prev_anchor: string;
  next_anchor: string;
  is_current: boolean;
}

export interface RetroDomainSlice {
  key: string;
  name: string;
  total: number;
  done: number;
}

export interface RetroGoalSlice {
  goal_id: number;
  title: string;
  total: number;
  done: number;
  focus_minutes: number;
}

/** 「下期调整」的候选：本期没做完的任务 */
export interface RetroDraft {
  plan_id: number;
  title: string;
  end_date: string;
  priority: number;
  goal_id: number | null;
  overdue_days: number;
  reason: string | null;
}

export interface RetroStats {
  start: string;
  end: string;
  as_of: string;
  planned: number;
  done: number;
  cancelled: number;
  overdue: number;
  postpone_tasks: number;
  postpone_times: number;
  focus_minutes: number;
  /** 本期没有任务时为 null，界面显示空态而不是 0% */
  rate: number | null;
  postpone_rate: number | null;
  domains: RetroDomainSlice[];
  goals: RetroGoalSlice[];
  drafts: RetroDraft[];
}

export interface Retro {
  id: number;
  kind: RetroKind;
  period_start: string;
  period_end: string;
  good: string;
  blockers: string;
  next_steps: string;
  mood: number | null;
  /** 保存那一刻的统计快照（JSON 字符串） */
  auto_stats: string | null;
  created_at: string;
  updated_at: string | null;
}

export interface RetroInput {
  kind: RetroKind;
  /** 周期里任意一天，后端贴到周期首日 */
  period_start: string;
  good?: string | null;
  blockers?: string | null;
  next_steps?: string | null;
  mood?: number | null;
  /** 重算统计快照；不传表示已有快照就保留当时的判断 */
  recalc?: boolean;
}

export interface RetroDraftInput {
  plan_id: number;
  title?: string | null;
  priority?: number | null;
  goal_id?: number | null;
  estimate_minutes?: number | null;
  /** 顺延到的截止日；不传用下期末日 */
  end_date?: string | null;
}

export interface HeatDay {
  date: string;
  done: number;
  focus_minutes: number;
}

export interface GoalAhead {
  id: number;
  title: string;
  domain_key: string | null;
  domain_name: string | null;
  /** 实际进度（自动进度优先，否则手填） */
  progress: number;
  /** 时间已过百分比 */
  time_pct: number;
  /** progress - time_pct：正数超预期 */
  delta: number;
  period_start: string;
  period_end: string;
  /** 距期末还有几天，负数表示已过期还在挂着 */
  left_days: number;
  status: string;
}

/** 某个周期里任意一天 → 周期的首末与相邻锚点 */
export const retroPeriod = (kind: RetroKind, anchor: string) =>
  invoke<RetroPeriod>("retro_period", { kind, anchor });

export const retroStats = (kind: RetroKind, periodStart: string) =>
  invoke<RetroStats>("retro_stats", { kind, periodStart });

export const retroGet = (kind: RetroKind, periodStart: string) =>
  invoke<Retro | null>("retro_get", { kind, periodStart });

export const retroList = (kind?: RetroKind, limit?: number) =>
  invoke<Retro[]>("retro_list", { kind: kind ?? null, limit: limit ?? null });

export const retroSave = (input: RetroInput) => invoke<Retro>("retro_save", { input });

export const retroDelete = (id: number) => invoke<void>("retro_delete", { id });

export const retroApplyDrafts = (
  kind: RetroKind,
  periodStart: string,
  items: RetroDraftInput[]
) => invoke<number>("retro_apply_drafts", { kind, periodStart, items });

export const statsHeatmap = (days?: number) =>
  invoke<HeatDay[]>("stats_heatmap", { days: days ?? null });

export const goalAchievements = () => invoke<GoalAhead[]>("goal_achievements");

// ============ 模板与复制上周（0.14.0） ============

export interface TemplateItem {
  id: number;
  template_id: number;
  parent_id: number | null;
  title: string;
  content: string | null;
  note: string | null;
  priority: number;
  estimate_minutes: number | null;
  track: PlanTrack;
  /** 从应用起始日算起的天数偏移 */
  start_offset: number;
  /** 持续天数；0 = 当天结束 */
  span_days: number;
  /** 标签 id；应用时已失效的自动跳过 */
  tags: number[];
  ord: number;
}

export interface Template {
  id: number;
  name: string;
  note: string | null;
  /** manual（手写）| week（从某一周打包） */
  source: "manual" | "week";
  use_count: number;
  last_used_at: string | null;
  ord: number;
  created_at: string;
  updated_at: string | null;
  item_count: number;
  items: TemplateItem[];
}

/** 保存时的条目：父子关系用「在本数组里的下标」表达，只允许指向前面的条目 */
export interface TemplateItemInput {
  title: string;
  content?: string | null;
  note?: string | null;
  priority?: number;
  estimate_minutes?: number | null;
  track?: PlanTrack;
  start_offset?: number;
  span_days?: number;
  tags?: number[];
  parent_index?: number | null;
}

export interface TemplateInput {
  id?: number | null;
  name: string;
  note?: string | null;
  items: TemplateItemInput[];
  source?: "manual" | "week" | null;
}

export interface ApplyTemplateResult {
  template_id: number;
  created: number[];
  start_date: string;
}

export interface CopyWeekResult {
  source_week: string;
  target_week: string;
  created: number[];
  skipped: number;
}

export const templateList = () => invoke<Template[]>("template_list");
export const templateGet = (id: number) => invoke<Template>("template_get", { id });
export const templateSave = (input: TemplateInput) =>
  invoke<Template>("template_save", { input });
export const templateDelete = (id: number) => invoke<void>("template_delete", { id });
/** startDate 不给就按今天展开；返回新建的任务 id */
export const templateApply = (id: number, startDate?: string | null) =>
  invoke<ApplyTemplateResult>("template_apply", { id, startDate: startDate ?? null });
/** 把某一周（默认本周）的任务整体存成模板 */
export const templateFromWeek = (name: string, weekStart?: string | null) =>
  invoke<Template>("template_from_week", { name, weekStart: weekStart ?? null });
export const templateFromPlans = (name: string, planIds: number[]) =>
  invoke<Template>("template_from_plans", { name, planIds });
/** 把上周没取消的任务搬到 targetWeek（默认本周）；同名已存在的会跳过 */
export const planCopyLastWeek = (targetWeek?: string | null) =>
  invoke<CopyWeekResult>("plan_copy_last_week", { targetWeek: targetWeek ?? null });
export const weekBounds = (monday: string) =>
  invoke<[string, string]>("week_bounds", { monday });

// ============ 全局搜索（0.14.0） ============

export type SearchKind = "plan" | "note" | "diary" | "retro" | "goal";

export interface SearchHit {
  kind: SearchKind;
  /** 任务/日记/复盘/目标为数字 id 的字符串；笔记为 vault 相对路径 */
  id: string;
  title: string;
  snippet: string;
  date: string;
  extra: string | null;
  /** 打开时需要的额外定位参数：目前只有复盘用（day / week / month） */
  sub: string | null;
  /** 0 标题完全相同、1 标题开头、2 标题包含、3 仅正文包含 */
  score: number;
}

/** 某一类里没显示出来的条数 */
export interface SearchOmitted {
  kind: SearchKind;
  remaining: number;
}

export interface SearchResult {
  /** 已按 任务 → 笔记 → 日记 → 复盘 → 目标 分组，组内按得分与时间排好 */
  hits: SearchHit[];
  /** 名额不够时被截掉的条数，按同样的分组顺序 */
  omitted: SearchOmitted[];
}

export const globalSearch = (q: string, limit?: number) =>
  invoke<SearchResult>("global_search", { q, limit: limit ?? null });

// ============ CSV 导出（0.14.0） ============

export interface CsvResult {
  path: string;
  rows: number;
}

/** path 由调用方用保存对话框取到；没扩展名会自动补 .csv */
export const planExportCsv = (args: {
  path: string;
  from?: string | null;
  to?: string | null;
  track?: PlanTrack | null;
  status?: PlanStatus | null;
}) =>
  invoke<CsvResult>("plan_export_csv", {
    path: args.path,
    from: args.from ?? null,
    to: args.to ?? null,
    track: args.track ?? null,
    status: args.status ?? null,
  });

export const timerExportCsv = (args: { path: string; from?: string | null; to?: string | null }) =>
  invoke<CsvResult>("timer_export_csv", {
    path: args.path,
    from: args.from ?? null,
    to: args.to ?? null,
  });

export const domainReorder = (ids: number[]) => invoke<Domain[]>("domain_reorder", { ids });
