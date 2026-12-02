/**
 * Tauri CLI 薄封装：转发所有命令；在 macOS 上 `build` 成功后补生成 DMG。
 * 规避某些沙箱环境下 Tauri 内置 create-dmg 脚本的 grep 正则兼容问题。
 */
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const bin = path.join(root, "node_modules", ".bin", process.platform === "win32" ? "tauri.cmd" : "tauri");
const args = process.argv.slice(2);

const result = spawnSync(bin, args, {
  cwd: root,
  stdio: "inherit",
  shell: process.platform === "win32",
});
if (result.status !== 0) {
  process.exit(result.status ?? 1);
}

if (args[0] === "build" && process.platform === "darwin") {
  const dmg = spawnSync(process.execPath, [path.join(root, "scripts/build-dmg.mjs")], {
    cwd: root,
    stdio: "inherit",
  });
  process.exit(dmg.status ?? 1);
}
