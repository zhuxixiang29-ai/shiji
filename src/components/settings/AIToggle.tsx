import { useEffect, useState } from "react";
import { Button } from "../ui/Button";
import { setSetting } from "../../lib/ipc";
import { loadAIConfig, askAI, AIError } from "../../lib/ai";

/**
 * AI 增强开关：默认关闭，关闭时零网络请求。
 * API Key 只存本地 SQLite，不明文外发。
 */
export function AIToggle() {
  const [enabled, setEnabled] = useState(false);
  const [apiKey, setApiKey] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [model, setModel] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<string | null>(null);

  useEffect(() => {
    loadAIConfig().then((c) => {
      setEnabled(c.enabled);
      setApiKey(c.apiKey);
      setBaseUrl(c.baseUrl);
      setModel(c.model);
    });
  }, []);

  const toggle = async () => {
    const next = !enabled;
    setEnabled(next);
    await setSetting("ai_enabled", String(next));
    setTestResult(null);
  };

  const saveKey = async () => {
    await setSetting("ai_api_key", apiKey.trim());
    await setSetting("ai_base_url", baseUrl.trim());
    await setSetting("ai_model", model.trim());
    setTestResult("已保存到本机");
  };

  const test = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      const reply = await askAI("回复两个字：可用");
      setTestResult(`连接正常：${reply.slice(0, 20)}`);
    } catch (e) {
      const err = e as AIError;
      setTestResult(err.message ?? String(e));
    } finally {
      setTesting(false);
    }
  };

  return (
    <div className="section-stack">
      <div style={{ display: "flex", alignItems: "center", gap: "var(--space-3)" }}>
        <button
          role="switch"
          aria-checked={enabled}
          aria-label="AI 增强开关"
          onClick={toggle}
          className={enabled ? "btn btn-primary" : "btn"}
        >
          {enabled ? "已开启" : "已关闭"}
        </button>
        <span className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
          关闭时所有核心功能断网可用，且不产生任何网络请求
        </span>
      </div>

      {enabled && (
        <>
          <label>
            <div style={{ marginBottom: "var(--space-1)" }}>API Key（仅存本机）</div>
            <div style={{ display: "flex", gap: "var(--space-2)" }}>
              <input
                className="input"
                type={showKey ? "text" : "password"}
                value={apiKey}
                onChange={(e) => setApiKey(e.target.value)}
                placeholder="sk-..."
                autoComplete="off"
              />
              <Button variant="ghost" onClick={() => setShowKey((v) => !v)}>
                {showKey ? "隐藏 Key" : "显示 Key"}
              </Button>
            </div>
          </label>
          <label>
            <div style={{ marginBottom: "var(--space-1)" }}>接口地址</div>
            <input
              className="input"
              value={baseUrl}
              onChange={(e) => setBaseUrl(e.target.value)}
              placeholder="https://api.openai.com/v1"
            />
          </label>
          <label>
            <div style={{ marginBottom: "var(--space-1)" }}>模型</div>
            <input
              className="input"
              value={model}
              onChange={(e) => setModel(e.target.value)}
              placeholder="gpt-4o-mini"
            />
          </label>
          <div style={{ display: "flex", gap: "var(--space-2)" }}>
            <Button variant="primary" onClick={saveKey}>
              保存 AI 配置
            </Button>
            <Button onClick={test} disabled={testing}>
              测试连接
            </Button>
          </div>
          <p className="muted" style={{ fontSize: "var(--font-size-sm)" }}>
            隐私提示：开启后，你提交的文本会发送到上述接口地址。Key 保存在本机数据库，不会写入日志或上传到其他服务。
          </p>
        </>
      )}
      {testResult && (
        <p className={testResult.startsWith("连接正常") || testResult === "已保存到本机" ? "text-success" : "text-danger"}>
          {testResult}
        </p>
      )}
    </div>
  );
}
