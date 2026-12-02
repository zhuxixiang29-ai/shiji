-- 拾级 · v6（0.3.0 P2）：计划批量导入。
-- 迁移 runner 以 PRAGMA user_version 记录版本，请勿修改已发布的迁移文件。
-- 旧记录（笔记 / JSON 导入）没有批次号，列留空即可，不影响既有读取。

ALTER TABLE ImportRecord ADD COLUMN kind TEXT;                          -- plan / 空（历史记录）
ALTER TABLE ImportRecord ADD COLUMN batch_id TEXT;                      -- 同一次导入的批次号，撤销按它走
ALTER TABLE ImportRecord ADD COLUMN sheet TEXT;                         -- Excel 工作表名；CSV 为空
ALTER TABLE ImportRecord ADD COLUMN skipped INTEGER NOT NULL DEFAULT 0; -- 因为错误被跳过的行数
ALTER TABLE ImportRecord ADD COLUMN undone_at TEXT;                     -- 整批撤销的时间

CREATE INDEX idx_import_batch ON ImportRecord(batch_id);
