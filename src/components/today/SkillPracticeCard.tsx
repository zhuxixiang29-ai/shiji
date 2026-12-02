import { Skill } from "../../lib/ipc";

/** 技能练习卡片：展示等级最低、值得打磨的技能（level ≤ 2）。 */
export function SkillPracticeCard({ skill }: { skill: Skill }) {
  return (
    <div className="card">
      <div className="page-header">
        <h3>{skill.name}</h3>
        <span className="badge text-accent">
          Lv<span className="num">{skill.level}</span>
        </span>
      </div>
      {skill.radar_group && (
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          分组：{skill.radar_group}
        </p>
      )}
    </div>
  );
}
