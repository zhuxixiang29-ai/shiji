import { Button } from "../ui/Button";

interface Props {
  disabled?: boolean;
  onGrade: (quality: number) => void;
}

const GRADES: { label: string; quality: number; hint: string; variant: "danger" | "default" | "primary" }[] = [
  { label: "忘记", quality: 0, hint: "明天重来", variant: "danger" },
  { label: "困难", quality: 2, hint: "明天重来", variant: "default" },
  { label: "良好", quality: 4, hint: "间隔递增", variant: "primary" },
  { label: "简单", quality: 5, hint: "间隔大跨步", variant: "primary" },
];

/** 四档评分按钮：首页与复习页共用同一套语义，避免两处打分口径不一致。 */
export function RatingButtons({ disabled, onGrade }: Props) {
  return (
    <div
      style={{
        display: "grid",
        gridTemplateColumns: "repeat(4, 1fr)",
        gap: "var(--space-2)",
      }}
    >
      {GRADES.map((g) => (
        <Button
          key={g.quality}
          variant={g.variant}
          disabled={disabled}
          onClick={() => onGrade(g.quality)}
          aria-label={`${g.label}，${g.hint}`}
        >
          {g.label}
        </Button>
      ))}
    </div>
  );
}
