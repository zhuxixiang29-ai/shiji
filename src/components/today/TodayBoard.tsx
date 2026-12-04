import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { CalendarClock, CheckCircle2, Play, Square } from "lucide-react";
import { Button } from "../ui/Button";
import { Card } from "../ui/Card";
import { PostponeDialog } from "../plan/PostponeDialog";
import { PriorityDot, durationText } from "../plan/PlanRow";
import {
  TodayBoard as Board,
  TodayItem,
  planPostpone,
  planSetStatus,
} from "../../lib/ipc";
import { shortDate, toDateString } from "../../lib/date";

interface Props {
  board: Board | null;
  onChanged: () => void;
}

/** 四组的展示顺序与口径，跟后端 `today_board` 的分组一一对应。 */
const GROUPS: { key: "overdue" | "due_today" | "doing" | "planned"; label: string; hint: string }[] = [
  { key: "overdue", label: "已逾期", hint: "先处理这些，不然只会越欠越多" },
  { key: "due_today", label: "今天到期", hint: "" },
  { key: "doing", label: "进行中", hint: "" },
  { key: "planned", label: "今天可做", hint: "" },
];

function minutesSum(items: TodayItem[]): number {
  return items.reduce((s, i) => s + (i.estimate_minutes ?? 0), 0);
}

/**
 * 今日看板：只回答「今天该做什么」。
 *
 * 不做完整计划行的那一套（编辑、子任务、删除）：今日页是执行面，
 * 要改结构去计划页。这里只留三个动作 —— 完成、专注、顺延。
 */
export function TodayBoard({ board, onChanged }: Props) {
  const navigate = useNavigate();
  const [busyId, setBusyId] = useState<number | null>(null);
  const [postponing, setPostponing] = useState<TodayItem | null>(null);
  const todayStr = toDateString(new Date());

  const total = board
    ? board.overdue.length + board.due_today.length + board.doing.length + board.planned.length
    : 0;

  const toggleDone = async (item: TodayItem) => {
    setBusyId(item.id);
    try {
      await planSetStatus(item.id, "done");
    } finally {
      setBusyId(null);
      onChanged();
    }
  };

  const submitPostpone = async (endDate: string, reason: string) => {
    if (!postponing) return;
    setBusyId(postponing.id);
    try {
      await planPostpone(postponing.id, endDate, reason || null);
      setPostponing(null);
    } finally {
      setBusyId(null);
      onChanged();
    }
  };

  return (
    <Card>
      <div className="page-header">
        <div>
          <h3>今天该做什么</h3>
          <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            {total === 0 ? (
              "今天没有待办"
            ) : (
              <>
                <span className="num">{total}</span> 条 · 预计{" "}
                <span className="num">{durationText(board?.total_minutes ?? 0)}</span>
                {board && board.focus_minutes > 0 && (
                  <>
                    {" "}
                    · 已专注 <span className="num">{durationText(board.focus_minutes)}</span>
                  </>
                )}
                {board && board.done_today > 0 && (
                  <>
                    {" "}
                    · 已完成 <span className="num">{board.done_today}</span> 条
                  </>
                )}
              </>
            )}
          </span>
        </div>
        <Button variant="ghost" onClick={() => navigate("/plans?new=1")}>
          新建计划
        </Button>
      </div>

      {total === 0 ? (
        <p className="muted" style={{ marginTop: "var(--space-3)" }}>
          今天没有安排。写一条要学的东西，首页与周报就都有据可查。
        </p>
      ) : (
        <div className="today-board">
          {GROUPS.map((g) => {
            const items = board?.[g.key] ?? [];
            if (items.length === 0) return null;
            return (
              <section
                key={g.key}
                className={`board-group${g.key === "overdue" ? " is-danger" : ""}`}
                aria-label={g.label}
              >
                <div className="board-group-head">
                  <h4>
                    {g.label}
                    <span className="num board-group-count">{items.length}</span>
                  </h4>
                  <span className="muted">
                    {minutesSum(items) > 0 && `预计 ${durationText(minutesSum(items))}`}
                    {minutesSum(items) > 0 && g.hint ? " · " : ""}
                    {g.hint}
                  </span>
                </div>

                {items.map((item) => (
                  <div key={item.id} className="board-row" data-domain={item.domain_key ?? undefined}>
                    <button
                      type="button"
                      className="btn btn-ghost board-check"
                      onClick={() => void toggleDone(item)}
                      disabled={busyId === item.id}
                      aria-label="标记已完成"
                    >
                      <Square size={18} aria-hidden />
                    </button>

                    <div className="board-row-main">
                      <span className="board-row-title">
                        {item.domain_key && <span className="domain-dot" aria-hidden />}
                        {item.title}
                      </span>
                      <span className="muted board-row-meta">
                        {item.goal_title && (
                          <span className="domain-chip" data-domain={item.domain_key ?? undefined}>
                            {item.goal_title}
                          </span>
                        )}
                        <PriorityDot priority={item.priority} />
                        {item.status === "doing" && <span className="text-accent">进行中</span>}
                        {item.overdue_days > 0 ? (
                          <span className="text-danger">逾期 {item.overdue_days} 天</span>
                        ) : item.end_date === todayStr ? (
                          <span>今天到期</span>
                        ) : (
                          <span>到 {shortDate(item.end_date)}</span>
                        )}
                        {item.estimate_minutes !== null && (
                          <span>预计 {durationText(item.estimate_minutes)}</span>
                        )}
                        {item.focus_minutes > 0 && (
                          <span>已专注 {durationText(item.focus_minutes)}</span>
                        )}
                        {item.progress > 0 && <span className="num">{item.progress}%</span>}
                      </span>
                    </div>

                    <div className="board-row-actions">
                      {item.overdue_days > 0 && (
                        <Button
                          variant="ghost"
                          onClick={() => setPostponing(item)}
                          disabled={busyId === item.id}
                          aria-label={`顺延「${item.title}」`}
                        >
                          <CalendarClock size={16} aria-hidden />
                          顺延
                        </Button>
                      )}
                      <Button
                        variant="primary"
                        onClick={() => navigate(`/plans?focus=${item.id}`)}
                        disabled={busyId === item.id}
                      >
                        <Play size={15} aria-hidden />
                        {item.status === "doing" ? "继续专注" : "专注"}
                      </Button>
                    </div>
                  </div>
                ))}
              </section>
            );
          })}
        </div>
      )}

      <PostponeDialog
        open={postponing !== null}
        plan={postponing}
        busy={busyId !== null}
        onClose={() => setPostponing(null)}
        onSubmit={(endDate, reason) => void submitPostpone(endDate, reason)}
      />

      {board && board.done_today > 0 && total === 0 && (
        <p className="muted" style={{ marginTop: "var(--space-3)" }}>
          <CheckCircle2 size={14} aria-hidden /> 今天完成了 {board.done_today} 条，收工。
        </p>
      )}
    </Card>
  );
}
