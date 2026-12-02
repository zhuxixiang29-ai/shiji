#!/usr/bin/env node
/**
 * release.mjs — 一条命令出包：
 *   1. 同步版本号到 package.json / src-tauri/tauri.conf.json / src-tauri/Cargo.toml
 *   2. 调 tauri build（内含 DMG 生成）
 *   3. 打印产物路径
 *
 * 用法：
 *   npm run release            # 用当前 package.json 版本
 *   npm run release -- 0.3.0   # 先改版本再打包
 */
import { spawnSync } from "node:child_process";
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const PKG = path.join(root, "package.json");
const CONF = path.join(root, "src-tauri", "tauri.conf.json");
const CARGO = path.join(root, "src-tauri", "Cargo.toml");

const target = process.argv[2];
const pkg = JSON.parse(readFileSync(PKG, "utf8"));
const version = target ?? pkg.version;

if (!/^\d+\.\d+\.\d+$/.test(version)) {
  console.error(`版本号格式应为 x.y.z，收到：${version}`);
  process.exit(1);
}

// 1. 三处版本同步
pkg.version = version;
writeFileSync(PKG, `${JSON.stringify(pkg, null, 2)}\n`);

const conf = JSON.parse(readFileSync(CONF, "utf8"));
conf.version = version;
writeFileSync(CONF, `${JSON.stringify(conf, null, 2)}\n`);

// 只改 [package] 段里的第一处 version
const cargo = readFileSync(CARGO, "utf8");
const nextCargo = cargo.replace(/^version\s*=\s*"[^"]*"/m, `version = "${version}"`);
writeFileSync(CARGO, nextCargo);

console.log(`[release] 版本号已同步为 ${version}`);

// 2. 打包
const build = spawnSync(process.execPath, [path.join(root, "scripts", "tauri-cli.mjs"), "build"], {
  cwd: root,
  stdio: "inherit",
  env: { ...process.env, PATH: `/usr/bin:/bin:${process.env.PATH ?? ""}` },
});
if (build.status !== 0) {
  console.error("[release] 打包失败，检查上面的输出");
  process.exit(build.status ?? 1);
}

// 3. 产物
const dmg = path.join(root, "src-tauri", "target", "release", "bundle", "dmg", `拾级_${version}_aarch64.dmg`);
const app = path.join(root, "src-tauri", "target", "release", "bundle", "macos", "拾级.app");
console.log("\n[release] 产物：");
if (existsSync(app)) console.log(`  ${app}`);
if (existsSync(dmg)) console.log(`  ${dmg}`);
if (!existsSync(dmg)) {
  console.log("  未生成 DMG，可直接分发 .app（右键 → 显示包内容即可拷贝）");
}
