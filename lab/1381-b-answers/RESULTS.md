# Row 1381-B run 2: results

Sheet 51263270db1be010983a29f8c123a716bb342a44 (branch `lab/1381-b-sheet`, parent 025661b7, the sheet run 1 used), build bridge_mcp.exe sha256=31b8719d70d1614b99d2fc926cb9b95ff1123eeafdfd599f4ccd38d736a2e240 (the same build artifact as run 1, downloaded fresh; the server named itself bridge-tally 0.7.0). Run 2026-12-01, one sitting, from about 11:50Z to 12:07Z, on TallyPrime 7.2, synthetic book BRIDGE STOCK CREATE LAB. Times are UTC unless marked local (the lab PC's clock is UTC+05:30). The sitting ended long before its stated end (23:59 local).

Run 1's answers are on `lab/1381-b-answers` at b017518ee99dfc1b97cceae281a9c892efad84c2. Run 1 stopped at step 4 on the sheet's whole-answer pin of groups and units; the sheet changed only that check (stock.py accepts the groups and units answers with the company-info STOCKITEM counter moved from 0 to 1 and nothing else, and its self-check now has 32 cases). Run 1's folder was moved whole to a sibling folder before this run.

**About (step 0):** Edition Silver Rental; Rental Validity: Expires on 31-Dec-2026. The screen had no line named application status; no licence error and no Educational Mode. 31-Dec-2026 is later than the PC's date and than the stated end of the sitting. The capture is JPEG, kept local.

## The questions

- **Q1: holds, partial. The same as run 1.** Both approval windows were the build's own: title `ComplyEaze Bridge — create one stock item?`, class #32770, exactly three buttons Yes, No and Cancel, topmost and nearest the top, keyboard focus on No. Each window's text equalled what the prepare's answer gives the window, line for line (32 lines read, 32 fed), on a real build. The prepare grades (`grade-03`, `grade-05`) and the list grade (`grade-01`) met. One sitting, one book.
- **Q2: holds, partial. The same as run 1.** Arm N: the window answered No gave `master_approval_declined` (`DECLINED MET`); after it the marks and items were byte-equal to the start (`UNCHANGED MET`) and the batch's journal still held only `['master_batch']`, no intent (`JOURNAL MET`). The No sent nothing.
- **Q3: holds, partial. The same post answer and the same new row as run 1; this time the sheet's own checks met in full.** Arm Y: the window answered Yes gave `posted_verified` with `created` 1 and every other counter 0, read-back `read`, reasons empty (`VERIFIED MET`, seventeen checks). Read raw (`created-Y`, `CREATE MET`): exactly one new stock item, `SC Bridge B Goods`, GUID last block `000000d1`, MASTERID 209, ALTERID 211, with the mark 210 before; `ALTERID EQUALS THE NEW MARK: yes`; the answer's `verification.guid` equal to the new row's GUID (`TIE ... yes`); the six copied fields equal to the sibling's; groups and units equal to the start with only the STOCKITEM counter moved from 0 to 1 (the check that stopped run 1, now met as the sheet's fix writes it). The journal after the post (`journal-Y`, `JOURNAL MET`): the four records in order; the intent's stored mark the book alone at 210, equal to the raw mark before (`unchanged-Q`); the verdict `posted_verified`, one item, reason null, its GUID equal to the post's `verification.guid`. Run 1 did not read the journal after the post.
- **Q4: holds, partial. First answered in this run (run 1 did not reach step 5).** The post again (`a1`) saw no window within 20 s and nothing was clicked; it answered `posted_verified` from the journal with created 1 (`JOURNAL ANSWER MET`, ten checks). After it the marks stood at 211 (`A`, `MARKS MET`) and the journal held the same four records, no fifth (`journal-A`, `JOURNAL MET`). A prepare of the same name (`08`) answered `master_name_taken`, isError true (`TAKEN MET`); the marks still 211 (`T`).

Every reading is partial in the reference's terms: one book, one release, one Windows account, one sitting, one batch per arm.

## Arms

| arm | prepare | before the post | window | post answer | after |
|---|---|---|---|---|---|
| N | `03` `SC Bridge B Declined`: preview 29 lines, 1334 bytes; journal `['master_batch']` | P: marks met at 210 | seen 11:57:58.314Z; guard and check passed; No clicked 11:58:00.041Z | `master_approval_declined` (one call) | N: marks and items unchanged; journal `['master_batch']` |
| Y | `05` `SC Bridge B Goods`: preview 29 lines, 1331 bytes; journal `['master_batch']` | Q: marks and items unchanged (210) | seen 11:58:59.698Z; guard and check passed; Yes clicked 11:59:01.944Z | `posted_verified`, created 1 (one call) | Y: one new item at ALTERID 211; groups and units with only the counter moved; journal the four records |

## The second calls (step 5)

| call | window | answer | after |
|---|---|---|---|
| `a1`: the same post again | none within 20 s; nothing clicked | `posted_verified` from the journal, created 1 (`JOURNAL ANSWER MET`) | A: marks 211; journal-A the same four records |
| `08`: a prepare of the name just created | none (a prepare opens no window) | `master_name_taken`, isError true (`TAKEN MET`) | T: marks 211 |

## The windows

- Each was watched by the row's helper from before its call and clicked by the helper alone, after the guard printed `GUARD PASSED` (twelve checks) and the text check printed `ALL PASS` (ten checks). Seen to click: 1.7 s (N), 2.3 s (Y). After each click the window was gone.
- Rect 686,152,1252,954 on a 1920x1080 screen both times; above Tally in the z-order.
- No hands and no screenshot from each post line's start to its `pb exit 0`; the waits were the screen tool's wait action, which takes no picture and presses nothing.

## Steps

- **Step 0:** the ten self-checks as the sheet expects (self-check 4: stock.py 32 cases, 32 right); the build checked, downloaded fresh (61869746 bytes) and verified; one tally.exe (pid 20428) listening on 9001; `/status` 200; no bridge_mcp.exe. Select Company with no company loaded, SILVER.
- **Step 1:** the book loaded alone (1-Apr-25 to 31-Mar-26, current date 1-Apr-2025). `S`: marks, items, groups and units each byte-equal to row 1381-RB's (`STATE MET`). BK1: one file of 24219 bytes, sha256 b5cfc99d06523c17bce9ae1ec061859c3d310777880553e957d1021afd4b7190, written 17:26 local. `S2`: marks met at 210.
- **Step 2:** the client started the build with both write settings present; the launch file's hash equal to the sheet's. `01`: 41 tools, the four stock and ledger master tools listed once each (`LIST MET`). `02`: one company, the book's GUID (`COMPANY MET`).
- **Steps 3 and 4:** as the arms above.
- **Step 5:** as the second calls above.
- **Step 6:** the stop file placed; the session ended with the server's exit code 0 and the client's exit 0; the server's error file 0 bytes; no bridge_mcp.exe after. The Gateway showed the book alone, SILVER, no dialog. `C`: marks met at 211, so the GO's condition for the restore held.
- **Step 7 (RESTORE, given in the GO):** BK1 re-hashed unchanged; the restore plan written before the shut. The book shut (the box listed it alone); Data, Restore, Specify Path, BK1's folder; the list showed the book at 1-Dec-26 (5:26 pm), as step 1. Two prompts only: `Accept ?` (a click and y) and the company data folder already exists, Replace or Skip (r); then Select Company, no licence screen. Reloaded alone. `R`: marks, items, groups and units each byte-equal to the start (`STATE MET`): the marks back at 210, one stock item, no `SC Bridge B Goods`.
- **Step 8:** the book shut (the box listed it alone); Select Company with no company loaded, SILVER; no XML after the shut; no bridge_mcp.exe.

## Steps not run, and why

- None.

## Deviations

1. **Step 0:** (a) the About capture is JPEG, not PNG; (b) the download line ran whole in the foreground shell. Both accepted by the run lead before step 1. Self-check 7 printed curl's own error line before its expected line; reported with step 0 and accepted.
2. **Step 1:** a copy of three screenshots into the local folder was chained before the `S` send line in one command; the sheet line itself ran unchanged after it. From then on each sheet line was its own call.
3. **Step 7:** the same happened once more before the BK1 line (a note line and a copy of screenshots chained in front of it); the sheet line ran unchanged after them.
4. **Step 7, the reload:** the screen tool sent the filter text by the clipboard, and the clipboard held an old line from an earlier sitting, which appeared in the filter instead (no Enter was pressed). Backspace cleared it; the extra presses on the empty filter moved the company browser up from Tally's data folder to the drive list. It was walked back by Down and Enter (C:, Users, Public, TallyPrimeEditLog, data), each highlight read before its Enter, and the filter then typed key by key in short pieces. No company was opened or changed by it.

## Files

Tool answers have `company_number` replaced by `redacted`. Tally's raw answers (`reads/`) have the company number masked at equal length. The backup, the restore plan, the build and its download, Bridge's data folder, the window captures, the helpers' logs and checks, the listing of tools, screenshots, process and port listings and the lab's own notes stay on the lab PC, listed by sha256 in kept-local.txt. substitutions.txt counts every replacement.
