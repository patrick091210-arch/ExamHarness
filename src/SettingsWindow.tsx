import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  engineAvailability,
  getSettings,
  getSubjects,
  inTauri,
  libraryPath,
  removeSecret,
  revealLibrary,
  saveSettings,
  setSecret,
} from "./api";
import {
  copy,
  detectPreset,
  PRESETS,
  subjectLabel,
  type ServicePreset,
} from "./copy/zh-Hans";
import type { AppSettings, EngineAvailability, Subject } from "./types";

const PANES = [
  { id: "status", label: copy.paneStatus },
  { id: "services", label: copy.paneServices },
  { id: "storage", label: copy.paneStorage },
  { id: "advanced", label: copy.paneAdvanced },
] as const;

type Pane = (typeof PANES)[number]["id"];

export function SettingsWindow() {
  const saved = localStorage.getItem("settings-pane");
  const [pane, setPane] = useState<Pane>(
    PANES.some((item) => item.id === saved) ? (saved as Pane) : "status",
  );
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [subjects, setSubjects] = useState<Subject[]>([]);
  const [path, setPath] = useState("");
  const [secretName, setSecretName] = useState<"mineru_api" | "llm_api" | "embedding_api" | null>(null);
  const [secretValue, setSecretValue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [engines, setEngines] = useState<EngineAvailability | null>(null);
  const [lights, setLights] = useState<{ service: string; light: string; friendly_message: string }[]>([]);

  const title = PANES.find((item) => item.id === pane)?.label ?? copy.settingsTitle;

  useEffect(() => {
    document.title = title;
    localStorage.setItem("settings-pane", pane);
    if (inTauri()) void getCurrentWindow().setTitle(title);
  }, [pane, title]);

  async function refreshLights() {
    if (!inTauri()) return;
    const { invoke } = await import("@tauri-apps/api/core");
    setLights(await invoke("check_services"));
  }

  useEffect(() => {
    if (!inTauri()) return;
    Promise.all([getSettings(), getSubjects(), libraryPath(), engineAvailability()])
      .then(([s, sub, p, eng]) => {
        setSettings(s);
        setSubjects(sub);
        setPath(p);
        setEngines(eng);
      })
      .catch((err) => setError(String(err)));
    void refreshLights();
  }, []);

  async function persist(next: AppSettings) {
    setError(null);
    try {
      setSettings(await saveSettings(next));
    } catch (err) {
      setError(String(err));
    }
  }

  function applyPreset(preset: ServicePreset) {
    if (!settings || preset === "custom") return;
    const chosen = PRESETS[preset];
    void persist({
      ...settings,
      llm_endpoint: chosen.endpoint,
      llm_model: chosen.model,
      embedding_endpoint: chosen.endpoint,
      embedding_model: preset === "openai" ? "text-embedding-3-small" : chosen.embedModel,
    });
  }

  return (
    <div className="settings-shell">
      <div className="settings-toolbar" role="tablist" aria-label={copy.settingsTitle}>
        {PANES.map((item) => (
          <button
            key={item.id}
            role="tab"
            aria-current={pane === item.id ? "page" : undefined}
            onClick={() => setPane(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>
      <div className="settings-body">
        {error && (
          <p className="status-error" role="alert">
            {error}
          </p>
        )}
        {!settings && <p className="muted">{copy.settingsUnavailable}</p>}
        {settings && pane === "status" && (
          <>
            {lights.map((item) => (
              <p key={item.service}>
                <span aria-hidden="true">{item.light === "green" ? "●" : item.light === "yellow" ? "▲" : "✕"}</span>{" "}
                {item.friendly_message}
              </p>
            ))}
            <button className="btn" type="button" onClick={() => void refreshLights()}>
              {copy.recheckAll}
            </button>
          </>
        )}
        {settings && pane === "services" && (
          <>
            <fieldset className="field">
              <legend>{copy.usage}</legend>
              <label>
                <input
                  type="radio"
                  name="usage"
                  checked={settings.adapter_mode === "live"}
                  onChange={() => void persist({ ...settings, adapter_mode: "live" })}
                />{" "}
                {copy.usageLive}
              </label>
              <label>
                <input
                  type="radio"
                  name="usage"
                  checked={settings.adapter_mode !== "live"}
                  onChange={() => void persist({ ...settings, adapter_mode: "mock" })}
                />{" "}
                {copy.usageMock}
              </label>
            </fieldset>
            {settings.adapter_mode === "live" && !(settings.mineru_key_saved && settings.llm_key_saved) && (
              <p className="status-review" role="status">
                {copy.liveNeedsKeys}
              </p>
            )}
            <label className="field">
              {copy.mineru}
              <select
                value={settings.mineru_mode}
                onChange={(e) => void persist({ ...settings, mineru_mode: e.target.value })}
              >
                <option value="cloud">{copy.mineruCloud}</option>
                <option value="custom">{copy.mineruCustom}</option>
              </select>
            </label>
            <p className="field">
              文档识别密钥
              <span className="muted">{settings.mineru_key_saved ? copy.keySaved : copy.keyMissing}</span>
            </p>
            <button className="btn" type="button" onClick={() => setSecretName("mineru_api")}>
              {copy.setKey}
            </button>{" "}
            <button className="btn" type="button" onClick={() => void removeSecret("mineru_api").then(setSettings)}>
              {copy.removeKey}
            </button>
            <label className="field">
              {copy.llm}
              <select
                value={detectPreset(settings.llm_endpoint)}
                onChange={(e) => applyPreset(e.target.value as ServicePreset)}
              >
                <option value="lmstudio">{copy.presetLmStudio}</option>
                <option value="ollama">{copy.presetOllama}</option>
                <option value="openai">{copy.presetOpenAI}</option>
                <option value="custom">{copy.presetCustom}</option>
              </select>
            </label>
            <label className="field">
              {copy.modelName}
              <input
                value={settings.llm_model}
                onChange={(e) => setSettings({ ...settings, llm_model: e.target.value })}
                onBlur={() => void persist(settings)}
              />
            </label>
            <p className="field">
              AI 模型密钥
              <span className="muted">{settings.llm_key_saved ? copy.keySaved : copy.keyMissing}</span>
            </p>
            <button className="btn" type="button" onClick={() => setSecretName("llm_api")}>
              {copy.setKey}
            </button>{" "}
            <button className="btn" type="button" onClick={() => void removeSecret("llm_api").then(setSettings)}>
              {copy.removeKey}
            </button>
            <label className="field">
              {copy.embedding}
              <select
                value={settings.embedding_model}
                onChange={(e) => {
                  const embedding_model = e.target.value;
                  const embedding_endpoint =
                    embedding_model === "nomic-embed-text" || embedding_model === "bge-m3"
                      ? "http://127.0.0.1:11434"
                      : embedding_model === "text-embedding-3-small"
                        ? "https://api.openai.com"
                        : settings.embedding_endpoint;
                  void persist({ ...settings, embedding_model, embedding_endpoint });
                }}
              >
                <option value="mock-embed">{copy.embedMock}</option>
                <option value="text-embedding-3-small">{copy.embedOpenAI}</option>
                <option value="bge-m3">{copy.embedBge}</option>
                <option value="nomic-embed-text">{copy.embedNomic}</option>
              </select>
            </label>
            <p className="field">
              智能搜题密钥
              <span className="muted">{settings.embedding_key_saved ? copy.keySaved : copy.keyMissing}</span>
            </p>
            <button className="btn" type="button" onClick={() => setSecretName("embedding_api")}>
              {copy.setKey}
            </button>{" "}
            <button className="btn" type="button" onClick={() => void removeSecret("embedding_api").then(setSettings)}>
              {copy.removeKey}
            </button>
            {secretName && (
              <form
                className="field"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (!secretValue.trim()) {
                    setError(copy.pasteKey);
                    return;
                  }
                  void setSecret(secretName, secretValue).then((next) => {
                    setSettings(next);
                    setSecretName(null);
                    setSecretValue("");
                    setError(null);
                  });
                }}
              >
                <label>
                  {secretName === "mineru_api" ? "文档识别密钥" : secretName === "embedding_api" ? "智能搜题密钥" : "AI 模型密钥"}
                  <input
                    type="password"
                    autoComplete="off"
                    value={secretValue}
                    onChange={(e) => setSecretValue(e.target.value)}
                  />
                </label>
                {error === copy.pasteKey && (
                  <p className="status-error" role="alert">
                    {copy.pasteKey}
                  </p>
                )}
                <button className="btn-prominent" type="submit">
                  {copy.saveKey}
                </button>
              </form>
            )}
          </>
        )}
        {settings && pane === "storage" && (
          <>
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
            <p>
              {copy.libraryFolder}
              <br />
              <span className="muted">{path}</span>{" "}
              <button className="btn" type="button" onClick={() => void revealLibrary()}>
                {copy.revealFinder}
              </button>
            </p>
            <p className="muted">{engines?.tectonic ? copy.typesetReady : copy.typesetMissing}</p>
          </>
        )}
        {settings && pane === "advanced" && (
          <>
            <details>
              <summary>{copy.advancedEndpoints}</summary>
              <label className="field">
                文档识别服务地址
                <input
                  value={settings.mineru_endpoint}
                  onChange={(e) => setSettings({ ...settings, mineru_endpoint: e.target.value })}
                  onBlur={() => void persist(settings)}
                />
              </label>
              <label className="field">
                AI 服务地址
                <input
                  value={settings.llm_endpoint}
                  onChange={(e) => setSettings({ ...settings, llm_endpoint: e.target.value })}
                  onBlur={() => void persist(settings)}
                />
              </label>
              <label className="field">
                智能搜题服务地址
                <input
                  value={settings.embedding_endpoint}
                  onChange={(e) => setSettings({ ...settings, embedding_endpoint: e.target.value })}
                  onBlur={() => void persist(settings)}
                />
              </label>
            </details>
            <details>
              <summary>{copy.advancedSearch}</summary>
              <fieldset className="field">
                <legend>搜索方式</legend>
                <label>
                  <input
                    type="radio"
                    name="search-mode"
                    checked={settings.search_mode !== "fts"}
                    onChange={() => void persist({ ...settings, search_mode: "hybrid" })}
                  />{" "}
                  {copy.searchSmart}
                </label>
                <label>
                  <input
                    type="radio"
                    name="search-mode"
                    checked={settings.search_mode === "fts"}
                    onChange={() => void persist({ ...settings, search_mode: "fts" })}
                  />{" "}
                  {copy.searchKeyword}
                </label>
              </fieldset>
            </details>
            <details>
              <summary>{copy.advancedTypeset}</summary>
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
                  onChange={(e) => setSettings({ ...settings, tectonic_timeout_sec: Number(e.target.value) })}
                  onBlur={() => void persist(settings)}
                />
              </label>
            </details>
          </>
        )}
      </div>
    </div>
  );
}
