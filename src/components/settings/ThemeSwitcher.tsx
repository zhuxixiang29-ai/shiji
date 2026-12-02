import { useThemeStore, ThemeMode } from "../../theme/useTheme";

const OPTIONS: { value: ThemeMode; label: string }[] = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "浅色" },
  { value: "dark", label: "深色" },
];

/** 主题三态切换：即时生效，重启保持。 */
export function ThemeSwitcher() {
  const mode = useThemeStore((s) => s.mode);
  const setMode = useThemeStore((s) => s.setMode);
  return (
    <div
      role="radiogroup"
      aria-label="主题模式"
      style={{ display: "flex", gap: "var(--space-2)" }}
    >
      {OPTIONS.map((o) => (
        <button
          key={o.value}
          role="radio"
          aria-checked={mode === o.value}
          className={mode === o.value ? "btn btn-primary" : "btn"}
          onClick={() => setMode(o.value)}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
