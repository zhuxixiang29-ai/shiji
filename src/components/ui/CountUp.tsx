import { useCountUp } from "../../lib/useCountUp";

/** 指标数字：滚动到目标值。省略 suffix 时就只渲染数字。 */
export function CountUp({ value, suffix = "" }: { value: number; suffix?: string }) {
  const shown = useCountUp(value);
  return (
    <>
      {shown}
      {suffix}
    </>
  );
}
