# Row 1761-S1b run 2: results

Sheet 4a79fc4b58e85b163363f0f2f6ff12f8edfdd137 (branch `lab/1761-s1b-sheet`), build made from 8c3fb9f2 (bridge_mcp.exe sha256=1e3dd5402178d6ae5576d7c410cc54247e2faf0864d291f6b56cbdc91ff76b59, the server named itself bridge-tally 0.7.0). Run 2026-12-01, one sitting, from about 11:19Z to 11:42Z, on TallyPrime 7.2, synthetic book BRIDGE CASHPAY LAB. Times are UTC unless marked local (the lab PC's clock is UTC+05:30). Run 1's answers are on `lab/1761-s1b-answers` at 31c580213eab724a066b7393bb03e996f30b9d9a; this run's are on `lab/1761-s1b-answers-run2`.

**About (step 0):** Edition Silver Rental; Rental Validity: Expires on 31-Dec-2026. The screen had no line named application status; no licence error and no Educational Mode. 31-Dec-2026 is later than the PC's date and than the stated end of the sitting (23:59 local on 2026-12-01). The capture is JPEG, kept local.

## The questions

- **Q1: holds, partial.** With two cash ledgers in one batch, build 8c3fb9f2 refused arm R on the one ledger that went below zero and named it: `refused reason cash_projection_negative ledger Cash date 20260406 balance -200`. Petty Cash in the same batch did not stop the build. **Against run 1:** the same refusal, word for word (ledger, date and balance).
- **Q2: holds, partial.** The projection read across 31 March 2026 into the next year and tied. Arm R found Cash at -200 on 6 Apr 2026, the one day-end past the year end. Arm B's admitted build shows `cash_projection from 20260325 to 20270331`, then the lowest Cash day-end (date 20260406, balance 1000), then the lowest Petty Cash day-end (date 20260327, balance 2000), in that order. No `cash_projection_not_tied`. **Against run 1:** the same window and the same two lowest lines, in the same order.
- **Q3: holds, partial.** The two-ledger batch reached the approval window. The window showed exactly the text the code builds (`BOX TEXT EQUAL`, `BOX PASS`, exit 0). One left click on Yes posted it once: `14` answered `posted_verified`, created 2, errors 0, alter id 4 to 6, and the marks went from V 4 to V 6 with M 215 unchanged. Each Contra moved its own cash ledger (`17` to `19`). **Against run 1:** run 1 did not answer Q3. Its grade stopped on a listing-format defect in the row's helpers (boxtext.ps1 joined its header and its box count on one line), so nothing was pressed there. Sheet 4a79fc4b fixed the helper; run 2's listing has `BOXES 1` on its own line and every listing line graded right.

Every reading is partial in the reference's terms: one book, one release, one Windows account, one sitting, one batch per arm.

## Arms (one line each)

| arm | parse (open, vouchers) | build | post | marks |
|---|---|---|---|---|
| R | `05` open 2, vouchers 0 (deposits 7200.00 and 3000.00); `06` open 0, vouchers 2 | `07` refused `cash_projection_negative`, Cash, 20260406, -200 (6.397 s) | not run (never, by design) | `08` V 4, M 215 |
| B | `09` open 2, vouchers 0 (deposits 6000.00 and 3000.00); `10` open 0, vouchers 2 | `11` admitted (9.505 s): voucher_count 2, debit and credit 9000 each; window 20260325 to 20270331; lowest Cash on 20260406 at 1000; lowest Petty Cash on 20260327 at 2000 | `13` pending, retry after 15 s; after the Yes, `14` `posted_verified`, created 2, errors 0 | `12` V 4, M 215 before; `20` V 6, M 215 after |

Every parse answer showed `over_limit 0` and `suspense 0`, and every id and hash shape was True. Both statements matched the sheet's hashes: stmt-R.csv 473 bytes, sha256 c0e0c8df025886737b236cc837aa429152cc685390a301e728b07d580527be64; stmt-B.csv 473 bytes, sha256=6e776f865a188302dcc38228b0361ceb03cb9e3f9b2504f7b7e0ae7892603fb8 (both kept local: each holds a ten-digit synthetic account number).

## Steps 1 to 5 (book and seed)

- **Step 1:** BRIDGE CASHPAY LAB was loaded alone. The Gateway showed period 1-Apr-25 to 31-Mar-26 and current date Tuesday, 1-Apr-2025. Reads `s1`: V 1, M 214; Petty Cash rows 0; fy25 one row (the seed Journal); fy26 rows 0.
- **Step 2:** BK1 holds one file of 25675 bytes, sha256=408b78a7c0ccbc23b7fbfe61a31832c61c0bb19b371991299fef752dbb0a1492, written at 16:55 local (11:25Z). `s1b` against `s1`: equal.
- **Steps 3 to 5:** each import answered with CREATED 1, 2 and 1 respectively, ERRORS 0 and EXCEPTIONS 0.
  - After step 3: V 1, M 215, with Petty Cash under Cash-in-Hand.
  - After step 4: V 3, M 215.
  - After step 5: V 4, M 215, LASTVOUCHERDATE 20260406.
  - The seed in fy25: two Receipts on 20260320. The seed in fy26: one Contra on 20260406. Tally 7.2 took the imported Contra dated 6-Apr-2026 with the period unchanged.
  - `count.py` prints no entry lines, so the sheet's fy26 entry figures were not graded by a named line. No other command was typed to read them.

## The launch (step 6)

- **Start, 11:29:22Z:** client.py started the build whole, by the shell tool's own background run. Launch file sha256 b1b8a4f6375cbf16a2746102cd7550a8b031ec2addffe756aff904bdef6b0f7a, equal to the sheet's line. Server pid 9288; initialized at 11:29:23Z.
- **Calls 01 to 03:** `01` tools 37, the nine names present. `02` companies 1, the book's GUID, identity verified_tuple. `03` V 4, M 215; Cash and Petty Cash under Cash-in-Hand.
- **Calls answered:** eighteen (`01` to `03`, `05` to `14`, `16` to `20`), each logged in client-log.txt.
- **Part 9:** the stop file was placed at 11:36:53Z. The session ended with the server's exit code 0 and the client's exit 0. The server's error log is 0 bytes. No bridge_mcp.exe ran after.

## The window (arm B, part 7)

**Timeline:**

| time (UTC) | event |
|---|---|
| 11:32:29.186Z | the watch started |
| 11:32:42Z | call `13` sent (sha256=0bcca40b26f45bb8282619beda977ee9c86dd3ef2a81d974dda34ce6d4514d81) |
| 11:32:52.106Z | the helper (pid 14788, parent 9288, `--confirm-journal`) created |
| 11:32:53.770Z | R1: one window, visible, not minimised |
| 11:32:55.800Z | R1b: the same |
| 11:32:55.802Z | first reads done; the watch exit 0 |
| 11:33:02.738Z | T, exit 0 |
| 11:33:10.475Z | the age read: `age_s 18`, exit 0 |
| 11:33:14.751Z | S1 before (the one screenshot of the window, kept local) |
| 11:33:22.596Z | S1 after |
| 11:33:22Z | `13` answered (40.1 s): pending, retry after 15 s |
| 11:33:27.582Z | R2: the same window, topmost, foreground, focus on No |
| about 11:33:30Z | the one left click on Yes |
| 11:33:53.408Z | R3: windows 0 |
| 11:34:36Z | call `14` sent (the same bytes as `13`) |
| 11:35:08Z | the helper gone (exit 0) |

**What T read:**
- The title was `ComplyEaze Bridge — post 2 vouchers?`, not minimised and visible.
- Buttons were id 6 `&Yes`, id 7 `&No` and id 2 `Cancel`. Yes was at (722,742,802,768) in the box's own frame.
- The text was 1367 characters on 27 lines.
- `BOXES 1` stood on a line of its own (the helper as fixed at 4a79fc4b).

**The grade:**
- `listing one box: right`
- `listing title: right`
- `listing not minimised: right`
- `listing buttons: right`
- `box text chars 1367 lines 27 crlf 0; expected chars 1367 lines 27`
- `BOX TEXT EQUAL`
- `BOX PASS`
- exit 0

**The click:**
- R2 read the window at the rectangle (686,124,1254,983) of R1, in physical pixels of the 1920x1080 screen, topmost and in the foreground, with the focus on No.
- One left click at (722,716) in the screen tool's 1456x819 frame: the centre of Yes as S1 shows it. No key was pressed.
- R3, about 23 s later, read no window.

**What followed:**
- `13` (sent 11:32:42Z, 40.1 s): `approval state pending dialog_remaining_s 89 retry_after_s 15`, then `attempt_recorded False dispatch state not_dispatched`. This is the first shape the sheet expects.
- `14` (sent 11:34:36Z, 18.099 s): isError False; `dispatch state posted_verified created 2 errors 0`; `alter_id_delta before 4 after_seen 6 delta 2`; `counts posted_verified 2`. No third post call was placed.

## Part 8 (read-backs)

- **`16` (3.131 s):** `dispatch previous_attempt_reconciled`; alter id 4 to 6; posted_verified 2.
- **`17`:** state complete, total 5. The two new vouchers:
  - Contra on 20260325, narration `from Cash | CSV 5678 | 25-Mar-2026`: BRIDGE Bank A -6000.00 Dr, Cash 6000.00 Cr.
  - Contra on 20260327, narration `from Petty Cash | CSV 5678 | 27-Mar-2026`: BRIDGE Bank A -3000.00 Dr, Petty Cash 3000.00 Cr.
  - With them, the seed's two Receipts and the 6 Apr Contra.
- **`18`, Cash:** opening 0.00, debit -8000, credit 7000, closing -1000, complete, touching 3. The 6 Apr voucher was read. The projection's lowest Cash, 1000 on 6 Apr, is cash on hand; `18`'s closing of -1000 is the same 1,000.00 Dr in Tally's sign.
- **`19`, Petty Cash:** opening 0.00, debit -6000, credit 3000, closing -3000, complete, touching 3.
- **`20`:** V 6, M 215.

## Step 7 (state after the launch)

- The Gateway showed the book alone with last entry 6-Apr-26 and no dialog. C2 held: one tally.exe (pid 20428) listening on 9001, `/status` 200, no bridge_mcp.exe.
- Reads `after`: V 6, M 215, LASTVOUCHERDATE 20260406.
  - fy25 five rows: the Journal, the two Receipts, and the two posted Contras (numbers 1 and 2, on 20260325 and 20260327).
  - fy26 one row (the seed Contra).
- Arm B posted: the GO's first case, so the restore of step 8 ran.

## The restore (step 8)

- **BK1 re-hash:** the lines of step 2; BK1 unchanged. restore-plan.txt was written before the shut (kept local).
- **The keys:** the book shut (the box listed BRIDGE CASHPAY LAB alone), then Data, Restore, Specify Path, and BK1's folder. The list showed the book at 1-Dec-26 (4:55 pm), the time of step 2.
- **The prompts:** `Accept ?` was answered by a click and y. The data-folder prompt (Replace / Skip) was answered with r. Select Company followed, with no other prompt and no licence screen.
- **The reload:** loaded alone, period 1-Apr-25 to 31-Mar-26, current date 1-Apr-2025.
- **Reads `s9`:**
  - `--same-row` against `s1`: equal, V 1 against 1, M 214 against 214.
  - Petty Cash LEDGER rows 0.
  - fy25 one row (the seed Journal).
  - fy26 rows 0.
- The book holds what step 1 read.

## The close (step 9, C10)

- The book shut (the box listed it alone). Select Company showed, with no company loaded and no dialog, in the SILVER title.
- C2 held: tally.exe pid 20428; port 9001 listening on that pid; `/status` 200; no bridge_mcp.exe.
- The Gateway's current date at the last load (step 8's reload) was 1-Apr-2025. No XML was sent after the shut. The sitting ended about 11:42Z.

## Steps not run, and why

- None. Every step of the sheet ran, and every named EXPECT was met. The one exception is step 5's fy26 entry figures, which `count.py` does not print (below).

## Deviations

1. **(a) About, F1:** at the first try F1 was refused because another window held the keyboard. By the sheet's own rule, the Select Company filter box was clicked once with nothing typed, then F1 again.
2. **(b) About capture:** the screen tool gives JPEG, not PNG. It is kept local.
3. **(c) Self-checks:** each self-check went as a separate call.
4. **Arm R part 5:** the stmt-R line and `05`'s place line went in one message as two calls. The stmt line printed its expected line first, then `05` was placed. From then on, each line was its own call.
5. **Waits:** the shell tool refuses a foreground sleep.
   - R3's line was started by the shell tool's background run, with a UTC stamp in front.
   - The 15 s wait before `14`, and the short waits between answer checks, used the screen tool's wait. That wait does nothing on screen.
6. **Step 5's fy26 entry figures** were not graded by a named line (`count.py` prints none). `17` later showed the 6 Apr Contra's lines.
7. **Screens:** no screenshot was taken between launch part 3 and the end of part 9, apart from the sheet's one screenshot S1. All screenshots stay on the lab PC.

## Files

Tool answers have `company_number` replaced by `redacted`. Tally's raw answers have the company number masked at equal length. These stay on the lab PC, listed by sha256 in kept-local.txt:
- the backup and the restore plan;
- the window's text, listing and grade files;
- Bridge's data folder;
- process and port listings and screenshots;
- the statements and the lab's own files.

substitutions.txt counts every replacement.
