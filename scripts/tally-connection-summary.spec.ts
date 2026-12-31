// SPDX-License-Identifier: Apache-2.0
import { expect, test } from "@playwright/test";

// Mounted UI states only. No system clipboard or Tally transport is used.
test("support copies exactly the preview on demand and drops stale clipboard results", async ({ page }, testInfo) => {
  await page.addInitScript(() => {
    const writes: string[] = [];
    const calls: string[] = [];
    const controls = { writes, calls, finish: () => {}, finishProbe: () => {}, finishCompany: () => {} };
    Object.assign(window, { controls });
    Object.defineProperty(navigator, "clipboard", {
      value: {
        async writeText(text: string) {
          writes.push(text);
          if (writes.length === 1) await new Promise<void>((resolve) => { controls.finish = resolve; });
          if (writes.length === 2) throw new Error("Permission denied");
        },
      },
    });
    window.__TAURI_INTERNALS__ = {
      invoke: async (command: string) => {
        calls.push(command);
        if (command === "desktop_terms_status") return { terms_version: "2026-10.1", state: "accepted", accepted: true };
        if (command === "tally_persisted_company_profiles") return { profiles: [], total_profiles: 0, limit: 100, truncated: false };
        if (command === "fetch_tally_companies") {
          if (calls.filter((call) => call === command).length === 1) throw new Error("private-discovery");
          return [{ name: "private-company", shown_name: "private-company" }];
        }
        if (command === "bootstrap_direct_tally_company") {
          await new Promise<void>((resolve) => { controls.finishCompany = resolve; });
          throw {
            code: "tally_company_context_failed", category: "private-category", message: "private-verification",
            retry: "after_change", local_state_changed: false, tally_state_may_have_changed: false, remediation: "private-action",
          };
        }
        if (command === "probe_tally") {
          if (calls.filter((call) => call === command).length === 2) {
            await new Promise<void>((resolve) => { controls.finishProbe = resolve; });
            return {
              connection: { reachable: true }, profile: { transports: {}, packs: {}, features: {} },
              companies: [], canonical_origin: "private-host",
            };
          }
          throw {
            code: "endpoint_unreachable", category: "private-category", message: "private-content from 192.0.2.1",
            retry: "after_change", local_state_changed: false, tally_state_may_have_changed: false, remediation: "private-action",
          };
        }
        return [];
      },
    } as typeof window.__TAURI_INTERNALS__;
  });
  const observe = () => page.evaluate(() => {
    const { writes, calls } = (window as unknown as { controls: { writes: string[]; calls: string[] } }).controls;
    return { writes, probes: calls.filter((c) => c === "probe_tally").length };
  });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  const panel = page.locator(".tally-connection-summary");
  const preview = panel.getByRole("textbox");
  const button = panel.getByRole("button", { name: "Copy summary" });
  const status = panel.getByRole("status");
  await expect(preview).toBeHidden();
  await panel.locator("summary").press("Enter");
  await expect(preview).toHaveValue(/not checked yet/);
  expect(await observe()).toEqual({ writes: [], probes: 0 });
  const initial = await preview.inputValue();
  await button.press("Enter");
  await expect(button).toHaveAttribute("aria-disabled", "true");
  await expect(button).toBeFocused();
  await page.keyboard.press("Enter");
  expect(await observe()).toEqual({ writes: [initial], probes: 0 });
  await page.getByLabel("Host", { exact: true }).fill("private-host");
  await page.getByRole("button", { name: "Check Tally", exact: true }).click();
  await expect(preview).toHaveValue(/Tally answered: unverified/);
  await page.evaluate(() => (window as unknown as { controls: { finish(): void } }).controls.finish());
  await expect(status).toBeEmpty();
  const failed = await preview.inputValue();
  expect(failed).toContain("Last error code: endpoint_unreachable");
  expect(failed).not.toMatch(/private-|192\.0\.2\.1|9000/);
  await button.press("Enter");
  await expect(status).toContainText("Copy failed");
  await expect(button).toBeFocused();
  await preview.focus();
  expect(await preview.evaluate((el: HTMLTextAreaElement) => el.value.slice(el.selectionStart, el.selectionEnd))).toBe(failed);
  await button.press("Enter");
  await expect(status).toHaveText("Summary copied.");
  await expect(button).toBeFocused();
  expect(await observe()).toEqual({ writes: [initial, failed, failed], probes: 1 });
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(button).toBeVisible();
    expect(await panel.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    expect(await preview.evaluate((el) => el.scrollHeight <= el.clientHeight + 1)).toBe(true);
    await panel.screenshot({ path: testInfo.outputPath(`summary-${width}.png`) });
  }
  await page.getByRole("button", { name: "Check Tally", exact: true }).click();
  await expect(preview).toHaveValue(/Tally answered: checking/);
  await button.focus();
  await page.evaluate(() => (window as unknown as { controls: { finishProbe(): void } }).controls.finishProbe());
  await expect(preview).toHaveValue(/Tally answered: succeeded/);
  await expect(button).toBeFocused();
  await expect(preview).toHaveValue(/Find companies/);
  expect(await preview.inputValue()).not.toMatch(/private-|endpoint_unreachable/);
  await expect(status).toBeEmpty();
  const companies = page.getByRole("button", { name: "Companies", exact: true });
  const settings = page.getByRole("button", { name: "Settings", exact: true });
  const disclosure = panel.locator("summary");
  await companies.click();
  await page.getByRole("button", { name: "Find companies" }).click();
  await expect(page.getByText("ComplyEaze Bridge could not list companies from Tally.")).toBeVisible();
  await settings.click();
  await disclosure.click();
  await expect(preview).toHaveValue(/Company search failed/);
  expect(await preview.inputValue()).not.toContain("private-");
  await companies.click();
  await page.getByRole("button", { name: "Find companies" }).click();
  await page.getByRole("button", { name: /private-company/ }).click();
  await settings.click();
  await disclosure.click();
  await expect(preview).toHaveValue(/Company verification in progress/);
  await expect(preview).toHaveValue(/Tally answered: succeeded/);
  await page.evaluate(() => (window as unknown as { controls: { finishCompany(): void } }).controls.finishCompany());
  await expect(preview).toHaveValue(/Company verification failed .code: tally_company_context_failed/);
  const companyFailure = await preview.inputValue();
  expect(companyFailure).not.toMatch(/private-|Company search failed|Last error: none shown/);
  await button.click();
  await expect(status).toHaveText("Summary copied.");
  await page.getByRole("spinbutton", { name: "Port" }).fill("9123");
  await expect(preview).toHaveValue(initial);
  await expect(status).toBeEmpty();
  expect(await observe()).toEqual({ writes: [initial, failed, failed, companyFailure], probes: 2 });
});
