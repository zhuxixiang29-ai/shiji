import { useEffect, useState } from "react";
import { Button } from "../ui/Button";
import {
  AiConfig,
  clearAiKey,
  loadAiConfig,
  saveAiConfig,
  setAiKey,
  testAiKey,
} from "../../lib/ai";

/**
 * AI 增强配置：默认关闭，关闭时零网络请求。
 * Key 写进钥匙串，界面只显示「已保存 / 未保存」，不回显明文。
 */
export function AIToggle() {
  const [cfg, setCfg] = useState<AiConfig | null>(null);
  const [baseUrl, setBaseUrl] = useState("");
  const [model, setModel] = useState("");
  const [keyDraft, setKeyDraft] = useState("");
  const [privacy, setPrivacy] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string } | null>(null);

  const apply = (next: AiConfig) => {
    setCfg(next);
    setBaseUrl(next.base_url);
    setModel(next.model);
    setPrivacy(next.privacy_accepted);
  };

  useEffect(() => {
    loadAiConfig()
      .then(apply)
      .catch((e) => setMessage({ ok: false, text: String(e) }));
  }, []);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setMessage(null);
    try {
      await fn();
    } catch (e) {
      setMessage({ ok: false, text: String(e) });
    } finally {
      setBusy(false);
    }
  };

  const toggle = () =>
    run(async () => {
      if (!cfg) return;
      const next = await saveAiConfig({
        enabled: !cfg.enabled,
        baseUrl,
        model,
        privacyAccepted: privacy,
      });
      apply(next);
      setMessage({ ok: true, text: next.enabled ? "已开启 AI 增强" : "已关闭，不会发起任何请求" });
    });

  const saveConfig = () =>
    run(async () => {
      if (!cfg) return;
      const next = await saveAiConfig({
        enabled: cfg.enabled,
        baseUrl,
        model,
        privacyAccepted: privacy,
      });
      apply(next);
      setMessage({ ok: true, text: "配置已保存" });
    });

  const saveKey = () =>
    run(async () => {
      if (!cfg) return;
      const next = await setAiKey(keyDraft);
      apply(next);
      setKeyDraft("");
      setMessage({ ok: true, text: "Key 已写入钥匙串" });
    });

  const removeKey = () =>
    run(async () => {
      if (!cfg) return;
      const next = await clearAiKey();
      apply(next);
      setMessage({ ok: true, text: "已从钥匙串删除 Key" });
    });

  const test = () =>
    run(async () => {
      const ms = await testAiKey();
      setMessage({ ok: true, text: `连接正常（${ms} ms）` });
    });

  if (!cfg) {
    return (
      <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
        正在读取 AI 配置…
      </p>
    );
  }

  return (
    <div className="section-stack">
      <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)", flexWrap: "wrap" }}>
        <button
          role="switch"
          aria-checked={cfg.enabled}
          aria-label="AI 增强开关"
          onClick={toggle}
          disabled={busy}
          className={cfg.enabled ? "btn btn-primary" : "btn"}
        >
          {cfg.enabled ? "已开启" : "已关闭"}
        </button>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          关闭时所有核心功能断网可用，且不产生任何网络请求
        </span>
      </div>

      <label>
        <div style={{ marginBottom: "var(--space-1)" }}>API Key</div>
        <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
          <input
            className="input"
            type="password"
            value={keyDraft}
            onChange={(e) => setKeyDraft(e.target.value)}
            placeholder={cfg.has_key ? "已保存，留空则不改动" : "sk-..."}
            autoComplete="off"
          />
          <Button variant="primary" onClick={saveKey} disabled={busy || !keyDraft.trim()}>
            保存 Key
          </Button>
          {cfg.has_key && (
            <Button variant="ghost" onClick={removeKey} disabled={busy}>
              删除 Key
            </Button>
          )}
        </div>
        <p className="muted" style={{ marginTop: "var(--space-1)", fontSize: "var(--font-size-sm)" }}>
          存在 macOS 钥匙串，数据库只留引用；导出与日志都不包含 Key
        </p>
      </label>

      <label>
        <div style={{ marginBottom: "var(--space-1)" }}>接口地址</div>
        <input
          className="input"
          value={baseUrl}
          onChange={(e) => setBaseUrl(e.target.value)}
          placeholder="https://api.deepseek.com"
        />
      </label>

      <label>
        <div style={{ marginBottom: "var(--space-1)" }}>模型</div>
        <input
          className="input"
          value={model}
          onChange={(e) => setModel(e.target.value)}
          placeholder="deepseek-chat"
        />
      </label>

      <label style={{ display: "flex", alignItems: "center", gap: "var(--space-2)" }}>
        <input
          type="checkbox"
          checked={privacy}
          onChange={(e) => setPrivacy(e.target.checked)}
        />
        <span style={{ fontSize: "var(--font-size-sm)" }}>
          我了解：开启后提交的文本会发送到上面的接口地址，本地不保存请求内容
        </span>
      </label>

      <div style={{ display: "flex", gap: "var(--space-2)", flexWrap: "wrap" }}>
        <Button onClick={saveConfig} disabled={busy}>
          保存 AI 配置
        </Button>
        <Button onClick={test} disabled={busy || !cfg.has_key}>
          测试连接
        </Button>
      </div>

      {message && (
        <p className={message.ok ? "text-success" : "text-danger"}>{message.text}</p>
      )}
    </div>
  );
}
