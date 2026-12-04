import { useEffect, useState } from "react";
import { Link2 } from "lucide-react";
import { noteLinks, NoteLink } from "../../lib/ipc";
import { EmptyState } from "../ui/EmptyState";

const ENTITY_LABEL: Record<string, string> = {
  skill: "技能",
  path: "路径",
  review_card: "复习卡",
};

/** 关联展示：列出平台维护的笔记指针，正文始终留在 vault。 */
export function NoteLinkList() {
  const [links, setLinks] = useState<NoteLink[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    noteLinks()
      .then(setLinks)
      .catch((e) => setError(String(e)));
  }, []);

  if (error) {
    return <p className="text-danger">关联列表读取失败：{error}</p>;
  }

  if (links.length === 0) {
    return (
      <EmptyState
        title="暂无关联笔记"
        description="带 skill / path / pg_id 的笔记会出现在这里，对应到技能、路径或复习卡。想浏览全部笔记，去左侧「笔记」页"
      />
    );
  }

  return (
    <div className="section-stack">
      {links.map((link) => (
        <div key={link.id} className="card">
          <div className="page-header">
            <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
              <Link2 size={16} aria-hidden />
              <h3>{link.vault_rel_path}</h3>
            </div>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              {ENTITY_LABEL[link.entity_type] ?? link.entity_type} · #{link.entity_id}
            </span>
          </div>
          <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
            hash <span className="num">{link.hash.slice(0, 12)}</span> · 更新于{" "}
            <span className="num">{link.updated_at.slice(0, 19).replace("T", " ")}</span>
          </p>
        </div>
      ))}
    </div>
  );
}
