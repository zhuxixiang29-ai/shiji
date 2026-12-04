import { ReviewCard } from "../../lib/ipc";
import { RatingButtons } from "../review/RatingButtons";
import { DueBadge } from "./DueBadge";

interface Props {
  card: ReviewCard;
  grading: boolean;
  onGrade: (quality: number) => void;
}

/** 复习队列卡片：四档操作复用 RatingButtons，两个入口的按钮不会长歪。 */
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
      <RatingButtons disabled={grading} onGrade={onGrade} />
    </div>
  );
}
