import { useState } from "react";
import { Timer } from "lucide-react";
import { Button } from "../ui/Button";
import { sessionAdd } from "../../lib/ipc";
import { todayStr } from "../today/DueBadge";

/** 记录学习时长：写入 StudySession，驱动统计图表与概览条。 */
export function StudyLogCard({ onLogged }: { onLogged: () => void }) {
  const [minutes, setMinutes] = useState("25");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);

  const log = async () => {
    const m = Number(minutes);
    if (!Number.isFinite(m) || m <= 0) return;
    setBusy(true);
    try {
      await sessionAdd({ date: todayStr(), minutes: Math.round(m) });
      setDone(true);
      onLogged();
      setTimeout(() => setDone(false), 2000);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
      <Timer size={16} aria-hidden />
      <input
        className="input"
        type="number"
        min={1}
        value={minutes}
        onChange={(e) => setMinutes(e.target.value)}
        style={{ maxWidth: "90px" }}
        aria-label="学习分钟数"
      />
      <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>分钟</span>
      <Button onClick={log} disabled={busy}>
        记录学习时长
      </Button>
      {done && <span className="text-success" style={{ fontSize: "var(--font-size-sm)" }}>已记录</span>}
    </div>
  );
}
