import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Download } from "lucide-react";
import { Button } from "../ui/Button";
import { PlanStatus, PlanTrack, planExportCsv, timerExportCsv } from "../../lib/ipc";
import { toDateString } from "../../lib/date";

/**
 * CSV 导出（0.14.0）。
 *
 * 只做两件事：把任务清单导出去、把专注记录导出去。
 * 范围默认是「今年以来到今天」，想缩范围就在两个日期框里改。
 * 文件开头写 BOM，Excel 双击打开不会乱码。
 */
export function ExportPanel() {
  const today = toDateString(new Date());
  const [from, setFrom] = useState(`${today.slice(0, 4)}-01-01`);
  const [to, setTo] = useState(today);
  const [track, setTrack] = useState<PlanTrack | "">("");
  const [status, setStatus] = useState<PlanStatus | "">("");
  const [busy, setBusy] = useState<"plan" | "timer" | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const exportPlans = async () => {
    setBusy("plan");
    setError(null);
    setNotice(null);
    try {
      const target = await save({
        title: "导出任务清单",
        defaultPath: `拾级-任务-${from}-${to}.csv`,
        filters: [{ name: "CSV 表格", extensions: ["csv"] }],
      });
      if (!target) return;
      const r = await planExportCsv({
        path: target,
        from,
        to,
        track: track || null,
        status: status || null,
      });
      setNotice(`已导出 ${r.rows} 条任务：${r.path}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const exportTimers = async () => {
    setBusy("timer");
    setError(null);
    setNotice(null);
    try {
      const target = await save({
        title: "导出专注记录",
        defaultPath: `拾级-专注记录-${from}-${to}.csv`,
        filters: [{ name: "CSV 表格", extensions: ["csv"] }],
      });
      if (!target) return;
      const r = await timerExportCsv({ path: target, from, to });
      setNotice(`已导出 ${r.rows} 条专注记录：${r.path}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div>
      <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
        按开始日期取范围。导出的文件带 UTF-8 BOM，Excel 与 WPS 打开不会乱码，
        也能直接拿去透视。
      </p>

      <div
        style={{
          marginTop: "var(--space-3)",
          display: "flex",
          alignItems: "center",
          gap: "var(--space-3)",
          flexWrap: "wrap",
        }}
      >
        <label className="template-field">
          从
          <input
            className="input plan-date-input"
            type="date"
            value={from}
            onChange={(e) => setFrom(e.target.value)}
            aria-label="导出范围开始"
          />
        </label>
        <label className="template-field">
          到
          <input
            className="input plan-date-input"
            type="date"
            value={to}
            onChange={(e) => setTo(e.target.value)}
            aria-label="导出范围结束"
          />
        </label>
        <label className="template-field">
          方向
          <select
            className="select"
            value={track}
            onChange={(e) => setTrack(e.target.value as PlanTrack | "")}
            aria-label="导出哪个方向"
          >
            <option value="">全部方向</option>
            <option value="study">学习</option>
            <option value="work">工作</option>
            <option value="life">生活</option>
          </select>
        </label>
        <label className="template-field">
          状态
          <select
            className="select"
            value={status}
            onChange={(e) => setStatus(e.target.value as PlanStatus | "")}
            aria-label="导出哪种状态"
          >
            <option value="">全部状态</option>
            <option value="todo">待开始</option>
            <option value="doing">进行中</option>
            <option value="done">已完成</option>
            <option value="cancelled">已取消</option>
          </select>
        </label>
        <Button onClick={() => void exportPlans()} disabled={busy !== null}>
          <Download size={16} aria-hidden />
          导出任务
        </Button>
        <Button onClick={() => void exportTimers()} disabled={busy !== null}>
          <Download size={16} aria-hidden />
          导出专注记录
        </Button>
      </div>

      {notice && (
        <p className="text-success" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          {notice}
        </p>
      )}
      {error && (
        <p className="text-danger" style={{ marginTop: "var(--space-2)", fontSize: "var(--font-size-sm)" }}>
          {error}
        </p>
      )}
    </div>
  );
}
