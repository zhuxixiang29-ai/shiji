import { useCallback, useEffect, useRef, useState } from "react";
import { AiKind, aiCancel, aiStream, loadAiConfig } from "../../lib/ai";

/** 读取 AI 是否可用（开启 + 存了 Key）。null 表示还在加载。 */
export function useAiReady(): boolean | null {
  const [ready, setReady] = useState<boolean | null>(null);
  useEffect(() => {
    loadAiConfig()
      .then((c) => setReady(c.enabled && c.has_key))
      .catch(() => setReady(false));
  }, []);
  return ready;
}

interface RunArgs {
  text?: string;
  question?: string;
  context?: string;
}

/** 一次流式请求的状态机：输出边到边显示，可随时取消。 */
export function useAiRun() {
  const [busy, setBusy] = useState(false);
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [truncated, setTruncated] = useState(false);
  const [requestId, setRequestId] = useState<number | null>(null);
  const idRef = useRef<number | null>(null);

  const run = useCallback(async (kind: AiKind, args: RunArgs) => {
    setBusy(true);
    setError(null);
    setText("");
    setTruncated(false);
    try {
      const result = await aiStream(
        kind,
        args,
        (chunk) => setText((prev) => prev + chunk),
        (id) => {
          idRef.current = id;
          setRequestId(id);
        }
      );
      setText(result.text);
      setTruncated(result.truncated);
      return result.text;
    } catch (e) {
      setError(String(e));
      return "";
    } finally {
      setBusy(false);
      setRequestId(null);
      idRef.current = null;
    }
  }, []);

  const cancel = useCallback(() => {
    const id = idRef.current;
    if (id !== null) void aiCancel(id);
  }, []);

  const reset = useCallback(() => {
    setText("");
    setError(null);
    setTruncated(false);
  }, []);

  return { busy, text, error, truncated, requestId, run, cancel, reset, setText };
}
