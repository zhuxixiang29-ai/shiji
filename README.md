# 拾级

单用户、本地优先的个人成长桌面工具。聚焦「知识 + 技能」成长：学习路径与进度、间隔复习、技能树与雷达图；另含按日期归档的日记与固定四段式周报（本地存储，不接大模型）。

技术栈：Tauri 2 + React 19 + TypeScript + SQLite（rusqlite）。笔记正文不进平台，外接 Obsidian vault 双向读写。

## 运行

```bash
npm install
npm run tauri dev
```

首次运行需 Rust 工具链（`~/.cargo/env` 已写进 `~/.zshrc`）。

打包：

```bash
npm run tauri build
# 产物：
#   src-tauri/target/release/bundle/macos/拾级.app
#   src-tauri/target/release/bundle/dmg/拾级_0.1.0_aarch64.dmg
```

`tauri` 脚本经 `scripts/tauri-cli.mjs` 转发；macOS 下 `build` 成功后用 `hdiutil` 直接生成 DMG，避开 Tauri 内置 create-dmg 脚本在本机的 grep 兼容问题。单独重生成 DMG 可运行 `npm run build:dmg`。

## 自检

```bash
npm run build:theme     # theme.json → src/styles/tokens.css
npm run lint:tokens     # 扫描组件内联硬编码色值/字号/圆角
npm run lint:copy       # 按钮文案「动词+宾语」审阅
cd src-tauri && cargo test   # SM-2、frontmatter、导入事务、日记/周报
```

## 结构

```
theme.json              视觉唯一真源（riso 三态主题），改这里不改组件
scripts/build-theme.mjs 生成 tokens.css
src/lib/ipc.ts          前后端唯一调用入口（类型安全封装）
src/lib/ai.ts           AI 增强层，默认关闭，关闭时零网络请求
src/lib/date.ts         本地日期与「周一至周日」周计算
src/pages/DiaryPage.tsx 日记编辑（一天多条、学习/工作/生活分区、自动保存）
src/pages/WeeklyPage.tsx 周数据罗列、四段式初稿、上一周对比
src/pages/HistoryPage.tsx 日记/周报历史与搜索
src-tauri/migrations/   SQLite 迁移（PRAGMA user_version 版本化）
src-tauri/src/commands/diary.rs  日记读写与列表
src-tauri/src/commands/weekly.rs 周数据汇总与周报生成/保存/列表
src-tauri/src/vault/    frontmatter 有序解析、扫描、写回、冲突
```

## 数据位置

- SQLite：应用数据目录 `shiji.db`（macOS: `~/Library/Application Support/cn.shiji.app/`）
- 笔记正文：你自己的 Obsidian vault，由设置页选择目录
- API Key：仅存本机 SQLite `Setting` 表
- 日记与周报：仅存本机 `shiji.db` 的 `Diary` / `WeeklyReport` 表，不对外分享、不接大模型

## 设计约束

- 视觉：孔版印刷 Risograph（叠印错位、半调网点、zine 排版），主色 `#A7E6CB` / `#0B3DFF` / `#FF2E88`
- 所有颜色/字号/间距/圆角/阴影/动效时长走 Token，组件禁止内联硬编码
- 一个按钮样式、一个卡片样式、一套圆角刻度
- 尊重 `prefers-reduced-motion`；文字对比度 WCAG AA（高饱和色仅作强调与纹理）
