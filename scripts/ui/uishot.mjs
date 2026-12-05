#!/usr/bin/env node
/**
 * uishot.mjs — 一键「切到某页 + 截图」，改完 UI 后自查用
 *
 * 默认走真实 Tauri 窗口：cliclick 点侧栏 → 截图 → 读像素判断哪一行真的被选中 →
 * 不对就按行距补点再截。自带校准，窗口漂了也能收敛，不会「以为截了周报其实是日记」。
 *
 * 用法：
 *   npm run ui                  # 只截当前页
 *   npm run ui -- 周报          # 切到周报再截
 *   npm run ui -- 专注 /tmp/a.png
 *   npm run ui -- 今日 --browser   # 浏览器路线（无 Tauri 数据，只适合看纯版式）
 *   npm run ui -- --list
 *
 * 依赖：~/.local/bin/cliclick（点击）、scripts/ui/bounds.swift（找窗口）、scripts/ui/pixel.swift（读像素）
 */
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const here = path.dirname(fileURLToPath(import.meta.url));
const APP = "/Applications/拾级.app";
const CLICLICK = path.join(os.homedir(), ".local", "bin", "cliclick");
const CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const DEV = "http://localhost:1420";

const NAV = ["今日", "计划", "复习", "日记", "笔记", "周报", "复盘", "历史", "目标", "技能", "设置"];
// 顺序必须与 NAV 一一对应：浏览器路线直接用这个下标取路由
const ROUTE = [
  "/",
  "/plans",
  "/review",
  "/diary",
  "/notes",
  "/weekly",
  "/retro",
  "/history",
  "/goals",
  "/skills",
  "/settings",
];
const ROW_Y0 = 132; // 首行中心相对窗口顶部的偏移（点）
const ROW_H = 46; // 行距（点）
const NAV_X = 83; // 点击落在图标与文字之间
const PROBE_X = 100; // 取色点：避开图标与文字，只落在胶囊底色上
const DARK = 200; // 亮度低于此值视为「选中行」（浅紫底 ≈ 232）
let _trusted = null; // 辅助功能权限的缓存（见 trusted()）
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---------- 参数 ----------
const argv = process.argv.slice(2);
const wantBrowser = argv.includes("--browser");
if (argv.includes("--list")) {
  console.log(NAV.join(" / "));
  process.exit(0);
}
const positional = argv.filter((a) => !a.startsWith("--"));
const page = positional[0] && !positional[0].endsWith(".png") ? positional[0] : null;
const out = positional.find((a) => a.endsWith(".png")) ?? path.join("/tmp/shiji-ui", `${page ?? "current"}.png`);

if (page && !NAV.includes(page)) {
  console.error(`[ui] 未知页面：${page}\n     可选：${NAV.join(" / ")}`);
  process.exit(1);
}
fs.mkdirSync(path.dirname(out), { recursive: true });

if (wantBrowser) process.exit((await shotBrowser(out)) ? 0 : 1);
process.exit(shotWindow(out));

// ---------- 真机窗口：点击 + 像素校准 ----------
function shotWindow(target) {
  const win = waitWindow();
  const tmp = path.join(os.tmpdir(), "shiji-ui-probe.png");

  if (!page) {
    shoot(win, target);
    report(target, `当前页（窗口 ${win.w}×${win.h}）`);
    return 0;
  }

  const targetIdx = NAV.indexOf(page);
  if (!trusted()) {
    // 没有辅助功能权限时，合成点击会被系统直接丢掉，页面不会动
    console.error(
      "[ui] 缺少「辅助功能」权限，合成点击会被系统丢弃。\n" +
        "     打开 系统设置 → 隐私与安全性 → 辅助功能，勾选 WorkBuddy，然后重试。\n" +
        "     或者改用浏览器路线看版式：npm run ui -- " + page + " --browser"
    );
    spawnSync("open", ["x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"]);
    return 1;
  }
  focus(win); // 不激活的话第一下点击只会被窗口吃掉，不产生任何跳转
  let y = win.y + ROW_Y0 + ROW_H * targetIdx;
  let last = -2; // 上一次读到的选中行，用来区分「没生效」和「点偏了」
  let ok = false;
  for (let attempt = 0; attempt < 4 && !ok; attempt++) {
    click(win.x + NAV_X, y, `导航「${page}」${attempt ? `（第 ${attempt + 1} 次，y=${Math.round(y)}）` : ""}`);
    const cur = activeRow(win, tmp);
    if (cur === targetIdx) {
      ok = true;
      break;
    }
    if (cur < 0) {
      console.error("[ui] 读不出选中行，放弃");
      return 1;
    }
    if (cur === last) continue; // 页面没动：再点一次同一位置，别去动 y
    last = cur;
    y += (targetIdx - cur) * ROW_H; // 实际落在 cur 行，按差值挪回目标行
  }

  shoot(win, target);
  if (!ok) {
    console.error(`[ui] 已截图，但没能切到「${page}」，请人工确认 ${target}`);
    return 1;
  }
  report(target, `${page}（窗口 ${win.w}×${win.h}）`);
  return 0;
}

/** 截一张临时图，找出侧栏哪一行是选中态；返回行下标，读不出返回 -1 */
function activeRow(win, tmp) {
  grab(win, tmp);
  if (!fs.existsSync(tmp)) return -1;
  const probes = NAV.map((_, i) => `${PROBE_X * 2},${(ROW_Y0 + ROW_H * i) * 2}`);
  const r = spawnSync("swift", [path.join(here, "pixel.swift"), tmp, ...probes], { encoding: "utf8" });
  const lums = (r.stdout ?? "")
    .trim()
    .split("\n")
    .map((line) => Number(line.split("=")[1]?.split(":")[0])) // 形如 "200,264=241:238,240,255"
    .filter((n) => Number.isFinite(n));
  if (lums.length !== NAV.length) return -1;
  let best = 0;
  lums.forEach((v, i) => {
    if (v < lums[best]) best = i;
  });
  if (lums[best] >= DARK) {
    // 十行全亮：多半是屏幕休眠/锁屏，截到的是空白帧
    spawnSync("caffeinate", ["-u", "-t", "1"]);
    spawnSync("sleep", ["1.5"]);
    console.error("[ui] 十行都没有选中色，屏幕可能已休眠，已尝试唤醒后继续");
    return -1;
  }
  return best;
}

/** 有没有辅助功能权限（合成点击的前提），每次运行只查一次 */
function trusted() {
  if (_trusted === null) {
    const r = spawnSync("swift", [path.join(here, "trust.swift")], { encoding: "utf8" });
    _trusted = (r.stdout ?? "").trim() === "true";
  }
  return _trusted;
}

function waitWindow() {
  for (let i = 0; i < 12; i++) {
    const r = spawnSync("swift", [path.join(here, "bounds.swift"), "拾级"], { encoding: "utf8" });
    const line = (r.stdout ?? "").trim().split("\n").pop() ?? "";
    if (line.startsWith("{")) return JSON.parse(line);
    if (i === 0) {
      console.log("[ui] 窗口没开，先拉起应用 …");
      spawnSync("open", ["-a", APP]);
    }
    spawnSync("sleep", ["0.8"]);
  }
  console.error("[ui] 等不到拾级窗口");
  process.exit(1);
}

function focus(win) {
  spawnSync("open", ["-a", APP]); // 拉到前台
  spawnSync("sleep", ["0.7"]);
  // 点一下标题栏空白处，确保后续点击落在前台窗口的内容上（标题栏不会触发跳转）
  spawnSync(CLICLICK, [`c:${Math.round(win.x + win.w / 2)},${Math.round(win.y + 12)}`], { encoding: "utf8" });
  spawnSync("sleep", ["0.4"]);
}

function click(x, y, label) {
  const r = spawnSync(CLICLICK, [`c:${Math.round(x)},${Math.round(y)}`], { encoding: "utf8" });
  if (r.status !== 0) {
    console.error(`[ui] 点击失败：${r.stderr ?? r.status}`);
    process.exit(1);
  }
  console.log(`[ui] 点击 ${label}`);
  spawnSync("sleep", ["1.2"]); // 等入场动效与数字滚动落定
}

function shoot(win, target) {
  grab(win, target);
  if (!fs.existsSync(target)) {
    console.error("[ui] 截图失败");
    process.exit(1);
  }
}

/**
 * 按窗口矩形截屏（-R）而不是按窗口编号（-l）。
 * -l 会拿到窗口的旧缓存帧，页面明明跳了截图却还是上一页，校准就会越修越偏。
 */
function grab(win, target) {
  const rect = [win.x, win.y, win.w, win.h].map((n) => Math.round(n)).join(",");
  const r = spawnSync("screencapture", ["-x", `-R${rect}`, target], { encoding: "utf8" });
  if (r.status !== 0) console.error("[ui] screencapture：", (r.stderr ?? "").trim());
}

// ---------- 浏览器路线：只看版式，没有 Tauri 数据 ----------
async function shotBrowser(target) {
  const url = `${DEV}/#${ROUTE[page ? NAV.indexOf(page) : 0]}`;
  const dev = await ensureDev();
  if (!dev) return false;
  try {
    const r = spawnSync(CHROME, [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox", // WorkBuddy 沙箱内必须关掉 Chrome 自身沙箱
      "--hide-scrollbars",
      "--force-device-scale-factor=2",
      "--window-size=1200,800",
      `--user-data-dir=${path.join(os.tmpdir(), "shiji-ui-chrome")}`,
      "--no-first-run",
      "--virtual-time-budget=2500",
      `--screenshot=${target}`,
      url,
    ], { encoding: "utf8", timeout: 60_000 });
    if (!fs.existsSync(target)) {
      console.error("[ui] Chrome 截图失败：", (r.stderr ?? "").trim().split("\n").slice(-2).join(" "));
      return false;
    }
    report(target, `${url}（浏览器路线，数据为空属正常）`);
    return true;
  } finally {
    dev.kill(); // dev 跟着脚本收，别留僵尸
  }
}

/** 需要时拉起 vite dev，返回句柄；已在跑就不管它 */
async function ensureDev() {
  if (await isUp()) return { kill() {} };
  console.log("[ui] 启动 vite dev …");
  const child = spawn("npm", ["run", "dev"], { cwd: root, stdio: "ignore" });
  for (let i = 0; i < 60; i++) {
    await sleep(500);
    if (await isUp()) return child;
    if (child.exitCode !== null) {
      console.error(`[ui] vite dev 退出（code ${child.exitCode}）`);
      return null;
    }
  }
  child.kill();
  console.error(`[ui] ${DEV} 起不来`);
  return null;
}

async function isUp() {
  try {
    const res = await fetch(DEV, { signal: AbortSignal.timeout(1500) });
    return res.ok; // 500 说明是半死的旧进程，不算就绪
  } catch {
    return false;
  }
}

function report(target, note) {
  const kb = Math.round(fs.statSync(target).size / 1024);
  console.log(`[ui] ${target} (${kb}KB) ← ${note}`);
}
