/** 本地日期工具：统一 YYYY-MM-DD 与「周一至周日」的周计算。 */

export function toDateString(d: Date): string {
  const y = d.getFullYear();
  const m = `${d.getMonth() + 1}`.padStart(2, "0");
  const day = `${d.getDate()}`.padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function parseDate(date: string): Date {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y, m - 1, d);
}

export function shiftDate(date: string, delta: number): string {
  const d = parseDate(date);
  d.setDate(d.getDate() + delta);
  return toDateString(d);
}

export function mondayOf(date: string): string {
  const d = parseDate(date);
  const back = (d.getDay() + 6) % 7;
  d.setDate(d.getDate() - back);
  return toDateString(d);
}

export function prettyDate(date: string): string {
  return parseDate(date).toLocaleDateString("zh-CN", {
    year: "numeric",
    month: "long",
    day: "numeric",
    weekday: "long",
  });
}

export function prettyWeek(weekStart: string): string {
  return `${prettyDate(weekStart)} ~ ${prettyDate(shiftDate(weekStart, 6))}`;
}

/** ISO 周归属：跨年周按 ISO 8601 算到所属年份。 */
export function isoWeek(date: string): { year: number; week: number } {
  const d = parseDate(date);
  // 以周四判定归属年：把日期移到本周周四
  const thursday = new Date(d);
  thursday.setDate(d.getDate() - ((d.getDay() + 6) % 7) + 3);
  const year = thursday.getFullYear();
  const firstThursday = new Date(year, 0, 4);
  firstThursday.setDate(
    firstThursday.getDate() - ((firstThursday.getDay() + 6) % 7) + 3
  );
  const week =
    1 + Math.round((thursday.getTime() - firstThursday.getTime()) / (7 * 86400000));
  return { year, week };
}

export function shortDate(date: string): string {
  return date.slice(5);
}

/** 周分组标题，例：`2026-W49（11-30 ~ 12-06）`。 */
export function weekGroupLabel(weekStart: string): string {
  const { year, week } = isoWeek(weekStart);
  return `${year}-W${String(week).padStart(2, "0")}（${shortDate(weekStart)} ~ ${shortDate(
    shiftDate(weekStart, 6)
  )}）`;
}

/** 计划日期区间展示：单日只写一天。 */
export function planRange(start: string, end: string): string {
  return start === end ? shortDate(start) : `${shortDate(start)} ~ ${shortDate(end)}`;
}
