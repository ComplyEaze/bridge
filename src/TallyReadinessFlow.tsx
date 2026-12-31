import React from "react";
import { Cable, Check } from "lucide-react";

export type TallyReadinessFlowProps = {
  config: { host: string; port: number };
  endpointReachable: boolean;
  passportObserved: boolean;
  companyReady: boolean;
  busy: boolean;
  settingsLocked: boolean;
  settingsLockMessage: string | null;
  /// Text from `buildConnectionSummary`; copied only when the operator selects Copy summary.
  connectionSummary: string;
  onHostChange: (value: string) => void;
  onPortChange: (value: number) => void;
  onCheck: () => void;
  onOpenCompanies: () => void;
  onOpenOverview: () => void;
};

// Keep the focused button mounted. A late result, even after the preview
// changes back to its original text, cannot confirm a different revision.
function CopySummary({ summary }: { summary: string }) {
  const [state, setState] = React.useState<"idle" | "copying" | "copied" | "failed">("idle");
  const revision = React.useRef(0);
  React.useLayoutEffect(() => {
    revision.current += 1;
    setState((current) => current === "copying" ? current : "idle");
  }, [summary]);

  async function copy() {
    if (state === "copying") return;
    const started = revision.current;
    setState("copying");
    try {
      await navigator.clipboard.writeText(summary);
      setState(started === revision.current ? "copied" : "idle");
    } catch {
      setState(started === revision.current ? "failed" : "idle");
    }
  }
  return (
    <div className="copy-control">
      <button className="secondary-action" type="button" aria-disabled={state === "copying"} onClick={() => void copy()}>
        Copy summary
      </button>
      <span className={state === "failed" ? "copy-status copy-failed" : "copy-status"} role="status">
        {state === "failed" ? "Copy failed. Select the text above and copy it manually."
          : state === "copied" ? "Summary copied." : state === "copying" ? "Copying…" : ""}
      </span>
    </div>
  );
}

export function TallyReadinessFlow({
  config,
  endpointReachable,
  passportObserved,
  companyReady,
  busy,
  settingsLocked,
  settingsLockMessage,
  connectionSummary,
  onHostChange,
  onPortChange,
  onCheck,
  onOpenCompanies,
  onOpenOverview,
}: TallyReadinessFlowProps) {
  const endpointComplete = endpointReachable && passportObserved;
  const guidance = companyReady
    ? "Tally matches your saved company. Open Overview to view outstandings."
    : endpointComplete
    ? "Connection checked. Choose a company on Companies to continue."
    : "Enter the address where Tally is running, then check the connection.";

  return (
    <section className="tally-readiness" aria-label="Connect Tally">
      <p className="tally-readiness-intro">Connect the company that is currently open in Tally. Checking the connection does not change data in Tally.</p>
      <div className="tally-readiness-action">
        <div className="tally-readiness-fields">
          <label>
            Host
            <input disabled={busy || settingsLocked} value={config.host} onChange={(event) => onHostChange(event.target.value)} />
          </label>
          <label>
            Port
            <input aria-describedby="tally-port-help" disabled={busy || settingsLocked} type="number" min="1" max="65535" value={config.port} onChange={(event) => onPortChange(Number(event.target.value))} />
            <small id="tally-port-help">Tally&rsquo;s HTTP port, usually 9000.</small>
          </label>
        </div>
        <div className="tally-readiness-action-copy">
          {settingsLockMessage && <p role="status">{settingsLockMessage}</p>}
          <p aria-live="polite">{guidance}</p>
        </div>
        <div className="tally-readiness-actions">
          <button className="primary" type="button" onClick={onCheck} disabled={busy || settingsLocked}>
            {endpointComplete && !busy ? <Check size={18} /> : <Cable size={18} />}
            {busy ? "Checking Tally…" : endpointComplete ? "Check Tally again" : "Check Tally"}
          </button>
          {endpointComplete && (
            <button className="secondary-action" type="button" onClick={companyReady ? onOpenOverview : onOpenCompanies} disabled={busy || settingsLocked}>
              {companyReady ? "Open Overview" : "Choose a company"}
            </button>
          )}
        </div>
      </div>
      <details className="diagnostic-disclosure tally-connection-summary">
        <summary>Connection summary for support</summary>
        <p>Review the text before you copy it. Nothing is sent to support.</p>
        <textarea
          aria-label="Connection summary text"
          readOnly
          rows={connectionSummary.split("\n").length + 1}
          value={connectionSummary}
          onFocus={(event) => event.currentTarget.select()}
        />
        <CopySummary summary={connectionSummary} />
      </details>
    </section>
  );
}
