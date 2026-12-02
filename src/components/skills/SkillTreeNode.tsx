import { ChevronDown, ChevronRight, Plus } from "lucide-react";
import { Skill } from "../../lib/ipc";

interface Props {
  skill: Skill;
  all: Skill[];
  collapsed: Set<number>;
  selectedId: number | null;
  activeGroup: string | null;
  onToggle: (id: number) => void;
  onSelect: (id: number) => void;
  onAddChild: (id: number) => void;
  depth?: number;
}

/** 技能树节点：collapsed / expanded / selected 三态，递归渲染子树。 */
export function SkillTreeNode({
  skill,
  all,
  collapsed,
  selectedId,
  activeGroup,
  onToggle,
  onSelect,
  onAddChild,
  depth = 0,
}: Props) {
  const children = all.filter((s) => s.parent_id === skill.id);
  const isCollapsed = collapsed.has(skill.id);
  const selected = selectedId === skill.id;
  const inGroup = activeGroup === null || skill.radar_group === activeGroup;
  return (
    <li style={{ listStyle: "none", opacity: inGroup ? 1 : 0.45 }}>
      <div
        className="card card-interactive"
        onClick={() => onSelect(skill.id)}
        style={{
          padding: "var(--space-2) var(--space-3)",
          outline: selected ? "2px solid var(--color-accent)" : undefined,
          display: "flex",
          alignItems: "center",
          gap: "var(--space-2)",
        }}
      >
        {children.length > 0 ? (
          <button
            className="btn btn-ghost"
            style={{ padding: 0, border: 0, boxShadow: "none" }}
            aria-label={isCollapsed ? "展开子技能" : "折叠子技能"}
            onClick={(e) => {
              e.stopPropagation();
              onToggle(skill.id);
            }}
          >
            {isCollapsed ? <ChevronRight size={16} /> : <ChevronDown size={16} />}
          </button>
        ) : (
          <span style={{ width: 16 }} />
        )}
        <span style={{ flex: 1 }}>{skill.name}</span>
        <span className="badge text-accent">
          Lv<span className="num">{skill.level}</span>
        </span>
        <button
          className="btn btn-ghost"
          onClick={(e) => {
            e.stopPropagation();
            onAddChild(skill.id);
          }}
          aria-label={`在 ${skill.name} 下添加子技能`}
        >
          <Plus size={14} aria-hidden />
          添加子技能
        </button>
      </div>
      {!isCollapsed && children.length > 0 && (
        <ul
          style={{
            marginLeft: "var(--space-5)",
            marginTop: "var(--space-2)",
            display: "flex",
            flexDirection: "column",
            gap: "var(--space-2)",
          }}
        >
          {children.map((c) => (
            <SkillTreeNode
              key={c.id}
              skill={c}
              all={all}
              collapsed={collapsed}
              selectedId={selectedId}
              activeGroup={activeGroup}
              onToggle={onToggle}
              onSelect={onSelect}
              onAddChild={onAddChild}
              depth={depth + 1}
            />
          ))}
        </ul>
      )}
    </li>
  );
}
