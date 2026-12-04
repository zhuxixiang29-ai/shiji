-- 计划与专注合并（0.9.0）
--
-- 1) 计划加「方向」：学习 / 工作 / 生活，单选。
--    老计划一律落 study：它们本来就是学习计划，语义不变。
-- 2) 标签体系：两级（父 → 子），独立于方向，同一个标签可跨方向复用。
--    标签本身就是「记忆」——输入过的词留在表里，下次输入即可补全。
-- 3) 计划与标签是多对多。

ALTER TABLE Plan ADD COLUMN track TEXT NOT NULL DEFAULT 'study';

CREATE INDEX IF NOT EXISTS idx_plan_track ON Plan(track) WHERE deleted_at IS NULL;

CREATE TABLE Tag (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  name       TEXT NOT NULL,                     -- 本层名字，不含父路径
  parent_id  INTEGER REFERENCES Tag(id),        -- NULL 即一级标签；只允许两层
  ord        INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT,
  deleted_at TEXT
);

-- 同一父级下不重名。SQLite 的 UNIQUE 对 NULL 不生效（两个 NULL 视为不同），
-- 所以一级标签用 0 兜底参与比较。
CREATE UNIQUE INDEX IF NOT EXISTS idx_tag_sibling
  ON Tag(COALESCE(parent_id, 0), name) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_tag_parent ON Tag(parent_id) WHERE deleted_at IS NULL;

CREATE TABLE PlanTag (
  plan_id INTEGER NOT NULL REFERENCES Plan(id),
  tag_id  INTEGER NOT NULL REFERENCES Tag(id),
  PRIMARY KEY (plan_id, tag_id)
);

CREATE INDEX IF NOT EXISTS idx_plantag_tag ON PlanTag(tag_id);
