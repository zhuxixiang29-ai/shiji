-- 复盘（0.13.0）
--
-- 与周报分家：周报是对外汇报（六段、给导师看、可导出），复盘是对内反思。
-- 两边读同一批任务数据，但复盘自己存一份「当时看到的数据快照」，互不覆盖。
--
-- 设计取舍：
-- 1) 一个周期一份：UNIQUE(kind, period_start) 只在未删除的行上生效。
--    软删之后再写就是新的一份，历史不会被悄悄覆盖。
-- 2) auto_stats 存 JSON 快照，不在打开时重算。复盘是「当时怎么判断的」，
--    数据后来补录、任务后来完成，都不该改写当时结论；要最新数就点「重算」。
-- 3) 三段文本用 good / blockers / next_steps 三个固定字段，不做自定义字段。
--    字段一多就没人填，三段的填写率最高。
-- 4) mood 用 1–5，NULL 表示没记。跟复习评分的 0–3 不是一套东西，别混。
-- 5) 不建 Template 表：模板（复制上周、重复规则）在 0.14 才用得上，
--    等真有复用的需求再建，避免建一张空表等三个月。

CREATE TABLE Retro (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  kind          TEXT NOT NULL CHECK (kind IN ('day', 'week', 'month')),
  period_start  TEXT NOT NULL,                    -- YYYY-MM-DD，周期首日
  period_end    TEXT NOT NULL,                    -- YYYY-MM-DD，周期末日
  good          TEXT NOT NULL DEFAULT '',         -- 做得好的
  blockers      TEXT NOT NULL DEFAULT '',         -- 卡点 / 阻塞
  next_steps    TEXT NOT NULL DEFAULT '',         -- 下一步
  mood          INTEGER CHECK (mood IS NULL OR mood BETWEEN 1 AND 5),
  auto_stats    TEXT,                             -- 生成时的统计快照（JSON）
  created_at    TEXT NOT NULL,
  updated_at    TEXT,
  deleted_at    TEXT
);

-- 同一周期只有一份「活着」的复盘；软删的那份不占位
CREATE UNIQUE INDEX idx_retro_period ON Retro(kind, period_start) WHERE deleted_at IS NULL;
CREATE INDEX idx_retro_kind_end ON Retro(kind, period_start DESC) WHERE deleted_at IS NULL;
