import { GoalAhead } from "../../lib/ipc";

interface Props {
  items: GoalAhead[];
}

function verdict(delta: number): { text: string; cls: string } {
  if (delta >= 5) return { text: `超预期 ${delta} 个点`, cls: "is-ahead" };
  if (delta <= -5) return { text: `落后 ${Math.abs(delta)} 个点`, cls: "is-behind" };
  return { text: "基本同步", cls: "is-even" };
}

/**
 * 目标达成率：进度条上叠一条「时间已到哪」的刻线。
 *
 * 只给百分比没法判断好坏 —— 40% 在期初是超前、在期末是落后，
 * 所以每个目标都配一句结论，结论就是进度减时间进度。
 */
export function GoalAheadList({ items }: Props) {
  if (items.length === 0) {
    return <p className="muted retro-hint">还没有在办的目标，去「目标」页定一个再来对照</p>;
  }

  return (
    <ul className="ahead-list">
      {items.map((g) => {
        const v = verdict(g.delta);
        const marker = Math.max(0, Math.min(100, g.time_pct));
        return (
          <li key={g.id} data-domain={g.domain_key ?? undefined}>
            <div className="ahead-head">
              <span className="ahead-title">
                <i className="domain-dot" aria-hidden />
                {g.title}
              </span>
              <span className={`ahead-verdict ${v.cls}`}>{v.text}</span>
            </div>
            <div className="ahead-track">
              <span
                className="ahead-fill"
                style={{ width: `${Math.max(0, Math.min(100, g.progress))}%` }}
              />
              {/* 刻线本身不说话，具体数字放到底下一行，免得压到标题或按钮 */}
              <span className="ahead-marker" style={{ left: `${marker}%` }} />
            </div>
            <div className="ahead-foot">
              <span className="muted num">进度 {g.progress}%</span>
              <span className="muted">
                <span title="时间进度：这一期已经过去的比例">时间 {g.time_pct}%</span>
                {" · "}
                {g.left_days >= 0 ? (
                  <>还剩 {g.left_days} 天</>
                ) : (
                  <span className="text-danger">已过期 {Math.abs(g.left_days)} 天</span>
                )}
              </span>
            </div>
          </li>
        );
      })}
    </ul>
  );
}
