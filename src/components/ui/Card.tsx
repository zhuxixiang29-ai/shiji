import { HTMLAttributes, ReactNode } from "react";

interface Props extends HTMLAttributes<HTMLDivElement> {
  interactive?: boolean;
  children: ReactNode;
}

/** 全应用唯一卡片样式。interactive 时有 hover 抬升反馈。 */
export function Card({ interactive = false, className = "", ...rest }: Props) {
  const cls = interactive ? "card card-interactive" : "card";
  return <div className={`${cls} ${className}`.trim()} {...rest} />;
}
