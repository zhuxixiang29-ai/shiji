import { ButtonHTMLAttributes, ReactNode } from "react";

type Variant = "default" | "primary" | "danger" | "ghost";

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  children: ReactNode;
}

/** 全应用唯一按钮样式。文案约定：动词 + 宾语。 */
export function Button({ variant = "default", className = "", ...rest }: Props) {
  const cls =
    variant === "default"
      ? "btn"
      : `btn btn-${variant}`;
  return <button className={`${cls} ${className}`.trim()} {...rest} />;
}
