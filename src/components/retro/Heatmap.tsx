import { useMemo } from "react";
import { HeatDay } from "../../lib/ipc";
import { parseDate } from "../../lib/date";

interface Props {
  data: HeatDay[];
}

/** 一天算几档：专注时长为主，没专注但有完成也算一格（说明那天动过） */
function levelOf(d: HeatDay): number {
  const m = d.focus_minutes;
  if (m <= 0) return d.done > 0 ? 1 : 0;
  if (m <= 30) return 1;
  if (m <= 60) return 2;
  if (m <= 120) return 3;
  return 4;
}

function titleOf(d: HeatDay): string {
  const [, mm, dd] = d.date.split("-");
  const md = `${Number(mm)} 月 ${Number(dd)} 日`;
  if (d.focus_minutes === 0 && d.done === 0) return `${md} · 没有记录`;
  return `${md} · 专注 ${d.focus_minutes} 分 · 完成 ${d.done} 条`;
}

/**
 * 近半年的热力图：一列一周、一行一天，周一起头。
 *
 * 第一列要按首日是周几补空位，否则整个日历会错行 ——
 * 这是这类图最容易画错的地方，所以补空格放在这里而不是靠数据对齐。
 */
export function Heatmap({ data }: Props) {
  // 按周切成列：每列固定 7 格，缺的那几天留 null。
  // 不用 grid-auto-flow 自动分列 —— 列数一变就容易错行，显式切块最稳。
  const weeks = useMemo(() => {
    if (data.length === 0) return [] as (HeatDay | null)[][];
    const first = parseDate(data[0].date);
    // JS 里周日是 0，这里要「周一起算」的偏移
    const offset = (first.getDay() + 6) % 7;
    const flat: (HeatDay | null)[] = [
      ...Array.from({ length: offset }, () => null),
      ...data,
    ];
    const out: (HeatDay | null)[][] = [];
    for (let i = 0; i < flat.length; i += 7) {
      const week = flat.slice(i, i + 7);
      while (week.length < 7) week.push(null);
      out.push(week);
    }
    return out;
  }, [data]);

  if (data.length === 0) {
    return <p className="muted retro-hint">还没有足够的数据画热力图</p>;
  }

  return (
    <div className="heat-wrap">
      <div
        className="heat-grid"
        role="img"
        aria-label={`近 ${data.length} 天的专注与完成热力图`}
      >
        {weeks.map((week, wi) => (
          <div className="heat-week" key={`w-${wi}`}>
            {week.map((d, di) =>
              d ? (
                <span
                  key={d.date}
                  className="heat-cell"
                  data-level={levelOf(d)}
                  title={titleOf(d)}
                />
              ) : (
                <span key={`pad-${wi}-${di}`} className="heat-cell is-pad" />
              )
            )}
          </div>
        ))}
      </div>
      <div className="heat-legend">
        <span className="muted">少</span>
        {[0, 1, 2, 3, 4].map((lv) => (
          <span key={lv} className="heat-cell" data-level={lv} aria-hidden />
        ))}
        <span className="muted">多</span>
      </div>
    </div>
  );
}
