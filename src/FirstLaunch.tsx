import { useState } from "react";
import { checkApiConnectivity, completeOnboarding } from "./api";
import type { OnboardingState } from "./types";

export function FirstLaunch({
  state,
  onDone,
}: {
  state: OnboardingState;
  onDone: (next: OnboardingState) => void;
}) {
  const [step, setStep] = useState(0);
  const [current, setCurrent] = useState(state);
  const [template, setTemplate] = useState(state.default_template || "mixed");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const keysPresent = current.mineru_key_saved || current.llm_key_saved || current.embedding_key_saved;

  async function finish(useMock: boolean) {
    setBusy(true);
    setError(null);
    try {
      const next = await completeOnboarding(useMock, template);
      onDone(next);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function check() {
    setBusy(true);
    setError(null);
    try {
      setCurrent(await checkApiConnectivity());
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
      <div className="wizard">
        <h1 id="wizard-title">欢迎使用 APForge</h1>
        {step === 0 && (
          <>
            <p>
              把 AP 真题变成你自己的题库，一键组出可打印的试卷。所有题目都保存在这台 Mac 上。
            </p>
            <p className="muted">
              {current.tectonic_available
                ? "高精度试卷排版已就绪"
                : "高精度排版组件缺失，请重新安装 APForge"}
            </p>
          </>
        )}
        {step === 1 && (
          <>
            <p>连接服务后，就能识别你自己的试卷。</p>
            <p className={current.connectivity === "failed" ? "status-error" : "muted"}>
              {current.connectivity_detail}
            </p>
            <p className="caption">
              文档识别密钥：{current.mineru_key_saved ? "已保存" : "未填写"} · AI 模型密钥：
              {current.llm_key_saved ? "已保存" : "未填写"} · 智能搜题密钥：
              {current.embedding_key_saved ? "已保存" : "未填写"}
            </p>
            <button className="btn" type="button" onClick={() => void check()} disabled={busy}>
              检测连接
            </button>
          </>
        )}
        {step === 2 && (
          <>
            <p>默认试卷样式可以稍后在组卷时再选。</p>
            <label className="field">
              默认试卷
              <select value={template} onChange={(e) => setTemplate(e.target.value)}>
                <option value="mixed">选择题和简答题</option>
                <option value="ap_mcq">仅选择题</option>
                <option value="ap_frq">仅简答题</option>
              </select>
            </label>
          </>
        )}
        {error && (
          <p className="status-error" role="alert">
            {error}
          </p>
        )}
        <div className="wizard-actions">
          <button className="btn" type="button" onClick={() => void finish(true)} disabled={busy}>
            先用示例题体验
          </button>
          {step > 0 && (
            <button className="btn" type="button" onClick={() => setStep(step - 1)} disabled={busy}>
              上一步
            </button>
          )}
          {step < 2 ? (
            <button className="btn-prominent" type="button" onClick={() => setStep(step + 1)}>
              下一步
            </button>
          ) : (
            <button
              className="btn-prominent"
              type="button"
              disabled={busy}
              onClick={() => void finish(!keysPresent)}
            >
              开始使用
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
