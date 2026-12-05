-- 拾级 v15（0.14.0）：任务模板 —— 「这一周怎么过」可以存下来再用一次。
--
-- 为什么不做自动重复规则：
-- 自动生成任务需要一个准点调度器，一旦某天没启动应用，补发就会在下次打开时
-- 一次性倒进去十几条任务；如果规则写错，用户会看到自己没同意过的任务不断增殖。
-- 这里改成「用户主动应用一次」，生成的是普通任务，看得见、删得掉、改得了。
-- 真需要周期任务，应用一次模板的代价是两次点击，换来的是数据永远可解释。
--
-- 四条取舍：
-- 1) 模板只记「该做什么」，不记「做到哪」：没有 status / done_at / progress。
--    否则从模板建出来的任务会自带完成状态，直接污染当周统计。
-- 2) 日期存相对偏移（第几天、持续几天），不存绝对日期。
--    模板要能反复用，绝对日期第二次用就是错的。
-- 3) 条目标题允许与既有任务重名：模板是蓝图，不是索引，重名由应用时的去重负责。
-- 4) 标签存 id 的 JSON 数组：应用时已失效的标签自动跳过，不悄悄新建标签。
--    模板宁可少挂一个标签，也不该在用户不知情时改动标签体系。

CREATE TABLE Template (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  name         TEXT NOT NULL,
  note         TEXT,
  -- manual（手写）| week（从某一周打包）
  source       TEXT NOT NULL DEFAULT 'manual'
               CHECK (source IN ('manual', 'week')),
  -- 应用次数与最后一次应用时间：用来把常用的排在前面
  use_count    INTEGER NOT NULL DEFAULT 0,
  last_used_at TEXT,
  ord          INTEGER NOT NULL DEFAULT 0,
  created_at   TEXT NOT NULL,
  updated_at   TEXT,
  deleted_at   TEXT
);

CREATE UNIQUE INDEX idx_template_name ON Template(name) WHERE deleted_at IS NULL;
CREATE INDEX idx_template_use ON Template(use_count DESC, ord) WHERE deleted_at IS NULL;

CREATE TABLE TemplateItem (
  id               INTEGER PRIMARY KEY AUTOINCREMENT,
  template_id      INTEGER NOT NULL REFERENCES Template(id),
  -- 与 Plan 一致，只允许两级
  parent_id        INTEGER REFERENCES TemplateItem(id),
  title            TEXT NOT NULL,
  content          TEXT,
  note             TEXT,
  priority         INTEGER NOT NULL DEFAULT 2 CHECK (priority BETWEEN 1 AND 3),
  estimate_minutes INTEGER,
  track            TEXT NOT NULL DEFAULT 'study',
  -- 从应用起始日算起的天数偏移（0 = 当天开始）
  start_offset     INTEGER NOT NULL DEFAULT 0,
  -- 持续天数，0 表示当天结束
  span_days        INTEGER NOT NULL DEFAULT 0,
  -- 标签 id 的 JSON 数组，如 [3,7]
  tags             TEXT NOT NULL DEFAULT '[]',
  ord              INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_template_item ON TemplateItem(template_id, ord);
CREATE INDEX idx_template_item_parent ON TemplateItem(parent_id);
