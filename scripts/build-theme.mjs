#!/usr/bin/env node
/**
 * build-theme.mjs — theme.json → src/styles/tokens.css
 * theme.json 是视觉唯一真源；本脚本在 dev/build 前置运行。
 * 输出三态：:root（light 默认）、[data-theme="dark"]、shared 常量。
 */
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const theme = JSON.parse(readFileSync(join(root, "theme.json"), "utf8"));

const toVars = (obj) =>
  Object.entries(obj)
    .map(([k, v]) => `  --${k}: ${v};`)
    .join("\n");

const css = `/* 由 scripts/build-theme.mjs 自动生成，禁止手改。视觉真源：theme.json */

:root {
${toVars(theme.light)}

${toVars(theme.shared)}
}

[data-theme="dark"] {
${toVars(theme.dark)}
}
`;

const out = join(root, "src/styles/tokens.css");
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, css);
console.log(`[build-theme] tokens.css generated: ${Object.keys(theme.light).length + Object.keys(theme.shared).length} tokens (light+dark+shared)`);
