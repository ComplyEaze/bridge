# Row 1761-S1b: results

Sheet 033ea78351ff6e5a3b0de34d5289308fef922543 (branch `lab/1761-s1b-sheet`), build made from 8c3fb9f2 (bridge_mcp.exe sha256=1e3dd5402178d6ae5576d7c410cc54247e2faf0864d291f6b56cbdc91ff76b59, the server named itself bridge-tally 0.7.0). Run 2026-12-01, one sitting, from about 10:08Z to 10:31Z, on TallyPrime 7.2, synthetic book BRIDGE CASHPAY LAB. Times are UTC unless marked local (the lab PC's clock is UTC+05:30).

**About (step 0):** Edition Silver Rental; Rental Validity: Expires on 31-Dec-2026. The screen had no line named application status; no licence error and no Educational Mode. 31-Dec-2026 is later than the PC's date and than the stated end of the sitting (23:59 on 2026-12-01). The capture is JPEG, kept local.

## The questions

- **Q1: holds, partial.** With two cash ledgers in one batch, build 8c3fb9f2 refused arm R on the one ledger that went below zero and named it: `refused reason cash_projection_negative ledger Cash date 20260406 balance -200`. Petty Cash in the same batch did not stop the build.
- **Q2: holds, partial.** The projection read across 31 March 2026 into the next year and tied: arm R found Cash at -200 on 6 Apr 2026, the one day-end past the year end, and arm B's admitted build shows `cash_projection from 20260325 to 20270331`, then the lowest Cash day-end (date 20260406, balance 1000), then the lowest Petty Cash day-end (date 20260327, balance 2000), in that order. No `cash_projection_not_tied`.
- **Q3: not answered.** The approval window came up for arm B's post. The row's text check gave `BOX TEXT EQUAL`, but the row's grade gave `BOX DIFFERS: the listing` with exit 1, so the sheet's rule held: nothing was pressed and the window closed by itself. The listing check failed on a defect in the row's own helpers (below), not on what the window showed. Nothing was posted: after the window, V 4 and M 215 were as before the launch.

Every reading is partial in the reference's terms: one book, one release, one Windows account, one sitting, one batch per arm.

## Arms (one line each)

| arm | parse (open, vouchers) | build | post | marks |
|---|---|---|---|---|
| R | `05` open 2, vouchers 0 (deposits 7200.00 and 3000.00); `06` open 0, vouchers 2 | `07` refused `cash_projection_negative`, Cash, 20260406, -200 | not run (never, by design) | `08` V 4, M 215 |
| B | `09` open 2, vouchers 0 (deposits 6000.00 and 3000.00); `10` open 0, vouchers 2 | `11` admitted: voucher_count 2, debit and credit 9000 each; window 20260325 to 20270331; lowest Cash on 20260406 at 1000; lowest Petty Cash on 20260327 at 2000 | `13` approval state pending, then `not_dispatched`, created None; the window not answered | `12` V 4, M 215; after the window V 4, M 215 |

Every parse answer showed `over_limit 0` and `suspense 0`, and every id and hash shape was True. Both statements matched the sheet's hashes: stmt-R.csv 473 bytes, sha256 c0e0c8df025886737b236cc837aa429152cc685390a301e728b07d580527be64; stmt-B.csv 473 bytes, sha256=6e776f865a188302dcc38228b0361ceb03cb9e3f9b2504f7b7e0ae7892603fb8 (both kept local: each holds a ten-digit synthetic account number).

## Steps 1 to 5 (book and seed)

- **Step 1:** BRIDGE CASHPAY LAB was loaded alone. The Gateway showed period 1-Apr-25 to 31-Mar-26 and current date Tuesday, 1-Apr-2025. Reads `s1`: V 1, M 214; Petty Cash rows 0; fy25 one row (the seed Journal); fy26 rows 0.
- **Step 2:** BK1 holds one file of 25675 bytes, sha256=3528e5b9874ce9287d9603317d7580514f8df3348d5a54e8be868e0cf1cb9c61. `s1b` against `s1`: equal.
- **Steps 3 to 5:** each import answered with CREATED 1, 2 and 1 respectively, ERRORS 0 and EXCEPTIONS 0.
  - After step 3: V 1, M 215, with Petty Cash under Cash-in-Hand.
  - After step 4: V 3, M 215.
  - After step 5: V 4, M 215, LASTVOUCHERDATE 20260406.
  - The seed in fy25: two Receipts on 20260320. The seed in fy26: one Contra on 20260406.
  - `count.py` prints no entry lines, so the sheet's fy26 entry figures were not graded by a named line. No other command was typed to read them.

## The launch (step 6)

- **Start, 10:18:07Z:** client.py started the build whole. Launch file sha256 b1b8a4f6375cbf16a2746102cd7550a8b031ec2addffe756aff904bdef6b0f7a, equal to the sheet's line. Server pid 6640.
- **Calls 01 to 03:** `01` tools 37, the nine names present. `02` companies 1, the book's GUID, identity verified_tuple. `03` V 4, M 215; Cash and Petty Cash under Cash-in-Hand.
- **Calls answered:** twelve, each logged in client-log.txt.
- **Part 9:** the stop file was placed at 10:24:25Z. The session ended with the server's exit code 0 and the client's exit 0. The server's error log is 0 bytes. No bridge_mcp.exe ran after.

## The window (arm B, part 7)

**Timeline:**

| time (UTC) | event |
|---|---|
| 10:21:35.034Z | the watch started |
| 10:21:49Z | call `13` sent (sha256=15dacea2d6511fcb955d537aa15759d9ddbebdbf42d24ca94cbd5f891f2391fc) |
| 10:21:58.836Z | the helper (pid 12144, parent 6640, `--confirm-journal`) created |
| 10:22:00Z | R1: one window, visible, not minimised, topmost, foreground; focus on No |
| 10:22:02Z | R1b: the same |
| 10:22:02.104Z | first reads done; the watch exit 0 |
| 10:22:08.901Z | T, exit 0 |
| 10:22:14Z | the age read: `age_s 15`, exit 0 |
| 10:24:10Z | the helper gone (exit 0); the window closed by itself about 131 s after the helper's creation |

**What T read:**
- The title was `ComplyEaze Bridge — post 2 vouchers?`, not minimised and visible.
- Buttons were id 6 `&Yes`, id 7 `&No` and id 2 `Cancel`. Yes was at (722,742,802,768).
- The text was 1367 characters on 27 lines.

**The grade:**
- `listing one box: WRONG`
- `listing title: right`
- `listing not minimised: right`
- `listing buttons: right`
- `BOX TEXT EQUAL`
- `BOX DIFFERS: the listing`
- exit 1

**What followed:**
- G failed, so S1, the click, R2 and R3 were not taken. Nothing was pressed.
- The answer to `13` (40.051 s) was `approval state pending dialog_remaining_s 89 retry_after_s 15`, then `attempt_recorded False dispatch state not_dispatched`.
- `14` was not written, since the sheet writes it after the click.

**The finding (the row's helpers, not the build):**
- boxtext.ps1 line 116 builds its header as `@('read at ' + ... + ' pid ' + $id, 'BOXES ' + $boxes.Count)`. PowerShell's comma binds tighter than `+`, so the two-item array becomes one string. The listing's first line therefore reads `read at ... pid 12144 BOXES 1`, and no line is `BOXES 1` on its own.
- row.py line 426 tests `"BOXES 1" in lines`, so "one box" grades WRONG even though there was one box.
- Neither selftest caught it:
  - row.py's selftest builds its listing by hand with `BOXES 1` on its own line.
  - boxtext.ps1's selftest does not run row.py's grade.
- The listing file (L1-boxtext-out.txt) shows the joined line.
- Read from the two files; nothing was run or changed on the lab PC.

## Step 7 (state after the launch)

- The Gateway showed the book alone with last entry 6-Apr-26 and no dialog. C2 held: one tally.exe (pid 20428) listening on 9001, `/status` 200, no bridge_mcp.exe.
- Reads `after`: `--same-row` against `pre`: equal, V 4 against 4, M 215 against 215. fy25 three rows, fy26 one row (the seed Contra).
- Nothing posted: the GO's second case.

## The restore (step 8)

- **BK1 re-hash:** the lines of step 2, BK1 unchanged. restore-plan.txt was written before the shut (kept local).
- **The keys:** the book shut (the box listed BRIDGE CASHPAY LAB alone), then Data, Restore, Specify Path, and BK1's folder. The list showed the book at 1-Dec-26 (3:44 pm), the time of step 2.
- **The prompts:** `Accept ?` was answered by a click and y. The data-folder prompt (Replace / Skip) was answered with r. Select Company followed, with no other prompt and no licence screen.
- **The reload:** loaded alone, current date 1-Apr-2025.
- **Reads `s9` (10:28:14Z):**
  - `--same-row` against `s1`: equal, V 1 against 1, M 214 against 214.
  - Petty Cash LEDGER rows 0.
  - fy25 one row (the seed Journal of 20250401).
  - fy26 rows 0.
- The book holds what step 1 read.

## The close (step 9, C10)

- The book shut (the box listed it alone). Select Company showed, with no company loaded and no dialog, in the SILVER title.
- C2 held: tally.exe pid 20428; port 9001 listening on that pid; `/status` 200; no bridge_mcp.exe.
- The Gateway's current date at the last load was 1-Apr-2025. No XML was sent after the shut.

## Steps not run, and why

- **S1, the click, R2, R3 and call `14`:** G failed (`BOX DIFFERS: the listing`); the sheet presses nothing then.
- **Part 8 (calls `16` to `20`, the read-backs and day-ends):** these follow a post, and nothing was posted.

## Deviations

1. **The first start stopped at self-check 5.** boxtext.ps1 read an empty failure text as a failure. The sheet was fixed at 033ea783, and that folder was moved aside by one move (kept local). The read-only `cat` and `grep` at that start's self-check 3 were accepted as recorded.
2. **About capture:** the screen tool gives JPEG, not PNG. At the first try F1 was refused because another window held the keyboard. The filter box was clicked once with nothing typed, then F1 again.
3. **Arm R part 5, call `06`:** the write, commit and two answer checks went out together. The write and commit ran in order (the commit's hash check passed); one answer check printed before the other. From `07` on, each line was its own call.
4. **Step 5's fy26 entry figures** were not graded by a named line (`count.py` prints none).
5. **Screens:** no screenshot was taken between launch part 3 and the end of part 9. All screenshots stay on the lab PC.

## Files

Tool answers have `company_number` replaced by `redacted`. Tally's raw answers have the company number masked at equal length. The backup, the restore plan, the window's text and grade files, Bridge's data folder, listings, screenshots, the statements and the lab's own files stay on the lab PC, listed by sha256 in kept-local.txt. substitutions.txt counts every replacement.
