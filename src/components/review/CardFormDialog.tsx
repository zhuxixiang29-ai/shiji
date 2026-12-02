import { useEffect, useState } from "react";
import { Dialog } from "../ui/Dialog";
import { Button } from "../ui/Button";
import { ReviewCard } from "../../lib/ipc";

export const CARD_TAGS = ["学习", "工作", "生活"];

export interface CardFormValue {
  front: string;
  back: string;
  tags: string[];
  source_type: string;
  source_ref: string;
}

interface Props {
  open: boolean;
  initial?: ReviewCard | null;
  busy?: boolean;
  onClose: () => void;
  onSubmit: (value: CardFormValue) => void;
}

const SOURCES = [
  { value: "manual", label: "手动" },
  { value: "note", label: "笔记" },
  { value: "milestone", label: "里程碑" },
];

/** 新建 / 编辑卡片：正面必填，其余可选。 */
export function CardFormDialog({ open, initial, busy, onClose, onSubmit }: Props) {
  const [front, setFront] = useState("");
  const [back, setBack] = useState("");
  const [tags, setTags] = useState<string[]>([]);
  const [sourceType, setSourceType] = useState("manual");
  const [sourceRef, setSourceRef] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setFront(initial?.front ?? "");
    setBack(initial?.back ?? "");
    setTags(initial?.tags ?? []);
    setSourceType(initial?.source_type ?? "manual");
    setSourceRef(initial?.source_type && initial.source_type !== "manual" ? initial.source_ref : "");
    setError(null);
  }, [open, initial]);

  const toggleTag = (tag: string) =>
    setTags((prev) => (prev.includes(tag) ? prev.filter((t) => t !== tag) : [...prev, tag]));

  const submit = () => {
    if (!front.trim()) {
      setError("卡片正面不能为空");
      return;
    }
    onSubmit({
      front: front.trim(),
      back: back.trim(),
      tags,
      source_type: sourceType,
      source_ref: sourceRef.trim(),
    });
  };

  return (
    <Dialog
      open={open}
      title={initial ? "编辑卡片" : "新建卡片"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            取消编辑
          </Button>
          <Button variant="primary" onClick={submit} disabled={busy}>
            {initial ? "保存修改" : "创建卡片"}
          </Button>
        </>
      }
    >
      <div className="section-stack">
        <label>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            正面（问题 / 提示）
          </span>
          <textarea
            className="textarea"
            rows={2}
            value={front}
            onChange={(e) => setFront(e.target.value)}
            placeholder="例：SM-2 的 interval 在第二次通过时是多少？"
            style={{ marginTop: "var(--space-1)" }}
          />
        </label>
        <label>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            背面（答案，可留空）
          </span>
          <textarea
            className="textarea"
            rows={3}
            value={back}
            onChange={(e) => setBack(e.target.value)}
            placeholder="例：3 天"
            style={{ marginTop: "var(--space-1)" }}
          />
        </label>
        <div>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            标签
          </span>
          <div style={{ display: "flex", gap: "var(--space-2)", marginTop: "var(--space-2)" }}>
            {CARD_TAGS.map((tag) => (
              <button
                key={tag}
                type="button"
                className={tags.includes(tag) ? "btn btn-primary" : "btn"}
                onClick={() => toggleTag(tag)}
                aria-pressed={tags.includes(tag)}
              >
                {tag}
              </button>
            ))}
          </div>
        </div>
        <label>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            来源
          </span>
          <select
            className="select"
            value={sourceType}
            onChange={(e) => setSourceType(e.target.value)}
            style={{ marginTop: "var(--space-1)" }}
          >
            {SOURCES.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>
        </label>
        {sourceType !== "manual" && (
          <label>
            <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
              关联引用（笔记路径或里程碑名）
            </span>
            <input
              className="input"
              value={sourceRef}
              onChange={(e) => setSourceRef(e.target.value)}
              placeholder="例：学习/Rust/所有权.md"
              style={{ marginTop: "var(--space-1)" }}
            />
          </label>
        )}
        {error && <p className="text-danger">{error}</p>}
      </div>
    </Dialog>
  );
}
