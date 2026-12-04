/**
 * 数字展示的收尾处理。
 *
 * 分钟从 0.5 这类小数开始支持之后，浮点求和会出现 0.30000000000000004 这种尾巴，
 * 展示前统一抹掉；整数仍然显示成整数，不强行补 .0。
 */
export function fmtMinutes(value: number | null | undefined): string {
  const n = Number(value ?? 0);
  if (!Number.isFinite(n)) return "0";
  const rounded = Math.round(n * 10) / 10;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
}
