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
        <h1 id="wizard-title">Set Up APForge</h1>
        {step === 0 && (
          <>
            <p>
              APForge keeps a local question bank and compiles exams on this Mac. Mock mode works
              without API keys.
            </p>
            <p className="muted">
              {current.tectonic_available
                ? "Tectonic is available for compile."
                : "Tectonic was not found. Compile can use system XeLaTeX if it is installed."}
            </p>
          </>
        )}
        {step === 1 && (
          <>
            <p>Check API connectivity, or continue in mock mode when keys are absent.</p>
            <p className={current.connectivity === "failed" ? "status-error" : "muted"}>
              {current.connectivity_detail}
            </p>
            <p className="caption">
              MinerU key: {current.mineru_key_saved ? "saved" : "none"} · LLM key:{" "}
              {current.llm_key_saved ? "saved" : "none"} · Embedding key:{" "}
              {current.embedding_key_saved ? "saved" : "none"}
            </p>
            <button className="btn" type="button" onClick={() => void check()} disabled={busy}>
              Check Connection
            </button>
          </>
        )}
        {step === 2 && (
          <>
            <p>Choose the default exam template. You can change this later for each exam.</p>
            <label className="field">
              Default template
              <select value={template} onChange={(e) => setTemplate(e.target.value)}>
                <option value="mixed">Mixed MCQ and FRQ</option>
                <option value="ap_mcq">AP MCQ</option>
                <option value="ap_frq">AP FRQ</option>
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
            Use Mock Mode
          </button>
          {step > 0 && (
            <button className="btn" type="button" onClick={() => setStep(step - 1)} disabled={busy}>
              Back
            </button>
          )}
          {step < 2 ? (
            <button className="btn-prominent" type="button" onClick={() => setStep(step + 1)}>
              Continue
            </button>
          ) : (
            <button
              className="btn-prominent"
              type="button"
              disabled={busy}
              onClick={() => void finish(!keysPresent)}
            >
              Done
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
