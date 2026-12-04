import { useEffect, useRef, useState } from "react";

const prefersReduced = () =>
  typeof window !== "undefined" &&
  window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * 数字滚动：从 0 缓动到目标值，默认 600ms。
 * 目标值变化时从当前显示值继续滚，不跳回 0；系统开了「减少动态效果」则直接落值。
 */
export function useCountUp(target: number, duration = 600): number {
  const [shown, setShown] = useState(0);
  const from = useRef(0);
  // 目标是 0.5 这种小数时保留一位，别滚成整数后看不出区别
  const places = Number.isInteger(target) ? 0 : 1;
  const round = (v: number) => Math.round(v * 10 ** places) / 10 ** places;

  useEffect(() => {
    if (prefersReduced()) {
      from.current = target;
      setShown(round(target));
      return;
    }
    const begin = from.current;
    const start = performance.now();
    let raf = 0;

    const step = (t: number) => {
      const p = Math.min(1, (t - start) / duration);
      const eased = 1 - Math.pow(1 - p, 3);
      setShown(round(begin + (target - begin) * eased));
      if (p < 1) {
        raf = requestAnimationFrame(step);
      } else {
        from.current = target;
      }
    };

    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target, duration]);

  return shown;
}
