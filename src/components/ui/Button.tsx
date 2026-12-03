import {
  ButtonHTMLAttributes,
  PointerEvent as ReactPointerEvent,
  ReactNode,
  useRef,
} from "react";

type Variant = "default" | "primary" | "danger" | "ghost";

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  children: ReactNode;
}

const prefersReduced = () =>
  typeof window !== "undefined" &&
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const clamp = (v: number, min: number, max: number) => Math.min(max, Math.max(min, v));

/** 从落点扩散一圈涟漪：纯 DOM 插入，扩散交给 CSS transform。 */
function spawnRipple(el: HTMLButtonElement, clientX: number, clientY: number) {
  if (prefersReduced()) return;
  const rect = el.getBoundingClientRect();
  const dot = document.createElement("span");
  dot.className = "ripple-dot";
  dot.style.left = `${clientX - rect.left}px`;
  dot.style.top = `${clientY - rect.top}px`;
  el.appendChild(dot);
  window.setTimeout(() => dot.remove(), 620);
}

/** 全应用唯一按钮样式。文案约定：动词 + 宾语。磁吸位移 ≤4px，指针进入按钮后生效。 */
export function Button({
  variant = "default",
  className = "",
  onPointerMove,
  onPointerLeave,
  onPointerDown,
  ...rest
}: Props) {
  const ref = useRef<HTMLButtonElement>(null);
  const cls = variant === "default" ? "btn" : `btn btn-${variant}`;

  const handleMove = (e: ReactPointerEvent<HTMLButtonElement>) => {
    onPointerMove?.(e);
    const el = ref.current;
    if (!el || el.disabled || prefersReduced()) return;
    const rect = el.getBoundingClientRect();
    const dx = e.clientX - (rect.left + rect.width / 2);
    const dy = e.clientY - (rect.top + rect.height / 2);
    el.style.transform = `translate(${clamp(dx * 0.1, -4, 4)}px, ${clamp(dy * 0.14, -3, 3)}px)`;
  };

  const handleLeave = (e: ReactPointerEvent<HTMLButtonElement>) => {
    onPointerLeave?.(e);
    if (ref.current) ref.current.style.transform = "";
  };

  const handleDown = (e: ReactPointerEvent<HTMLButtonElement>) => {
    onPointerDown?.(e);
    if (ref.current && !ref.current.disabled) {
      spawnRipple(ref.current, e.clientX, e.clientY);
    }
  };

  return (
    <button
      ref={ref}
      className={`${cls} ${className}`.trim()}
      onPointerMove={handleMove}
      onPointerLeave={handleLeave}
      onPointerDown={handleDown}
      {...rest}
    />
  );
}
