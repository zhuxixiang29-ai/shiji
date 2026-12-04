-- 目标层（0.10.0）
--
-- 一条链：目标 Goal → 项目 Path → 里程碑 Milestone → 任务 Plan。
-- 这一步只补「目标」和两头的外键，任务层级（parent_id 等）留给 0012。
--
-- 设计取舍：
-- 1) 领域（Domain）落表而不是写死：默认 6 个，改名/新增/停用都不改代码。
--    颜色不存 hex，只存 color_key，由主题令牌决定明暗两套值，
--    否则深色模式里就得再存一份颜色。
-- 2) 周期用「类型 + 起止日」两个字段，不存「2026 Q4」这种字符串：
--    起止日是算达成率、排期、复盘区间唯一可靠的依据。
-- 3) 外键一律不加 ON DELETE CASCADE：删除都是软删（deleted_at），
--    真要清库走回收站，级联删除会让「恢复」变成不可能。

CREATE TABLE Domain (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT NOT NULL,
  key        TEXT NOT NULL,                       -- health / study / ... 主题色的挂点
  color_key  TEXT NOT NULL DEFAULT 'study',
  ord        INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT,
  deleted_at TEXT
);

CREATE UNIQUE INDEX idx_domain_key ON Domain(key) WHERE deleted_at IS NULL;

INSERT INTO Domain(name, key, color_key, ord, created_at) VALUES
  ('健康', 'health',   'health',   1, '2026-01-01T00:00:00+08:00'),
  ('学习', 'study',    'study',    2, '2026-01-01T00:00:00+08:00'),
  ('事业', 'career',   'career',   3, '2026-01-01T00:00:00+08:00'),
  ('关系', 'relation', 'relation', 4, '2026-01-01T00:00:00+08:00'),
  ('财务', 'finance',  'finance',  5, '2026-01-01T00:00:00+08:00'),
  ('兴趣', 'interest', 'interest', 6, '2026-01-01T00:00:00+08:00');

CREATE TABLE Goal (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  title        TEXT NOT NULL,
  why          TEXT,                              -- 为什么做：复盘时最该回看的一栏
  period       TEXT NOT NULL DEFAULT 'quarter'
               CHECK (period IN ('year', 'quarter', 'month', 'week')),
  period_start TEXT NOT NULL,                     -- YYYY-MM-DD
  period_end   TEXT NOT NULL,                     -- YYYY-MM-DD，>= period_start
  domain_id    INTEGER REFERENCES Domain(id),
  priority     INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  status       TEXT NOT NULL DEFAULT 'active'
               CHECK (status IN ('idea', 'active', 'paused', 'done', 'dropped')),
  -- 手填进度。任务/指标都在时以派生值为准（见 commands/goal.rs），
  -- 这一列留给「没有可自动汇总的东西」的目标，以及用户想自己定口径的时候。
  progress     INTEGER NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 100),
  note         TEXT,
  created_at   TEXT NOT NULL,
  updated_at   TEXT,
  deleted_at   TEXT
);

CREATE INDEX idx_goal_period ON Goal(period, period_start, period_end) WHERE deleted_at IS NULL;
CREATE INDEX idx_goal_status ON Goal(status) WHERE deleted_at IS NULL;
CREATE INDEX idx_goal_domain ON Goal(domain_id) WHERE deleted_at IS NULL;

-- 量化目标：阅读 24 本 / 跑步 500km。
-- source 决定 current 是手填还是算出来的：
--   manual        → 用户自己改
--   tasks         → 该目标下已完成的任务数
--   focus_minutes → 该目标下任务的累计专注分钟
--   milestones    → 该目标下项目里已完成的里程碑数
CREATE TABLE GoalMetric (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  goal_id    INTEGER NOT NULL REFERENCES Goal(id),
  name       TEXT NOT NULL,
  unit       TEXT,                                -- 本 / km / 次
  target     REAL NOT NULL DEFAULT 0,
  current    REAL NOT NULL DEFAULT 0,
  source     TEXT NOT NULL DEFAULT 'manual'
             CHECK (source IN ('manual', 'tasks', 'focus_minutes', 'milestones')),
  ord        INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT
);

CREATE INDEX idx_metric_goal ON GoalMetric(goal_id, ord);

-- 项目：Path 升级。kind 区分「项目」与「阶段」，里程碑仍挂在 Path 上。
ALTER TABLE Path ADD COLUMN goal_id INTEGER REFERENCES Goal(id);
ALTER TABLE Path ADD COLUMN kind TEXT NOT NULL DEFAULT 'project';

CREATE INDEX idx_path_goal ON Path(goal_id) WHERE deleted_at IS NULL;

-- 任务挂到目标/项目。0 表示「不挂」由前端处理成 NULL，库里只存 NULL 或真 id。
ALTER TABLE Plan ADD COLUMN goal_id INTEGER REFERENCES Goal(id);
ALTER TABLE Plan ADD COLUMN project_id INTEGER REFERENCES Path(id);

CREATE INDEX idx_plan_goal ON Plan(goal_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_plan_project ON Plan(project_id) WHERE deleted_at IS NULL;
