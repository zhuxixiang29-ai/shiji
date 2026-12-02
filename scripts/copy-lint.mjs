#!/usr/bin/env node
/**
 * copy-lint.mjs — 文案自检：按钮应为「动词+宾语」，不写空话套话 AI 腔。
 * 扫描 src/ 下 tsx 中的按钮文案与常见禁忌词。
 */
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(fileURLToPath(import.meta.url), "..", "..");
const SRC = join(root, process.argv[2] ?? "src");

const BANNED = [
  { re: /赋能|抓手|闭环|颗粒度|打通|链路|心智/, label: "空话套话" },
  { re: /亲爱的用户|尊敬的用户/, label: "AI 腔称谓" },
  { re: /^(确定|确认|好的|提交|是|否)$/, label: "模糊按钮文案" },
];

const files = [];
const walk = (dir) => {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p);
    else if (/\.tsx$/.test(name)) files.push(p);
  }
};
walk(SRC);

let bad = 0;
for (const f of files) {
  const content = readFileSync(f, "utf8");
  // 检查 Button/按钮 children 文案
  const btnRe = /<(?:Button|button)[^>]*>([^<>{]+)<\/(?:Button|button)>/g;
  let m;
  while ((m = btnRe.exec(content)) !== null) {
    const text = m[1].trim();
    for (const { re, label } of BANNED) {
      if (re.test(text)) {
        console.error(`✗ ${relative(root, f)} 按钮文案「${text}」命中规则：${label}`);
        bad++;
      }
    }
  }
  for (const { re, label } of BANNED.slice(0, 2)) {
    if (re.test(content)) {
      console.error(`✗ ${relative(root, f)} 文案命中规则：${label}（${content.match(re)?.[0]}）`);
      bad++;
    }
  }
}

if (bad > 0) {
  console.error(`\n共 ${bad} 处文案问题。按钮用「动词+宾语」，不写空话套话。`);
  process.exit(1);
}
console.log(`[copy-lint] ${files.length} 个文件文案检查通过。`);
