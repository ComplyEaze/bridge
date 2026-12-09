# GST1-A results, 2026-12-09

Row GST1-A of `../sheet.md`, run on the lab PC on 2026-12-09 from 09:32Z to 09:38Z, on the recorded word. Book: BRIDGE PILOT LAB (synthetic), loaded alone. TallyPrime 7.2 (Latest), Silver Rental, TDLs configured None, port 9001. The run sent only the four kit requests. No Bridge process talked to Tally, nothing was keyed or posted, and no setting was changed.

## Answers to the questions

| Q | Answer | Confidence |
|---|---|---|
| 1. TDL names of GSTR-1 and GSTR-3B | GSTR-1: developer view off. GSTR-3B: developer view off. The names wait for the owner. | verified (Startup Settings screenshots) |
| 2. GSTR-1 screen, 2026-08 | Total 39; included 27; not relevant 7; uncertain 5. Of 19 sections, only B2C (Small) - 7 carries a count. See below. | verified (zoomed, native-pixel read) |
| 3. Unknown report name | HTTP 200, `STATUS` 0, one `LINEERROR`: `Could not find Report 'Bridge Unknown Report Probe'!` | verified (`a-u-U-unknown.xml`) |
| 4. Do the two screens change the flags or marks? | No. `f1` is byte-equal to `f0`, and `m1` to `m0`. | verified for BRIDGE Sales vouchers of 2026-08 and the marks only |

## S0 and S1: before-state

- One tally.exe on port 9001, 0 established connections. No bridge_mcp. A resident `bridge.exe` (installed app, started 2026-11-19) was left untouched, as in earlier rows. `claude_desktop_config.json` was absent at both paths.
- Deviation: Claude Desktop was not quit, because this lab session runs inside it. No extension is installed and the config is absent, so nothing of Claude Desktop talks to Tally.
- Gateway: current period 1-Apr-26 to 31-Mar-27; current date Tuesday, 15-Sep-2026. PC date 2026-12-09.
- Backup: BRIDGE PILOT LAB was shut with Shut Company; folder files nShut=21. Copied whole to a new empty `bk-gst`: 21 files, 949,760 B. certutil and Get-FileHash both gave differing=0. Loaded alone: nLoaded=24.
- `m0`: one company in the collection, named BRIDGE PILOT LAB, GUID `6b43e498-430c-4d5c-bfef-d32e2ab93c85`, voucher mark 71, master mark 254. The answer's other `COMPANY` element is the CMPINFO counter, not a company.

## S1.5: f0 class counts

The answer was parsed with ElementTree, counting only vouchers under `DATA`. The CMPINFO `VOUCHER` counter is excluded. Vouchers: 32, all BRIDGE Sales, dated 20260801 to 20260822 (6 distinct dates). Classes were taken in the sheet's order, cancelled first.

| class | count |
|---|---|
| cancelled | 1 |
| optional | 1 |
| post-dated | 0 |
| included | 25 |
| uncertain | 5 |
| excluded | 0 |
| all three No | 0 |

`ISGSTOVERRIDDEN`: Yes=5, No=27.

## S2: the control

`a-u-U-unknown.xml`, 448 B. HTTP 200. `STATUS` 0. `DATA` holds one `LINEERROR`: `Could not find Report 'Bridge Unknown Report Probe'!`. The answer has no "Unknown Request" text. This matches the shape §12a.16 measured on 7.1. After the send, the screen showed the Gateway with no dialog.

## S3: the screens

**Mode.** Help (F1) > Settings > Startup opened Startup Settings, "List of Configurations". With Show More pressed, it lists:
- Load companies on startup: Yes
- Companies to load: < 1 selected >
- Open Dashboard on loading a Company: No
- Start application in full screen: Yes
- Enable Auto-login for companies with same credentials: No
- Cache size for accessing data from TallyPrime Server: Not Applicable
- Optimise batch processing for data operations: Yes
- Optimise loading of companies: Yes
- Optimise loading of reports: Yes

No line names a mode, so the row records **developer view off**. Show Less and one Esc returned to the Gateway with no question. No value was touched.

**GSTR-1** (Display More Reports > Statutory Reports > GST Reports > GSTR-1). It opened on 1-Aug-26 to 31-Aug-26, so no period change was made and F2: Period was not pressed. Status: Not Filed.

Summary counts:
- Total Vouchers 39
- Included in Return 27
  - Ready for Upload 27
  - Modified in Books After Upload/Export 27
- Not Relevant for This Return 7
- Uncertain Transactions (Corrections needed) 5
- Check Vouchers Having Potential Conflicts with Masters: Yes

Return View sections, top to bottom (19):

| section | Vch Count |
|---|---|
| B2B Invoices - 4A, 4B, 4C, 6B, 6C | blank |
| B2C (Large) Invoices - 5A, 5B | blank |
| Exports Invoices - 6A | blank |
| Credit or Debit Notes (Registered) - 9B | blank |
| Credit or Debit Notes (Unregistered) - 9B | blank |
| Amended B2B Invoices - 9A | blank |
| Amended B2C (Large) Invoices - 9A | blank |
| Amended Exports Invoices - 9A | blank |
| Amended Credit or Debit Notes (Registered) - 9C | blank |
| Amended Credit or Debit Notes (Unregistered) - 9C | blank |
| B2C (Small) Invoices - 7 | 27, Summary 2 |
| Nil Rated Invoices - 8A, 8B, 8C, 8D | blank |
| Amendment B2C (Small) Invoices - 10 | blank |
| Tax Liability (Advances Received) - 11A(1), 11A(2) | blank |
| Adjustment of Advances - 11B(1), 11B(2) | blank |
| Amended Tax Liability (Advances Received) - 11A | blank |
| Amendment of Adjusted Advances - 11B | blank |
| HSN Summary - 12 (B2B - B2C Supplies) | blank |
| Document Summary - 13 | blank |

The B2C (Small) line also shows a Taxable Amount, CGST, SGST/UTGST and Tax Amount. Those amounts are kept in the local screenshot only.

Reading method: the TallyPrime window was maximized to show more rows, and set back to its earlier size at the end. The highlight moved with End and Down only. No line was opened; the HSN Summary and Document Summary lines were only highlighted. TDL name: developer view off.

**GSTR-3B** (same menu). Period 1-Aug-26 to 31-Aug-26, no change. Its summary block shows:
- Total Vouchers 39
- Included in Return 27
- Not Relevant for This Return 5
- Uncertain Transactions (Corrections needed) 7

Table headings:
- 3.1 Tax on Outward and Reverse Charge Inward Supplies
- 3.2 Interstate Supplies
- 4 Eligible for Input Tax Credit
  - A. Input Tax Credit Available (either in part or in full)
  - B. Input Tax Credit Reversed
  - C. Net Input Tax Credit Available (A) - (B)
  - D. Other Details
    - 1. ITC reclaimed which was reversed under Table 4(B)(2) in earlier tax period
    - 2. Ineligible ITC under section 16(4) and ITC restricted due to PoS rules
- 5 Exempt, Nil Rated, and Non-GST Inward Supplies
- 6.1 Interest, Late Fee, Penalty and Others

TDL name: developer view off.

**Finding.** On the same book and period, GSTR-1 shows not relevant=7 and uncertain=5, while GSTR-3B shows not relevant=5 and uncertain=7. The two screens swap the two counts. This row does not explain it.

**Finding.** GSTR-1's included=27 counts all voucher types. The f0 flags (BRIDGE Sales only) give included=25. The two are not the same set, so no difference is claimed.

**Leaving.** Esc was pressed one at a time, with a screenshot after each: GSTR-3B > GST Reports > Statutory Reports > Display More Reports > Gateway. No dialog or question appeared at any point in the row.

## S4: before and after

| pair | bytes | sha256 | equal |
|---|---|---|---|
| f0, f1 | f0=108442, f1=108442 | `6b6b5e0af19d2bc6df7cfaf03a954aedc7b515b9870106e967d95e6243ee3a34` | yes (cmp) |
| m0, m1 | m0=3394, m1=3394 | `1cc49ea17019aa54aa26688a9ed9a77c49769633eb29cbb8d94d86683db8353f` | yes (cmp) |

## S5: close

No difference in S4, and no dialog was answered with Esc, so no restore was run. BRIDGE PILOT LAB stays loaded alone, read only. Row end at 09:38:24Z: no bridge_mcp; the resident `bridge.exe` untouched; one tally.exe on 9001 with 0 established connections; config absent at both paths.

## Period and date changes

None. Both reports opened on 1-Aug-26 to 31-Aug-26. Tally's current date stayed Tuesday, 15-Sep-2026, and the company period stayed 1-Apr-26 to 31-Mar-27. Nothing needed setting back. The only window change, the maximize, was set back.

## Screenshots (kept on the lab PC)

| file | sha256 |
|---|---|
| s0-about.jpg | `0916cb239e0922a5a03833841ba8780303235ffe0345ac386f6d37f7f1b9cc3b` |
| s3-startup-settings.jpg | `0eaaaadb6980fb4d86d3091b6359352679380aad5e8e027995e8027564790bdd` |
| s3-startup-settings-more.jpg | `61541047f079fa4eb58aaafd00c8e92f9ce961d1a1935c3611189bf244b7d48f` |
| s3-gstr1-top.jpg | `8cd4477bf3cd3ec5c56853b63b60091274e214c3a410e3dac151436c84307c89` |
| s3-gstr1-sections-bottom.jpg | `d719974fcf870008b9c157b58bbb2da934874105766d310990715e96665d3c69` |
| s3-gstr3b.jpg | `f38bae6cb2960e0931599f0c154c503804d27c79f6cc1453cb83effcae818559` |

## Files here

- The answers `a-*.xml`, kept whole. None carries a company number: a search for the number in UTF-8 and UTF-16LE, and for a company-number element, found 0. Nothing was redacted.
- The logs `log-*.txt`.
- `SHA256.txt` over every file here.

## Checked, assumed, not checked

**Checked:**
- The kit hashes.
- Backup equality (21 files).
- One company in `m0`.
- The f0 class counts, by structure.
- The control's answer.
- The startup settings lines.
- The GSTR-1 counts and section names, with native-pixel reads of the B2C (Small) digits.
- The GSTR-3B counts and headings.
- f1 and m1 byte-equal to f0 and m0.
- The row-end processes.

**Assumed:**
- That Startup Settings is where TallyPrime 7.2 would show a Developer mode line, as the sheet says. No other place was looked at.
- That maximizing the window and moving the highlight change nothing in the books. S4 supports this only for the BRIDGE Sales flags and the marks.

**Not checked:**
- The TDL names (developer view off).
- Any voucher type other than BRIDGE Sales in the flags.
- Why the two report screens swap their not-relevant and uncertain counts.
- Whether opening the screens changes answers other than the flags and marks requests.
- The S3 times are from the taskbar clock, to the minute, not from a log.
