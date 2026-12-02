import { Path } from "../../lib/ipc";
import { Card } from "../ui/Card";

const TYPE_LABEL: Record<string, string> = {
  course: "课程",
  book: "书籍",
  project: "项目",
};

interface Props {
  paths: Path[];
  selectedId: number | null;
  onSelect: (id: number) => void;
}

/** 左侧路径列表。 */
export function PathList({ paths, selectedId, onSelect }: Props) {
  return (
    <div className="section-stack" role="list" aria-label="路径列表">
      {paths.map((p) => (
        <Card
          key={p.id}
          interactive
          role="listitem"
          onClick={() => onSelect(p.id)}
          style={
            selectedId === p.id
              ? { outline: "2px solid var(--color-accent)" }
              : undefined
          }
        >
          <div className="page-header">
            <h3 style={{ fontSize: "var(--font-size-lg)" }}>{p.title}</h3>
            <span className="badge muted">{TYPE_LABEL[p.type] ?? p.type}</span>
          </div>
          {p.target_date && (
            <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
              目标 <span className="num">{p.target_date}</span>
            </p>
          )}
        </Card>
      ))}
    </div>
  );
}
