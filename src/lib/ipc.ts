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
  ease: number;
  interval: number;
  reps: number;
  due_date: string;
  last_reviewed: string | null;
}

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
}

export interface ReportSections {
  completed: string;
  highlights: string;
  issues: string;
  next_plan: string;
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
}) => invoke<number>("path_create", { input });
export const pathUpdate = (input: {
  id: number;
  title?: string;
  type?: PathType;
  status?: PathStatus;
  target_date?: string | null;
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

// ============ review ============

export const reviewDueList = () => invoke<ReviewCard[]>("review_due_list");
export const reviewGrade = (cardId: number, quality: number) =>
  invoke<ReviewCard>("review_grade", { cardId, quality });
export const reviewCardCreate = (input: {
  source_type: string;
  source_ref: string;
  due_date?: string | null;
}) => invoke<number>("review_card_create", { input });
export const reviewStats = (days: number) =>
  invoke<ReviewStatsDay[]>("review_stats", { days });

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
export const weeklyReportList = (keyword?: string) =>
  invoke<WeeklyReport[]>("weekly_report_list", { keyword: keyword ?? null });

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
export const vaultWrite = (relPath: string, fields: Record<string, unknown>) =>
  invoke<VaultWriteResult>("vault_write", { relPath, fields });
export const vaultResolveConflict = (relPath: string, choice: ConflictChoice) =>
  invoke<void>("vault_resolve_conflict", { relPath, choice });
