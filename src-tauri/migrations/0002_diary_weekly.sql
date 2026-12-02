-- 拾级 · v2：日记与周报基础表，为里程碑补充完成时间。
-- 迁移 runner 以 PRAGMA user_version 记录版本，请勿修改已发布的迁移文件。

CREATE TABLE Diary (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  date TEXT NOT NULL UNIQUE,
  content TEXT NOT NULL DEFAULT '',
  tags TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX idx_diary_date ON Diary(date);

CREATE TABLE WeeklyReport (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  week_start TEXT NOT NULL UNIQUE,
  week_end TEXT NOT NULL,
  completed TEXT NOT NULL DEFAULT '',
  highlights TEXT NOT NULL DEFAULT '',
  issues TEXT NOT NULL DEFAULT '',
  next_plan TEXT NOT NULL DEFAULT '',
  source_snapshot TEXT NOT NULL DEFAULT '{}',
  generated_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

ALTER TABLE Milestone ADD COLUMN done_at TEXT;
