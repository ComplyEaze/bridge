// SPDX-License-Identifier: Apache-2.0

import type { classifyTallyError } from "./tally-error-copy";

// New codes are omitted until reviewed. Neither raw errors nor values identifying
// an address or company are interpolated into the support text.
const RETRY_CHECK = "Check Tally again before choosing or saving a company.";
const CHECK_GUIDANCE = new Map<string, [string, string]>([
  ["tally_endpoint_busy", ["Tally is busy", "Wait a few seconds, then check Tally again."]],
  ["tally_endpoint_draining", ["An earlier request is still finishing", "Wait for the earlier request to finish before checking again."]],
  ["tally_endpoint_lock_unavailable", ["Local coordination is unavailable", "Check that the application data folder is writable before continuing."]],
  ["terms_not_accepted", ["Terms of Use", "Review the Terms of Use in ComplyEaze Bridge before continuing."]],
  ["terms_record_unavailable", ["Terms of Use record unavailable", "Check that the application data folder is writable before reviewing the terms again."]],
  ["capability_profile_commitment_failed", ["Capability check incomplete", RETRY_CHECK]],
  ["reviewed_probe_commitment_failed", ["Connection review incomplete", RETRY_CHECK]],
  ["endpoint_unreachable", ["Connection check incomplete", "Check the address in Settings and confirm the intended company is open in Tally before continuing."]],
  ["request_cancelled", ["Check cancelled", "Check Tally again when you are ready."]],
  ["tally_runtime_temporarily_unavailable", ["Check temporarily unavailable", "Wait for active requests to finish before checking again."]],
  ["company_base_currency_changed", ["Company changed", "Confirm the intended company is still open before checking again."]],
]);

export const SUMMARY_ERROR_CODES: ReadonlySet<string> = new Set([
  ...CHECK_GUIDANCE.keys(),
  "endpoint_configuration_invalid",
  "response_validation_failed",
  "tally_company_context_failed",
  "tally_request_deadline_exceeded",
]);

type ConnectionSummaryInput = {
  endpointChecked: boolean;
  endpointReachable: boolean;
  passportObserved: boolean;
  canChooseCompany: boolean;
  companySelected: boolean;
  companyOpenInTally: boolean;
  companySaved: boolean;
  checking: boolean;
  settingsLocked: boolean;
  companyActivity: "discover" | "bootstrap" | "save" | null;
  companyIssue: {
    stage: "discovery" | "verification" | "save" | "cleanup";
    error: string | { code: string };
  } | null;
  lastError: string | null | {
    code: string;
    retry: string;
    local_state_changed: boolean;
    tally_state_may_have_changed: boolean;
  };
};

function state(value: unknown, yes: string, no: string) {
  return value === true ? yes : value === false ? no : "unknown";
}

function describeError(error: NonNullable<ConnectionSummaryInput["lastError"]>, classify: typeof classifyTallyError) {
  const details = typeof error === "string" ? null : error;
  const code = !details ? "none" : SUMMARY_ERROR_CODES.has(details.code) ? details.code : "unlisted";
  if (!details || code === "unlisted") {
    return {
      code, area: "Connection check incomplete", retry: null, localState: null, tallyState: null,
      action: "Review the error shown in Settings before continuing.",
    };
  }
  const guidance = classify({ code, message: "" });
  const [area, action] = CHECK_GUIDANCE.get(code) ?? [guidance.category, guidance.action];
  const retry = details.retry;
  return {
    code,
    area,
    retry: retry === "safe" ? "safe" : retry === "after_change" ? "after a change"
      : retry === "not_recommended" ? "not recommended" : "unknown",
    localState: state(details.local_state_changed, "changed", "unchanged"),
    tallyState: state(details.tally_state_may_have_changed, "may have changed", "unchanged by this read-only check"),
    action: retry === "not_recommended" ? "Review the error in Settings before taking further action." : action,
  };
}

function companyProgress(input: ConnectionSummaryInput) {
  if (input.checking) return null;
  const action = input.companyActivity;
  if (action) {
    const task = action === "discover" ? "Company search" : action === "bootstrap" ? "Company verification" : "Company save";
    return { line: task + " in progress", next: "Wait for the company operation to finish, then review the summary again." };
  }
  if (!input.companyIssue) return null;
  const { stage, error } = input.companyIssue;
  const code = typeof error === "string" ? "none" : SUMMARY_ERROR_CODES.has(error.code) ? error.code : "unlisted";
  const step = {
    discovery: "Company search failed",
    verification: "Company verification failed",
    save: "Saving the company failed",
    cleanup: "Company saved with a cleanup warning",
  }[stage];
  const next = stage === "cleanup" ? "Restart ComplyEaze Bridge before checking or saving another company."
    : CHECK_GUIDANCE.get(code)?.[1] ?? (stage === "discovery"
      ? "Confirm the intended company is open in Tally, then select Find companies on the Companies screen."
      : "Review the error on the Companies screen and confirm the intended company is open in Tally.");
  return { line: step + " (code: " + code + ")", next };
}

function outcome(reached: boolean, passed: boolean) {
  if (!reached) return "not reached";
  return passed ? "succeeded" : "failed";
}

export function buildConnectionSummary(input: ConnectionSummaryInput, classify: typeof classifyTallyError) {
  const { checking, endpointChecked, endpointReachable, passportObserved, companySelected, companyOpenInTally } = input;
  const error = checking || input.lastError === null ? null : describeError(input.lastError, classify);
  // A rejected command returns no status. It can fail before contacting Tally or
  // after receiving a response. Even endpoint_unreachable is a fallback
  // in tally_runtime_command_error, not proof that Tally did not answer.
  const checked = !checking && endpointChecked;
  const reached = checked && endpointReachable;
  const companyCheck = reached && passportObserved;
  const chosen = companyCheck && companySelected;
  const first = checking ? "checking" : checked ? outcome(true, endpointReachable)
    : error ? "unverified" : "not checked yet";
  const steps = [
    { label: "Tally answered", outcome: first },
    { label: "Tally described what it supports", outcome: !checked && !checking ? first : outcome(reached, passportObserved) },
    { label: "A company is chosen", outcome: outcome(companyCheck, companySelected) },
    { label: "The chosen company is open in Tally", outcome: outcome(chosen, companyOpenInTally) },
    { label: "The chosen company is saved on this computer", outcome: outcome(chosen && companyOpenInTally, input.companySaved) },
  ];
  const company = companyProgress(input);
  let nextAction: string;
  if (checking) nextAction = "Wait for the current check to finish, then copy the summary again.";
  else if (input.settingsLocked) nextAction = "Follow the message in Settings to unlock the connection before checking again.";
  else if (error) nextAction = error.action;
  else if (company) nextAction = company.next;
  else if (!checked) nextAction = "Select Check Tally, then copy the summary again.";
  else if (!reached) nextAction = "Make sure Tally is running with its XML server turned on at the port shown in Settings, then check Tally again.";
  else if (!passportObserved) nextAction = "Check Tally again to verify what it supports.";
  else if (!companySelected && !input.canChooseCompany) nextAction = "Open a company in Tally. Then open Companies and select Find companies.";
  else if (!companySelected) nextAction = "Open Companies and choose the company you want to work with.";
  else if (!companyOpenInTally) nextAction = "Open the chosen company in Tally, then check Tally again.";
  else if (!input.companySaved) nextAction = "Open Companies and select Use this company.";
  else nextAction = "No action needed. The connection and company are ready.";

  const lines = [
    "Tally connection summary (format 1)",
    ...steps.map((step) => `- ${step.label}: ${step.outcome}`),
    `Connection settings locked: ${input.settingsLocked ? "yes" : "no"}`,
    "",
  ];
  if (error) {
    lines.push(`Last error code: ${error.code}`, `Last error area: ${error.area}`);
    if (error.retry !== null) lines.push(`Retry: ${error.retry}`, `Local state: ${error.localState}`, `Tally state: ${error.tallyState}`);
  } else {
    lines.push("Connection check error: none");
  }
  if (company) lines.push(company.line);
  lines.push("", `Next action: ${nextAction}`);
  return { steps, error, nextAction, text: lines.join("\n") };
}
