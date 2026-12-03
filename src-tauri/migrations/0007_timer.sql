-- 0.4.0 番茄钟：一轮计时结束后落一条记录
-- 与既有表保持同一套约定：INTEGER 主键、RFC3339 文本时间、软删除列。
CREATE TABLE TimerRecord (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  -- 关联学习计划；计划被删时置空，但 plan_title 快照仍在，记录不丢上下文
  plan_id INTEGER REFERENCES Plan(id) ON DELETE SET NULL,
  plan_title TEXT,
  start_time TEXT NOT NULL,
  end_time TEXT NOT NULL,
  -- 时长按分钟存（自用口径足够；统计只做求和）
  duration INTEGER NOT NULL CHECK (duration > 0),
  mode TEXT NOT NULL CHECK (mode IN ('focus', 'rest')),
  note TEXT,
  created_at TEXT NOT NULL,
  deleted_at TEXT
);

CREATE INDEX idx_timer_start ON TimerRecord(start_time);
CREATE INDEX idx_timer_mode_start ON TimerRecord(mode, start_time);
CREATE INDEX idx_timer_plan ON TimerRecord(plan_id);
CREATE INDEX idx_timer_deleted ON TimerRecord(deleted_at);
