import { ReviewCard } from "../../lib/ipc";
import { Button } from "../ui/Button";
import { DueBadge } from "./DueBadge";

interface Props {
  card: ReviewCard;
  grading: boolean;
  onGrade: (quality: number) => void;
}

const GRADES: { label: string; quality: number; hint: string }[] = [
  { label: "忘记", quality: 0, hint: "明天重来" },
  { label: "困难", quality: 2, hint: "明天重来" },
  { label: "良好", quality: 4, hint: "间隔递增" },
  { label: "简单", quality: 5, hint: "间隔大跨步" },
];

/** 复习队列卡片：四档操作，点击即禁用防重复提交。 */
export function ReviewQueueCard({ card, grading, onGrade }: Props) {
  return (
    <div className="card animate-enter section-stack">
      <div className="page-header">
        <div>
          <h3>{card.source_ref}</h3>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            来源：{card.source_type} · 已复习 <span className="num">{card.reps}</span> 次
          </span>
        </div>
        <DueBadge dueDate={card.due_date} />
      </div>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(4, 1fr)",
          gap: "var(--space-2)",
        }}
      >
        {GRADES.map((g) => (
          <Button
            key={g.quality}
            variant={g.quality >= 4 ? "primary" : g.quality <= 1 ? "danger" : "default"}
            disabled={grading}
            onClick={() => onGrade(g.quality)}
            aria-label={`${g.label}，${g.hint}`}
          >
            {g.label}
          </Button>
        ))}
      </div>
    </div>
  );
}
