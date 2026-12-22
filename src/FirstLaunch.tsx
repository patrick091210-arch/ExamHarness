import { useEffect, useState, type ReactNode } from "react";
import { completeOnboarding, getOnboarding, loadMockBank, pickImportFile, setSecret } from "./api";
import { copy } from "./copy/zh-Hans";
import type { OnboardingState } from "./types";

type Light = { service: string; light: string; friendly_message: string };

export function FirstLaunch({
  state,
  onDone,
  onImportPath,
  onState,
}: {
  state: OnboardingState;
  onDone: (next: OnboardingState) => void;
  onImportPath: (path: string) => void;
  onState?: (next: OnboardingState) => void;
}) {
  const [lights, setLights] = useState<Light[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [advanced, setAdvanced] = useState(false);
  const [mineruKey, setMineruKey] = useState("");
  const [llmKey, setLlmKey] = useState("");

  async function refresh() {
    setBusy(true);
    setError(null);
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      setLights(await invoke("check_services"));
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    void refresh();
  }, []);

  const mineru = lights.find((item) => item.service === "mineru");
  const llm = lights.find((item) => item.service === "llm");
  const liveReady = state.mineru_key_saved && state.llm_key_saved;

  async function saveLaunchKeys() {
    setBusy(true);
    setError(null);
    try {
      if (mineruKey.trim()) await setSecret("mineru_api", mineruKey.trim());
      if (llmKey.trim()) await setSecret("llm_api", llmKey.trim());
      if (llmKey.trim()) await setSecret("embedding_api", llmKey.trim());
      const next = await getOnboarding();
      onState?.(next);
      await refresh();
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }
  const ready = liveReady && mineru?.light === "green" && llm?.light === "green";

  async function finish(useMock: boolean) {
    setBusy(true);
    setError(null);
    try {
      if (useMock) await loadMockBank();
      const next = await completeOnboarding(useMock, state.default_template || "mixed");
      onDone(next);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function chooseFile() {
    const path = await pickImportFile();
    if (!path) return;
    setBusy(true);
    try {
      const next = await completeOnboarding(false, state.default_template || "mixed");
      onDone(next);
      onImportPath(path);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
      <div className="wizard launch-cards">
        <h1 id="wizard-title">{copy.welcome}</h1>
        <p>{copy.welcomeBody}</p>
        <div className="launch-grid">
          <ServiceCard
            title="① 文档识别服务"
            light={liveReady ? mineru : { service: "mineru", light: "red", friendly_message: "尚未连接文档识别服务。" }}
            onCheck={() => void refresh()}
            busy={busy}
          >
            {!state.mineru_key_saved && (
              <label className="field">
                识别服务密钥
                <input
                  type="password"
                  value={mineruKey}
                  onChange={(e) => setMineruKey(e.target.value)}
                  autoComplete="off"
                />
              </label>
            )}
          </ServiceCard>
          <ServiceCard
            title="② AI 模型"
            light={liveReady ? llm : { service: "llm", light: "red", friendly_message: "尚未连接 AI 模型。" }}
            onCheck={() => void refresh()}
            busy={busy}
          >
            {!state.llm_key_saved && (
              <label className="field">
                AI 模型密钥
                <input
                  type="password"
                  value={llmKey}
                  onChange={(e) => setLlmKey(e.target.value)}
                  autoComplete="off"
                />
              </label>
            )}
          </ServiceCard>
          <section className="launch-card">
            <h2>③ 导入第一份试卷</h2>
            <p className="muted">
              {ready ? "把 PDF 拖到这里，或选择文件。" : "前两项都连通后，就可以导入自己的试卷。"}
            </p>
            <button className="btn-prominent" type="button" disabled={!ready || busy} onClick={() => void chooseFile()}>
              {copy.chooseFile}
            </button>
          </section>
        </div>
        {(!state.mineru_key_saved || !state.llm_key_saved) && (
          <button className="btn" type="button" disabled={busy} onClick={() => void saveLaunchKeys()}>
            保存密钥并检测
          </button>
        )}
        <button className="btn" type="button" onClick={() => setAdvanced((v) => !v)}>
          {advanced ? "收起高级选项" : "高级选项（服务地址、模型名称）"}
        </button>
        {advanced && <p className="caption">服务地址和模型名称在设置 › 高级选项里修改。</p>}
        {error && (
          <p className="status-error" role="alert">
            {error}
          </p>
        )}
        <div className="wizard-actions">
          <button className="btn" type="button" onClick={() => void finish(true)} disabled={busy}>
            {copy.useSample}
          </button>
          <button className="btn" type="button" onClick={() => void finish(false)} disabled={busy}>
            {copy.setupLater}
          </button>
        </div>
      </div>
    </div>
  );
}

function ServiceCard({
  title,
  light,
  onCheck,
  busy,
  children,
}: {
  title: string;
  light?: Light;
  onCheck: () => void;
  busy: boolean;
  children?: ReactNode;
}) {
  const mark = light?.light === "green" ? "●" : light?.light === "yellow" ? "▲" : "✕";
  const tone = light?.light === "green" ? "status-ok" : light?.light === "yellow" ? "status-review" : "status-error";
  return (
    <section className="launch-card">
      <h2>{title}</h2>
      <p className={tone}>
        <span aria-hidden="true">{light ? mark : "○"}</span> {light?.friendly_message ?? "尚未检测"}
      </p>
      {children}
      <button className="btn" type="button" onClick={onCheck} disabled={busy}>
        {copy.checkConnection}
      </button>
    </section>
  );
}
