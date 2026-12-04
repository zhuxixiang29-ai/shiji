import { Button } from "../ui/Button";

interface Props {
  disabled?: boolean;
  onGrade: (quality: number) => void;
}

/**
 * 四档评分走一个蓝色阶，深浅就是语义：忘记最浓 → 困难 → 良好 → 简单最浅。
 * 越浓越该被看见（要重来），越浅越轻松；文字统一墨色，深浅全交给底色。
 * SM-2 口径：<3 分都会退回 1 天，所以前两档的提示都写「明天重来」。
 */
const GRADES: { label: string; quality: number; hint: string; grade: string }[] = [
  { label: "忘记", quality: 0, hint: "明天重来", grade: "forgot" },
  { label: "困难", quality: 2, hint: "明天重来", grade: "hard" },
  { label: "良好", quality: 4, hint: "间隔递增", grade: "good" },
  { label: "简单", quality: 5, hint: "间隔大跨步", grade: "easy" },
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
          className="grade-btn"
          data-grade={g.grade}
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
