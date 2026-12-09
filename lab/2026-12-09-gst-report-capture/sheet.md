# Lab row GST1-A, 2026-12-09: the exact names of Tally's GSTR-1 and GSTR-3B reports, the screen's GSTR-1 counts, and the refusal shape on this release

Not for merge. Written 9 Dec 2026 against master. This is phase A of the first step named by issues 2011, 2012 and 2013: one capture on a synthetic book, before anything is built (AGENTS.md P1).

**No report is requested by a guessed name.** Tally documents no export name for these reports; the name is the TDL report name, read from Tally's own developer view. Phase B, a later sheet, sends the names this row records, from request files written and pinned off the lab PC. The one exception is the control `U-unknown.xml`, a name chosen not to exist (S2).

This row sends only raw read requests and looks at Tally's screens. No Bridge process runs, nothing is keyed, nothing is posted, and no setting is changed. The general rules of `lab/2026-12-06-cap-raise-rows/sheet.md` ("Rules for every row") apply. That file is called "the cap-raise sheet" below, and "this sheet" means this file. Each finding is recorded with its confidence: verified (seen in a kept answer file or a zoomed screenshot), partial or unverified.

## Questions
1. Under which exact names does Tally know its GSTR-1 and GSTR-3B reports, as its developer view shows them?
2. What does GSTR-1's screen show for 1 to 31 August 2026? Record the total vouchers, the counts of included, not relevant (excluded) and uncertain vouchers, and each section's name and count.
3. How does this release answer a report name it does not have?
4. Does opening the two report screens change the GSTR-1 status flags of the **BRIDGE Sales** vouchers of August 2026, or the company's marks? The flags request selects that voucher type only, so this row says nothing about other types.

## Book
BRIDGE PILOT LAB, already loaded alone, read only, after row I. It is the book whose August 2026 GSTR-1 status flags are committed (the `gst-status` fixtures, protocol reference §9.20).

Protocol reference §12a.31 found that opening GSTR-1 and its HSN summary on screen changed nothing, verified with one read each. Opening a code's voucher list from the HSN summary did change a later master read, and the marks did not show it. So this row opens only the two report screens, never a voucher list or a line. It also treats "marks unchanged" as weak evidence: marks show voucher and master writes, not every change in what Tally answers.

## Kit
In `kit/` beside this sheet. Before the first send, check every file against `kit/SHA256.txt` with `certutil -hashfile <file> SHA256`.
- `timed.py`: byte-equal to the cap-raise kit's sender. It reads each request from its own folder and writes the answer `a-<label>-<file>` and the log `log-<label>.txt` there. So run it from `kit/`: `python -I timed.py http://localhost:9001 <label> <FILE>`. Use the port Tally serves on, recorded in S0, if it is not 9001.
- `P-marks.xml`: the company marks (GUID, voucher and master high water). It is the cap-raise kit's `M-marks.xml` with only the company name changed, to BRIDGE PILOT LAB.
- `F-flags-august.xml`: the GSTR-1 status flags of the **BRIDGE Sales** vouchers dated 1 to 31 August 2026. It also fetches `ISCANCELLED`, `ISOPTIONAL` and `ISPOSTDATED`. It is byte-equal to the committed fixture `pilot-lab-gst-status-august.request.utf16le.xml`, the request the gst-status code renders.
- `U-unknown.xml`: a report name Tally does not have, for 1 to 31 August 2026. This is the control.

## The two rules that keep Tally reachable
A modal dialog in Tally blocks the XML gateway until someone answers it (protocol reference §1.2, company-identity part). `timed.py` has no time limit, by design.
1. **Before every send, zoom on Tally's screen.** It must show the Gateway of Tally with no dialog. If it shows anything else, send nothing.
2. **If a dialog or a question appears at any time:**
   - Record its whole text and take a screenshot.
   - Press Esc once. (UNVERIFIED: that Esc answers no and changes nothing. S4 judges it.)
   - Zoom. If it has cleared, go on.
   - If it has not cleared, STOP. Press nothing more, send nothing, and leave Tally as it is. Report to the run coordinator. Only the owner can act on it, and he is away to 16 Dec, so the lab does screen-free work until then.

**Moving between screens:** one Esc at a time, with a zoom after each, until the title shows Gateway of Tally. Never press Esc at the Gateway.

## Steps

**S0 Before anything.**
- The TallyPrime screen grant must be live. If it has lapsed, the row does not start. If it lapses during the row, send nothing further, take no screen step, and record where the row stopped.
- One tally.exe, no Bridge process, Claude Desktop quit. Record the port Tally serves on.
- BRIDGE PILOT LAB is loaded alone.
- Record, as text:
  - Tally's release and edition, from its About screen;
  - Tally's current date and the PC's date;
  - the company's current period, as the Gateway shows it.
- Check the kit's sha256s.

**S1 Backup and before-state.**
1. Shut BRIDGE PILOT LAB with Tally's Shut Company. Count its data folder's files, as `nShut`.
2. Copy the data folder whole into a new empty folder `bk-gst`. Hash every file on both sides with certutil. EXPECT `nShut` files, every one equal. Record the total size. Any difference: STOP.
3. Load BRIDGE PILOT LAB alone. Count the folder again, as `nLoaded`.
4. Send `P-marks.xml`, label `m0`. EXPECT exactly one company in the answer, named BRIDGE PILOT LAB. Record its GUID, voucher mark and master mark: m0 is the baseline. Another company, or more than one: STOP.
5. Send `F-flags-august.xml`, label `f0`. Parse the answer and count by structure, never by substring:
   - the vouchers;
   - for each, `ISCANCELLED`, `ISOPTIONAL` and `ISPOSTDATED` first, then the three status flags and `ISGSTOVERRIDDEN`.
   Record the counts by class: cancelled, optional, post-dated, included, uncertain, excluded, and all three No. Per §9.20, a cancelled voucher reads included and an optional one reads all three No, so class those first.

**S2 The control.** Send `U-unknown.xml`, label `u`. This is the only report-by-name request in the row, and its name is chosen not to exist. EXPECT HTTP 200 with `STATUS` 0 and a `LINEERROR` "Could not find Report …", as §12a.16 measured on 7.1. Record this release's answer whole, whatever it is. If `timed.py` stops on "Unknown Request", record that as the answer: it is a finding (§12a.1 saw it on another build), and the row goes on.

**S3 The screens.** Look only. Change no setting, no feature and no company data.
1. **The mode.** Open Help (F1), then Settings, then the startup settings, and read the mode TallyPrime runs in. Esc back without changing anything. Record the mode as text, with a zoomed screenshot.
2. **GSTR-1.** Open GSTR-1 from Tally's GST reports.
   - If the period shown is not 1 to 31 August 2026, change the report's period with the period button that Tally's right-hand button bar shows on that screen; record the button's label. Record the period before and after the change. The owner allowed period and current-date changes on lab books, recorded and set back. This is a view setting of the report, not company data.
   - Record the counts that Q2 names, and each section's name and count.
   - **Only if the mode is Developer:** find the report's TDL name using a button or key that Tally's own screen shows for it (on the right-hand button bar, or by the developer view's own report-information key). Record the name character for character, and how it was shown, with a zoomed screenshot. Do not look anything up elsewhere and do not try other keys. If the screen shows no such button or key, record "name not shown".
   - Do not open any line, voucher list or HSN summary. Esc back to the Gateway by the rule above.
3. **GSTR-3B.** Open it for the same month, by the same period rule. Record its table headings, not the amounts. Find its TDL name the same way, only in Developer mode. Esc back.
4. If the mode is not Developer, record "developer view off". The names wait for the owner. Q2's counts are still recorded.
5. If any period or date was changed, set it back and record that the value now equals the value from S0.

**S4 After-state.** At the Gateway, with no dialog, send `F-flags-august.xml` (label `f1`), then `P-marks.xml` (label `m1`).
- EXPECT `f1` byte-equal to `f0`, and `m1` byte-equal to `m0`.
- If either differs, record which vouchers or which marks differ and how. A difference is this row's main finding. Go to S5 and restore.

**S5 Close.**
- **Restore** if S4 found a difference, or if any dialog was answered with Esc in S3:
  1. Shut BRIDGE PILOT LAB.
  2. Put the folder back from `bk-gst`. Any file the copy does not hold goes to the Recycle Bin; list it by name.
  3. Hash every file. EXPECT `nShut` files, every one equal to `bk-gst`.
  4. Load the company alone. EXPECT `nLoaded` files.
  5. Send `P-marks.xml`, label `mend`. EXPECT byte-equal to `m0`. Not equal: STOP, keep everything, and report.
- Otherwise leave BRIDGE PILOT LAB loaded alone, read only.
- No Bridge process runs at the end.

## Stop rules
The cap-raise sheet's "Rules for every row", and:
- A licence, renewal or activation dialog: STOP, report it, do not click.
- A dialog that one Esc does not clear: the STOP of rule 2 above.
- `timed.py` stopping on a curl failure or an HTTP code other than 200, at any step: record it whole, send nothing more, and report. Before reporting, zoom on Tally's screen and apply rule 2 if a dialog is up.
- Send no file that is not in `kit/`.

## Push
1. Copy every answer file, every `log-*.txt` and the RESULTS.md into `gst1a/` beside this sheet. Screenshots stay on the lab PC: list each by name and sha256 in RESULTS.md.
2. Write `gst1a/SHA256.txt` over every file in `gst1a/`.
3. Redact the company number in both encodings, as in earlier rows.
4. Commit, without an AI trailer.
5. Send the commit's full sha, and the attribution-grep count, to the run coordinator by the same session message route as earlier rows. Push only after the coordinator's yes for that sha. While waiting, do no screen step.

RESULTS.md holds:
- the two names verbatim, or "name not shown" or "developer view off";
- the mode;
- Q2's screen counts;
- the control's answer;
- the f0 class counts;
- the before and after comparison;
- every period or date change and its setting back.
