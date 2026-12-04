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

/**
 * 周期取整：与后端 `goal::period_bounds` 同一口径。
 * 只用于表单里的即时预览（选了「季度」就先看到 10-01 ~ 12-31），
 * 最终写库的值仍以 Rust 那边算出的为准，两边算法要一起改。
 */
export function periodRange(
  period: "year" | "quarter" | "month" | "week",
  start: string
): { start: string; end: string } {
  const d = parseDate(start);
  const y = d.getFullYear();
  const m = d.getMonth(); // 0-11
  const day = (yy: number, mm: number, dd: number) => toDateString(new Date(yy, mm, dd));
  switch (period) {
    case "year":
      return { start: day(y, 0, 1), end: day(y, 11, 31) };
    case "quarter": {
      const q = Math.floor(m / 3);
      return { start: day(y, q * 3, 1), end: day(y, q * 3 + 3, 0) };
    }
    case "month":
      return { start: day(y, m, 1), end: day(y, m + 1, 0) };
    case "week": {
      const mon = mondayOf(start);
      return { start: mon, end: shiftDate(mon, 6) };
    }
  }
}

/** 带本地时区偏移的 RFC3339，后端按本地日期归日，不能用 toISOString（会变成 UTC）。 */
export function toLocalIsoString(d: Date): string {
  const pad = (n: number) => `${n}`.padStart(2, "0");
  const offset = -d.getTimezoneOffset();
  const sign = offset >= 0 ? "+" : "-";
  const abs = Math.abs(offset);
  return (
    `${toDateString(d)}T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}` +
    `${sign}${pad(Math.floor(abs / 60))}:${pad(abs % 60)}`
  );
}

/** `2026-12-03T09:05:00+08:00` → `09:05` */
export function clockOf(iso: string): string {
  const m = iso.match(/T(\d{2}:\d{2})/);
  return m ? m[1] : iso.slice(11, 16);
}

