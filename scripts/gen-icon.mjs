#!/usr/bin/env node
/**
 * 生成应用图标 icons/icon.png（512x512）：纸白底 + 三色叠印阶梯。
 * 手写最小 PNG 编码（无依赖）。
 */
import { deflateSync } from "node:zlib";
import { writeFileSync, mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const S = 512;
const root = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "icons");
mkdirSync(root, { recursive: true });

// 调色板
const PAPER = [247, 243, 234];
const MINT = [167, 230, 203];
const BLUE = [11, 61, 255];
const PINK = [255, 46, 136];
const INK = [27, 27, 34];

// 正片叠底（riso 叠印效果）
const multiply = (a, b) => a.map((v, i) => Math.round((v * b[i]) / 255));

const px = new Uint8Array(S * S * 4);
for (let i = 0; i < S * S; i++) px.set([...PAPER, 255], i * 4);

const put = (x, y, c, blend = false) => {
  if (x < 0 || y < 0 || x >= S || y >= S) return;
  const o = (y * S + x) * 4;
  if (blend) px.set([...multiply([px[o], px[o + 1], px[o + 2]], c), 255], o);
  else px.set([...c, 255], o);
};

const circle = (cx, cy, r, c, blend = true) => {
  for (let y = -r; y <= r; y++)
    for (let x = -r; x <= r; x++)
      if (x * x + y * y <= r * r) put(cx + x, cy + y, c, blend);
};

const rect = (x0, y0, x1, y1, c, blend = false) => {
  for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) put(x, y, c, blend);
};

// 背景半调网点
for (let y = 8; y < S; y += 16)
  for (let x = 8; x < S; x += 16) circle(x, y, 1, [220, 214, 198]);

// 三级台阶（拾级而上）：薄荷绿 → 蓝 → 粉，叠印
rect(96, 340, 200, 420, MINT, false);
rect(200, 260, 310, 420, BLUE, true);
rect(310, 180, 416, 420, PINK, true);
// 墨色描边
rect(96, 340, 200, 348, INK);
rect(200, 260, 310, 268, INK);
rect(310, 180, 416, 188, INK);
rect(96, 340, 104, 420, INK);
rect(200, 260, 208, 340, INK);
rect(310, 180, 318, 260, INK);
rect(408, 180, 416, 420, INK);
rect(96, 412, 416, 420, INK);

// PNG 编码
const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
const crc32 = (buf) => {
  let c = 0xffffffff;
  for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
};
const chunk = (type, data) => {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
};
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(S, 0);
ihdr.writeUInt32BE(S, 4);
ihdr[8] = 8; // bit depth
ihdr[9] = 6; // color type: RGBA
const stride = S * 4 + 1;
const raw = Buffer.alloc(S * stride);
for (let y = 0; y < S; y++) {
  raw[y * stride] = 0;
  px.slice(y * S * 4, (y + 1) * S * 4).forEach((v, i) => (raw[y * stride + 1 + i] = v));
}
const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", ihdr),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);
const out = join(root, "icon.png");
writeFileSync(out, png);
console.log(`[icon] ${out} (${png.length} bytes)`);
