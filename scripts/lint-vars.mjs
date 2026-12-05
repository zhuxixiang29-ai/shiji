#!/usr/bin/env node
/**
 * lint-vars.mjs — 揪出「引用了但没定义」的 CSS 变量。
 *
 * 为什么需要：`var(--color-bg-raised)` 这种拼错的令牌不会报任何错，
 * 只是那条声明整行失效（背景变透明、圆角变 0），肉眼上又常被阴影掩盖。
 * 0.12 就踩过一次，所以把这条检查固化下来。
 *
 * 判定：var() 里的变量名必须在 src 下任意 .css 里被声明过（含主题/属性块里给的）。
 * 例外：确实由 JS 运行时注入的变量，登记在 ALLOW 里。
 */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(fileURLToPath(import.meta.url), "..", "..");
const SRC = join(root, "src");

/** 由 JS 在运行时写进 style 的变量（目前没有；有的话在这里登记并注明出处） */
const ALLOW = new Set([]);

const cssFiles = [];
const codeFiles = [];

const walk = (dir) => {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p);
    else if (name.endsWith(".css")) cssFiles.push(p);
    else if (/\.tsx?$/.test(name)) codeFiles.push(p);
  }
};
walk(SRC);

const DECLARED = /(--[a-zA-Z0-9-]+)\s*:/g;
const USED = /var\(\s*(--[a-zA-Z0-9-]+)/g;

const defined = new Set();
const sources = new Map(); // 变量 -> 首次声明位置，报错时指路

for (const f of cssFiles) {
  const text = readFileSync(f, "utf8");
  for (const m of text.matchAll(DECLARED)) {
    if (!defined.has(m[1])) {
      defined.add(m[1]);
      const line = text.slice(0, m.index).split("\n").length;
      sources.set(m[1], `${relative(root, f)}:${line}`);
    }
  }
}

let bad = 0;
const check = (file, text) => {
  text.split("\n").forEach((line, i) => {
    for (const m of line.matchAll(USED)) {
      const name = m[1];
      if (defined.has(name) || ALLOW.has(name)) continue;
      console.error(
        `✗ ${relative(root, file)}:${i + 1} 引用了未定义的变量 ${name}（这条声明会整行失效）`
      );
      bad++;
    }
  });
};

for (const f of cssFiles) check(f, readFileSync(f, "utf8"));
for (const f of codeFiles) check(f, readFileSync(f, "utf8"));

if (bad > 0) {
  console.error(`\n共 ${bad} 处：变量必须先在 tokens.css 或 global.css 里定义。`);
  process.exit(1);
}
console.log(
  `[lint-vars] 已定义 ${defined.size} 个变量，${cssFiles.length} 个样式文件 + ${codeFiles.length} 个组件内引用全部有据可查。`
);
