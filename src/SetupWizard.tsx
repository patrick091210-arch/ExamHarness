import { useEffect, useState } from "react";
import {
  completeOnboarding,
  fetchRemoteModels,
  getSettings,
  loadMockBank,
  saveSettings,
  setSecret,
  testServiceConnection,
} from "./api";
import {
  COMMON_EMBED_MODELS,
  PROVIDER_PRESETS,
  detectProviderPreset,
  isLocalUrl,
} from "./providers";
import type {
  AppSettings,
  OnboardingState,
  RemoteModelInfo,
  ServiceTestResult,
} from "./types";

type ModeChoice = "demo" | "local" | "cloud";
type EmbedStrategy = "offline" | "same_as_llm" | "custom";

const STEPS = [
  { id: 0, title: "选择方式" },
  { id: 1, title: "文档识别" },
  { id: 2, title: "AI 模型" },
  { id: 3, title: "智能搜题" },
  { id: 4, title: "检查并开始" },
];

export function SetupWizard({
  mode = "first-launch",
  defaultTemplate = "mixed",
  onFinished,
  onCancel,
}: {
  mode?: "first-launch" | "settings-rerun";
  defaultTemplate?: string;
  onFinished: (onboarding: OnboardingState | null, settings: AppSettings | null) => void;
  onCancel?: () => void;
}) {
  const [step, setStep] = useState(0);
  const [choice, setChoice] = useState<ModeChoice>("local");
  const [settings, setSettings] = useState<AppSettings | null>(null);

  // Editable draft fields across the wizard
  const [mineruMode, setMineruMode] = useState<"cloud" | "custom">("cloud");
  const [mineruEndpoint, setMineruEndpoint] = useState("https://mineru.net");
  const [mineruKey, setMineruKey] = useState("");
  const [mineruKeySaved, setMineruKeySaved] = useState(false);

  const [llmPresetId, setLlmPresetId] = useState("lmstudio");
  const [llmEndpoint, setLlmEndpoint] = useState("http://127.0.0.1:1234/v1");
  const [llmModel, setLlmModel] = useState("local-model");
  const [llmKey, setLlmKey] = useState("");
  const [llmKeySaved, setLlmKeySaved] = useState(false);
  const [llmModels, setLlmModels] = useState<RemoteModelInfo[]>([]);

  const [embedStrategy, setEmbedStrategy] = useState<EmbedStrategy>("offline");
  const [embedPresetId, setEmbedPresetId] = useState("lmstudio");
  const [embedEndpoint, setEmbedEndpoint] = useState("http://127.0.0.1:1234/v1");
  const [embedModel, setEmbedModel] = useState("mock-embed");
  const [embedKey, setEmbedKey] = useState("");
  const [embedKeySaved, setEmbedKeySaved] = useState(false);
  const [embedModels, setEmbedModels] = useState<RemoteModelInfo[]>([]);
  const [detectedDims, setDetectedDims] = useState<number | null>(null);

  // Per-step live progress & test feedback
  const [loadingInit, setLoadingInit] = useState(true);
  const [testing, setTesting] = useState<string | null>(null);
  const [fetchingModels, setFetchingModels] = useState<"llm" | "embedding" | null>(null);
  const [saving, setSaving] = useState(false);
  const [savingStage, setSavingStage] = useState("");
  const [error, setError] = useState<string | null>(null);

  const [mineruResult, setMineruResult] = useState<ServiceTestResult | null>(null);
  const [llmResult, setLlmResult] = useState<ServiceTestResult | null>(null);
  const [embedResult, setEmbedResult] = useState<ServiceTestResult | null>(null);
  const [typesetResult, setTypesetResult] = useState<ServiceTestResult | null>(null);

  useEffect(() => {
    let active = true;
    getSettings()
      .then((s) => {
        if (!active) return;
        setSettings(s);
        setMineruMode(s.mineru_mode === "custom" ? "custom" : "cloud");
        setMineruEndpoint(s.mineru_endpoint || "https://mineru.net");
        setMineruKeySaved(s.mineru_key_saved);

        const detectedLlm = detectProviderPreset(s.llm_endpoint);
        setLlmPresetId(detectedLlm.id);
        setLlmEndpoint(s.llm_endpoint || detectedLlm.endpoint);
        setLlmModel(s.llm_model || detectedLlm.defaultLlmModel);
        setLlmKeySaved(s.llm_key_saved);

        const detectedEmbed = detectProviderPreset(s.embedding_endpoint);
        setEmbedPresetId(detectedEmbed.id);
        setEmbedEndpoint(s.embedding_endpoint || detectedEmbed.endpoint);
        setEmbedModel(s.embedding_model || "mock-embed");
        setEmbedKeySaved(s.embedding_key_saved);
        setDetectedDims(s.embedding_dimensions ?? null);

        if (s.embedding_model === "mock-embed") {
          setEmbedStrategy("offline");
        } else if (s.embedding_endpoint === s.llm_endpoint) {
          setEmbedStrategy("same_as_llm");
        } else {
          setEmbedStrategy("custom");
        }

        if (s.adapter_mode === "mock" && !s.mineru_key_saved && !s.llm_key_saved) {
          setChoice("demo");
        } else if (isLocalUrl(s.llm_endpoint)) {
          setChoice("local");
        } else {
          setChoice("cloud");
        }
      })
      .catch((err) => {
        if (active) setError(String(err));
      })
      .finally(() => {
        if (active) setLoadingInit(false);
      });
    return () => {
      active = false;
    };
  }, []);

  function applyModeChoice(next: ModeChoice) {
    setChoice(next);
    setError(null);
    if (next === "local") {
      const lm = PROVIDER_PRESETS.find((p) => p.id === "lmstudio")!;
      setLlmPresetId(lm.id);
      setLlmEndpoint(lm.endpoint);
      setLlmModel(lm.defaultLlmModel);
      setEmbedPresetId(lm.id);
      setEmbedEndpoint(lm.endpoint);
      setEmbedStrategy("same_as_llm");
      setEmbedModel(lm.defaultEmbedModel);
    } else if (next === "cloud") {
      const currentPreset = detectProviderPreset(llmEndpoint);
      if (currentPreset.category === "local") {
        const ds = PROVIDER_PRESETS.find((p) => p.id === "deepseek")!;
        setLlmPresetId(ds.id);
        setLlmEndpoint(ds.endpoint);
        setLlmModel(ds.defaultLlmModel);
        setEmbedStrategy("offline");
        setEmbedModel("mock-embed");
      }
    }
  }

  function applyLlmPreset(id: string) {
    setLlmPresetId(id);
    const preset = PROVIDER_PRESETS.find((p) => p.id === id);
    if (!preset || id === "custom") return;
    setLlmEndpoint(preset.endpoint);
    if (preset.defaultLlmModel) setLlmModel(preset.defaultLlmModel);
    setLlmResult(null);
    if (embedStrategy === "same_as_llm") {
      setEmbedEndpoint(preset.endpoint);
      if (preset.defaultEmbedModel && preset.defaultEmbedModel !== "mock-embed") {
        setEmbedModel(preset.defaultEmbedModel);
      }
    }
  }

  function applyEmbedPreset(id: string) {
    setEmbedPresetId(id);
    const preset = PROVIDER_PRESETS.find((p) => p.id === id);
    if (!preset || id === "custom") return;
    setEmbedEndpoint(preset.endpoint);
    if (preset.defaultEmbedModel) setEmbedModel(preset.defaultEmbedModel);
    setEmbedResult(null);
  }

  async function pullModels(target: "llm" | "embedding") {
    const endpoint = target === "llm" ? llmEndpoint : effectiveEmbedEndpoint();
    const key = target === "llm" ? llmKey : effectiveEmbedKey();
    const secretName = target === "llm" ? "llm_api" : embedStrategy === "same_as_llm" ? "llm_api" : "embedding_api";
    setFetchingModels(target);
    setError(null);
    try {
      const list = await fetchRemoteModels(endpoint, secretName, key || undefined);
      if (target === "llm") {
        setLlmModels(list);
        if (!llmModel.trim() || llmModel === "local-model") {
          const chat = list.find((m) => !m.isEmbedding) ?? list[0];
          if (chat) setLlmModel(chat.id);
        }
      } else {
        setEmbedModels(list);
        const emb = list.find((m) => m.isEmbedding) ?? list[0];
        if (emb && (embedModel === "mock-embed" || !embedModel.trim())) {
          setEmbedModel(emb.id);
        }
      }
    } catch (err) {
      setError(`拉取模型列表失败：${String(err).replace(/^Error:\s*/, "")}`);
    } finally {
      setFetchingModels(null);
    }
  }

  function effectiveEmbedEndpoint(): string {
    return embedStrategy === "same_as_llm" ? llmEndpoint : embedEndpoint;
  }

  function effectiveEmbedModel(): string {
    return embedStrategy === "offline" ? "mock-embed" : embedModel;
  }

  function effectiveEmbedKey(): string {
    if (embedStrategy === "offline") return "";
    if (embedStrategy === "same_as_llm") return llmKey;
    return embedKey;
  }

  async function testOne(service: "mineru" | "llm" | "embedding" | "typeset") {
    setTesting(service);
    setError(null);
    try {
      const res = await testServiceConnection(
        service === "mineru"
          ? {
              service: "mineru",
              endpoint: mineruEndpoint,
              mineruMode,
              apiKey: mineruKey || null,
            }
          : service === "llm"
            ? {
                service: "llm",
                endpoint: llmEndpoint,
                model: llmModel,
                apiKey: llmKey || null,
              }
            : service === "embedding"
              ? {
                  service: "embedding",
                  endpoint: effectiveEmbedEndpoint(),
                  model: effectiveEmbedModel(),
                  apiKey: effectiveEmbedKey() || null,
                }
              : {
                  service: "typeset",
                  endpoint: "",
                },
      );
      if (service === "mineru") setMineruResult(res);
      if (service === "llm") {
        setLlmResult(res);
        if (res.detectedModels.length > 0) setLlmModels(res.detectedModels);
      }
      if (service === "embedding") {
        setEmbedResult(res);
        if (res.detectedModels.length > 0) setEmbedModels(res.detectedModels);
        if (res.detectedDimensions) setDetectedDims(res.detectedDimensions);
      }
      if (service === "typeset") setTypesetResult(res);
    } catch (err) {
      setError(String(err));
    } finally {
      setTesting(null);
    }
  }

  async function runSummaryChecks() {
    setTesting("all");
    setError(null);
    try {
      const [m, l, e, t] = await Promise.all([
        testServiceConnection({
          service: "mineru",
          endpoint: mineruEndpoint,
          mineruMode,
          apiKey: mineruKey || null,
        }),
        testServiceConnection({
          service: "llm",
          endpoint: llmEndpoint,
          model: llmModel,
          apiKey: llmKey || null,
        }),
        testServiceConnection({
          service: "embedding",
          endpoint: effectiveEmbedEndpoint(),
          model: effectiveEmbedModel(),
          apiKey: effectiveEmbedKey() || null,
        }),
        testServiceConnection({ service: "typeset", endpoint: "" }),
      ]);
      setMineruResult(m);
      setLlmResult(l);
      setEmbedResult(e);
      setTypesetResult(t);
      if (e.detectedDimensions) setDetectedDims(e.detectedDimensions);
    } catch (err) {
      setError(String(err));
    } finally {
      setTesting(null);
    }
  }

  async function finishDemoMode() {
    setSaving(true);
    setError(null);
    try {
      setSavingStage("正在准备内置示例题库并建立索引…");
      await loadMockBank();
      setSavingStage("正在保存设置…");
      const onboarding = await completeOnboarding(true, defaultTemplate);
      const latest = await getSettings();
      onFinished(onboarding, latest);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
      setSavingStage("");
    }
  }

  async function finishLiveSetup() {
    if (!settings) return;
    setSaving(true);
    setError(null);
    try {
      setSavingStage("正在安全保存密钥到系统钥匙串…");
      if (mineruKey.trim()) {
        await setSecret("mineru_api", mineruKey.trim());
      }
      if (llmKey.trim()) {
        await setSecret("llm_api", llmKey.trim());
      }
      const finalEmbedKey = effectiveEmbedKey().trim();
      if (finalEmbedKey) {
        await setSecret("embedding_api", finalEmbedKey);
      }

      setSavingStage("正在写入接口与模型配置…");
      const nextSettings: AppSettings = {
        ...settings,
        adapter_mode: "live",
        mineru_mode: mineruMode,
        mineru_endpoint: mineruEndpoint.trim() || "https://mineru.net",
        llm_endpoint: llmEndpoint.trim() || "https://api.openai.com/v1",
        llm_model: llmModel.trim() || "gpt-4o-mini",
        embedding_endpoint:
          embedStrategy === "offline"
            ? settings.embedding_endpoint || "https://api.openai.com/v1"
            : effectiveEmbedEndpoint().trim() || "http://127.0.0.1:1234/v1",
        embedding_model: effectiveEmbedModel().trim() || "mock-embed",
        embedding_dimensions: detectedDims ?? settings.embedding_dimensions ?? null,
        onboarding_complete: true,
      };
      const saved = await saveSettings(nextSettings);

      setSavingStage("正在完成初始化…");
      const onboarding =
        mode === "first-launch"
          ? await completeOnboarding(false, defaultTemplate)
          : null;
      onFinished(onboarding, saved);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
      setSavingStage("");
    }
  }

  async function handleNextFromStep0() {
    if (choice === "demo") {
      await finishDemoMode();
      return;
    }
    setStep(1);
  }

  function goToStep(nextStep: number) {
    setError(null);
    setStep(nextStep);
    if (nextStep === 4) {
      void runSummaryChecks();
    }
  }

  if (loadingInit) {
    return (
      <div className="wizard-shell">
        <div className="wizard-loading">
          <div className="inline-bar inline-bar-indeterminate">
            <span />
          </div>
          <p className="muted">正在读取当前配置…</p>
        </div>
      </div>
    );
  }

  const llmPresetsToShow =
    choice === "local"
      ? PROVIDER_PRESETS.filter((p) => p.category === "local" || p.category === "custom")
      : PROVIDER_PRESETS;

  return (
    <div className="wizard-shell">
      <header className="wizard-header">
        <div>
          <h1 id="wizard-title">
            {mode === "first-launch" ? "欢迎使用 APForge" : "配置引导向导"}
          </h1>
          <p className="muted">
            跟着下面几个简单步骤完成连接，每一步都可以现场测试，随时都能在设置里改。
          </p>
        </div>
        {onCancel && (
          <button className="btn" type="button" onClick={onCancel} disabled={saving}>
            返回设置
          </button>
        )}
      </header>

      <ol className="wizard-stepper" aria-label="配置步骤">
        {STEPS.map((s) => {
          const state = s.id < step ? "done" : s.id === step ? "current" : "upcoming";
          return (
            <li key={s.id} className={`wizard-step wizard-step-${state}`}>
              <button
                type="button"
                className="wizard-step-btn"
                disabled={saving || (choice === "demo" && s.id > 0)}
                onClick={() => goToStep(s.id)}
              >
                <span className="wizard-step-dot" aria-hidden="true">
                  {state === "done" ? "✓" : s.id + 1}
                </span>
                <span>{s.title}</span>
              </button>
            </li>
          );
        })}
      </ol>

      {saving && (
        <div className="wizard-progress-box" role="status">
          <div className="inline-bar inline-bar-indeterminate">
            <span />
          </div>
          <p className="caption">{savingStage || "正在保存配置…"}</p>
        </div>
      )}

      {error && (
        <p className="status-error wizard-alert" role="alert">
          {error}
        </p>
      )}

      {/* Step 0: Choose usage path */}
      {step === 0 && (
        <section className="wizard-body">
          <h2>第 1 步：您想怎么使用 APForge？</h2>
          <p className="muted">不用担心选错，所有选项以后都可以随时切换。</p>
          <div className="mode-card-grid">
            <button
              type="button"
              className={`mode-card ${choice === "demo" ? "mode-card-selected" : ""}`}
              aria-pressed={choice === "demo"}
              onClick={() => applyModeChoice("demo")}
            >
              <div className="mode-card-top">
                <strong>先用示例题体验</strong>
                <span className="pill pill-ok">免配置</span>
              </div>
              <p className="muted">
                不联网、不需要任何 API 密钥。自动载入内置 AP 微积分 BC 样例，10 秒体验核对、搜题、组卷与导出 PDF。
              </p>
            </button>

            <button
              type="button"
              className={`mode-card ${choice === "local" ? "mode-card-selected" : ""}`}
              aria-pressed={choice === "local"}
              onClick={() => applyModeChoice("local")}
            >
              <div className="mode-card-top">
                <strong>连接本机免费模型</strong>
                <span className="pill">LM Studio / Ollama</span>
              </div>
              <p className="muted">
                使用自己电脑上运行的 LM Studio 或 Ollama（支持 Qwen、Llama 及 Qwen3-Embedding 等），零 API 费用且隐私不出本机。
              </p>
            </button>

            <button
              type="button"
              className={`mode-card ${choice === "cloud" ? "mode-card-selected" : ""}`}
              aria-pressed={choice === "cloud"}
              onClick={() => applyModeChoice("cloud")}
            >
              <div className="mode-card-top">
                <strong>连接云端 API 或自定义接口</strong>
                <span className="pill">最自由</span>
              </div>
              <p className="muted">
                支持 DeepSeek、硅基流动、阿里云百炼、智谱、OpenAI、OpenRouter、Gemini 以及任意自定义 OpenAI 兼容接口。
              </p>
            </button>
          </div>

          <div className="wizard-actions">
            {mode === "first-launch" && (
              <button
                className="btn"
                type="button"
                disabled={saving}
                onClick={async () => {
                  setSaving(true);
                  try {
                    const onboarding = await completeOnboarding(true, defaultTemplate);
                    const latest = await getSettings();
                    onFinished(onboarding, latest);
                  } catch (err) {
                    setError(String(err));
                  } finally {
                    setSaving(false);
                  }
                }}
              >
                跳过，稍后设置
              </button>
            )}
            <button
              className="btn-prominent"
              type="button"
              disabled={saving}
              onClick={() => void handleNextFromStep0()}
            >
              {choice === "demo" ? "载入示例题并开始体验" : "下一步：配置文档识别 →"}
            </button>
          </div>
        </section>
      )}

      {/* Step 1: Document recognition (MinerU) */}
      {step === 1 && (
        <section className="wizard-body">
          <h2>第 2 步：配置文档识别服务（MinerU）</h2>
          <p className="muted">
            文档识别负责把 PDF 试卷或扫描图片转成可编辑的文字、LaTeX 公式和高清配图。如暂时只做组卷或稍后再填，也可以直接跳过。
          </p>

          <div className="segmented-row">
            <button
              type="button"
              className={`btn ${mineruMode === "cloud" ? "btn-selected" : ""}`}
              onClick={() => {
                setMineruMode("cloud");
                if (!mineruEndpoint || isLocalUrl(mineruEndpoint)) {
                  setMineruEndpoint("https://mineru.net");
                }
                setMineruResult(null);
              }}
            >
              MinerU 官方云端（推荐）
            </button>
            <button
              type="button"
              className={`btn ${mineruMode === "custom" ? "btn-selected" : ""}`}
              onClick={() => {
                setMineruMode("custom");
                if (mineruEndpoint === "https://mineru.net") {
                  setMineruEndpoint("http://127.0.0.1:8000");
                }
                setMineruResult(null);
              }}
            >
              本机 / 自建 MinerU 接口
            </button>
          </div>

          <label className="field">
            服务地址（API Endpoint，可自由修改）
            <input
              value={mineruEndpoint}
              placeholder={mineruMode === "cloud" ? "https://mineru.net" : "http://127.0.0.1:8000"}
              onChange={(e) => {
                setMineruEndpoint(e.target.value);
                setMineruResult(null);
              }}
            />
          </label>

          <label className="field">
            API 密钥（保存在 macOS 钥匙串）
            <input
              type="password"
              autoComplete="off"
              value={mineruKey}
              placeholder={
                mineruKeySaved
                  ? "已保存密钥（留空则保持不变，输入新密钥可覆盖）"
                  : mineruMode === "cloud"
                    ? "在 mineru.net 申请并粘贴 Token"
                    : "本机自建服务如无鉴权可留空"
              }
              onChange={(e) => setMineruKey(e.target.value)}
            />
          </label>

          <TestBar
            busy={testing === "mineru"}
            label="测试文档识别连接"
            result={mineruResult}
            onTest={() => void testOne("mineru")}
          />

          <div className="wizard-actions">
            <button className="btn" type="button" onClick={() => goToStep(0)}>
              ← 上一步
            </button>
            <button className="btn" type="button" onClick={() => goToStep(2)}>
              暂时跳过
            </button>
            <button className="btn-prominent" type="button" onClick={() => goToStep(2)}>
              下一步：配置 AI 模型 →
            </button>
          </div>
        </section>
      )}

      {/* Step 2: AI Model (LLM) */}
      {step === 2 && (
        <section className="wizard-body">
          <h2>第 3 步：配置 AI 模型（拆题、组卷与公式修复）</h2>
          <p className="muted">
            可选择任意常用服务商，或直接填写您的自定义 OpenAI 兼容接口地址与模型名称。支持一键自动拉取可用模型。
          </p>

          <label className="field">
            服务商快捷预设
            <select value={llmPresetId} onChange={(e) => applyLlmPreset(e.target.value)}>
              {llmPresetsToShow.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}（{p.badge}）
                </option>
              ))}
            </select>
          </label>
          <p className="caption" style={{ marginTop: -8, marginBottom: 12 }}>
            {PROVIDER_PRESETS.find((p) => p.id === llmPresetId)?.description}
          </p>

          <label className="field">
            API 接口地址（Base URL，自动兼容是否带 /v1）
            <input
              value={llmEndpoint}
              placeholder="例如：http://127.0.0.1:1234/v1 或 https://api.deepseek.com/v1"
              onChange={(e) => {
                setLlmEndpoint(e.target.value);
                setLlmPresetId(detectProviderPreset(e.target.value).id);
                setLlmResult(null);
              }}
            />
          </label>

          <label className="field">
            API 密钥{isLocalUrl(llmEndpoint) ? "（本机服务通常可留空）" : "（必填，保存在 macOS 钥匙串）"}
            <input
              type="password"
              autoComplete="off"
              value={llmKey}
              placeholder={
                llmKeySaved
                  ? "已保存密钥（留空则保持不变）"
                  : PROVIDER_PRESETS.find((p) => p.id === llmPresetId)?.keyHint || "输入 API Key"
              }
              onChange={(e) => setLlmKey(e.target.value)}
            />
          </label>

          <div className="field">
            <span>模型名称（可自由手填，或点右侧自动拉取）</span>
            <div className="input-with-btn">
              <input
                value={llmModel}
                placeholder="例如：gpt-4o-mini、deepseek-chat、qwen2.5"
                onChange={(e) => setLlmModel(e.target.value)}
              />
              <button
                className="btn"
                type="button"
                disabled={fetchingModels === "llm" || !llmEndpoint.trim()}
                onClick={() => void pullModels("llm")}
              >
                {fetchingModels === "llm" ? "正在拉取…" : "拉取可用模型"}
              </button>
            </div>
          </div>

          {fetchingModels === "llm" && (
            <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 8 }}>
              <span />
            </div>
          )}

          {llmModels.length > 0 && (
            <div className="model-picker">
              <span className="caption">点击选择已发现的模型（共 {llmModels.length} 个）：</span>
              <div className="chip-row" style={{ padding: "6px 0 0" }}>
                {llmModels
                  .filter((m) => !m.isEmbedding)
                  .slice(0, 12)
                  .map((m) => (
                    <button
                      key={m.id}
                      type="button"
                      className={`btn ${llmModel === m.id ? "btn-selected" : ""}`}
                      onClick={() => setLlmModel(m.id)}
                    >
                      {m.id}
                    </button>
                  ))}
              </div>
            </div>
          )}

          <TestBar
            busy={testing === "llm"}
            label="测试 AI 模型连接"
            result={llmResult}
            onTest={() => void testOne("llm")}
          />

          <div className="wizard-actions">
            <button className="btn" type="button" onClick={() => goToStep(1)}>
              ← 上一步
            </button>
            <button className="btn-prominent" type="button" onClick={() => goToStep(3)}>
              下一步：配置智能搜题 →
            </button>
          </div>
        </section>
      )}

      {/* Step 3: Embedding (Semantic Search) */}
      {step === 3 && (
        <section className="wizard-body">
          <h2>第 4 步：配置智能搜题（向量模型）</h2>
          <p className="muted">
            智能搜题用于按知识点语义搜索题目和找相似题。支持任意维度的向量模型（包括 LM Studio 上的 Qwen3-Embedding-4B-GGUF），也可直接使用免联网的内置索引。
          </p>

          <div className="segmented-row">
            <button
              type="button"
              className={`btn ${embedStrategy === "offline" ? "btn-selected" : ""}`}
              onClick={() => {
                setEmbedStrategy("offline");
                setEmbedModel("mock-embed");
                setEmbedResult(null);
              }}
            >
              内置离线索引（最稳）
            </button>
            <button
              type="button"
              className={`btn ${embedStrategy === "same_as_llm" ? "btn-selected" : ""}`}
              onClick={() => {
                setEmbedStrategy("same_as_llm");
                setEmbedEndpoint(llmEndpoint);
                if (embedModel === "mock-embed") {
                  const preset = detectProviderPreset(llmEndpoint);
                  setEmbedModel(
                    preset.defaultEmbedModel !== "mock-embed"
                      ? preset.defaultEmbedModel
                      : "text-embedding-qwen3-embedding-4b",
                  );
                }
                setEmbedResult(null);
              }}
            >
              与 AI 模型同一服务
            </button>
            <button
              type="button"
              className={`btn ${embedStrategy === "custom" ? "btn-selected" : ""}`}
              onClick={() => {
                setEmbedStrategy("custom");
                if (embedModel === "mock-embed") setEmbedModel("bge-m3");
                setEmbedResult(null);
              }}
            >
              单独配置向量服务
            </button>
          </div>

          {embedStrategy === "offline" && (
            <p className="caption">
              已启用内置离线向量索引（384 维），无需联网或额外模型，依然支持关键词 + 语义混合搜题。
            </p>
          )}

          {embedStrategy !== "offline" && (
            <>
              {embedStrategy === "custom" && (
                <>
                  <label className="field">
                    向量服务商预设
                    <select value={embedPresetId} onChange={(e) => applyEmbedPreset(e.target.value)}>
                      {PROVIDER_PRESETS.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}（{p.badge}）
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="field">
                    向量 API 地址（Base URL）
                    <input
                      value={embedEndpoint}
                      placeholder="例如：http://127.0.0.1:1234/v1 或 http://127.0.0.1:11434/v1"
                      onChange={(e) => {
                        setEmbedEndpoint(e.target.value);
                        setEmbedPresetId(detectProviderPreset(e.target.value).id);
                        setEmbedResult(null);
                      }}
                    />
                  </label>
                  <label className="field">
                    向量服务密钥{isLocalUrl(embedEndpoint) ? "（本机可留空）" : "（云端必填）"}
                    <input
                      type="password"
                      autoComplete="off"
                      value={embedKey}
                      placeholder={embedKeySaved ? "已保存密钥（留空保持不变）" : "输入向量服务 API Key"}
                      onChange={(e) => setEmbedKey(e.target.value)}
                    />
                  </label>
                </>
              )}

              <div className="field">
                <span>向量模型名称（支持自由输入任意模型名，维度自动探测）</span>
                <div className="input-with-btn">
                  <input
                    list="common-embed-models"
                    value={embedModel}
                    placeholder="例如：text-embedding-qwen3-embedding-4b、bge-m3、text-embedding-3-small"
                    onChange={(e) => {
                      setEmbedModel(e.target.value);
                      setEmbedResult(null);
                    }}
                  />
                  <datalist id="common-embed-models">
                    {COMMON_EMBED_MODELS.map((m) => (
                      <option key={m.id} value={m.id}>
                        {m.label} · {m.note}
                      </option>
                    ))}
                  </datalist>
                  <button
                    className="btn"
                    type="button"
                    disabled={fetchingModels === "embedding" || !effectiveEmbedEndpoint().trim()}
                    onClick={() => void pullModels("embedding")}
                  >
                    {fetchingModels === "embedding" ? "正在拉取…" : "拉取向量模型"}
                  </button>
                </div>
              </div>

              {fetchingModels === "embedding" && (
                <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 8 }}>
                  <span />
                </div>
              )}

              {embedModels.length > 0 && (
                <div className="model-picker">
                  <span className="caption">已发现的模型（向量模型已置前）：</span>
                  <div className="chip-row" style={{ padding: "6px 0 0" }}>
                    {embedModels
                      .slice()
                      .sort((a, b) => Number(b.isEmbedding) - Number(a.isEmbedding))
                      .slice(0, 12)
                      .map((m) => (
                        <button
                          key={m.id}
                          type="button"
                          className={`btn ${embedModel === m.id ? "btn-selected" : ""}`}
                          onClick={() => setEmbedModel(m.id)}
                        >
                          {m.isEmbedding ? "★ " : ""}
                          {m.id}
                        </button>
                      ))}
                  </div>
                </div>
              )}
            </>
          )}

          <TestBar
            busy={testing === "embedding"}
            label="测试智能搜题（实测向量维度）"
            result={embedResult}
            onTest={() => void testOne("embedding")}
          />

          <div className="wizard-actions">
            <button className="btn" type="button" onClick={() => goToStep(2)}>
              ← 上一步
            </button>
            <button className="btn-prominent" type="button" onClick={() => goToStep(4)}>
              下一步：核对全部连接 →
            </button>
          </div>
        </section>
      )}

      {/* Step 4: Summary & Save */}
      {step === 4 && (
        <section className="wizard-body">
          <h2>第 5 步：核对服务状态并开始使用</h2>
          <p className="muted">
            下面是即将保存的四项核心服务状态。即使某一项暂时未连通，也可以先保存进入主界面，稍后在设置里微调。
          </p>

          {testing === "all" && (
            <div className="wizard-progress-box" role="status">
              <div className="inline-bar inline-bar-indeterminate">
                <span />
              </div>
              <p className="caption">正在并发检测四项服务连接状态…</p>
            </div>
          )}

          <div className="summary-grid">
            <SummaryRow
              title="文档识别（MinerU）"
              subtitle={`${mineruMode === "cloud" ? "云端" : "自建"} · ${mineruEndpoint}`}
              result={mineruResult}
              onFix={() => goToStep(1)}
            />
            <SummaryRow
              title="AI 模型"
              subtitle={`${llmModel || "未填模型"} · ${llmEndpoint}`}
              result={llmResult}
              onFix={() => goToStep(2)}
            />
            <SummaryRow
              title="智能搜题（向量）"
              subtitle={
                embedStrategy === "offline"
                  ? "内置离线索引（384 维）"
                  : `${effectiveEmbedModel()}${detectedDims ? `（${detectedDims} 维）` : ""} · ${effectiveEmbedEndpoint()}`
              }
              result={embedResult}
              onFix={() => goToStep(3)}
            />
            <SummaryRow
              title="高精度 PDF 排版"
              subtitle="内置 Tectonic / 系统 TeX"
              result={typesetResult}
            />
          </div>

          <div className="wizard-actions">
            <button className="btn" type="button" onClick={() => goToStep(3)} disabled={saving}>
              ← 上一步
            </button>
            <button
              className="btn"
              type="button"
              onClick={() => void runSummaryChecks()}
              disabled={testing === "all" || saving}
            >
              {testing === "all" ? "检测中…" : "全部重新检测"}
            </button>
            <button
              className="btn-prominent"
              type="button"
              disabled={saving}
              onClick={() => void finishLiveSetup()}
            >
              {saving ? "保存中…" : "保存配置并开始使用"}
            </button>
          </div>
        </section>
      )}
    </div>
  );
}

function TestBar({
  busy,
  label,
  result,
  onTest,
}: {
  busy: boolean;
  label: string;
  result: ServiceTestResult | null;
  onTest: () => void;
}) {
  return (
    <div className="test-bar">
      <div className="test-bar-row">
        <button className="btn" type="button" disabled={busy} onClick={onTest}>
          {busy ? "正在测试连接…" : label}
        </button>
        {result && (
          <span
            className={
              result.light === "green"
                ? "status-ok"
                : result.light === "yellow"
                  ? "status-review"
                  : "status-error"
            }
          >
            {result.light === "green" ? "● " : result.light === "yellow" ? "▲ " : "✕ "}
            {result.friendlyMessage}
            {result.latencyMs > 0 ? `（${result.latencyMs} ms）` : ""}
          </span>
        )}
      </div>
      {busy && (
        <div className="inline-bar inline-bar-indeterminate">
          <span />
        </div>
      )}
    </div>
  );
}

function SummaryRow({
  title,
  subtitle,
  result,
  onFix,
}: {
  title: string;
  subtitle: string;
  result: ServiceTestResult | null;
  onFix?: () => void;
}) {
  const light = result?.light;
  const tone =
    light === "green" ? "status-ok" : light === "yellow" ? "status-review" : light === "red" ? "status-error" : "muted";
  const icon = light === "green" ? "●" : light === "yellow" ? "▲" : light === "red" ? "✕" : "○";
  return (
    <div className="summary-row">
      <div className="summary-row-info">
        <strong>{title}</strong>
        <span className="caption">{subtitle}</span>
        <span className={tone}>
          {icon} {result ? result.friendlyMessage : "等待检测…"}
        </span>
      </div>
      {onFix && (
        <button className="btn" type="button" onClick={onFix}>
          修改
        </button>
      )}
    </div>
  );
}
