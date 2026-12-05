import { useCallback, useEffect, useState } from "react";
import { Copy, LayoutTemplate, Trash2 } from "lucide-react";
import { Button } from "../ui/Button";
import { Dialog } from "../ui/Dialog";
import {
  ApplyTemplateResult,
  CopyWeekResult,
  Template,
  planCopyLastWeek,
  templateApply,
  templateDelete,
  templateFromWeek,
  templateList,
} from "../../lib/ipc";
import { mondayOf, prettyWeek, toDateString } from "../../lib/date";

interface Props {
  open: boolean;
  onClose: () => void;
  /** 模板应用或复制之后要刷新列表 */
  onApplied: (result: ApplyTemplateResult | CopyWeekResult) => Promise<void> | void;
  /** 存模板时默认使用的周：一般是当前筛选看到的那一周 */
  defaultWeek?: string;
}

type Mode = "apply" | "copy";

/**
 * 模板与「复制上周」。
 *
 * 这里刻意没有模板编辑器：模板由「这一周」打包生成，要调整就先改周里的任务、
 * 再存一次。少一个编辑器就少一处会和任务表说不清的地方 ——
 * 模板只是个蓝图，真正的数据永远在任务表里。
 */
export function TemplateDialog({ open, onClose, onApplied, defaultWeek }: Props) {
  const [mode, setMode] = useState<Mode>("apply");
  const [list, setList] = useState<Template[] | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [startDate, setStartDate] = useState(() => toDateString(new Date()));
  const [targetWeek, setTargetWeek] = useState(() => mondayOf(toDateString(new Date())));
  const [saveName, setSaveName] = useState("");
  const [saveWeek, setSaveWeek] = useState(() => mondayOf(toDateString(new Date())));
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const reload = useCallback(async () => {
    try {
      setList(await templateList());
    } catch (e) {
      setError(String(e));
      setList([]);
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    setError(null);
    setNotice(null);
    void reload();
    if (defaultWeek) {
      setSaveWeek(defaultWeek);
      setTargetWeek(mondayOf(toDateString(new Date())));
    }
  }, [open, reload, defaultWeek]);

  const run = async (fn: () => Promise<string>) => {
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      setNotice(await fn());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const current = list?.find((t) => t.id === picked) ?? null;

  return (
    <Dialog
      open={open}
      title="模板与重复"
      onClose={onClose}
      footer={
        <Button variant="ghost" onClick={onClose}>
          关闭
        </Button>
      }
    >
      <div className="plan-track-tabs" role="tablist" aria-label="选择要做的动作">
        <button
          type="button"
          role="tab"
          aria-selected={mode === "apply"}
          className={mode === "apply" ? "plan-track-tab is-active" : "plan-track-tab"}
          onClick={() => setMode("apply")}
        >
          用模板排一期
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={mode === "copy"}
          className={mode === "copy" ? "plan-track-tab is-active" : "plan-track-tab"}
          onClick={() => setMode("copy")}
        >
          复制上周
        </button>
      </div>

      {mode === "apply" ? (
        <>
          <p className="muted weekly-tip-line">
            模板里存的是「第几天做什么」，排进计划时按起始日展开成普通任务，之后随便改。
          </p>

          {list === null ? (
            <p className="muted">正在读模板…</p>
          ) : list.length === 0 ? (
            <p className="muted" style={{ marginTop: "var(--space-3)" }}>
              还没有模板。先在下面把某一周存成模板 —— 常用的一周存一次，以后两下就能排好。
            </p>
          ) : (
            <ul className="tag-manage template-list">
              {list.map((t) => (
                <li key={t.id} className="tag-manage-row">
                  <label className="template-pick">
                    <input
                      type="radio"
                      name="template"
                      checked={picked === t.id}
                      onChange={() => setPicked(t.id)}
                    />
                    <span className="tag-manage-name">
                      {t.name}
                      <span className="muted tag-manage-count">
                        {t.item_count} 条 · 用过 {t.use_count} 次
                      </span>
                    </span>
                  </label>
                  <Button
                    variant="ghost"
                    disabled={busy}
                    onClick={() =>
                      run(async () => {
                        await templateDelete(t.id);
                        if (picked === t.id) setPicked(null);
                        await reload();
                        return "已删除这个模板";
                      })
                    }
                    aria-label={`删除模板 ${t.name}`}
                  >
                    <Trash2 size={15} aria-hidden />
                    删除
                  </Button>
                </li>
              ))}
            </ul>
          )}

          {current && (
            <div className="template-detail">
              <p className="muted">
                {current.items
                  .filter((i) => i.parent_id === null)
                  .map((i) => (i.start_offset === 0 ? i.title : `第 ${i.start_offset + 1} 天 · ${i.title}`))
                  .join("、")}
              </p>
              <div className="template-apply-row">
                <label className="template-field">
                  从哪天开始
                  <input
                    className="input plan-date-input"
                    type="date"
                    value={startDate}
                    onChange={(e) => setStartDate(e.target.value)}
                    aria-label="模板从哪天开始"
                  />
                </label>
                <Button
                  variant="primary"
                  disabled={busy}
                  onClick={() =>
                    run(async () => {
                      const r = await templateApply(current.id, startDate);
                      await onApplied(r);
                      await reload();
                      return `已排进 ${r.created.length} 条任务`;
                    })
                  }
                >
                  <LayoutTemplate size={16} aria-hidden />
                  排进计划
                </Button>
              </div>
            </div>
          )}
        </>
      ) : (
        <>
          <p className="muted weekly-tip-line">
            把上周没取消的任务原样搬到指定的一周，日期整体后移；目标周已经有的同名任务会跳过，
            同一周点两次不会出现两遍。
          </p>
          <div className="template-apply-row">
            <label className="template-field">
              复制到哪一周
              <input
                className="input plan-date-input"
                type="date"
                value={targetWeek}
                onChange={(e) => setTargetWeek(mondayOf(e.target.value))}
                aria-label="复制到哪一周"
              />
              <span className="muted">{prettyWeek(targetWeek)}</span>
            </label>
            <Button
              variant="primary"
              disabled={busy}
              onClick={() =>
                run(async () => {
                  const r = await planCopyLastWeek(targetWeek);
                  await onApplied(r);
                  if (r.created.length === 0) {
                    return r.skipped > 0
                      ? `上周的 ${r.skipped} 条都已存在或是已取消，没有新增`
                      : "上周没有可复制的任务";
                  }
                  return `已复制 ${r.created.length} 条${r.skipped > 0 ? `，跳过 ${r.skipped} 条` : ""}`;
                })
              }
            >
              <Copy size={16} aria-hidden />
              复制过去
            </Button>
          </div>
        </>
      )}

      <div className="template-save">
        <p className="muted">把某一周存成模板</p>
        <div className="template-apply-row">
          <label className="template-field">
            哪一周
            <input
              className="input plan-date-input"
              type="date"
              value={saveWeek}
              onChange={(e) => setSaveWeek(mondayOf(e.target.value))}
              aria-label="把哪一周存成模板"
            />
            <span className="muted">{prettyWeek(saveWeek)}</span>
          </label>
          <input
            className="input template-name"
            value={saveName}
            placeholder="模板名，例如「常规一周」"
            aria-label="模板名"
            onChange={(e) => setSaveName(e.target.value)}
          />
          <Button
            variant="default"
            disabled={busy || !saveName.trim()}
            onClick={() =>
              run(async () => {
                const t = await templateFromWeek(saveName.trim(), saveWeek);
                setSaveName("");
                setPicked(t.id);
                setMode("apply");
                await reload();
                return `已存下「${t.name}」，${t.item_count} 条任务`;
              })
            }
          >
            存成模板
          </Button>
        </div>
      </div>

      {notice && <p className="weekly-tip-line">{notice}</p>}
      {error && <p className="weekly-hint">{error}</p>}
    </Dialog>
  );
}
