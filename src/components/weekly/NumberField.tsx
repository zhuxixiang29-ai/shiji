import { useEffect, useState } from "react";

interface Props {
  value: number;
  label: string;
  disabled?: boolean;
  onCommit: (value: number) => void;
}

/**
 * 非负整数字段：草稿态输入。
 *
 * 直接用受控数字框会出现「删不掉、输不进」的老问题——清空瞬间被回落成 0，
 * 光标又跳回末尾。这里允许空串，失焦或回车才算数，空串按 0 收下（模板要求「没数据填 0」）。
 */
export function NumberField({ value, label, disabled, onCommit }: Props) {
  const [draft, setDraft] = useState(() => String(value));

  useEffect(() => {
    setDraft(String(value));
  }, [value]);

  const commit = () => {
    const trimmed = draft.trim();
    if (trimmed === "") {
      setDraft("0");
      if (value !== 0) onCommit(0);
      return;
    }
    const n = Number(trimmed);
    if (!Number.isFinite(n) || n < 0) {
      setDraft(String(value));
      return;
    }
    const next = Math.floor(n);
    setDraft(String(next));
    if (next !== value) onCommit(next);
  };

  return (
    <label className="weekly-num">
      <span className="muted weekly-label">{label}</span>
      <input
        className="input num"
        type="text"
        inputMode="numeric"
        value={draft}
        disabled={disabled}
        onChange={(e) => {
          if (/^\d*$/.test(e.target.value)) setDraft(e.target.value);
        }}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
          if (e.key === "Escape") {
            setDraft(String(value));
            e.currentTarget.blur();
          }
        }}
        aria-label={label}
      />
    </label>
  );
}
