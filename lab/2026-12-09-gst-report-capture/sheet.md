# Lab row GST1-A, 2026-12-09: the exact names of Tally's GSTR-1 and GSTR-3B reports, the screen's GSTR-1 counts, and the refusal shape on this release

Not for merge. Written 9 Dec 2026 against master. This is phase A of the first step named by issues 2011, 2012 and 2013: one capture on a synthetic book, before anything is built (AGENTS.md P1).

No report is requested by a guessed name. Tally documents no export name for these reports; the name is the TDL report name, read from Tally's own developer view. Phase B, a later sheet, sends the names this row records, from request files written and pinned off the lab PC.

This row sends only raw read requests and looks at Tally's screens. No Bridge process runs, nothing is keyed, and nothing is posted. The rules of `lab/2026-12-06-cap-raise-rows/sheet.md` ("Rules for every row") apply in full. Each finding is recorded with its confidence: verified (seen in a kept answer file or a zoomed screenshot), partial or unverified.

## Questions
1. Under which exact names does Tally know its GSTR-1 and GSTR-3B reports, as its developer view shows them?
2. What does GSTR-1's screen show for August 2026? Record the total vouchers and the counts of included, not relevant (excluded) and uncertain vouchers, and the section names with their counts.
3. How does this release answer a report name it does not have?
4. Does opening the two screens change any voucher's GSTR-1 status flags, or the company's marks?

## Book
BRIDGE PILOT LAB, already loaded alone, read only, after row I. It is the book whose August 2026 GSTR-1 status flags are committed (the `gst-status` fixtures, protocol reference §9.20). Protocol reference §12a.31 found that opening GSTR-1 and its HSN summary on screen changed nothing, verified with one read each. It also found that opening a code's voucher list from the HSN summary did change a later master read. So this row opens only the two report screens, and no voucher list.

## Kit
In `kit/` beside this sheet. Check every file against `kit/SHA256.txt` before the first send.
- `timed.py`: byte-equal to the cap-raise kit's sender. It reads each request from its own folder and writes the answers and its log there, so run it in `kit/` itself: `python -I timed.py http://localhost:<port> <label> <FILE>`.
- `P-marks.xml`: the company marks (GUID, voucher and master high water) for BRIDGE PILOT LAB. It is the cap-raise kit's `M-marks.xml` with only the company name changed.
- `F-flags-august.xml`: the GSTR-1 status flags of every voucher in 1 to 31 August 2026. It is byte-equal to the committed fixture `pilot-lab-gst-status-august.request.utf16le.xml`, the request the gst-status code renders.
- `U-unknown.xml`: a report name Tally does not have, for 1 to 31 August 2026. This is the control.

Send one file at a time, while no Bridge process runs. `timed.py` stops by itself on a curl failure, an HTTP code other than 200, or "Unknown Request". Each of those is recorded whole. For `U-unknown.xml`, "Unknown Request" is a finding, not a failure (§12a.1 saw it on another build).

## Steps

**S0 Before anything.**
- **The TallyPrime screen grant must be live.** If it has lapsed, the row does not start: only the owner can grant it again. If it lapses during the row, send nothing further and take no screen step; record where the row stopped.
- One tally.exe, no Bridge process, Claude Desktop quit.
- BRIDGE PILOT LAB is loaded alone. Check its GUID as row I did.
- Record Tally's release and edition from its About screen, as text.
- Take a backup `bk-gst` of the company folder by the method of `sheet.md` R2. Shut the company for the copy, then load it alone again. Record the file count.

**S1 Before-state.** Send `P-marks.xml` (label `m0`), then `F-flags-august.xml` (label `f0`). From `f0`, count the vouchers and each voucher's three status flags by parsing the answer, never by substring.

**S2 The control.** Send `U-unknown.xml`, label `u`. EXPECT HTTP 200 with `STATUS` 0 and a `LINEERROR` "Could not find Report …", as §12a.16 measured on 7.1. Record this release's answer whole, whatever it is.

**S3 The names, on screen, changing no setting.**
- Is Tally's developer view already on? It shows a report's TDL name on demand. Record how it was seen. **Do not change any Tally setting, startup mode or configuration to turn it on.** If it is off, record "developer view off" and skip to S4. The names then wait for the owner.
- With it on, open GSTR-1 from Tally's GST reports for 1 to 31 August 2026. Record:
  - the report's exact TDL name, character for character, with a zoomed screenshot;
  - the screen's total vouchers and the counts of included, not relevant and uncertain vouchers;
  - each section's name and count, as the screen shows them.
  Do not drill into any line, voucher list or HSN summary. Escape back to the Gateway.
- Open GSTR-3B for the same month and record its exact TDL name, with a zoomed screenshot. Record its table headings, not amounts. Do not drill into anything. Escape back.
- After every key, zoom before the next key. If a dialog or a question appears, record its whole text and take a screenshot. Then press Esc once. (UNVERIFIED: that Esc answers no and changes nothing; S4 judges it.) If the dialog does not clear, STOP and go to S5.

**S4 After-state.** Send `F-flags-august.xml` (label `f1`), then `P-marks.xml` (label `m1`).
- EXPECT `f1` byte-equal to `f0`, and `m1` byte-equal to `m0`.
- If either differs, record which vouchers or marks differ and how, then restore in S5. A difference is this row's main finding.

**S5 Close.**
- If S4 found a difference, or any dialog was answered: restore `bk-gst` as `sheet.md` R2 restores, prove it by the file count and by a marks answer byte-equal to `m0`, then load BRIDGE PILOT LAB alone again.
- Otherwise leave it loaded alone, read only.
- No Bridge process runs at the end.

## Stop rules
`sheet.md`'s rules, and:
- A licence, renewal or activation dialog: STOP, report it, do not click.
- Any dialog that one Esc does not clear: STOP, record it, go to S5.
- An answer to `P-marks.xml` naming another company or GUID: STOP.
- Send no file that is not in `kit/`. Send no report request by name in this row.

## Push
Evidence goes to this branch, under `gst1a/`. It holds RESULTS.md (the two names verbatim, the screen counts, the control's answer and the before and after comparison), every answer file, the `timed.py` log, the screenshots' names with their sha256 (the images stay on the lab PC), and `SHA256.txt`. Redact the company number in both encodings, as in earlier rows. Send the sha to the run coordinator before any push, and push only after the coordinator's yes for that sha.
