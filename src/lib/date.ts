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
