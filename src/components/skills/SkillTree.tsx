import { Skill } from "../../lib/ipc";
import { SkillTreeNode } from "./SkillTreeNode";

interface Props {
  skills: Skill[];
  collapsed: Set<number>;
  selectedId: number | null;
  activeGroup: string | null;
  onToggle: (id: number) => void;
  onSelect: (id: number) => void;
  onAddChild: (id: number) => void;
}

/** 技能树：根节点为 parent_id 为空的节点，子节点递归展开。 */
export function SkillTree({ skills, ...rest }: Props) {
  const roots = skills.filter((s) => s.parent_id === null);
  return (
    <ul
      className="section-stack"
      style={{ gap: "var(--space-2)" }}
      role="tree"
      aria-label="技能树"
    >
      {roots.map((s) => (
        <SkillTreeNode key={s.id} skill={s} all={skills} {...rest} />
      ))}
    </ul>
  );
}
