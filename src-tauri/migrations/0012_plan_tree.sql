-- 任务树与执行跟踪（0.11.0）
--
-- 这一版只做「一条任务能拆、能推进、说得清为什么推迟」，不做复盘（0013）也不做重复规则。
--
-- 三处取舍：
-- 1) 延期不落状态。status 只有 todo / doing / done / cancelled 四个「人决定的」值，
--    而「延期」是 end_date 与今天比较的结果。若把延期存成状态，第二天就得跑批改回来，
--    一旦漏跑，数据就永久错了；算出来的东西不会腐坏。
-- 2) Plan 必须重建一次：旧表 status 的 CHECK 只允许三个值，SQLite 改不了 CHECK，
--    只能建新表搬数据。状态只加了一个 cancelled，语义上是「明确不做了」，
--    与「还没做」区分开 —— 否则取消的任务会一直躺在逾期里。
-- 3) PlanEvent 只记「与原值不同」的变更：延期（原截止日 → 新截止日 + 原因）、
--    状态变化（含子任务带动的父任务自动完成）。不记每次编辑表单，
--    否则记录会变成噪音，复盘时反而找不到关键的那几次推迟。
--
-- 注意：本迁移含 DROP TABLE Plan，runner 在执行迁移时会临时关闭外键检查，
-- 结束后统一跑 PRAGMA foreign_key_check；否则 TimerRecord.plan_id 的
-- ON DELETE SET NULL 会顺手清空所有专注记录归属。

CREATE TABLE Plan__new (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  title            TEXT NOT NULL,
  content          TEXT,
  start_date       TEXT NOT NULL,
  end_date         TEXT NOT NULL,
  status           TEXT NOT NULL DEFAULT 'todo'
                   CHECK (status IN ('todo', 'doing', 'done', 'cancelled')),
  priority         INTEGER NOT NULL DEFAULT 2
                   CHECK (priority BETWEEN 1 AND 3),
  note             TEXT,
  week_start       TEXT NOT NULL,
  source           TEXT NOT NULL DEFAULT 'manual'
                   CHECK (source IN ('manual', 'csv', 'xlsx', 'text')),
  source_batch     TEXT,
  done_at          TEXT,
  ord              INTEGER NOT NULL DEFAULT 0,
  created_at       TEXT NOT NULL,
  updated_at       TEXT,
  deleted_at       TEXT,
  track            TEXT NOT NULL DEFAULT 'study',
  goal_id          INTEGER REFERENCES Goal(id),
  project_id       INTEGER REFERENCES Path(id),
  -- 只允许两级：父任务 parent_id 为空，子任务挂在父任务上。
  -- 再深一层在列表里就分不清谁是谁了，真的需要请拆成项目下的多个任务。
  parent_id        INTEGER REFERENCES Plan(id),
  -- 手工进度。有子任务时由子任务完成度回写，前端不允许直接改（见 rollup_parent）。
  progress         INTEGER NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 100),
  -- 预计耗时（分钟）。用于「今天塞得下吗」，也是后续过载提示的输入。
  estimate_minutes INTEGER
);

INSERT INTO Plan__new (
  id, title, content, start_date, end_date, status, priority, note, week_start,
  source, source_batch, done_at, ord, created_at, updated_at, deleted_at,
  track, goal_id, project_id, parent_id, progress, estimate_minutes
)
SELECT
  id, title, content, start_date, end_date, status, priority, note, week_start,
  source, source_batch, done_at, ord, created_at, updated_at, deleted_at,
  track, goal_id, project_id, NULL,
  CASE WHEN status = 'done' THEN 100 ELSE 0 END,
  NULL
FROM Plan;

DROP TABLE Plan;

ALTER TABLE Plan__new RENAME TO Plan;

CREATE INDEX idx_plan_week ON Plan(week_start, status, deleted_at);
CREATE INDEX idx_plan_range ON Plan(start_date, end_date);
CREATE INDEX idx_plan_deleted ON Plan(deleted_at);
CREATE INDEX idx_plan_batch ON Plan(source_batch);
CREATE INDEX idx_plan_goal ON Plan(goal_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_plan_project ON Plan(project_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_plan_track ON Plan(track) WHERE deleted_at IS NULL;
CREATE INDEX idx_plan_parent ON Plan(parent_id) WHERE deleted_at IS NULL;

-- 变更流水：只记与原值不同的那几次。
--   postpone → from_value 原截止日、to_value 新截止日、reason 卡在哪
--   status   → from_value 旧状态、to_value 新状态、reason 触发原因（如「子任务全部完成」）
--   progress → from_value / to_value 是百分比字符串，手改进度时记一条
CREATE TABLE PlanEvent (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  plan_id    INTEGER NOT NULL REFERENCES Plan(id),
  kind       TEXT NOT NULL CHECK (kind IN ('postpone', 'status', 'progress')),
  from_value TEXT,
  to_value   TEXT,
  reason     TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX idx_plan_event ON PlanEvent(plan_id, created_at);
