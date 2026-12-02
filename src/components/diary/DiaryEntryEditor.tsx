import { useCallback, useEffect, useRef, useState } from "react";
import { Button } from "../ui/Button";
import { diaryUpdate, Diary } from "../../lib/ipc";

const AUTOSAVE_MS = 800;

type SaveStatus = "idle" | "saving" | "saved" | "error";

const STATUS_LABEL: Record<SaveStatus, string> = {
  idle: "有未保存内容",
  saving: "保存中…",
  saved: "已保存到本机",
  error: "保存失败",
};

interface Props {
  entry: Diary;
  tag: string;
  onDelete: () => void;
}

/** 单条日记编辑：按条目独立防抖自动保存。 */
export function DiaryEntryEditor({ entry, tag, onDelete }: Props) {
  const [content, setContent] = useState(entry.content);
  const [status, setStatus] = useState<SaveStatus>("saved");
  const [error, setError] = useState<string | null>(null);
  const dirtyRef = useRef(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const tagsRef = useRef([tag]);
  const contentRef = useRef(entry.content);

  const enqueueSave = useCallback((text: string) => {
    queueRef.current = queueRef.current
      .catch(() => {})
      .then(async () => {
        setStatus("saving");
        try {
          await diaryUpdate(entry.id, text, tagsRef.current);
          setStatus("saved");
          setError(null);
        } catch (e) {
          setStatus("error");
          setError(String(e));
        }
      });
  }, [entry.id]);

  useEffect(() => {
    return () => {
      if (timerRef.current) {
        clearTimeout(timerRef.current);
        timerRef.current = null;
        if (dirtyRef.current) void diaryUpdate(entry.id, contentRef.current, tagsRef.current);
      }
    };
  }, [entry.id]);

  const onChange = (text: string) => {
    setContent(text);
    contentRef.current = text;
    dirtyRef.current = true;
    setStatus("idle");
    if (timerRef.current) clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => {
      timerRef.current = null;
      dirtyRef.current = false;
      enqueueSave(text);
    }, AUTOSAVE_MS);
  };

  return (
    <div className="card" style={{ marginBottom: "var(--space-3)" }}>
      <div className="page-header">
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          {entry.updated_at.slice(0, 16).replace("T", " ")}
        </span>
        <Button variant="ghost" onClick={onDelete}>
          删除条目
        </Button>
      </div>
      {error && (
        <p className="text-danger" style={{ marginTop: "var(--space-2)" }}>
          {error}；内容已保留在页面上。
        </p>
      )}
      <textarea
        className="textarea"
        rows={6}
        value={content}
        onChange={(e) => onChange(e.target.value)}
        placeholder="写下一条记录，支持分段与换行…"
        aria-label={`${tag}日记条目`}
        style={{ width: "100%", marginTop: "var(--space-3)" }}
      />
      <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
        {STATUS_LABEL[status]}
      </p>
    </div>
  );
}
