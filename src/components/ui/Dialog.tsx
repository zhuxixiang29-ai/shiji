import { ReactNode, useEffect, useRef } from "react";
import { Button } from "./Button";

interface Props {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}

/** 模态对话框：Esc 关闭，焦点回收。 */
export function Dialog({ open, title, onClose, children, footer }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  // onClose 每次渲染都是新函数，放进依赖会让下面的 effect 每帧重跑，
  // 每次都把焦点抢回面板——输入框于是每打一个字就失焦，输入法也无法组词。
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeRef.current();
    };
    document.addEventListener("keydown", onKey);
    // 只在打开时收一次焦点；焦点已在面板内部（用户正在输入）就不要动它
    const panel = ref.current;
    if (panel && !panel.contains(document.activeElement)) panel.focus();
    return () => document.removeEventListener("keydown", onKey);
  }, [open]);

  if (!open) return null;
  return (
    <div
      className="dialog-backdrop"
      onClick={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        className="card dialog-panel"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        tabIndex={-1}
        onKeyDown={(e) => {
          // 面板本身可聚焦，焦点在它上面时退格会被 WebKit 当成「后退」
          const t = e.target as HTMLElement;
          const editing =
            t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable;
          if (e.key === "Backspace" && !editing) e.preventDefault();
        }}
      >
        <div className="page-header">
          <h3>{title}</h3>
          <Button variant="ghost" onClick={onClose} aria-label="关闭对话框">
            关闭
          </Button>
        </div>
        <div style={{ marginTop: "var(--space-4)" }}>{children}</div>
        {footer && (
          <div
            style={{
              marginTop: "var(--space-5)",
              display: "flex",
              justifyContent: "flex-end",
              gap: "var(--space-3)",
            }}
          >
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}
