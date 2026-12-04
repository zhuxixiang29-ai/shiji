import { useEffect, useMemo, useRef, useState } from "react";
import { X } from "lucide-react";
import { PlanTag, tagCreate } from "../../lib/ipc";

interface Props {
  /** 全部可选标签（就是「记忆」：用过的都在这里） */
  tags: PlanTag[];
  /** 已选的标签 id */
  value: number[];
  disabled?: boolean;
  placeholder?: string;
  onChange: (ids: number[]) => void;
  /** 新建标签后让父组件刷新清单 */
  onCreated: () => Promise<void> | void;
}

/** 输入框里打的东西按 / 分层：`保险/校责险` 会建父再建子。 */
function splitPath(raw: string): string[] {
  return raw
    .split(/[/／]/)
    .map((s) => s.trim())
    .filter(Boolean)
    .slice(0, 2);
}

/**
 * 层级标签输入。
 *
 * 交互按「先搜后建」走：打几个字就把用过的标签顶上来（这就是记忆），
 * 没有匹配才回车新建；打 `父/子` 一次把两层建出来。
 * 输入法必须让开——拼音成形期间不能拦回车，否则永远选不中字。
 */
export function TagInput({
  tags,
  value,
  disabled,
  placeholder = "输入标签，回车添加；用 / 分层，如 保险/校责险",
  onChange,
  onCreated,
}: Props) {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [busy, setBusy] = useState(false);
  const boxRef = useRef<HTMLDivElement>(null);

  const selected = useMemo(
    () => value.map((id) => tags.find((t) => t.id === id)).filter((t): t is PlanTag => !!t),
    [tags, value]
  );

  const candidates = useMemo(() => {
    // 比较时把斜杠与空格都去掉：用户打「保险/校责险」，库里存的是「保险 / 校责险」
    const norm = (s: string) => s.toLowerCase().replace(/[/／\s]/g, "");
    const q = norm(text);
    if (!q) return [];
    return tags
      .filter((t) => !value.includes(t.id))
      .filter((t) => norm(t.path).includes(q) || norm(t.name).includes(q))
      .slice(0, 8);
  }, [tags, text, value]);

  useEffect(() => {
    setActive(0);
  }, [text]);

  // 点外面收起下拉
  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (boxRef.current && !boxRef.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDoc);
    return () => document.removeEventListener("mousedown", onDoc);
  }, [open]);

  const add = (id: number) => {
    if (!value.includes(id)) onChange([...value, id]);
    setText("");
    setOpen(false);
  };

  /** 输入的内容落成标签：已有就复用，没有就建（含父级）。 */
  const resolveInput = async () => {
    const parts = splitPath(text);
    if (parts.length === 0 || busy) return;
    setBusy(true);
    try {
      if (parts.length === 1) {
        const hit = tags.find(
          (t) => !t.parent_id && t.name.toLowerCase() === parts[0].toLowerCase()
        );
        const id = hit ? hit.id : (await tagCreate(parts[0], null)).id;
        await onCreated();
        add(id);
      } else {
        const [parentName, childName] = parts;
        const parentHit = tags.find(
          (t) => !t.parent_id && t.name.toLowerCase() === parentName.toLowerCase()
        );
        const parent = parentHit ?? (await tagCreate(parentName, null));
        const childHit = tags.find(
          (t) => t.parent_id === parent.id && t.name.toLowerCase() === childName.toLowerCase()
        );
        const child = childHit ?? (await tagCreate(childName, parent.id));
        await onCreated();
        add(child.id);
      }
    } finally {
      setBusy(false);
    }
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    // 拼音还没上屏，回车是给输入法的
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Enter") {
      e.preventDefault();
      if (open && candidates[active]) {
        add(candidates[active].id);
      } else {
        void resolveInput();
      }
      return;
    }
    if (e.key === "Backspace" && text === "" && value.length > 0) {
      onChange(value.slice(0, -1));
      return;
    }
    if (e.key === "ArrowDown" && candidates.length > 0) {
      e.preventDefault();
      setOpen(true);
      setActive((i) => (i + 1) % candidates.length);
      return;
    }
    if (e.key === "ArrowUp" && candidates.length > 0) {
      e.preventDefault();
      setOpen(true);
      setActive((i) => (i - 1 + candidates.length) % candidates.length);
      return;
    }
    if (e.key === "Escape") setOpen(false);
  };

  return (
    <div className="tag-input" ref={boxRef}>
      <div className="tag-input-row">
        {selected.map((t) => (
          <span key={t.id} className="tag-chip" title={t.path}>
            {t.path}
            <button
              type="button"
              className="tag-chip-x"
              aria-label={`移除标签 ${t.path}`}
              disabled={disabled}
              onClick={() => onChange(value.filter((id) => id !== t.id))}
            >
              <X size={11} aria-hidden />
            </button>
          </span>
        ))}
        <input
          className="input tag-input-field"
          value={text}
          disabled={disabled || busy}
          placeholder={selected.length === 0 ? placeholder : "继续添加"}
          onChange={(e) => {
            setText(e.target.value);
            setOpen(true);
          }}
          onFocus={() => setOpen(true)}
          onKeyDown={onKeyDown}
          onBlur={() => {
            // 下拉项的 onMouseDown 已 preventDefault，点它不会走到这里；
            // 走到这里说明用户把焦点移走了，那打的字就落成标签，别白打
            if (text.trim()) void resolveInput();
          }}
          aria-label="添加标签"
          aria-expanded={open && candidates.length > 0}
          role="combobox"
          aria-autocomplete="list"
        />
      </div>

      {open && candidates.length > 0 && (
        <ul className="tag-suggest" role="listbox">
          {candidates.map((t, i) => (
            <li key={t.id}>
              <button
                type="button"
                role="option"
                aria-selected={i === active}
                className={i === active ? "tag-suggest-item is-active" : "tag-suggest-item"}
                onMouseDown={(e) => {
                  e.preventDefault();
                  add(t.id);
                }}
                onMouseEnter={() => setActive(i)}
              >
                <span>{t.path}</span>
                <span className="muted tag-suggest-count">{t.plan_count} 条</span>
              </button>
            </li>
          ))}
        </ul>
      )}

      {text.trim() && (
        <p className="muted tag-input-hint">
          {candidates.length > 0
            ? `回车选中「${candidates[Math.min(active, candidates.length - 1)]?.path}」`
            : `回车新建「${splitPath(text).join(" / ")}」${
                splitPath(text).length === 2 ? "（父级不存在会一起建出来）" : ""
              }`}
        </p>
      )}
    </div>
  );
}
