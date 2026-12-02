import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const app = path.join(root, "src-tauri/target/release/bundle/macos/拾级.app");
const outDir = path.join(root, "src-tauri/target/release/bundle/dmg");
const arch = process.arch === "arm64" ? "aarch64" : "x86_64";
// 版本号以 package.json 为唯一来源，避免手写常量落后
const version = JSON.parse(
  fs.readFileSync(path.join(root, "package.json"), "utf8")
).version;
const dmg = path.join(outDir, `拾级_${version}_${arch}.dmg`);

if (!fs.existsSync(app)) {
  console.error(`[build-dmg] 找不到应用包：${app}`);
  process.exit(1);
}

fs.mkdirSync(outDir, { recursive: true });
fs.rmSync(dmg, { force: true });

console.log(`[build-dmg] 生成 ${path.basename(dmg)} …`);
const result = spawnSync(
  "hdiutil",
  ["create", "-volname", "拾级", "-srcfolder", app, "-ov", "-format", "UDZO", dmg],
  { cwd: root, stdio: "inherit" },
);
if (result.status !== 0) {
  console.error(`[build-dmg] hdiutil 失败，退出码 ${result.status}`);
  process.exit(result.status ?? 1);
}
console.log(`[build-dmg] 完成：${dmg}`);
