export function todayStr(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** 到期徽标：今日到期 / 逾期 N 天。 */
export function DueBadge({ dueDate }: { dueDate: string }) {
  const today = todayStr();
  if (dueDate >= today) {
    return <span className="badge text-accent">今日到期</span>;
  }
  const days = Math.round(
    (new Date(today).getTime() - new Date(dueDate).getTime()) / 86400000
  );
  return <span className="badge text-danger">逾期 {days} 天</span>;
}
