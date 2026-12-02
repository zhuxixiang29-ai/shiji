import { Milestone } from "../../lib/ipc";
import { Button } from "../ui/Button";
import { todayStr } from "../today/DueBadge";

interface Props {
  item: Milestone;
  onToggle: (id: number, done: boolean) => void;
  onDelete: (id: number) => void;
}

/** 里程碑时间线节点：done / undue / overdue 三态。 */
export function MilestoneItem({ item, onToggle, onDelete }: Props) {
  const overdue = !item.done && item.due_date && item.due_date < todayStr();
  return (
    <li
      style={{
        display: "flex",
        alignItems: "flex-start",
        gap: "var(--space-3)",
        paddingLeft: "var(--space-4)",
        borderLeft: "2px solid var(--color-border-default)",
        listStyle: "none",
      }}
    >
      <input
        type="checkbox"
        checked={item.done}
        onChange={(e) => onToggle(item.id, e.target.checked)}
        aria-label={`完成里程碑 ${item.title}`}
        style={{ marginTop: "var(--space-2)", accentColor: "var(--color-accent)" }}
      />
      <div style={{ flex: 1 }}>
        <div className="page-header">
          <span
            style={{
              textDecoration: item.done ? "line-through" : undefined,
              color: item.done ? "var(--color-text-muted)" : undefined,
            }}
          >
            {item.title}
          </span>
          {overdue && <span className="badge text-danger">已逾期</span>}
        </div>
        {item.next_action && (
          <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            下一步：{item.next_action}
          </p>
        )}
        {item.due_date && (
          <p className="muted num" style={{ fontSize: "var(--font-size-sm)" }}>
            截止 {item.due_date}
          </p>
        )}
      </div>
      <Button
        variant="ghost"
        onClick={() => onDelete(item.id)}
        aria-label={`删除里程碑 ${item.title}`}
      >
        删除里程碑
      </Button>
    </li>
  );
}
