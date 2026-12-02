-- 拾级 · 初始迁移：9 张表（结构化状态唯一真源）
-- 迁移 runner 以 PRAGMA user_version 记录版本，请勿修改已发布的迁移文件。

CREATE TABLE Skill (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  parent_id INTEGER REFERENCES Skill(id) ON DELETE CASCADE,
  level INTEGER NOT NULL DEFAULT 1 CHECK (level BETWEEN 1 AND 5),
  radar_group TEXT
);
CREATE INDEX idx_skill_parent ON Skill(parent_id);
CREATE INDEX idx_skill_radar_group ON Skill(radar_group);

CREATE TABLE Path (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  title TEXT NOT NULL,
  type TEXT NOT NULL CHECK (type IN ('course', 'book', 'project')),
  status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'paused', 'done', 'archived')),
  target_date TEXT
);

CREATE TABLE Milestone (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  path_id INTEGER NOT NULL REFERENCES Path(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  ord INTEGER NOT NULL DEFAULT 0,
  done INTEGER NOT NULL DEFAULT 0,
  due_date TEXT,
  next_action TEXT
);
CREATE INDEX idx_milestone_path_ord ON Milestone(path_id, ord);
CREATE INDEX idx_milestone_due ON Milestone(due_date);

CREATE TABLE ReviewCard (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  source_type TEXT NOT NULL,
  source_ref TEXT NOT NULL,
  ease REAL NOT NULL DEFAULT 2.5,
  interval INTEGER NOT NULL DEFAULT 0,
  reps INTEGER NOT NULL DEFAULT 0,
  due_date TEXT NOT NULL,
  last_reviewed TEXT
);
CREATE INDEX idx_reviewcard_due ON ReviewCard(due_date);

CREATE TABLE ReviewLog (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  card_id INTEGER NOT NULL REFERENCES ReviewCard(id) ON DELETE CASCADE,
  reviewed_at TEXT NOT NULL,
  quality INTEGER NOT NULL CHECK (quality BETWEEN 0 AND 5),
  interval_after INTEGER NOT NULL
);
CREATE INDEX idx_reviewlog_card ON ReviewLog(card_id);
CREATE INDEX idx_reviewlog_at ON ReviewLog(reviewed_at);

CREATE TABLE StudySession (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  date TEXT NOT NULL,
  minutes INTEGER NOT NULL CHECK (minutes > 0),
  path_id INTEGER REFERENCES Path(id) ON DELETE SET NULL
);
CREATE INDEX idx_studysession_date ON StudySession(date);

CREATE TABLE NoteLink (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  vault_rel_path TEXT NOT NULL UNIQUE,
  entity_type TEXT NOT NULL,
  entity_id INTEGER NOT NULL,
  hash TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX idx_notelink_entity ON NoteLink(entity_type, entity_id);

CREATE TABLE Setting (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE ImportRecord (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  file TEXT NOT NULL,
  at TEXT NOT NULL,
  count INTEGER NOT NULL DEFAULT 0,
  errors TEXT
);
