import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { diaryGet, diarySave } from "../lib/ipc";
import { prettyDate, shiftDate, toDateString } from "../lib/date";

const TAGS = ["学习", "工作", "生活"];
const AUTOSAVE_MS = 800;

type SaveStatus = "loading" | "idle" | "saving" | "saved" | "error";

const STATUS_LABEL: Record<SaveStatus, string> = {
  loading: "读取中…",
  idle: "有未保存内容",
  saving: "保存中…",
  saved: "已保存到本机",
  error: "保存失败",
};

/** 日记编辑页：一天一篇，纯文本分段，停止输入后自动保存。 */
export default function DiaryPage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const queryDate = searchParams.get("date");
  const [date, setDate] = useState(() =>
    queryDate && /^\d{4}-\d{2}-\d{2}$/.test(queryDate) ? queryDate : toDateString(new Date()),
  );
  const [content, setContent] = useState("");
  const [tags, setTags] = useState<string[]>([]);
  const [status, setStatus] = useState<SaveStatus>("loading");
  const [error, setError] = useState<string | null>(null);

  const dirtyRef = useRef(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queueRef = useRef<Promise<void>>(Promise.resolve());
  const dateRef = useRef(date);
  const contentRef = useRef(content);
  const tagsRef = useRef(tags);

  useEffect(() => {
    dateRef.current = date;
  }, [date]);

  useEffect(() => {
    if (queryDate && /^\d{4}-\d{2}-\d{2}$/.test(queryDate) && queryDate !== dateRef.current) {
      setDate(queryDate);
    }
  }, [queryDate]);

  // 同一日期的保存串行执行，避免防抖与切日期时产生并发覆盖。
  const enqueueSave = useCallback((targetDate: string, text: string, nextTags: string[]) => {
    queueRef.current = queueRef.current
      .catch(() => {})
      .then(async () => {
        setStatus("saving");
        try {
          await diarySave(targetDate, text, nextTags);
          if (targetDate === dateRef.current) {
            setStatus("saved");
            setError(null);
          }
        } catch (e) {
          if (targetDate === dateRef.current) {
            setStatus("error");
            setError(String(e));
          }
        }
      });
    return queueRef.current;
  }, []);

  const scheduleSave = useCallback(
    (targetDate: string, text: string, nextTags: string[]) => {
      dirtyRef.current = true;
      setStatus("idle");
      if (timerRef.current) clearTimeout(timerRef.current);
      timerRef.current = setTimeout(() => {
        timerRef.current = null;
        dirtyRef.current = false;
        void enqueueSave(targetDate, text, nextTags);
      }, AUTOSAVE_MS);
    },
    [enqueueSave],
  );

  const loadDate = useCallback(async (target: string) => {
    setStatus("loading");
    setError(null);
    try {
      const doc = await diaryGet(target);
      setContent(doc?.content ?? "");
      contentRef.current = doc?.content ?? "";
      setTags(doc?.tags ?? []);
      tagsRef.current = doc?.tags ?? [];
      setStatus(doc ? "saved" : "idle");
    } catch (e) {
      setContent("");
      contentRef.current = "";
      setTags([]);
      tagsRef.current = [];
      setStatus("error");
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    void loadDate(date);
    return () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, [date, loadDate]);

  const switchDate = async (delta: number | "today") => {
    if (timerRef.current) {
      clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (dirtyRef.current) {
      await enqueueSave(dateRef.current, contentRef.current, tagsRef.current);
      dirtyRef.current = false;
    }
    const next = delta === "today" ? toDateString(new Date()) : shiftDate(dateRef.current, delta);
    setDate(next);
  };

  const onContentChange = (text: string) => {
    setContent(text);
    contentRef.current = text;
    scheduleSave(dateRef.current, text, tagsRef.current);
  };

  const toggleTag = (tag: string) => {
    const next = tagsRef.current.includes(tag)
      ? tagsRef.current.filter((t) => t !== tag)
      : [...tagsRef.current, tag];
    setTags(next);
    tagsRef.current = next;
    scheduleSave(dateRef.current, contentRef.current, next);
  };

  return (
    <div className="page">
      <header className="page-header">
        <h2 className="riso-title">日记</h2>
        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
          <span className="muted">{prettyDate(date)}</span>
          <Button variant="ghost" onClick={() => navigate("/history")}>
            查看历史日记
          </Button>
        </div>
      </header>

      <Card>
        <div className="page-header">
          <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
            <Button variant="ghost" onClick={() => void switchDate(-1)}>
              上一天
            </Button>
            <Button variant="ghost" onClick={() => void switchDate("today")}>
              回到今天
            </Button>
            <Button variant="ghost" onClick={() => void switchDate(1)}>
              下一天
            </Button>
          </div>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            {STATUS_LABEL[status]}
          </span>
        </div>

        <p className="muted" style={{ marginTop: "var(--space-3)", fontSize: "var(--font-size-sm)" }}>
          标签可选，用来区分学习 / 工作 / 生活。内容只保存在本机，按日期归档。
        </p>
        <div
          style={{
            display: "flex",
            gap: "var(--space-2)",
            flexWrap: "wrap",
            marginTop: "var(--space-2)",
          }}
        >
          {TAGS.map((tag) => (
            <Button
              key={tag}
              variant={tags.includes(tag) ? "primary" : "ghost"}
              onClick={() => toggleTag(tag)}
              aria-pressed={tags.includes(tag)}
            >
              {tag}
            </Button>
          ))}
        </div>

        {error && (
          <p className="text-danger" style={{ marginTop: "var(--space-3)" }}>
            {error}；内容已保留在页面上，可继续编辑。
          </p>
        )}

        <div style={{ marginTop: "var(--space-4)" }}>
          {status === "loading" ? (
            <LoadingSkeleton rows={6} />
          ) : (
            <textarea
              className="textarea"
              rows={16}
              value={content}
              onChange={(e) => onContentChange(e.target.value)}
              placeholder="写下今天的记录，支持分段与换行…"
              aria-label="日记正文"
              style={{ width: "100%" }}
            />
          )}
        </div>
      </Card>
    </div>
  );
}
