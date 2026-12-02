-- 拾级 · v3：日记由「一天一篇」改为「一天多条」。
-- 保留 v2 已有日记，去掉 date 唯一约束，改由每条日记自己的 id 标识。

ALTER TABLE Diary RENAME TO Diary_v2;

CREATE TABLE Diary (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  date TEXT NOT NULL,
  content TEXT NOT NULL DEFAULT '',
  tags TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

INSERT INTO Diary(id, date, content, tags, created_at, updated_at)
SELECT id, date, content, tags, created_at, updated_at FROM Diary_v2;

DROP TABLE Diary_v2;

CREATE INDEX idx_diary_date ON Diary(date);
