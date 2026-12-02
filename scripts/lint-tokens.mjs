#!/usr/bin/env node
/**
 * lint-tokens.mjs — 扫描 src/ 下组件中的内联硬编码视觉值。
 * 发现 hex/rgb()/固定 font-size px 值即报错（tokens.css / global.css 例外）。
 */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(fileURLToPath(import.meta.url), "..", "..");
const SRC = join(root, "src");
const ALLOWED = new Set(["tokens.css", "global.css"]);

const PATTERNS = [
  { re: /#[0-9a-fA-F]{3,8}\b/, label: "hex 色值" },
  { re: /\brgba?\(/, label: "rgb()/rgba()" },
  { re: /font-size\s*:\s*\d+px/, label: "固定字号" },
  { re: /border-radius\s*:\s*\d+px/, label: "固定圆角" },
];

const files = [];
const walk = (dir) => {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p);
    else if (/\.(tsx?|css)$/.test(name) && !ALLOWED.has(name)) files.push(p);
  }
};
walk(SRC);

let bad = 0;
for (const f of files) {
  const lines = readFileSync(f, "utf8").split("\n");
  lines.forEach((line, i) => {
    for (const { re, label } of PATTERNS) {
      if (re.test(line)) {
        console.error(`✗ ${relative(root, f)}:${i + 1} 内联硬编码 ${label}: ${line.trim()}`);
        bad++;
      }
    }
  });
}

if (bad > 0) {
  console.error(`\n共 ${bad} 处违规：视觉值必须走 theme.json Token。`);
  process.exit(1);
}
console.log(`[lint-tokens] ${files.length} 个文件检查通过，无内联硬编码视觉值。`);
