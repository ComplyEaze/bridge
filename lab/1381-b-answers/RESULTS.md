# Row 1381-B: results

Sheet 025661b7f604c3d1cda7813aa5a80c7a59f3c58d (branch `lab/1381-b-sheet`), build bridge_mcp.exe sha256=31b8719d70d1614b99d2fc926cb9b95ff1123eeafdfd599f4ccd38d736a2e240 (the server named itself bridge-tally 0.7.0). Run 2026-12-01, one sitting, from about 10:41Z to 11:04Z, on TallyPrime 7.2, synthetic book BRIDGE STOCK CREATE LAB. Times are UTC unless marked local (the lab PC's clock is UTC+05:30). The sitting ended long before its stated end (23:59 local).

**About (step 0):** Edition Silver Rental; Rental Validity: Expires on 31-Dec-2026. The screen had no line named application status; no licence error and no Educational Mode. 31-Dec-2026 is later than the PC's date and than the stated end of the sitting. The capture is JPEG, kept local.

## The questions

- **Q1: holds, partial.** Both approval windows were the build's own: title `ComplyEaze Bridge — create one stock item?`, class #32770, buttons Yes, No and Cancel, topmost and nearest the top, focus on No. Each window's text equalled what the prepare's answer gives the window, line for line (32 lines read, 32 fed), on a real build: the first such measurement for this tool. The prepare grades (`grade-03`, `grade-05`) and the list grade (`grade-01`) met. One sitting, one book.
- **Q2: holds, partial.** Arm N: the window answered No gave `master_approval_declined` (`DECLINED MET`); after it the marks and items were equal to the start (`UNCHANGED MET`) and the batch's journal still held only `['master_batch']`, no intent (`JOURNAL MET`). The No sent nothing.
- **Q3: holds in part, partial.** Arm Y: the window answered Yes gave `posted_verified` with `created` 1 and every other counter 0, read-back `read`, reasons empty, the verdict recorded (`VERIFIED MET`, seventeen checks). Read raw, the book held exactly one new stock item, `SC Bridge B Goods`, at ALTERID 211 with the mark 210 before and 211 after; `ALTERID EQUALS THE NEW MARK: yes`; the answer's `verification.guid` equal to the new row's GUID (`TIE ... yes`); the six copied fields equal to the sibling's. The sheet's own grade (`created-Y`) ended `stop-CREATE: groups changed; units changed` (exit 1): it compared the groups and units answers whole, header included. One added read-only comparison (below) found one differing character in each, outside the group and unit records: the company-info counter of stock items, 0 before and 1 after. So "nothing else changed" rests on that one comparison, not on the sheet's own check. The journal after the post (`journal-Y`: the four records, the intent's stored mark, the verdict's item GUID) was not read: the sheet sends the row to step 6 after that stop.
- **Q4: not answered.** Step 5 (the post again, the prepare of the same name, and their reads) was not run.

Every reading is partial in the reference's terms: one book, one release, one Windows account, one sitting, one batch per arm.

## Arms

| arm | prepare | before the post | window | post answer | after |
|---|---|---|---|---|---|
| N | `03` `SC Bridge B Declined`: preview 29 lines, 1334 bytes; journal `['master_batch']` | P: marks met at 210 | seen 10:51:57.963Z; guard and check passed; No clicked 10:52:00.143Z | `master_approval_declined` (one call) | N: marks and items unchanged; journal `['master_batch']` |
| Y | `05` `SC Bridge B Goods`: preview 29 lines, 1331 bytes; journal `['master_batch']` | Q: marks and items unchanged (210) | seen 10:53:10.780Z; guard and check passed; Yes clicked 10:53:12.730Z | `posted_verified`, created 1 (one call) | Y: one new item at ALTERID 211; groups and units differ only in the header counter (below) |

## The windows

- Each was watched by the row's helper from before its call and clicked by the helper alone, after the guard printed `GUARD PASSED` (twelve checks) and the text check printed `ALL PASS` (ten checks). Seen to click: 2 s (N), 1.9 s (Y). After each click the window was gone.
- Rect 686,152,1252,954 on a 1920x1080 screen both times; above Tally in the z-order.
- No hands and no screen act from each post line's start to its `pb exit 0`.

## The added comparison (cmp-SY)

After the stop report, the run lead had one read-only line typed once: it compared the start (`S`) and after-post (`Y`) groups and units answers already on disk, sending nothing and writing only a local file. Its output:

```
groups: S 4170 B, Y 4170 B
groups: differing characters 1; element STOCKGROUP spans characters 1453 to 2031
  at 363 OUTSIDE STOCKGROUP: S '<STOCKITEM>0</STOCKITEM>' Y '<STOCKITEM>1</STOCKITEM>'
units: S 4040 B, Y 4040 B
units: differing characters 1; element UNIT spans characters 1454 to 1966
  at 363 OUTSIDE UNIT: S '<STOCKITEM>0</STOCKITEM>' Y '<STOCKITEM>1</STOCKITEM>'
exit 0
```

The group and unit records themselves did not change. The stop came from the sheet's whole-answer pin, which had never been measured after a create.

## Steps

- **Step 0:** the ten self-checks as the sheet expects; the build checked, downloaded (61869746 bytes) and verified; one tally.exe (pid 20428) listening on 9001; `/status` 200; no bridge_mcp.exe. Select Company with no company loaded, SILVER.
- **Step 1:** the book loaded alone (1-Apr-25 to 31-Mar-26, current date 1-Apr-2025). `S`: marks, items, groups and units each byte-equal to row 1381-RB's (`STATE MET`). BK1: one file of 24219 bytes, sha256=0d517c3ef2424a277616ad0c2382e4dccac6bb6db416bf0bc85df1927f2e2400, written 16:18 local. `S2`: marks met at 210.
- **Step 2:** the client started the build with both write settings present; the launch file's hash equal to the sheet's. `01`: 41 tools, the four stock and ledger master tools listed once each (`LIST MET`). `02`: one company, the book's GUID (`COMPANY MET`).
- **Steps 3 and 4:** as the arms above.
- **Step 5:** not run (the stop at step 4).
- **Step 6:** the stop file placed; the session ended with the server's exit code 0 and the client's exit 0; the server's error file 0 bytes; no bridge_mcp.exe after. The Gateway showed the book alone, SILVER, no dialog. The stop read (not `C`): marks met at 211.
- **Step 7 (RESTORE, the run lead's word after the stop was reported):** BK1 re-hashed unchanged; the restore plan written before the shut. The book shut (the box listed it alone); Data, Restore, Specify Path, BK1's folder; the list showed the book at 1-Dec-26 (4:18 pm), as step 1. Two prompts only: `Accept ?` (a click and y) and the company data folder already exists, Replace or Skip (r); then Select Company, no licence screen. Reloaded alone. `R`: marks, items, groups and units each byte-equal to the start (`STATE MET`): the marks back at 210, one stock item, no `SC Bridge B Goods`.
- **Step 8:** the book shut (the box listed it alone); Select Company with no company loaded, SILVER; no XML after the shut; no bridge_mcp.exe.

## Steps not run, and why

- `journal-Y` and step 5 (`a1`, `A`, `08`, `T`) and `C`: the sheet sends the row to step 6 after `stop-CREATE`, and the run lead's word kept it so.

## Deviations

1. **Step 0:** the first folder line was typed with a `date -u` stamp in front of it; the self-checks went in pairs as separate calls; F1 at Select Company was refused once because another window held the keyboard, so the filter box was clicked once with nothing typed; the About capture is JPEG, not PNG. All accepted by the run lead before step 1.
2. **Step 1:** the `S` send and its screenshot went in one message as two calls; the screenshot's time is after the send's end. From then on, one act per message.
3. **Post lines:** the shell tool refuses a timed sleep, so each post line's tail was read by hand a few seconds apart (three reads each) rather than every 5 s.
4. **Step 6:** the launch record shows `client exit 0` before `stop file placed`: the client ended before the line that logged the stop file finished writing it; the stop file was placed first in that line.
5. **Step 7:** the after-R screenshot's copy and the `state-R` line went in one command, the copy first.
6. **The added comparison** is the run lead's line, typed once, recorded under the row's local folder.

## Files

Tool answers have `company_number` replaced by `redacted`. Tally's raw answers (`reads/`) have the company number masked at equal length. The backup, the restore plan, the build and its download, Bridge's data folder, the window captures, the helpers' logs and checks, the listing of tools, screenshots, the added comparison's file, process and port listings and the lab's own notes stay on the lab PC, listed by sha256 in kept-local.txt. substitutions.txt counts every replacement.
