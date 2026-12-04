# 拾级

单用户、本地优先的个人成长桌面工具。聚焦「知识 + 技能」成长：学习路径与进度、间隔复习、技能树与雷达图、按周分组的计划（学习 / 工作 / 生活三方向、两级标签，支持 CSV / Excel 与粘贴清单批量导入，行内可直接开始番茄钟）；另含按日期归档的日记，以及按「业务线 × 维度」矩阵填报、可导出同版式 Excel 的工作周报，还有单轮番茄钟（可绑定计划、记录专注时长）。本地存储，不接大模型。

技术栈：Tauri 2 + React 19 + TypeScript + SQLite（rusqlite）。笔记正文不进平台，外接 Obsidian vault 双向读写。

## 运行

```bash
npm install
npm run tauri dev
```

首次运行需 Rust 工具链（`~/.cargo/env` 已写进 `~/.zshrc`）。

打包与发布：

```bash
npm run release            # 用当前版本打包
npm run release -- 0.3.0   # 同步三处版本号后打包（当前版本见 package.json）
# 产物：
#   src-tauri/target/release/bundle/macos/拾级.app
#   src-tauri/target/release/bundle/dmg/拾级_<version>_aarch64.dmg
```

`scripts/release.mjs` 会把版本号同步到 `package.json` / `tauri.conf.json` / `Cargo.toml`，再调 `tauri build`；`tauri` 脚本经 `scripts/tauri-cli.mjs` 转发，macOS 下 `build` 成功后用 `hdiutil` 直接生成 DMG，避开 Tauri 内置 create-dmg 脚本在本机的 grep 兼容问题。单独重生成 DMG 可运行 `npm run build:dmg`。

安装包未签名、未公证：首次打开右键 →「打开」；覆盖安装不删数据。

## 自检

```bash
npm run verify          # 构建 + 两个 lint + cargo test 一次跑完
```

单项：

```bash
npm run build:theme     # theme.json → src/styles/tokens.css
npm run lint:tokens     # 扫描组件内联硬编码色值/字号/圆角
npm run lint:copy       # 按钮文案「动词+宾语」审阅
cd src-tauri && cargo test   # SM-2、frontmatter、导入事务、日记/周报、备份恢复、复习、双同步
```

## 界面自查截图

改完 UI 想看一眼实际效果时，用 `npm run ui`，不必手动开窗口点来点去：

```bash
npm run ui                    # 截当前页
npm run ui -- 周报            # 切到周报页再截（真实 Tauri 窗口，含真实数据）
npm run ui -- 专注 /tmp/a.png # 指定输出路径
npm run ui -- 今日 --browser  # 浏览器路线：只截版式，数据区会显示加载失败（正常）
npm run ui -- --list          # 列出可用的页面名
```

实现要点（`scripts/ui/`）：

- `bounds.swift` 取窗口矩形，`grab()` 用 `screencapture -R` 按矩形截图。
  不要用 `-l<窗口号>`：窗口内容没刷新时它会返回旧帧，页面明明跳了截图还是上一页。
- `pixel.swift` 读侧栏十行的亮度，判断哪一行真的被选中；点偏了就按行距（46pt）补点再截，
  自带校准。返回 `x,y=lum:r,g,b`。
- 合成点击需要「系统设置 → 隐私与安全性 → 辅助功能」里勾选 WorkBuddy，否则点击会被系统直接丢弃；
  脚本检测 `AXIsProcessTrusted` 后会提前报错并打开该设置页。
- 屏幕休眠时截到的是空白帧，十行都读不到选中色，脚本会 `caffeinate -u` 唤醒后重试。
- cliclick 装在 `~/.local/bin/cliclick`（未走 Homebrew），arm64 未签名二进制需先 `codesign --force --sign -`，
  否则系统会直接 SIGKILL。

## 结构

```
theme.json              视觉唯一真源（柔性浮雕三态主题），改这里不改组件
scripts/build-theme.mjs 生成 tokens.css
src/lib/ipc.ts          前后端唯一调用入口（类型安全封装）
src/lib/ai.ts           AI 增强层，默认关闭；请求走 Rust，key 在钥匙串
src/lib/date.ts         本地日期与「周一至周日」周计算
src/pages/TodayPage.tsx 首页：今日计划、今日复习、路径下一步、今日摘要
src/pages/PlansPage.tsx 计划与专注：方向/标签筛选、按周分组、行内改状态与一键开始专注
src/pages/PlanImportPage.tsx 批量导入：选文件或粘贴清单 → 预览修正 → 提交，10 秒内可整批撤销
src/components/focus/FocusWorkbench.tsx 专注台：单轮番茄计时、绑定计划、当日记录与备注（已并入计划页）
src/components/timer/   计时单例（跨页面继续跑）、提声音、倒计时逻辑
src/components/plan/    计划行、新建/编辑对话框、层级标签输入与标签管理
src/pages/ReviewPage.tsx 复习中心：队列、建卡、暂停、撤销
src/pages/DiaryPage.tsx 日记编辑（一天多条、学习/工作/生活分区、自动保存）
src/pages/WeeklyPage.tsx 周数据罗列、四段式初稿、本周计划与本周专注、上一周对比、AI 辅助
src/pages/HistoryPage.tsx 日记/周报历史与搜索
src-tauri/migrations/   SQLite 迁移（PRAGMA user_version 版本化）
src-tauri/src/commands/backup.rs  每日备份、恢复、JSON 导出导入、回收站
src-tauri/src/commands/review.rs  复习卡 CRUD、队列、评分与撤销
src-tauri/src/commands/vault_watch.rs  vault 文件监听（防抖 + 忽略表）
src-tauri/src/commands/ai.rs      DeepSeek/OpenAI 兼容流式补全与取消
src-tauri/src/commands/diary.rs  日记读写与列表
src-tauri/src/commands/weekly.rs 周数据汇总、计划完成率统计（`week_plan_stats`）与旧版四段周报的生成/保存/列表
src-tauri/src/commands/weekly_form.rs 周报六段结构化读写：业务线矩阵、量化统计、画像、业务线增删、提交锁定
src-tauri/src/commands/weekly_export.rs 按模板版式导出 xlsx（合并单元格、浅蓝/浅黄底、细边框）
src-tauri/src/commands/plan.rs  计划 CRUD、状态流转、周次推导、统计、按方向与标签筛选
src-tauri/src/commands/tag.rs   两级标签：建/改名/删除/合并、计划绑定
src-tauri/src/commands/plan_import.rs  CSV/Excel 与粘贴文本解析（编码、表头别名、行内日期、优先级归一）、批量提交与撤销
src-tauri/src/commands/timer.rs  番茄记录的写入/列表/备注/软删除与区间统计（`timer_stats`）
src-tauri/src/dates.rs  本地日历日与周一/周日计算（计划与周报共用）
src-tauri/src/vault/    frontmatter 有序解析、扫描、写回、冲突
```

## 数据位置

- SQLite：应用数据目录 `shiji.db`（macOS: `~/Library/Application Support/cn.shiji.app/`）
- 自动备份：同目录 `backups/`，每天首次启动生成一份，保留最近 30 份
- 回收站：软删除的路径/里程碑/技能/卡片/日记/周报/计划/专注记录，保留 30 天
- 笔记正文：你自己的 Obsidian vault，由设置页选择目录；平台只存相对路径、标题、目录、字数与 hash（`Note` 表），正文始终在磁盘上
- 笔记索引不依赖 frontmatter：标题取 `title` → 首个 H1 → 文件名；frontmatter 里的 `skill` / `path` / `pg_id` 只决定要不要额外挂到技能、路径或复习卡上
- API Key：macOS 钥匙串（`cn.shiji.app` / `ai_api_key`），SQLite 只存引用；导出与日志都不含 Key
- 日记与周报：仅存本机 `shiji.db` 的 `Diary` / `WeeklyReport` 表，不对外分享
- 周报里的计划建议带 `【来自计划模块】` 标记：再带入时整块替换，块前的用户文字保留，不会重复堆叠
- 周报正文存 `WeeklyReport.payload` 一列 JSON，四段旧列继续写镜像值：历史关键词检索、旧周报只读回显、上一周对比都还依赖它们
- 业务线只归档不删除：归档后不再进新周报，历史那周的名称与内容原样保留
- 计划：`Plan` 表，`week_start` 在写入时按开始日期推导并落库，查询不再临时算
- 计划方向：`Plan.track` 取 `study / work / life`，0.9.0 之前的老计划一律落 `study`，语义不变
- 标签：`Tag` 两级（`parent_id` 自引用，同层同名唯一）＋ `PlanTag` 多对多。标签独立于方向，同一个标签可跨方向复用；「记忆」就是这张表本身——输过的词留在库里，下次输入直接补全
- 标签筛选含子级：选「保险」时，挂在「保险 / 校责险」下的计划也算命中
- 专注并入计划页：`/timer` 重定向到 `/plans`，番茄钟仍写 `TimerRecord`，只是入口从导航改为计划行上的「专注这条」
- 导入批次：`ImportRecord` 记文件名、行数、跳过数、批次号与撤销时间；同一 `source_batch` 的计划一次撤销全部软删除
- 番茄记录：`TimerRecord` 表，时间存本地 RFC3339、时长按分钟；绑定计划时把标题快照进 `plan_title`，计划删了记录仍可读；与「学习打卡」(`StudySession`) 分开统计，避免同一段时间算两遍

## AI 增强（可选）

默认关闭。不开也能用全部核心功能；开启并填入 Key 后，只有下面四个入口会联网，每个入口都先出结果、由你确认后才写入：

| 入口 | 位置 | 发出去的文本 | 产出 |
|---|---|---|---|
| 总结日记 | 日记条目「总结这条」 | 这一条日记正文 | 「做了什么 / 收获 / 待解决」，确认后以 `【小结】` 追加到该条 |
| 笔记出卡 | 复习页「从笔记出卡」 | 一篇关联笔记正文（去 frontmatter，4000 字截断） | 3–5 张卡片，逐张改完再写入队列 |
| 问今天 | 今日页「问今天」 | 今日待办 + 最近三天日记 + 最多两篇关联笔记 | 回答 + 「依据」引用条目 |
| 周报起草 | 周报页「AI 辅助填写」 | 本周日记 + 学习时长 + 完成的任务 + 业务线名单 | 每条业务线的学习重点/具体动作/专业知识、心得体会三段、下周动作，逐块填入 |

边界：单次上下文 4000 字上限，超出截断并提示；Key 存钥匙串，不进 SQLite、导出与日志；AI 生成的卡片带 `AI 生成` 标签，来源记为笔记相对路径，可随时删除进回收站。

## 设计约束

- 视觉：柔性浮雕 Soft Neumorphism（浅紫底 `#EEF1FF`、左上白光 + 右下冷影、大圆角、无描边），品牌蓝 `#3B5BFF`，标题字 Sora 已随包内置（`public/fonts`），离线可用
- 浮雕词汇：`.neu-raised` / `.neu-raised-sm` / `.neu-pressed` / `.neu-pressed-sm` / `.neu-press` / `.neu-circle` / `.neu-frosted` / `.neu-pulse`，直接叠在任意容器上即可，颜色一律走令牌（`shadow-*` 在 light / dark 各落一份实色，避免深色沿用浅色阴影）
- 章节色：`App.tsx` 按路由给 `.app-shell` 写 `data-chapter`，全局样式里由 `[data-chapter]` 提供 `--chapter`；导航选中、页标题短线、首块指标、进度条、计时环都吃这个变量，任一容器也可自带 `data-chapter` 局部覆盖
- 所有颜色/字号/间距/圆角/阴影/动效时长走 Token，组件禁止内联硬编码
- 一个按钮样式、一个卡片样式、一套圆角刻度
- 尊重 `prefers-reduced-motion`；文字对比度 WCAG AA（高饱和色仅作强调与纹理）
