import { useCallback, useEffect, useRef, useState } from "react";
import { Sparkles } from "lucide-react";
import { Button } from "../ui/Button";
import { AiOutput } from "../ai/AiOutput";
import { useAiReady, useAiRun } from "../ai/useAiRun";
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

/** 单条日记编辑：按条目独立防抖自动保存；可选「AI 总结」，结果为预览后追加。 */
export function DiaryEntryEditor({ entry, tag, onDelete }: Props) {
  const [content, setContent] = useState(entry.content);
  const [status, setStatus] = useState<SaveStatus>("saved");
  const [error, setError] = useState<string | null>(null);
  const dirtyRef = useRef(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const tagsRef = useRef([tag]);
  const contentRef = useRef(entry.content);
  const aiReady = useAiReady();
  const ai = useAiRun();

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

  // 只有内容够长才值得总结，太短会让模型复读原文
  const canSummarize = content.trim().length >= 30;

  const summarize = () => {
    if (!canSummarize || ai.busy) return;
    void ai.run("summarize", { text: content });
  };

  const adopt = () => {
    const block = `\n\n【小结】\n${ai.text.trim()}`;
    if (!ai.text.trim() || content.includes("【小结】")) return;
    onChange(`${content.trimEnd()}${block}`);
    ai.reset();
  };

  return (
    <div className="card" style={{ marginBottom: "var(--space-3)" }}>
      <div className="page-header">
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          {entry.updated_at.slice(0, 16).replace("T", " ")}
        </span>
        <div style={{ display: "flex", gap: "var(--space-2)" }}>
          {aiReady && (
            <Button
              variant="ghost"
              onClick={summarize}
              disabled={!canSummarize || ai.busy}
              title={canSummarize ? "把这条日记压成三行小结" : "写满 30 字后可总结"}
            >
              <Sparkles size={16} aria-hidden />
              总结这条
            </Button>
          )}
          <Button variant="ghost" onClick={onDelete}>
            删除条目
          </Button>
        </div>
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

      <AiOutput
        busy={ai.busy}
        text={ai.text}
        error={ai.error}
        truncated={ai.truncated}
        onCancel={ai.cancel}
        hint={undefined}
        actions={
          <>
            <Button variant="primary" onClick={adopt} disabled={content.includes("【小结】")}>
              追加到这条日记
            </Button>
            <Button variant="ghost" onClick={ai.reset}>
              丢弃小结
            </Button>
          </>
        }
      />
      {ai.text && content.includes("【小结】") && (
        <p className="muted" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          这条日记已有小结，先删掉旧的再追加
        </p>
      )}
    </div>
  );
}
