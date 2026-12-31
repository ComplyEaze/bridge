// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

import { buildConnectionSummary, SUMMARY_ERROR_CODES } from "../src/tally-connection-summary.ts";
import { classifyTallyError } from "../src/tally-error-copy.ts";

const wording = classifyTallyError;

// Synthetic values standing for everything the summary must leave out.
const SENTINELS = [
  "192.0.2.44",
  "9123",
  "SENTINEL-HOST",
  "Sentinel Traders Pvt Ltd",
  "C:\\Users\\sentinel-user\\Documents",
  "/home/sentinel-user/.config",
  "sentinel-password-0000",
  "SENTINEL-GUID-1234",
  "29ABCDE1234F1Z5",
  "<ENVELOPE>",
];
const LEAKY = SENTINELS.join(" ");

function ready(overrides = {}) {
  return {
    endpointChecked: true,
    endpointReachable: true,
    passportObserved: true,
    canChooseCompany: true,
    companySelected: true,
    companyOpenInTally: true,
    companySaved: true,
    checking: false,
    settingsLocked: false,
    companyActivity: null,
    companyIssue: null,
    lastError: null,
    ...overrides,
  };
}

function assertNoSentinel(text) {
  for (const sentinel of SENTINELS) {
    assert.equal(text.includes(sentinel), false, `summary leaked ${JSON.stringify(sentinel)}`);
  }
}

function outcomes(summary) {
  return summary.steps.map((step) => step.outcome);
}

test("a ready connection says every step succeeded and needs no action", () => {
  const summary = buildConnectionSummary(ready(), wording);
  assert.deepEqual(outcomes(summary), ["succeeded", "succeeded", "succeeded", "succeeded", "succeeded"]);
  assert.equal(summary.error, null);
  assert.equal(summary.nextAction, "No action needed. The connection and company are ready.");
  assert.match(summary.text, /^Tally connection summary \(format 1\)\n/);
  assert.match(summary.text, /\nConnection check error: none\n/);
});

test("before any check, the endpoint steps are not checked yet rather than failed", () => {
  const summary = buildConnectionSummary(ready({
    endpointChecked: false,
    endpointReachable: false,
    passportObserved: false,
    companySelected: false,
    companyOpenInTally: false,
    companySaved: false,
  }), wording);
  assert.deepEqual(outcomes(summary), ["not checked yet", "not checked yet", "not reached", "not reached", "not reached"]);
  assert.equal(summary.nextAction, "Select Check Tally, then copy the summary again.");
});

test("an explicit negative connection status fails only the first step", () => {
  const summary = buildConnectionSummary(ready({
    endpointReachable: false,
    passportObserved: false,
  }), wording);
  assert.deepEqual(outcomes(summary), ["failed", "not reached", "not reached", "not reached", "not reached"]);
  assert.match(summary.nextAction, /XML server turned on/);
});

test("a fallback error code cannot prove whether Tally answered", () => {
  const summary = buildConnectionSummary(ready({
    endpointChecked: false,
    lastError: { code: "endpoint_unreachable", retry: "after_change", local_state_changed: false, tally_state_may_have_changed: false },
  }), wording);
  assert.match(summary.text, /Tally answered: unverified/);
  assert.doesNotMatch(summary.text, /Last error area: Tally connection|Make sure Tally is running/);
  assert.match(summary.text, /\nLast error code: endpoint_unreachable\n/);
  assert.match(summary.text, /\nRetry: after a change\n/);
  assert.match(summary.text, /\nLocal state: unchanged\n/);
  assert.match(summary.text, /\nTally state: unchanged by this read-only check\n/);
});

test("the next step matches the company controls actually available", () => {
  const state = ready({ companySelected: false, companyOpenInTally: false, companySaved: false });
  assert.match(buildConnectionSummary(state, wording).nextAction, /choose the company/);
  assert.match(buildConnectionSummary({ ...state, canChooseCompany: false }, wording).nextAction, /Find companies/);
  assert.match(buildConnectionSummary(ready({ companySaved: false }), wording).nextAction, /Use this company/);
});

test("a company that is chosen but not open in Tally says so and names the next step", () => {
  const summary = buildConnectionSummary(ready({ companyOpenInTally: false, companySaved: false }), wording);
  assert.deepEqual(outcomes(summary), ["succeeded", "succeeded", "succeeded", "failed", "not reached"]);
  assert.equal(summary.nextAction, "Open the chosen company in Tally, then check Tally again.");
});

test("an error with its own wording sets the next action over the step list", () => {
  const summary = buildConnectionSummary(ready({
    companyOpenInTally: false,
    lastError: { code: "tally_request_deadline_exceeded", retry: "after_change", local_state_changed: true, tally_state_may_have_changed: false },
  }), wording);
  assert.equal(summary.nextAction, classifyTallyError({ code: "tally_request_deadline_exceeded", message: "" }).action);
  assert.equal(summary.error?.area, "Tally is taking longer than expected");
});

test("a check in progress or a locked setting asks the operator to wait", () => {
  assert.equal(
    buildConnectionSummary(ready({ checking: true, endpointReachable: false }), wording).nextAction,
    "Wait for the current check to finish, then copy the summary again.",
  );
  assert.equal(
    buildConnectionSummary(ready({ settingsLocked: true }), wording).nextAction,
    "Follow the message in Settings to unlock the connection before checking again.",
  );
});

test("an error sent only as text receives generic guidance and its text is never copied", () => {
  const summary = buildConnectionSummary(ready({
    endpointReachable: false,
    passportObserved: false,
    lastError: `connect failed to http://${SENTINELS[0]}:${SENTINELS[1]} for ${LEAKY}`,
  }), wording);
  assertNoSentinel(summary.text);
  assertNoSentinel(JSON.stringify(summary));
  assert.equal(summary.error?.code, "none");
  assert.equal(summary.error?.retry, null);
  assert.doesNotMatch(summary.text, /\nRetry:/);
  assert.doesNotMatch(summary.text, /connect failed/);
});

test("a structured error's message, category and remediation are never copied", () => {
  const summary = buildConnectionSummary(ready({
    lastError: {
      code: "tally_company_context_failed",
      category: LEAKY,
      message: LEAKY,
      remediation: LEAKY,
      retry: "after_change",
      local_state_changed: true,
      tally_state_may_have_changed: true,
    },
  }), wording);
  assertNoSentinel(summary.text);
  assertNoSentinel(JSON.stringify(summary));
  assert.equal(summary.error?.code, "tally_company_context_failed");
  assert.equal(summary.error?.tallyState, "may have changed");
});

test("an unlisted code is shown as unlisted, never verbatim, and gets only the generic wording", () => {
  for (const code of [
    `endpoint_${SENTINELS[0]}`,
    SENTINELS[4],
    "endpoint_configuration_invalid ",
    "ENDPOINT_UNREACHABLE",
    "__proto__",
    "constructor",
    "",
  ]) {
    const summary = buildConnectionSummary(ready({
      lastError: { code, retry: "safe", local_state_changed: false, tally_state_may_have_changed: false },
    }), wording);
    assert.equal(summary.error?.code, "unlisted", `code ${JSON.stringify(code)}`);
    assert.equal(summary.error?.area, "Connection check incomplete");
    assert.match(summary.nextAction, /Review the error shown in Settings/);
    assert.doesNotMatch(summary.text, /Retry:|Local state:|Tally state:/);
    assertNoSentinel(summary.text);
    if (code !== "") assert.equal(summary.text.includes(code), false, `code ${JSON.stringify(code)} was copied`);
  }
});

test("a retry or state value outside its closed set is shown as unknown", () => {
  for (const retry of ["always", "constructor", "__proto__", "toString", LEAKY]) {
    const summary = buildConnectionSummary(ready({
      lastError: { code: "endpoint_unreachable", retry, local_state_changed: "yes", tally_state_may_have_changed: null },
    }), wording);
    assert.equal(summary.error?.retry, "unknown", `retry ${JSON.stringify(retry)}`);
    assert.equal(summary.error?.localState, "unknown");
    assert.equal(summary.error?.tallyState, "unknown");
    assertNoSentinel(summary.text);
  }
});

test("every listed code is a plain identifier the backend or the error copy names", async () => {
  const [commands, errorCopy, terms] = await Promise.all([
    readFile(new URL("../src-tauri/src/commands.rs", import.meta.url), "utf8"),
    readFile(new URL("../src/tally-error-copy.ts", import.meta.url), "utf8"),
    readFile(new URL("../src-tauri/src/commands_terms.rs", import.meta.url), "utf8"),
  ]);
  for (const code of SUMMARY_ERROR_CODES) {
    assert.match(code, /^[a-z][a-z_]*$/);
    assert.ok(commands.includes(`"${code}"`) || errorCopy.includes(`"${code}"`) || terms.includes(`"${code}"`), `${code} is not sent by any known source`);
  }
});

test("the app builds the summary from flags and the shown error, never from the address or a company", async () => {
  const frontend = await readFile(new URL("../src/main.tsx", import.meta.url), "utf8");
  const start = frontend.indexOf("const connectionSummary = buildConnectionSummary(");
  assert.notEqual(start, -1);
  const call = frontend.slice(start, frontend.indexOf(".text;", start));
  assert.doesNotMatch(call, /\bconfig\b|\bhost\b|\bport\b|\.name\b|shown_name|guid|company_number|books_from|\.message\b/);
  assert.match(call, /lastError: status !== null \? null : dashboardError,/);
  assert.match(frontend, /connectionSummary=\{connectionSummary\}/);
});

test("no stale outcome or error survives while a new check is running", () => {
  const summary = buildConnectionSummary(ready({ checking: true, lastError: LEAKY }), wording);
  assert.deepEqual(outcomes(summary), ["checking", "not reached", "not reached", "not reached", "not reached"]);
  assert.equal(summary.error, null);
  assertNoSentinel(summary.text);
});

test("a rejected check without status cannot establish either connection step", () => {
  for (const code of ["endpoint_configuration_invalid", "endpoint_unreachable", "response_validation_failed", "unlisted"]) {
    const summary = buildConnectionSummary(ready({
      endpointChecked: false,
      lastError: { code, retry: "after_change", local_state_changed: false, tally_state_may_have_changed: false },
    }), wording);
    assert.deepEqual(outcomes(summary), ["unverified", "unverified", "not reached", "not reached", "not reached"]);
    assert.doesNotMatch(summary.text, /No action needed/);
  }
});

test("busy, terms and review failures give compatible next steps without exposing remediation", () => {
  for (const [code, retry, advice] of [
    ["tally_endpoint_busy", "safe", /Wait a few seconds/],
    ["tally_endpoint_draining", "safe", /earlier request/],
    ["tally_endpoint_lock_unavailable", "after_change", /writable/],
    ["terms_not_accepted", "after_change", /Terms of Use/],
    ["terms_record_unavailable", "after_change", /writable/],
    ["capability_profile_commitment_failed", "safe", /Check Tally again/],
    ["reviewed_probe_commitment_failed", "safe", /Check Tally again/],
    ["tally_runtime_temporarily_unavailable", "safe", /active requests/],
    ["request_cancelled", "safe", /Check Tally again/],
  ]) {
    const summary = buildConnectionSummary(ready({
      endpointChecked: false,
      lastError: { code, retry, remediation: LEAKY, local_state_changed: false, tally_state_may_have_changed: false },
    }), wording);
    assert.equal(summary.error.code, code);
    assert.match(summary.nextAction, advice);
    assert.doesNotMatch(summary.nextAction, /Do not retry/);
    assertNoSentinel(summary.text);
  }
});

test("company setup has its own progress and errors without replacing a successful endpoint result", () => {
  for (const stage of ["discovery", "verification", "save", "cleanup"]) {
    const companyIssue = { stage, error: { code: LEAKY, message: LEAKY } };
    const summary = buildConnectionSummary(ready({ companyIssue }), wording);
    assert.match(summary.text, /Tally answered: succeeded/);
    assert.match(summary.text, /code: unlisted/);
    assert.doesNotMatch(summary.text, /Last error: none shown|No action needed/);
    assertNoSentinel(summary.text);
    const pending = buildConnectionSummary(ready({ companyIssue, companyActivity: "bootstrap" }), wording);
    assert.match(pending.text, /Tally answered: succeeded/);
    assert.match(pending.text, /Company verification in progress/);
    assert.doesNotMatch(pending.text, /code: unlisted/);
  }
});
