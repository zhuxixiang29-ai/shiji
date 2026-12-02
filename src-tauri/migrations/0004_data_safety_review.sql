-- 拾级 · v4（0.2.0）：复习中心字段、软删除、时长来源、完成时间近似回填。
-- 迁移 runner 以 PRAGMA user_version 记录版本，请勿修改已发布的迁移文件。

-- A1 复习中心：手工卡需要正反面，笔记卡可回退到 source_ref
ALTER TABLE ReviewCard ADD COLUMN front TEXT;
ALTER TABLE ReviewCard ADD COLUMN back TEXT;
ALTER TABLE ReviewCard ADD COLUMN suspended INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ReviewCard ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
ALTER TABLE ReviewCard ADD COLUMN leech_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ReviewCard ADD COLUMN created_at TEXT;

-- E1 专注计时的来源标记；手动补录保持 manual
ALTER TABLE StudySession ADD COLUMN source TEXT NOT NULL DEFAULT 'manual';

-- A2 软删除：列表查询一律追加 deleted_at IS NULL
ALTER TABLE Path ADD COLUMN deleted_at TEXT;
ALTER TABLE Milestone ADD COLUMN deleted_at TEXT;
ALTER TABLE Skill ADD COLUMN deleted_at TEXT;
ALTER TABLE ReviewCard ADD COLUMN deleted_at TEXT;
ALTER TABLE Diary ADD COLUMN deleted_at TEXT;
ALTER TABLE WeeklyReport ADD COLUMN deleted_at TEXT;

CREATE INDEX idx_path_deleted ON Path(deleted_at);
CREATE INDEX idx_milestone_deleted ON Milestone(deleted_at);
CREATE INDEX idx_skill_deleted ON Skill(deleted_at);
CREATE INDEX idx_reviewcard_deleted ON ReviewCard(deleted_at);
CREATE INDEX idx_diary_deleted ON Diary(deleted_at);
CREATE INDEX idx_weeklyreport_deleted ON WeeklyReport(deleted_at);
CREATE INDEX idx_reviewcard_suspended ON ReviewCard(suspended, due_date);

-- 历史复习卡补建时间，供「全部」列表排序
UPDATE ReviewCard SET created_at = COALESCE(last_reviewed, due_date)
WHERE created_at IS NULL;

-- 历史已完成里程碑按 due_date 近似回填 done_at（P1-2），周报与统计自此有起点
UPDATE Milestone
SET done_at = due_date || 'T00:00:00'
WHERE done = 1 AND done_at IS NULL AND due_date IS NOT NULL;
