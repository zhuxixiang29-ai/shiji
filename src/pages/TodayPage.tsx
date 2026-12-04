import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { useReviewStore } from "../store/review";
import { useSkillStore } from "../store/skill";
import {
  ReviewStatsDay,
  StudyStatsDay,
  TodayBoard as Board,
  TodaySummary,
  reviewStats,
  sessionStats,
  todayBoard,
  todaySummary,
} from "../lib/ipc";
import { TodayHeader } from "../components/today/TodayHeader";
import { SummaryStrip } from "../components/today/SummaryStrip";
import { ReviewQueueCard } from "../components/today/ReviewQueueCard";
import { SkillPracticeCard } from "../components/today/SkillPracticeCard";
import { StudyLogCard } from "../components/today/StudyLogCard";
import { TodayBoard } from "../components/today/TodayBoard";
import { AIAskCard } from "../components/ai/AIAskCard";
import { ReviewStatsChart, StudyMinutesChart } from "../components/stats/StatsCharts";
import { EmptyState } from "../components/ui/EmptyState";
import { LoadingSkeleton } from "../components/ui/LoadingSkeleton";
import { ErrorState } from "../components/ui/ErrorState";
import { Button } from "../components/ui/Button";
import { Card } from "../components/ui/Card";
import { notify } from "../lib/notify";

/**
 * 首页 · 今天该做什么：计划看板、复习、技能练习与近况。
 * 层级：今日看板 > 学习打卡 > 到期复习 > 技能练习。
 */
export default function TodayPage() {
  const navigate = useNavigate();
  const review = useReviewStore();
  const skill = useSkillStore();
  const [summary, setSummary] = useState<TodaySummary | null>(null);
  const [summaryError, setSummaryError] = useState<string | null>(null);
  const [reviewDays, setReviewDays] = useState<ReviewStatsDay[]>([]);
  const [studyDays, setStudyDays] = useState<StudyStatsDay[]>([]);
  const [board, setBoard] = useState<Board | null>(null);
  const [notified, setNotified] = useState(false);

  const loadSummary = () => {
    todaySummary()
      .then((s) => {
        setSummary(s);
        setSummaryError(null);
        // 到期复习桌面提醒（未授权时静默降级为页面内队列）
        if (s.due_review_count > 0 && !notified) {
          setNotified(true);
          notify(
            "拾级 · 今日复习",
            `有 ${s.due_review_count} 张复习卡到期`
          );
        }
      })
      .catch((e) => setSummaryError(String(e)));
  };

  const loadBoard = () => {
    todayBoard()
      .then(setBoard)
      .catch(() => setBoard(null));
  };

  const loadStats = () => {
    reviewStats(14).then(setReviewDays).catch(() => setReviewDays([]));
    sessionStats(14).then(setStudyDays).catch(() => setStudyDays([]));
  };

  useEffect(() => {
    review.load();
    skill.load();
    loadSummary();
    loadBoard();
    loadStats();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const grade = async (cardId: number, quality: number) => {
    await review.grade(cardId, quality);
    loadSummary(); // 操作后即时更新待办数
    loadStats();
  };

  const weakSkills = skill.skills.filter((s) => s.level <= 2).slice(0, 3);
  const today = new Date().toLocaleDateString("zh-CN", {
    month: "long",
    day: "numeric",
    weekday: "long",
  });

  return (
    <div className="page">
      <TodayHeader dateLabel={today} />

      {summaryError ? (
        <ErrorState message={summaryError} onRetry={loadSummary} />
      ) : (
        <SummaryStrip summary={summary} />
      )}

      <TodayBoard
        board={board}
        onChanged={() => {
          loadBoard();
          loadSummary();
        }}
      />

      <Card>
        <div className="page-header">
          <h3>学习打卡</h3>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            记一笔时长，驱动统计与连续天数
          </span>
        </div>
        <div style={{ marginTop: "var(--space-3)" }}>
          <StudyLogCard
            onLogged={() => {
              loadSummary();
              loadStats();
            }}
          />
        </div>
      </Card>

      <section className="section-stack" aria-labelledby="sec-review">
        <div className="page-header">
          <h3 id="sec-review">今日复习</h3>
          <Button variant="ghost" onClick={() => review.load()} aria-label="刷新复习队列">
            刷新队列
          </Button>
        </div>
        {review.loading ? (
          <LoadingSkeleton rows={2} />
        ) : review.error ? (
          <ErrorState message={review.error} onRetry={() => review.load()} />
        ) : review.due.length === 0 ? (
          <EmptyState
            title="没有到期复习"
            description="从笔记或目标里建立复习卡后，到期的卡片会出现在这里"
          />
        ) : (
          review.due.map((c) => (
            <ReviewQueueCard
              key={c.id}
              card={c}
              grading={review.grading.has(c.id)}
              onGrade={(q) => grade(c.id, q)}
            />
          ))
        )}
      </section>

      <section className="section-stack" aria-labelledby="sec-skills">
        <h3 id="sec-skills">技能练习</h3>
        {weakSkills.length === 0 ? (
          <EmptyState
            title="没有待打磨的技能"
            description="到「技能」页建立技能树，等级较低的技能会推荐到这里"
          />
        ) : (
          weakSkills.map((s) => <SkillPracticeCard key={s.id} skill={s} />)
        )}
      </section>

      <section className="section-stack" aria-labelledby="sec-quick">
        <h3 id="sec-quick">快捷操作</h3>
        <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
          <Button variant="ghost" onClick={() => navigate("/plans")}>
            查看计划
          </Button>
          <Button variant="ghost" onClick={() => navigate("/goals")}>
            查看目标
          </Button>
          <Button variant="ghost" onClick={() => navigate("/skills")}>
            查看技能
          </Button>
          <Button variant="ghost" onClick={() => navigate("/settings")}>
            配置笔记目录
          </Button>
        </div>
      </section>

      <section className="section-stack" aria-labelledby="sec-stats">
        <h3 id="sec-stats">近 14 天</h3>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "var(--space-4)" }}>
          <Card>
            <h4 className="muted" style={{ fontSize: "var(--font-size-sm)", marginBottom: "var(--space-2)" }}>
              复习次数
            </h4>
            {reviewDays.length === 0 ? (
              <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                还没有复习记录
              </p>
            ) : (
              <ReviewStatsChart data={reviewDays} />
            )}
          </Card>
          <Card>
            <h4 className="muted" style={{ fontSize: "var(--font-size-sm)", marginBottom: "var(--space-2)" }}>
              学习时长（分钟）
            </h4>
            {studyDays.length === 0 ? (
              <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
                还没有学习记录
              </p>
            ) : (
              <StudyMinutesChart data={studyDays} />
            )}
          </Card>
        </div>
      </section>

      <AIAskCard />
    </div>
  );
}
