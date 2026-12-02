# 拾级

单用户、本地优先的个人成长桌面工具。聚焦「知识 + 技能」成长：学习路径与进度、间隔复习、技能树与雷达图。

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
# 产物：src-tauri/target/release/bundle/
```

## 自检

```bash
npm run build:theme     # theme.json → src/styles/tokens.css
npm run lint:tokens     # 扫描组件内联硬编码色值/字号/圆角
npm run lint:copy       # 按钮文案「动词+宾语」审阅
cd src-tauri && cargo test   # SM-2、frontmatter、导入事务
```

## 结构

```
theme.json              视觉唯一真源（riso 三态主题），改这里不改组件
scripts/build-theme.mjs 生成 tokens.css
src/lib/ipc.ts          前后端唯一调用入口（类型安全封装）
src/lib/ai.ts           AI 增强层，默认关闭，关闭时零网络请求
src-tauri/migrations/   SQLite 迁移（PRAGMA user_version 版本化）
src-tauri/src/vault/    frontmatter 有序解析、扫描、写回、冲突
```

## 数据位置

- SQLite：应用数据目录 `shiji.db`（macOS: `~/Library/Application Support/cn.shiji.app/`）
- 笔记正文：你自己的 Obsidian vault，由设置页选择目录
- API Key：仅存本机 SQLite `Setting` 表

## 设计约束

- 视觉：孔版印刷 Risograph（叠印错位、半调网点、zine 排版），主色 `#A7E6CB` / `#0B3DFF` / `#FF2E88`
- 所有颜色/字号/间距/圆角/阴影/动效时长走 Token，组件禁止内联硬编码
- 一个按钮样式、一个卡片样式、一套圆角刻度
- 尊重 `prefers-reduced-motion`；文字对比度 WCAG AA（高饱和色仅作强调与纹理）
