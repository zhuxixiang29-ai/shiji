import { PathNextAction } from "../../lib/ipc";
import { todayStr } from "./DueBadge";

/** 项目下一步卡片：显示每个进行中项目的下一个未完成里程碑。 */
export function NextActionCard({ item }: { item: PathNextAction }) {
  const ms = item.milestone;
  const overdue = ms?.due_date && ms.due_date < todayStr();
  return (
    <div className="card">
      <div className="page-header">
        <h3>{item.path.title}</h3>
        <span className="badge muted">{item.path.kind === "stage" ? "阶段" : "项目"}</span>
      </div>
      {ms ? (
        <div style={{ marginTop: "var(--space-2)" }}>
          <div>
            下一步：{ms.next_action ?? ms.title}
            {overdue && (
              <span className="badge text-danger" style={{ marginLeft: "var(--space-2)" }}>
                已逾期
              </span>
            )}
          </div>
          {ms.due_date && (
            <div className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              截止 <span className="num">{ms.due_date}</span>
            </div>
          )}
        </div>
      ) : (
        <p className="muted" style={{ marginTop: "var(--space-2)" }}>
          所有里程碑已完成
        </p>
      )}
    </div>
  );
}
