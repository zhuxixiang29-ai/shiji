import { ReactNode } from "react";

interface Props {
  title: string;
  description?: string;
  action?: ReactNode;
}

/** 空态引导：无数据时给出一句说明 + 一个动作。 */
export function EmptyState({ title, description, action }: Props) {
  return (
    <div className="card" style={{ textAlign: "center" }} role="status">
      <h3>{title}</h3>
      {description && (
        <p className="muted" style={{ marginTop: "var(--space-2)" }}>
          {description}
        </p>
      )}
      {action && <div style={{ marginTop: "var(--space-4)" }}>{action}</div>}
    </div>
  );
}
