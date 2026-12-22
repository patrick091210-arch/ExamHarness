import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  engineAvailability,
  fetchRemoteModels,
  getSettings,
  getSubjects,
  inTauri,
  libraryPath,
  pickExportDirectory,
  removeSecret,
  revealLibrary,
  saveSettings,
  setSecret,
  startReindex,
  testServiceConnection,
  waitForTask,
} from "./api";
import { copy, subjectLabel } from "./copy/zh-Hans";
import {
  COMMON_EMBED_MODELS,
  PROVIDER_PRESETS,
  detectProviderPreset,
  isLocalUrl,
} from "./providers";
import { SetupWizard } from "./SetupWizard";
import type {
  AppSettings,
  EngineAvailability,
  RemoteModelInfo,
  ServiceTestResult,
  Subject,
} from "./types";

const PANES = [
  { id: "status", label: copy.paneStatus },
  { id: "services", label: "模型与接口" },
  { id: "storage", label: copy.paneStorage },
  { id: "advanced", label: copy.paneAdvanced },
] as const;

type Pane = (typeof PANES)[number]["id"];
type LightItem = { service: string; light: string; friendly_message: string };

export function SettingsWindow() {
  const saved = localStorage.getItem("settings-pane");
  const [pane, setPane] = useState<Pane>(
    PANES.some((item) => item.id === saved) ? (saved as Pane) : "status",
  );
  const [wizardOpen, setWizardOpen] = useState(false);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [path, setPath] = useState("");
  const [engines, setEngines] = useState<EngineAvailability | null>(null);

  const [lights, setLights] = useState<LightItem[]>([]);
  const [checkingAll, setCheckingAll] = useState(false);
  const [testing, setTesting] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, ServiceTestResult>>({});

  const [secretInputs, setSecretInputs] = useState<Record<string, string>>({});
  const [savingSecret, setSavingSecret] = useState<string | null>(null);

  const [llmModels, setLlmModels] = useState<RemoteModelInfo[]>([]);
  const [embedModels, setEmbedModels] = useState<RemoteModelInfo[]>([]);
  const [fetchingModels, setFetchingModels] = useState<"llm" | "embedding" | null>(null);

  const [reindexing, setReindexing] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const title = wizardOpen
    ? "配置引导向导"
    : (PANES.find((item) => item.id === pane)?.label ?? copy.settingsTitle);

  useEffect(() => {
    document.title = title;
    localStorage.setItem("settings-pane", pane);
    if (inTauri()) void getCurrentWindow().setTitle(title);
  }, [pane, title]);

  async function refreshLights() {
    if (!inTauri()) return;
    setCheckingAll(true);
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      setLights(await invoke<LightItem[]>("check_services"));
    } catch (err) {
      setError(String(err));
    } finally {
      setCheckingAll(false);
    }
  }

  async function loadAll() {
    if (!inTauri()) return;
    try {
      const [s, sub, p, eng] = await Promise.all([
        getSettings(),
        getSubjects(),
        libraryPath(),
        engineAvailability(),
      ]);
      setSettings(s);
      setSubjects(sub);
      setPath(p);
      setEngines(eng);
    } catch (err) {
      setError(String(err));
    }
  }

  useEffect(() => {
    void loadAll();
    void refreshLights();
  }, []);

  async function persist(next: AppSettings, toast?: string) {
    setError(null);
    setNotice(null);
    try {
      const savedNext = await saveSettings(next);
      setSettings(savedNext);
      if (toast) setNotice(toast);
    } catch (err) {
      setError(String(err));
    }
  }

  async function saveKeyFor(name: "mineru_api" | "llm_api" | "embedding_api") {
    const val = (secretInputs[name] || "").trim();
    if (!val) {
      setError(copy.pasteKey);
      return;
    }
    setSavingSecret(name);
    setError(null);
    try {
      const next = await setSecret(name, val);
      setSettings(next);
      setSecretInputs((prev) => ({ ...prev, [name]: "" }));
      setNotice("密钥已安全保存到 macOS 钥匙串。");
    } catch (err) {
      setError(String(err));
    } finally {
      setSavingSecret(null);
    }
  }

  async function clearKeyFor(name: "mineru_api" | "llm_api" | "embedding_api") {
    setSavingSecret(name);
    setError(null);
    try {
      const next = await removeSecret(name);
      setSettings(next);
      setNotice("已从钥匙串移除密钥。");
    } catch (err) {
      setError(String(err));
    } finally {
      setSavingSecret(null);
    }
  }

  async function runSingleTest(service: "mineru" | "llm" | "embedding" | "typeset") {
    if (!settings) return;
    setTesting(service);
    setError(null);
    try {
      const res = await testServiceConnection(
        service === "mineru"
          ? {
              service: "mineru",
              endpoint: settings.mineru_endpoint,
              mineruMode: settings.mineru_mode,
              apiKey: secretInputs.mineru_api?.trim() || null,
            }
          : service === "llm"
            ? {
                service: "llm",
                endpoint: settings.llm_endpoint,
                model: settings.llm_model,
                apiKey: secretInputs.llm_api?.trim() || null,
              }
            : service === "embedding"
              ? {
                  service: "embedding",
                  endpoint: settings.embedding_endpoint,
                  model: settings.embedding_model,
                  apiKey: secretInputs.embedding_api?.trim() || null,
                }
              : { service: "typeset", endpoint: "" },
      );
      setTestResults((prev) => ({ ...prev, [service]: res }));
      if (service === "llm" && res.detectedModels.length > 0) {
        setLlmModels(res.detectedModels);
      }
      if (service === "embedding") {
        if (res.detectedModels.length > 0) setEmbedModels(res.detectedModels);
        if (res.detectedDimensions && res.detectedDimensions !== settings.embedding_dimensions) {
          await persist({ ...settings, embedding_dimensions: res.detectedDimensions });
        }
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setTesting(null);
    }
  }

  async function pullModels(target: "llm" | "embedding") {
    if (!settings) return;
    const endpoint = target === "llm" ? settings.llm_endpoint : settings.embedding_endpoint;
    const secretName = target === "llm" ? "llm_api" : "embedding_api";
    const override = secretInputs[secretName]?.trim() || undefined;
    setFetchingModels(target);
    setError(null);
    try {
      const list = await fetchRemoteModels(endpoint, secretName, override);
      if (target === "llm") {
        setLlmModels(list);
      } else {
        setEmbedModels(list);
      }
      setNotice(`已从接口获取到 ${list.length} 个模型，点击即可选用。`);
    } catch (err) {
      setError(`拉取模型列表失败：${String(err).replace(/^Error:\s*/, "")}`);
    } finally {
      setFetchingModels(null);
    }
  }

  async function runReindex() {
    setReindexing(true);
    setError(null);
    setNotice("正在后台重建智能搜索索引…");
    try {
      const handle = await startReindex();
      await waitForTask(handle.taskId);
      setNotice("智能搜索索引已重建完成。");
      await loadAll();
    } catch (err) {
      setError(String(err));
      setNotice(null);
    } finally {
      setReindexing(false);
    }
  }

  if (wizardOpen) {
    return (
      <div className="settings-shell">
        <div className="settings-body" style={{ gridRow: "1 / -1" }}>
          <SetupWizard
            mode="settings-rerun"
            defaultTemplate={settings?.default_template || "mixed"}
            onCancel={() => setWizardOpen(false)}
            onFinished={(_, updated) => {
              if (updated) setSettings(updated);
              setWizardOpen(false);
              setPane("status");
              void refreshLights();
              setNotice("配置已通过引导向导更新并保存。");
            }}
          />
        </div>
      </div>
    );
  }

  const llmPreset = settings ? detectProviderPreset(settings.llm_endpoint) : PROVIDER_PRESETS[0];
  const embedPreset = settings ? detectProviderPreset(settings.embedding_endpoint) : PROVIDER_PRESETS[0];

  return (
    <div className="settings-shell">
      <div className="settings-toolbar" role="tablist" aria-label={copy.settingsTitle}>
        {PANES.map((item) => (
          <button
            key={item.id}
            role="tab"
            aria-current={pane === item.id ? "page" : undefined}
            onClick={() => {
              setPane(item.id);
              setNotice(null);
            }}
          >
            {item.label}
          </button>
        ))}
        <div style={{ flex: 1 }} />
        <button
          className="btn-prominent settings-wizard-btn"
          type="button"
          onClick={() => setWizardOpen(true)}
        >
          启动配置向导
        </button>
      </div>

      <div className="settings-body">
        {error && (
          <p className="status-error wizard-alert" role="alert">
            {error}
          </p>
        )}
        {notice && (
          <p className="status-ok wizard-notice" role="status">
            {notice}
          </p>
        )}
        {!settings && <p className="muted">{copy.settingsUnavailable}</p>}

        {/* Pane 1: Connection Status */}
        {settings && pane === "status" && (
          <div className="settings-stack">
            <div className="settings-card">
              <div className="settings-card-head">
                <div>
                  <h2>服务连接总览</h2>
                  <p className="caption">
                    当前模式：{settings.adapter_mode === "live" ? "使用我的接口与模型" : "内置示例模式（无需联网）"}
                  </p>
                </div>
                <div className="settings-card-actions">
                  <button
                    className="btn"
                    type="button"
                    disabled={checkingAll}
                    onClick={() => void refreshLights()}
                  >
                    {checkingAll ? "正在检测…" : copy.recheckAll}
                  </button>
                  <button
                    className="btn-prominent"
                    type="button"
                    onClick={() => setWizardOpen(true)}
                  >
                    一步步重新配置
                  </button>
                </div>
              </div>

              {checkingAll && (
                <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 12 }}>
                  <span />
                </div>
              )}

              <div className="summary-grid">
                {lights.map((item) => {
                  const tone =
                    item.light === "green"
                      ? "status-ok"
                      : item.light === "yellow"
                        ? "status-review"
                        : "status-error";
                  const mark = item.light === "green" ? "●" : item.light === "yellow" ? "▲" : "✕";
                  const label =
                    item.service === "mineru"
                      ? "文档识别（MinerU）"
                      : item.service === "llm"
                        ? "AI 模型"
                        : item.service === "embedding"
                          ? "智能搜题（向量）"
                          : "高精度 PDF 排版";
                  return (
                    <div key={item.service} className="summary-row">
                      <div className="summary-row-info">
                        <strong>{label}</strong>
                        <span className={tone}>
                          {mark} {item.friendly_message}
                        </span>
                      </div>
                      {item.service !== "typeset" && (
                        <button
                          className="btn"
                          type="button"
                          onClick={() => setPane("services")}
                        >
                          去设置
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        )}

        {/* Pane 2: Models & Flexible API Endpoints */}
        {settings && pane === "services" && (
          <div className="settings-stack">
            <div className="settings-card">
              <div className="settings-card-head">
                <div>
                  <h2>运行模式</h2>
                  <p className="caption">自由切换离线示例体验，或连接您自己的任意本地/云端接口。</p>
                </div>
              </div>
              <div className="segmented-row">
                <button
                  type="button"
                  className={`btn ${settings.adapter_mode === "live" ? "btn-selected" : ""}`}
                  onClick={() => void persist({ ...settings, adapter_mode: "live" }, "已切换到我的服务模式。")}
                >
                  {copy.usageLive}
                </button>
                <button
                  type="button"
                  className={`btn ${settings.adapter_mode !== "live" ? "btn-selected" : ""}`}
                  onClick={() => void persist({ ...settings, adapter_mode: "mock" }, "已切换到示例题离线模式。")}
                >
                  {copy.usageMock}
                </button>
              </div>
            </div>

            {/* Card A: MinerU */}
            <div className="settings-card">
              <div className="settings-card-head">
                <div>
                  <h2>1. 文档识别服务（MinerU）</h2>
                  <p className="caption">把 PDF / 扫描件解析为 Markdown、公式与配图。</p>
                </div>
                <button
                  className="btn"
                  type="button"
                  disabled={testing === "mineru"}
                  onClick={() => void runSingleTest("mineru")}
                >
                  {testing === "mineru" ? "测试中…" : "测试连接"}
                </button>
              </div>
              {testing === "mineru" && (
                <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 10 }}>
                  <span />
                </div>
              )}
              <ResultLine result={testResults.mineru} />

              <label className="field">
                识别方式
                <select
                  value={settings.mineru_mode}
                  onChange={(e) => {
                    const nextMode = e.target.value;
                    const nextEndpoint =
                      nextMode === "cloud" && isLocalUrl(settings.mineru_endpoint)
                        ? "https://mineru.net"
                        : nextMode === "custom" && settings.mineru_endpoint === "https://mineru.net"
                          ? "http://127.0.0.1:8000"
                          : settings.mineru_endpoint;
                    void persist({ ...settings, mineru_mode: nextMode, mineru_endpoint: nextEndpoint });
                  }}
                >
                  <option value="cloud">{copy.mineruCloud}（API v4）</option>
                  <option value="custom">{copy.mineruCustom}（任意兼容地址）</option>
                </select>
              </label>
              <label className="field">
                接口地址（可自由填写）
                <input
                  value={settings.mineru_endpoint}
                  placeholder="https://mineru.net 或 http://127.0.0.1:8000"
                  onChange={(e) => setSettings({ ...settings, mineru_endpoint: e.target.value })}
                  onBlur={() => void persist(settings, "文档识别地址已保存。")}
                />
              </label>
              <InlineKeyField
                label="文档识别密钥"
                saved={settings.mineru_key_saved}
                value={secretInputs.mineru_api ?? ""}
                busy={savingSecret === "mineru_api"}
                placeholder={settings.mineru_mode === "custom" ? "自建免密服务可留空" : "粘贴 MinerU API Token"}
                onChange={(v) => setSecretInputs((prev) => ({ ...prev, mineru_api: v }))}
                onSave={() => void saveKeyFor("mineru_api")}
                onRemove={() => void clearKeyFor("mineru_api")}
              />
            </div>

            {/* Card B: LLM */}
            <div className="settings-card">
              <div className="settings-card-head">
                <div>
                  <h2>2. AI 模型（拆题 / 组卷 / 公式修复）</h2>
                  <p className="caption">支持所有 OpenAI 兼容接口，直接修改 Base URL 与任意模型名。</p>
                </div>
                <button
                  className="btn"
                  type="button"
                  disabled={testing === "llm"}
                  onClick={() => void runSingleTest("llm")}
                >
                  {testing === "llm" ? "测试中…" : "测试连接"}
                </button>
              </div>
              {testing === "llm" && (
                <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 10 }}>
                  <span />
                </div>
              )}
              <ResultLine result={testResults.llm} />

              <label className="field">
                服务商快捷预设
                <select
                  value={llmPreset.id}
                  onChange={(e) => {
                    const p = PROVIDER_PRESETS.find((item) => item.id === e.target.value);
                    if (!p || p.id === "custom") return;
                    void persist(
                      {
                        ...settings,
                        llm_endpoint: p.endpoint,
                        llm_model: p.defaultLlmModel || settings.llm_model,
                      },
                      `已切换到 ${p.name} 预设。`,
                    );
                  }}
                >
                  {PROVIDER_PRESETS.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}（{p.badge}）
                    </option>
                  ))}
                </select>
              </label>

              <label className="field">
                API 接口地址（Base URL，自动处理 /v1 路径）
                <input
                  value={settings.llm_endpoint}
                  placeholder="https://api.openai.com/v1 或 http://127.0.0.1:1234/v1"
                  onChange={(e) => setSettings({ ...settings, llm_endpoint: e.target.value })}
                  onBlur={() => void persist(settings, "AI 接口地址已保存。")}
                />
              </label>

              <div className="field">
                <span>模型名称（可手填任意名称，或点击拉取列表）</span>
                <div className="input-with-btn">
                  <input
                    value={settings.llm_model}
                    placeholder="gpt-4o-mini / deepseek-chat / qwen2.5"
                    onChange={(e) => setSettings({ ...settings, llm_model: e.target.value })}
                    onBlur={() => void persist(settings, "AI 模型名称已保存。")}
                  />
                  <button
                    className="btn"
                    type="button"
                    disabled={fetchingModels === "llm"}
                    onClick={() => void pullModels("llm")}
                  >
                    {fetchingModels === "llm" ? "拉取中…" : "拉取模型"}
                  </button>
                </div>
              </div>

              {llmModels.length > 0 && (
                <div className="chip-row" style={{ padding: "0 0 10px" }}>
                  {llmModels
                    .filter((m) => !m.isEmbedding)
                    .slice(0, 12)
                    .map((m) => (
                      <button
                        key={m.id}
                        type="button"
                        className={`btn ${settings.llm_model === m.id ? "btn-selected" : ""}`}
                        onClick={() => void persist({ ...settings, llm_model: m.id }, `已选用模型 ${m.id}`)}
                      >
                        {m.id}
                      </button>
                    ))}
                </div>
              )}

              <InlineKeyField
                label="AI 模型密钥"
                saved={settings.llm_key_saved}
                value={secretInputs.llm_api ?? ""}
                busy={savingSecret === "llm_api"}
                placeholder={isLocalUrl(settings.llm_endpoint) ? "本机 LM Studio / Ollama 可留空" : "粘贴 API Key"}
                onChange={(v) => setSecretInputs((prev) => ({ ...prev, llm_api: v }))}
                onSave={() => void saveKeyFor("llm_api")}
                onRemove={() => void clearKeyFor("llm_api")}
              />
            </div>

            {/* Card C: Embedding */}
            <div className="settings-card">
              <div className="settings-card-head">
                <div>
                  <h2>3. 智能搜题（Embedding 向量模型）</h2>
                  <p className="caption">
                    支持任意 OpenAI 兼容 /embeddings 模型（含 LM Studio 的 Qwen3-Embedding-4B-GGUF），维度自动探测
                    {settings.embedding_dimensions ? ` · 当前 ${settings.embedding_dimensions} 维` : ""}。
                  </p>
                </div>
                <button
                  className="btn"
                  type="button"
                  disabled={testing === "embedding"}
                  onClick={() => void runSingleTest("embedding")}
                >
                  {testing === "embedding" ? "实测中…" : "实测向量连接"}
                </button>
              </div>
              {testing === "embedding" && (
                <div className="inline-bar inline-bar-indeterminate" style={{ marginBottom: 10 }}>
                  <span />
                </div>
              )}
              <ResultLine result={testResults.embedding} />

              <label className="field">
                向量服务商预设
                <select
                  value={settings.embedding_model === "mock-embed" ? "offline" : embedPreset.id}
                  onChange={(e) => {
                    if (e.target.value === "offline") {
                      void persist(
                        { ...settings, embedding_model: "mock-embed", embedding_dimensions: 384 },
                        "已切换为内置离线向量索引。",
                      );
                      return;
                    }
                    const p = PROVIDER_PRESETS.find((item) => item.id === e.target.value);
                    if (!p || p.id === "custom") return;
                    void persist(
                      {
                        ...settings,
                        embedding_endpoint: p.endpoint,
                        embedding_model:
                          p.defaultEmbedModel && p.defaultEmbedModel !== "mock-embed"
                            ? p.defaultEmbedModel
                            : settings.embedding_model === "mock-embed"
                              ? "bge-m3"
                              : settings.embedding_model,
                      },
                      `已切换到 ${p.name} 向量预设。`,
                    );
                  }}
                >
                  <option value="offline">内置离线索引（无需联网，384 维）</option>
                  {PROVIDER_PRESETS.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}（{p.badge}）
                    </option>
                  ))}
                </select>
              </label>

              {settings.embedding_model !== "mock-embed" && (
                <>
                  <label className="field">
                    向量 API 接口地址（Base URL）
                    <input
                      value={settings.embedding_endpoint}
                      placeholder="http://127.0.0.1:1234/v1 或 https://api.openai.com/v1"
                      onChange={(e) => setSettings({ ...settings, embedding_endpoint: e.target.value })}
                      onBlur={() => void persist(settings, "向量接口地址已保存。")}
                    />
                  </label>

                  <div className="field">
                    <span>向量模型名称（可自由填写任意名称）</span>
                    <div className="input-with-btn">
                      <input
                        list="settings-embed-models"
                        value={settings.embedding_model}
                        placeholder="text-embedding-qwen3-embedding-4b / bge-m3 / text-embedding-3-small"
                        onChange={(e) => setSettings({ ...settings, embedding_model: e.target.value })}
                        onBlur={() => void persist(settings, "向量模型已保存（切换后可到“排版与存储”重建索引）。")}
                      />
                      <datalist id="settings-embed-models">
                        {COMMON_EMBED_MODELS.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.label} · {m.note}
                          </option>
                        ))}
                      </datalist>
                      <button
                        className="btn"
                        type="button"
                        disabled={fetchingModels === "embedding"}
                        onClick={() => void pullModels("embedding")}
                      >
                        {fetchingModels === "embedding" ? "拉取中…" : "拉取模型"}
                      </button>
                    </div>
                  </div>

                  {embedModels.length > 0 && (
                    <div className="chip-row" style={{ padding: "0 0 10px" }}>
                      {embedModels
                        .slice()
                        .sort((a, b) => Number(b.isEmbedding) - Number(a.isEmbedding))
                        .slice(0, 12)
                        .map((m) => (
                          <button
                            key={m.id}
                            type="button"
                            className={`btn ${settings.embedding_model === m.id ? "btn-selected" : ""}`}
                            onClick={() =>
                              void persist({ ...settings, embedding_model: m.id }, `已选用向量模型 ${m.id}`)
                            }
                          >
                            {m.isEmbedding ? "★ " : ""}
                            {m.id}
                          </button>
                        ))}
                    </div>
                  )}

                  <InlineKeyField
                    label="智能搜题密钥"
                    saved={settings.embedding_key_saved}
                    value={secretInputs.embedding_api ?? ""}
                    busy={savingSecret === "embedding_api"}
                    placeholder={
                      isLocalUrl(settings.embedding_endpoint)
                        ? "本机 LM Studio / Ollama 可留空"
                        : "粘贴向量服务 API Key"
                    }
                    onChange={(v) => setSecretInputs((prev) => ({ ...prev, embedding_api: v }))}
                    onSave={() => void saveKeyFor("embedding_api")}
                    onRemove={() => void clearKeyFor("embedding_api")}
                  />
                </>
              )}
            </div>
          </div>
        )}

        {/* Pane 3: Typesetting & Storage */}
        {settings && pane === "storage" && (
          <div className="settings-stack">
            <div className="settings-card">
              <h2>默认选项与题库存储</h2>
              <label className="field">
                {copy.defaultSubject}
                <select
                  value={settings.default_subject_id ?? ""}
                  onChange={(e) => void persist({ ...settings, default_subject_id: Number(e.target.value) })}
                >
                  {subjects.map((s) => (
                    <option key={s.id} value={s.id}>
                      {subjectLabel(s.code, s.name)}
                    </option>
                  ))}
                </select>
              </label>

              <div className="field">
                <span>默认导出文件夹（首次导出后记住，也可在这里修改）</span>
                <div className="input-with-btn">
                  <input
                    readOnly
                    value={settings.default_export_dir || "每次导出时询问保存位置"}
                  />
                  <button
                    className="btn"
                    type="button"
                    onClick={async () => {
                      const picked = await pickExportDirectory();
                      if (picked) {
                        await persist({ ...settings, default_export_dir: picked }, "已更新默认导出文件夹。");
                      }
                    }}
                  >
                    选择文件夹…
                  </button>
                  {settings.default_export_dir && (
                    <button
                      className="btn"
                      type="button"
                      onClick={() => void persist({ ...settings, default_export_dir: null }, "已恢复每次导出询问位置。")}
                    >
                      清除
                    </button>
                  )}
                </div>
              </div>

              <p>
                {copy.libraryFolder}
                <br />
                <span className="muted">{path}</span>{" "}
                <button className="btn" type="button" onClick={() => void revealLibrary()}>
                  {copy.revealFinder}
                </button>
              </p>
              <p className="muted">{engines?.tectonic ? copy.typesetReady : copy.typesetMissing}</p>
            </div>

            <div className="settings-card">
              <div className="settings-card-head">
                <div>
                  <h2>智能搜索向量索引</h2>
                  <p className="caption">
                    切换向量模型后，点击这里为已入库题目重新生成搜索向量（后台运行、实时显示进度）。
                  </p>
                </div>
                <button
                  className="btn"
                  type="button"
                  disabled={reindexing}
                  onClick={() => void runReindex()}
                >
                  {reindexing ? "正在重建…" : "重建搜索索引"}
                </button>
              </div>
              {reindexing && (
                <div className="inline-bar inline-bar-indeterminate">
                  <span />
                </div>
              )}
            </div>
          </div>
        )}

        {/* Pane 4: Advanced */}
        {settings && pane === "advanced" && (
          <div className="settings-stack">
            <div className="settings-card">
              <h2>搜索与排版行为</h2>
              <fieldset className="field">
                <legend>题库搜索方式</legend>
                <label>
                  <input
                    type="radio"
                    name="search-mode"
                    checked={settings.search_mode === "hybrid"}
                    onChange={() => void persist({ ...settings, search_mode: "hybrid" })}
                  />{" "}
                  {copy.searchSmart}（关键词 + 语义向量融合）
                </label>
                <label>
                  <input
                    type="radio"
                    name="search-mode"
                    checked={settings.search_mode === "fts"}
                    onChange={() => void persist({ ...settings, search_mode: "fts" })}
                  />{" "}
                  {copy.searchKeyword}（最快，完全不调用向量服务）
                </label>
                <label>
                  <input
                    type="radio"
                    name="search-mode"
                    checked={settings.search_mode === "vector"}
                    onChange={() => void persist({ ...settings, search_mode: "vector" })}
                  />{" "}
                  仅语义向量
                </label>
              </fieldset>

              <label className="field checkbox-row">
                <input
                  type="checkbox"
                  checked={settings.auto_compile_preview !== false}
                  onChange={(e) =>
                    void persist({ ...settings, auto_compile_preview: e.target.checked })
                  }
                />
                调整试卷题目 1.5 秒后自动重新排版预览
              </label>

              <label className="field">
                排版引擎
                <select
                  value={settings.compile_engine}
                  onChange={(e) => void persist({ ...settings, compile_engine: e.target.value })}
                >
                  <option value="auto">{copy.engineAuto}</option>
                  <option value="tectonic">{copy.engineTectonic}</option>
                  <option value="xelatex" disabled={!engines?.xelatex}>
                    {copy.engineXe}
                    {engines?.xelatex ? "" : `（${copy.engineMissing}）`}
                  </option>
                  <option value="pdflatex" disabled={!engines?.pdflatex}>
                    {copy.enginePdf}
                    {engines?.pdflatex ? "" : `（${copy.engineMissing}）`}
                  </option>
                </select>
              </label>
              <label className="field">
                {copy.timeout}
                <input
                  type="number"
                  min={5}
                  max={600}
                  value={settings.tectonic_timeout_sec}
                  onChange={(e) =>
                    setSettings({ ...settings, tectonic_timeout_sec: Number(e.target.value) })
                  }
                  onBlur={() => void persist(settings, "排版超时设置已保存。")}
                />
              </label>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

function ResultLine({ result }: { result?: ServiceTestResult }) {
  if (!result) return null;
  const tone =
    result.light === "green"
      ? "status-ok"
      : result.light === "yellow"
        ? "status-review"
        : "status-error";
  const icon = result.light === "green" ? "●" : result.light === "yellow" ? "▲" : "✕";
  return (
    <p className={`${tone} caption`} style={{ margin: "0 0 10px" }}>
      {icon} {result.friendlyMessage}
      {result.latencyMs > 0 ? `（${result.latencyMs} ms）` : ""}
    </p>
  );
}

function InlineKeyField({
  label,
  saved,
  value,
  busy,
  placeholder,
  onChange,
  onSave,
  onRemove,
}: {
  label: string;
  saved: boolean;
  value: string;
  busy: boolean;
  placeholder: string;
  onChange: (value: string) => void;
  onSave: () => void;
  onRemove: () => void;
}) {
  return (
    <div className="field">
      <span>
        {label}{" "}
        <span className={saved ? "status-ok caption" : "muted caption"}>
          · {saved ? copy.keySaved : copy.keyMissing}
        </span>
      </span>
      <div className="input-with-btn">
        <input
          type="password"
          autoComplete="off"
          value={value}
          placeholder={saved ? "输入新密钥可替换已保存的密钥" : placeholder}
          onChange={(e) => onChange(e.target.value)}
        />
        <button className="btn" type="button" disabled={busy || !value.trim()} onClick={onSave}>
          {busy ? "保存中…" : copy.saveKey}
        </button>
        {saved && (
          <button className="btn" type="button" disabled={busy} onClick={onRemove}>
            {copy.removeKey}
          </button>
        )}
      </div>
    </div>
  );
}
