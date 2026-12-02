-- 拾级 · v5（0.3.0 P1）：学习计划中心。
-- 迁移 runner 以 PRAGMA user_version 记录版本，请勿修改已发布的迁移文件。
-- 时间列沿用既有六表的 RFC3339 文本口径（deleted_at 与回收站、备份共用一套逻辑）。

CREATE TABLE Plan (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  title        TEXT NOT NULL,                    -- 计划名称
  content      TEXT,                             -- 学习内容
  start_date   TEXT NOT NULL,                    -- YYYY-MM-DD（本地日历日）
  end_date     TEXT NOT NULL,                    -- YYYY-MM-DD，>= start_date
  status       TEXT NOT NULL DEFAULT 'todo'
               CHECK (status IN ('todo', 'doing', 'done')),
  priority     INTEGER NOT NULL DEFAULT 2
               CHECK (priority BETWEEN 1 AND 3), -- 1 高 / 2 中 / 3 低
  note         TEXT,                             -- 备注
  week_start   TEXT NOT NULL,                    -- start_date 所在周的周一，写入时算好
  source       TEXT NOT NULL DEFAULT 'manual'
               CHECK (source IN ('manual', 'csv', 'xlsx', 'text')),
  source_batch TEXT,                             -- 导入批次，便于整批撤销
  done_at      TEXT,                             -- status=done 时写入
  ord          INTEGER NOT NULL DEFAULT 0,
  created_at   TEXT NOT NULL,
  updated_at   TEXT,
  deleted_at   TEXT
);

CREATE INDEX idx_plan_week ON Plan(week_start, status, deleted_at);
CREATE INDEX idx_plan_range ON Plan(start_date, end_date);
CREATE INDEX idx_plan_deleted ON Plan(deleted_at);
CREATE INDEX idx_plan_batch ON Plan(source_batch);
