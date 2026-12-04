-- 提醒（0.12.0）
--
-- 三种提醒共一张表：到期前（due）、每天（daily）、每周（weekly）。
-- 重复规则（任务本身每天/每周重做）是 0.14 的事，这里只负责「什么时候提醒我」。
--
-- 设计取舍：
-- 1) 时间只存 HH:MM，不存完整时间戳。提醒是「每天 9 点」这类意图，
--    存成 2026-12-05T09:00 就意味着每年要重写一遍；真正的目标时刻在调度时算。
-- 2) last_fired_at 存的是「本次目标时刻」（如 2026-12-05T09:00），不是「响过的时钟时间」。
--    只有这样，宽限期内重复 tick 才不会连环炸；改了提前量也不会重响一次。
-- 3) 提前量用分钟，1 天写成 1440。单位统一，减法只有一处。
-- 4) 每日汇总作为内置行（builtin=1）落库，跟普通提醒共用同一套调度，
--    不开两套代码；但内置行只能关不能删，免得误删后再也找不到。
-- 5) weekdays 存 '1,3,5'（1=周一 … 7=周日），NULL/空字符串 = 每天。
--    用字符串是为了让人在库里一眼看懂，不为这点数据单开一张表。
-- 6) 外键不加 ON DELETE CASCADE：删除一律软删，提醒跟着 Plan 的 deleted_at 判断。

CREATE TABLE Reminder (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  plan_id       INTEGER,                          -- 挂任务；NULL = 全局提醒
  goal_id       INTEGER,                          -- 挂目标（每周复盘一类）
  kind          TEXT NOT NULL DEFAULT 'daily'
                CHECK (kind IN ('due', 'daily', 'weekly')),
  at_time       TEXT NOT NULL DEFAULT '09:00',    -- HH:MM，本地时间
  weekdays      TEXT,                             -- '1,3,5'；NULL = 每天
  lead_min      INTEGER NOT NULL DEFAULT 0
                CHECK (lead_min BETWEEN 0 AND 10080),  -- 最多提前 7 天
  title         TEXT,                             -- 自定义标题；NULL 用派生文案
  enabled       INTEGER NOT NULL DEFAULT 1,
  builtin       INTEGER NOT NULL DEFAULT 0,       -- 1 = 内置（可关不可删）
  last_fired_at TEXT,                             -- 上次响过的目标时刻
  created_at    TEXT NOT NULL,
  updated_at    TEXT,
  deleted_at    TEXT
);

CREATE INDEX idx_reminder_plan ON Reminder(plan_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_reminder_live ON Reminder(enabled) WHERE deleted_at IS NULL;

-- 内置「今日清单」：每天 9:00 汇总今天的待办与逾期。
-- 默认开着 —— 0.12 的核心就是「打开就知道今天干什么」；
-- 不想要的用户在设置页关掉即可，关掉不会自己回来。
INSERT INTO Reminder(plan_id, goal_id, kind, at_time, weekdays, lead_min, title, enabled, builtin, created_at)
VALUES (NULL, NULL, 'daily', '09:00', NULL, 0, '今日清单', 1, 1,
        strftime('%Y-%m-%dT%H:%M:%S', 'now', 'localtime'));
