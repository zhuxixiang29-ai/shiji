import { FieldHint, WeekLineEntry } from "../../lib/ipc";
import { NumberField } from "./NumberField";

/** 六个维度，顺序与模板表头一致 */
const FIELDS: { key: keyof WeekLineEntry; label: string; rows: number }[] = [
  { key: "focus", label: "本周学习重点", rows: 3 },
  { key: "actions", label: "参与或推动的具体动作", rows: 3 },
  { key: "knowledge", label: "专业知识储备（学到什么）", rows: 3 },
  { key: "blockers", label: "问题与待支持", rows: 2 },
  { key: "next", label: "下周动作", rows: 2 },
];

interface Props {
  entry: WeekLineEntry;
  index: number;
  disabled: boolean;
  hints: FieldHint[];
  onChange: (field: keyof WeekLineEntry, value: string | number) => void;
}

/**
 * 一条业务线一张卡。
 *
 * 模板是 8 列宽表（A–H 合计 1269px），桌面窗口放不下还要横向滚动；
 * 拆成卡片后每个维度都能写多行，沟通数单独一个数字框，跟模板一一对应。
 */
export function BusinessLineCard({ entry, index, disabled, hints, onChange }: Props) {
  const title = entry.sub.trim() ? `${entry.name}（${entry.sub.trim()}）` : entry.name;
  const hintOf = (field: string) => hints.filter((h) => h.field === field);

  return (
    <section className="weekly-line" aria-label={`业务线 ${title}`}>
      <header className="weekly-line-head">
        <h4>
          <span className="weekly-line-no num">{index + 1}</span>
          {title}
        </h4>
        <NumberField
          label="客户（保险公司）沟通数"
          value={entry.touches}
          disabled={disabled}
          onCommit={(v) => onChange("touches", v)}
        />
      </header>

      <div className="weekly-line-grid">
        {FIELDS.map((f) => {
          const list = hintOf(f.key as string);
          return (
            <label key={f.key as string} className="weekly-field">
              <span className="muted weekly-label">{f.label}</span>
              <textarea
                className="textarea"
                rows={f.rows}
                value={String(entry[f.key] ?? "")}
                disabled={disabled}
                placeholder={f.key === "blockers" ? "没有就写「无」" : "…"}
                onChange={(e) => onChange(f.key, e.target.value)}
              />
              {list.map((h) => (
                <span key={`${h.field}-${h.soft}`} className={h.soft ? "weekly-tip" : "weekly-hint"}>
                  {h.message}
                </span>
              ))}
            </label>
          );
        })}
      </div>
    </section>
  );
}
