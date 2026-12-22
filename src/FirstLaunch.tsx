import { SetupWizard } from "./SetupWizard";
import type { OnboardingState } from "./types";

export function FirstLaunch({
  state,
  onDone,
  onState,
}: {
  state: OnboardingState;
  onDone: (next: OnboardingState) => void;
  onImportPath?: (path: string) => void;
  onState?: (next: OnboardingState) => void;
}) {
  return (
    <div className="wizard-backdrop" role="dialog" aria-modal="true" aria-labelledby="wizard-title">
      <div className="wizard wizard-guided">
        <SetupWizard
          mode="first-launch"
          defaultTemplate={state.default_template || "mixed"}
          onFinished={(onboarding) => {
            if (onboarding) {
              onState?.(onboarding);
              onDone(onboarding);
            }
          }}
        />
      </div>
    </div>
  );
}
