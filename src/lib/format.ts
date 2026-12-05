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

/**
 * 分钟转人话：90 → 1 小时 30 分，4.5 → 4.5 分。
 *
 * 计划行、今日页、复盘页共用这一份，别再各自写一遍取整 ——
 * 曾经两处各写一版，一处保留小数一处四舍五入，同一个专注时长在
 * 计划页显示 4.5 分钟、在复盘页显示 5 分。
 */
export function durationText(value: number | null | undefined): string {
  const n = Number(value ?? 0);
  if (!Number.isFinite(n)) return "0 分";
  const h = Math.floor(n / 60);
  const m = fmtMinutes(n % 60);
  if (h === 0) return `${m} 分`;
  return m === "0" ? `${h} 小时` : `${h} 小时 ${m} 分`;
}
