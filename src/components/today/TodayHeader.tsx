interface Props {
  dateLabel: string;
}

/** 今日页头：标题与日期，不承载操作。 */
export function TodayHeader({ dateLabel }: Props) {
  return (
    <header className="page-header">
      <h2 className="riso-title">今日</h2>
      <span className="muted">{dateLabel}</span>
    </header>
  );
}
