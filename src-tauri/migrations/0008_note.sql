-- 0.7.0 笔记索引：笔记本身升为一等公民，不再依赖 frontmatter 才被识别。
-- 正文仍留在 vault，这里只存检索用的元数据；扫描时按 rel_path 覆盖更新。
CREATE TABLE Note (
  -- vault 内相对路径，与 NoteLink.vault_rel_path 同一套口径
  rel_path TEXT PRIMARY KEY,
  -- 标题：frontmatter title > 首个 H1 > 文件名
  title TEXT NOT NULL,
  -- 所在目录（相对 vault，根目录为空串）
  dir TEXT NOT NULL DEFAULT '',
  -- 正文字数（去 frontmatter），用于列表展示与「值不值得读」的判断
  chars INTEGER NOT NULL DEFAULT 0,
  -- 内容 hash，供同步与冲突检测
  hash TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE INDEX idx_note_title ON Note(title);
CREATE INDEX idx_note_dir ON Note(dir);
CREATE INDEX idx_note_updated ON Note(updated_at);
