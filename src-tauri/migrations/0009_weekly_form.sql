-- 拾级 v9：周报按「外派工作汇报单」改造。
-- 结构化内容统一放 WeeklyReport.payload（JSON）：业务线 × 维度矩阵、量化统计、三段文字、导师评语。
-- 旧的四段文本列保留不删：历史周报要能只读回显，关键词检索与上一周对比也还依赖它们。

CREATE TABLE ReportProfile (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  name TEXT NOT NULL DEFAULT '',
  post TEXT NOT NULL DEFAULT '',
  unit TEXT NOT NULL DEFAULT '',
  mentor TEXT NOT NULL DEFAULT '',
  signature TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  updated_at TEXT NOT NULL DEFAULT ''
);

INSERT INTO ReportProfile(id) VALUES (1);

CREATE TABLE BusinessLine (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  sub TEXT NOT NULL DEFAULT '',
  ord INTEGER NOT NULL DEFAULT 0,
  archived_at TEXT
);

-- 模板预置的四条业务线，用户可改名、增删、调序
INSERT INTO BusinessLine(name, sub, ord) VALUES
  ('教育保险', '校责险', 0),
  ('燃气保险', '服务型家财', 1),
  ('宠物运输保险', '平安财险合作', 2),
  ('其他业务', '', 3);

ALTER TABLE WeeklyReport ADD COLUMN payload TEXT NOT NULL DEFAULT '';
ALTER TABLE WeeklyReport ADD COLUMN status TEXT NOT NULL DEFAULT 'draft';
ALTER TABLE WeeklyReport ADD COLUMN submitted_at TEXT;
