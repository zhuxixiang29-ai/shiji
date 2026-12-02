import { Milestone } from "../../lib/ipc";
import { MilestoneItem } from "./MilestoneItem";

interface Props {
  milestones: Milestone[];
  onToggle: (id: number, done: boolean) => void;
  onDelete: (id: number) => void;
}

/** 里程碑时间线（按 ord 顺序）。 */
export function MilestoneTimeline({ milestones, onToggle, onDelete }: Props) {
  return (
    <ol className="section-stack" style={{ gap: "var(--space-3)" }} aria-label="里程碑时间线">
      {milestones.map((m) => (
        <MilestoneItem key={m.id} item={m} onToggle={onToggle} onDelete={onDelete} />
      ))}
    </ol>
  );
}
