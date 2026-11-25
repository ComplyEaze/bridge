# Row 1761-S1b: the cash-book projection with two cash ledgers in one batch, over a year end, posted through the approval window

For #1761, slice 1, second live row. The live row of 3 Nov 2026 (answers `lab/1761-l1-cash-box-answers` at c394d740) measured the projection with one cash ledger inside one financial year; reference §12a.26 lists what it left: "two or more cash ledgers in one batch, a span over a year end". This row measures both in one batch of two deposits, Cash and Petty Cash, in March 2026, on a book whose last entry is in April 2026, so the projection's window runs to 31 March 2027. Two arms differ in one figure. Arm R is built and must be refused; arm B is built, posted through the approval window, verified and read back. One sitting, one synthetic book, one backup, a restore at the end on the run coordinator's word. Written 25 Nov 2026 on a branch cut at master 2ad8f78c. Until the row runs, every EXPECT is **unverified** unless its source says otherwise.

**How an EXPECT is marked.** **(code `file:line`)** is a rule read at master 2ad8f78c (and, where it says so, the same at 8c3fb9f2, the build used); **(lab `row`)** is an earlier observation, with the reference's confidence word where it records one; **(not shown)** is what this sitting measures. A helper's exit 2 is a failed read or a refused input, never "nothing found"; each helper's header says how it tells the two apart.

## The questions and the one variable between the arms

- **Q1.** With two cash ledgers in one batch, does the build project each ledger on its own and refuse on the one that would go below zero, naming that ledger?
- **Q2.** With the book's last entry in the next financial year, does the projection read Tally's day-ends across 31 March into the next year, tie them, and find a day-end there?
- **Q3.** Does the two-ledger batch that the projection admits show the approval text the code builds, post once on Yes, and read back as built?

| arm | Cash deposit on 25-Mar-2026 | Petty Cash deposit on 27-Mar-2026 | Cash day-ends after the deposits (by the seed) | built | posted |
|---|---|---|---|---|---|
| R | 7,200.00 | 3,000.00 | 800 on 25 Mar, -200 on 6 Apr 2026 | must be refused `cash_projection_negative`, Cash, 20260406, -200 | never |
| B | 6,000.00 | 3,000.00 | 2,000 on 25 Mar, 1,000 on 6 Apr 2026 | admitted, two Contra vouchers | once, after Yes |

The one variable is the Cash deposit's amount: the statement files differ only in that row's amount and the two running balances after it (`row.py` writes both). Petty Cash's figures are the same in both arms (5,000 seeded, 3,000 deposited, 1,000 back on 6 Apr: day-ends 2,000 on 27 Mar and 3,000 on 6 Apr). The 6 Apr 2026 day-end is the only one in the next financial year, and it lies after both deposits and after 31 Mar 2026: only a window that reaches past the year end can find Cash at -200 there. Arm R runs first; it writes nothing. Arm B runs only if arm R is refused exactly as written.

**No cash Payment anywhere.** Every voucher this row creates is a Receipt or a Contra (the seed) or a Contra (the batch). No cash Payment is dated on or after 1 April 2026, or at all, so the s.40A(3) check (`cash_payments_over_limit`) has nothing to judge, and the open question on payments in the new year is not touched. EXPECT `over_limit 0` in every parse answer (code: the tool's description at `src-tauri/src/agent_bank_statement.rs:123`, cash this file pays one payee over 10000.00 in a day).

## What the code does (master 2ad8f78c; the same at 8c3fb9f2 for every file below)

`git diff 8c3fb9f2 2ad8f78c` is empty for `src-tauri/src/agent_cash_projection.rs`, `src-tauri/src/tally/approved_import.rs`, `src-tauri/src/agent_bank_statement.rs` and `src-tauri/src/agent_import_approval.rs`. In `src-tauri/src/agent_import.rs` and `src-tauri/src/agent_import_post.rs` the two later commits change an e-invoice refusal and the next step of a post whose reply was lost; neither is on this row's path (no invoice, no lost reply).

- **Which deposits are projected.** The build collects, per cash ledger the batch resolves, each voucher's credit leg out of that ledger answered `own_cash_box` (code `src-tauri/src/agent_import.rs:1871`; `src-tauri/src/agent_cash_projection.rs:49-75`). With none, there is no projection; with any, the build projects before it writes a file.
- **The window.** `from` is the earliest deposit's date. The first `to` is the 31 March on or after the last deposit (`year_end`, code `agent_cash_projection.rs:364-371`). The build reads the Trial Balance and the book's extent over that window, then sets `to` to the 31 March on or after the later of the book's last voucher date and the first `to` (code `agent_cash_projection.rs:476-478`), and reads again when that moved it (`:479-494`). Here: from 20260325, first `to` 20260331, last voucher date 20260406 (by the seed), so `to` 20270331 and a second read over two financial years. The comment beside `year_end` and reference §12a.26 say the book's last entry date leaves out a voucher marked post-dated (verified, one voucher); this row's seed carries no post-dated mark.
- **Each ledger on its own.** `established` (code `agent_cash_projection.rs:274-359`) walks the books in ledger-name order (`Cash` before `Petty Cash`), skips a ledger with no deposit, adds the deposits to that ledger's day-ends from the day of its first deposit to `to`, and keeps the lowest day-end after its deposits (strictly lower replaces). A ledger already negative on a day it is deposited from is refused at once (`cash_book_already_negative`); one that would go below zero is refused after its own walk with its first such day (`cash_projection_negative`), and the later ledgers are not reached.
- **The tie.** Before that, each ledger's opening plus the day moves read must equal Tally's own closing for the window, or the build refuses `cash_projection_not_tied` (code `agent_cash_projection.rs:191-217`); a balance it cannot read is `cash_projection_balance_not_read`. The five refusal codes are at `agent_cash_projection.rs:79-115`.
- **The answers.** A refusal comes back as an ordinary answer, `isError` false, `state` refused with `reason`, `ledger`, `date` and `balance` (code `agent_import.rs:1881-1896`; shape as lab 1761-L1, verified there for one ledger). An admitted build carries `cash_projection`: `from`, `to`, and `lowest_day_end_after_deposits`, one `{ledger, date, balance}` per ledger deposited from (code `agent_cash_projection.rs:257-268`; `agent_import.rs:2212`), balances as Tally's sign with trailing zeros dropped (lab 1761-L1: `200`).
- **At the post.** Before it asks, the post re-reads the projected ledgers and refuses `cash_projection_stale` if the book moved (code `agent_import_post.rs:1104` and `:1257`, `agent_cash_projection.rs:497-515`). Nothing in this row writes between the build and the post.
- **A book that never held a voucher** is refused at build `empty_book_first_import` (code `agent_import.rs:179-181`). This book holds one voucher and gains three by the seed.
- **The period type** refuses only `from` after `to` (code `src-tauri/src/tally/runtime_trial_balance.rs:236-244`); a Trial Balance that Tally answers for another period is `trial_balance_period_not_honoured`, an error of the build, which this row records as a FINDING.

**The approval window** (code at master, `src-tauri/src/tally/approved_import.rs` and `src-tauri/src/agent_import_post.rs`): the title is `ComplyEaze Bridge — post 2 vouchers?` (`approved_import.rs:3411-3416`); the box is `MessageBoxW` with Yes, No and Cancel, No the default button, warning icon, set foreground, topmost and system-modal (`approved_import.rs:3419-3440`); its text is the answer lines, a blank line and the preview (`displayed_text`, `:2622-2629`), the answer lines being `Press Y (or click Yes) to post these 2 vouchers into Tally. Press N (or click No) to cancel. Nothing is posted until you answer.` wrapped at 100 characters (`:2440-2495`, `:2516-2539`). The preview is the listed form (`agent_import_approval.rs:664-676`: the totals form only after a listed box was remembered not to fit) built by `batch_review_text` (`agent_import_post.rs:4062`), its voucher lines by `voucher_review_lines` (`:3939`), dates by `shown_date` (`:3730`), limits `:3784-3799` (40 lines, 3,200 characters, 100 per line), headings `:3802` and `:3811`, the per-ledger lines `:4352`, and the one footer line of `agent_post_timing_lines` (`:3313-3318`). `row.py` ports these for this batch; its self-test checks the port against the code's own test literal `a_batch_that_marks_nothing_is_shown_whole` and against lab 1761-L1's box text (`s6-box.txt`). For arm B the expected text is 27 lines, 1,332 characters (the company number's digits change the count: `row.py box` compares the whole text). The box waits 120 s (`approved_import.rs:578`, `:2804`); its helper's error output goes to the null device (`:2800`).

**The tool sequence** (one launch, the client sends each call alone and waits for its answer): `tools/list`; `list_companies`; `ledger_masters` (the marks); `parse_bank_statement_csv` with no cash answers, which returns the two deposits as open `cash_questions`; the same call with `cash_answers`, each `own_cash_box` with its cash ledger (code `agent_bank_statement.rs:106-117`); `build_import_xml` with the answered parse's `proposals_id` and `sha256`; for arm B, `post_import` (pending while the window is open, then posted after Yes), `verify_import`, and the read-backs `vouchers`, `ledger_movement` for each cash ledger and `ledger_masters`. A deposit answered `own_cash_box` becomes a Contra, bank debited, the named cash ledger credited, narrated `from <ledger> | <account label> | <date>` (code `src-tauri/crates/bridge-bank-statement/src/proposals.rs:647`, `:664-668`, `:1022-1027`; `src-tauri/crates/bridge-bank-statement/src/cash.rs:181`); the CSV reader names a `CASH DEPOSIT` row a cash deposit (code `src-tauri/crates/bridge-bank-statement/src/csv_edge.rs:115`), and `own_cash_box` is among a deposit's answers (`cash.rs:80-100`).

## Book

`BRIDGE CASHPAY LAB` (synthetic), the book of rows 1761-S4 to 1761-S4v4, its GUID pinned as `BOOK` in `row.py` and `count.py` and held in the call files; loaded alone on TallyPrime 7.2 Silver, licensed. `LAB-COMMON.md` v3 applies in full; the stricter text wins.

- **Starting state** (lab 1761-S4v4, step 6, after its restore of its BK1; verified there): one COMPANY row with the book's GUID, ALTVCHID 1, ALTMSTID 214; books from 1 April 2025, current date 1-Apr-2025, last entry 1-Apr-25; one voucher, the seed Journal of 1 April 2025; ledgers BRIDGE Bank A (under Bank Accounts, opening 50,000.00 Dr), BRIDGE Bank B, BRIDGE Capital, BRIDGE Contractor A, BRIDGE Suspense, BRIDGE Wages, Cash; no `Petty Cash`. EXPECT exactly that at step 1. Any difference: STOP before the backup.
- **That backup exists.** Row 1761-S4v4's BK1 (one file, 25675 B, sha256 `79be45dd05c25c1eeb16b94f4a9dc76de4e1dbc78f03a48b48909f16db26a9c0`) is checked at step 0 in its folder. It is not restored by this row; it shows the state the book was left in can be rebuilt.
- **Writes, all by raw import of this row's own files, nothing keyed.** `I-seed-m.xml`: the ledger `Petty Cash` under Cash-in-Hand. `I-seed-v.xml`: two Receipts on 20-Mar-2026, Cash 8,000.00 and Petty Cash 5,000.00, each from BRIDGE Capital. `I-seed-n.xml`: one Contra on 6-Apr-2026, Petty Cash debited 1,000.00, Cash credited. No seed voucher touches a bank ledger, so no Bank Allocations screen can open (none is keyed at all). No balance goes below zero at any import (Cash 8,000 then 7,000; Petty Cash 5,000 then 6,000), so Tally's Negative Cash warning (lab 1761-S1, on a keyed voucher) has nothing to warn about. Then arm B's two Contra vouchers, by the post.
- **BK1 is the way back.** Taken at step 2, after step 1's reads and before the first write, into the new empty `C:\bridge-lab\1761-s1b\backups\BK1\` by C5; restored at step 8 by C6, and only if the run coordinator's GO for this row holds the word RESTORE (otherwise the row ends after step 7 and waits).
- **Next-year vouchers are measured, not assumed.** Whether TallyPrime 7.2 accepts an imported voucher dated after the book's first financial year, with the period unchanged, is not in the reference: §9.16 records one invoice dated in the next financial year that Tally declined with nothing created and one exception, with three things changed at once, so which one it declined is not established (PARTIAL). Step 5 sends one such voucher, a Contra between two cash ledgers, and STOPs on anything but CREATED 1.
- Record the release shown on Tally's screen, Tally's current date and the period the Gateway shows.

## Build

Only the build at 8c3fb9f2, already on the lab disk at the path the screen tool's grant list holds (lab 2569-S). No copy, move, download, install or build, at any path.

RC COMMIT: 8c3fb9f2277966fa98b31bdc775b65c5ea3c29f7  ZIP DIGEST: f8dc02e1f7bbb134e5ecc929c1f567aa265df2d3d1c866fea6636270e52e9472  MCPB archive_sha256: 445d45a6fe18035258f69f04c7538241f19c80a39ad9ad88165b8a7c9f15ac8f  EXE SHA256: 1e3dd5402178d6ae5576d7c410cc54247e2faf0864d291f6b56cbdc91ff76b59

EXE: `C:/bridge-lab/2569-r/exe-new/mcpb/bin/x86_64-pc-windows-msvc/bridge_mcp.exe`, version 0.7.0 (lab 2569-R, 2569-S). It carries the cash projection (merged before it; the diff above). The build at 6f541ae4 (not on the grant list) is not used: 8c3fb9f2 carries the same cash, statement and approval code.

## Shell

Every command is typed in **Git Bash**, from `/c/bridge-lab/1761-s1b`, exactly as written, as row 2162-RC's sheet does. Every line begins `cd /c/bridge-lab/1761-s1b && ` and depends on no shell variable and on no folder an earlier line changed; a value a line needs (a process id, a hash a helper printed) is read inside the line from the file that holds it. The interpreter is `python` (3.10), always as `python -I`, and `python -I -X utf8` for a helper whose output is kept; `python3` on the lab PC is the Store alias and is never used (lab 2162-RX). Every helper's output goes to a file under `evidence/` (or `reads-L1/`, `local/`) with its exit code, and is then printed whole. A line that begins `#` is an instruction, not typed. `tasklist` and `netstat` are typed in Git Bash with `//` options, as row 2162-RC does, a stated departure from C2's "from cmd.exe".

PowerShell helpers are started from Git Bash as `powershell -NoProfile -File C:/bridge-lab/1761-s1b/<script> ...` with forward-slash paths. No PowerShell cmdlet is typed.

**`local/` is the lab's own folder.** Everything the lab adds that this sheet does not name (screenshots, S1 included; captures; drafts of notes; its own helper scripts; the BK1 listing) goes in `local/`, made at step 0, and nowhere else. `check_sheet.py` skips `local/`, `evidence/`, `backups/`, `run-*/`, `data-*/` and `reads-*/` by name, and at the top level `run.py`'s `a-*` answers and `log-*` files, the statements `stmt-*`, `restore-plan.txt` and `kept-local.txt`; every other file outside `SHA256.txt` is an error, so it can be run in the working folder at any time.

## Launch

One launch, L1, by `client.py` (byte-equal to rows 2440-CP, 2569-R and 2569-S; sha256 `8d3729ea3ab3c5c272ddad1d1c7eb034b9c6fbdb6293b8b9620c190481b969fa`), run folder `run-L1`, data folder `data-L1`, reads `reads-L1`. It starts the server with no creation flags of its own (`client.py:47`), sends `tools/list` and then every call in its inbox one at a time in name order, waits for each answer (no timeout, never resent) and writes it to `run-L1/answers/`. The launch file `launch/L1-launch-env.json` holds row 2569-S's five settings with this row's data folder: writes enabled, terms accepted, host `127.0.0.1`, port `9001`, data folder `C:\bridge-lab\1761-s1b\data-L1\`. The four forbidden keys are absent; `client.py` refuses them. No script writes a launch file.

**The client start line** is one parenthesised unit, started whole by the operator's shell tool's own background run, as rows 2440-CP, 2569-R, 2569-S and 2162-RC did: no window, standard input from the null device. Type no `&`, change nothing in it, record how it was started. Its exit is read from the evidence file it appends to. The same holds for the watch's start line (the approval window, below).

**Inbox rule.** Every call goes into `run-L1/inbox/` under a name ending `.part` and is renamed only after its SHA-256 is checked (the client opens a name ending in .json at once; lab 2162-SALES-Q, deviation 4). A static call's hash comes from `SHA256.txt`; a call `row.py` writes is written straight to its `.part` name, and its hash is the one `row.py` printed into its evidence file. Each answer is graded by `row.py ans`; its exit 2 is a failed read.

**Placed inputs**, by SHA-256 (the same bytes as in `SHA256.txt`):

| file | sha256 |
|---|---|
| `calls/01-list.json` | `a36d354773162ec3c9b19e34e419cce1b329fc0ff34b2305d401bb2c8a3ee86f` |
| `calls/02-list_companies.json` | `37731b5b4f848e8edd35a3482e6ddc4b71328e517adabd847aeaa16db7ee63c6` |
| `calls/03-marks.json` | `0b5040321baa091999b68b2413e31ee0c7f3545d363c7db56f615295ceb67ba0` |
| `calls/05-parse-open-R.json` | `67ec094d395447b304c8b1fe0573538dbf2a1a0236556ad6206542756787f12d` |
| `calls/08-marks.json` | `0b5040321baa091999b68b2413e31ee0c7f3545d363c7db56f615295ceb67ba0` |
| `calls/09-parse-open-B.json` | `0ed99eb30a46ceef392c0adc474dfcaa1c04b578ea5203a3bfa38ab8a599e028` |
| `calls/12-marks.json` | `0b5040321baa091999b68b2413e31ee0c7f3545d363c7db56f615295ceb67ba0` |
| `calls/17-vouchers.json` | `53b5a2bcd9dd1be628b662db4f013f37e92313f7069a4f33abde8cc898055e20` |
| `calls/18-move-cash.json` | `0c907c54adff637cbe978fce89b71f2a2058c5fca223eae6ef3a2591f40900c1` |
| `calls/19-move-petty.json` | `c89fda19b9a912b66e7e72a58fcfa63edd52def78d2772697a216c3250b746c7` |
| `calls/20-marks.json` | `0b5040321baa091999b68b2413e31ee0c7f3545d363c7db56f615295ceb67ba0` |
| `launch/L1-launch-env.json` | `b1b8a4f6375cbf16a2746102cd7550a8b031ec2addffe756aff904bdef6b0f7a` |

The written calls are `06-parse-ans-R.json`, `07-build-R.json`, `10-parse-ans-B.json`, `11-build-B.json` (by `row.py answers` and `row.py build`), `13-post-1.json`, `14-post-2.json`, `15-post-3.json` (by `row.py post`) and `16-verify.json` (by `row.py verify`), each from the answer before it; no other call file is used. `03`, `08`, `12` and `20` are byte-equal to row 1761-S4v4's marks call (its answers' inbox file `024-s6-2-marks.json`).

No other ComplyEaze Bridge may call port 9001 during the launch, and **no raw request is sent while the exe runs**: every raw read and import of this row is before the launch or after its close.

## The approval window (arm B only)

The owner has authorised the lab session, on lab books, to answer approval windows and to ask for screen-tool grants. This row answers one window, once, with Yes, and only after it has read the window's text by Windows' own messages and found it equal to the text the code builds. **The window is read before any screenshot**: on 24 Nov the lab's screen tool minimised the window of an exe not on its grant list at a screenshot (lab 2569-S); the exe here is on the list (step 0 checks it), and the reads below come first all the same.

- **W, the watch.** `boxwatch.ps1` (row 2569-S's, byte-equal) starts before the post call, waits for the server's child whose command line holds `--confirm-journal`, and logs to `reads-L1/L1-watch.txt`: `watch start`; `HELPER pid <n> created <UTC>`; R1, `boxstate.ps1` on the helper up to 6 reads about 2 s apart until one shows a box line (a `WINDOW` line whose name starts `[ComplyEaze Bridge` and whose class is `#32770`), logged `R1 graded <file>` (or `R1 NO_BOX`, or `TWO_BOXES`); Q2h, `startinfo.ps1 -Mode process` on the helper; R1b, `boxstate.ps1` again; then `FIRST READS DONE helper pid <n>`. Exit 0 the first reads taken; 1 `NO_HELPER` (a result); 3 `HELPER_ENDED` (a result); 2 a failed watch or read (`CIM_FAILED`, `WATCH_FAILED`, `SERVER_GONE`, `BOXSTATE_FAILED`, `R1B_FAILED`), never "no box".
- **T, the text.** `boxtext.ps1` (new) on the helper: for each `#32770` window of that process, its title, `iconic`, visible and rectangle, and each child control's class, id, rectangle and text by `WM_GETTEXT` (2 s per message), into `reads-L1/L1-box-list.txt`; the one Static control that holds text is written whole, UTF-8, to `reads-L1/L1-box-text.txt`. It clicks nothing and sends no key. Exit 0 one box with one text; 1 anything else (a result); 2 a failed read (`READ_FAILED`, `BOXTEXT_FAILED`).
- **G, the grade.** `row.py box` compares the listing with the box the code shows (one box; the title above; `iconic=False`; buttons `id=6 &Yes`, `id=7 &No`, `id=2 Cancel`) and the whole text with the text the code builds for arm B's batch, from `11-build-B.json`'s own batch id and company number. EXPECT `BOX TEXT EQUAL` and `BOX PASS`, exit 0. `BOX DIFFERS` (exit 1) or exit 2: **nothing is pressed**; the window is left to time out.
- **The age rule.** `row.py age` prints the seconds since the helper's creation. S1 is taken only if it prints `age_s` under 90 (the window closes itself at 120 s); otherwise nothing is pressed.
- **S1.** `ops.ps1 -Op now` to `reads-L1/L1-S1-before.txt`; exactly ONE `screenshot` by the screen tool, the whole screen, no zoom; `ops.ps1 -Op now` to `reads-L1/L1-S1-after.txt`. EXPECT the window on top with the title above and its three buttons.
- **R2.** At once: `boxstate.ps1` on the helper to `reads-L1/L1-R2.txt`. EXPECT one box line, `iconic=False`, the same rectangle as R1.
- **Yes.** ONE `left_click` by the screen tool at the centre of the Yes button as S1 shows it. Never a key: No is the default button, so Enter answers No. Record the click's coordinates beside the Yes button's rectangle from the listing (the screen tool's coordinates may be scaled).
- **R3.** `sleep 10`, then `boxstate.ps1` on the helper to `reads-L1/L1-R3.txt`. EXPECT `windows 0` (the helper ended with its answer).

**STOP with nothing pressed** if any of these does not hold: the watch ends `FIRST READS DONE` with `R1 graded` and no `TWO_BOXES`; R1 and R1b show the box line `iconic=False`; T exits 0; G prints `BOX PASS` with exit 0; `age_s` under 90; S1 shows the window as above; R2 as above. The window then times out by itself; the post answers say so; the safe close follows. From the post call until R3 is saved, nothing else acts on the screen: no screenshot other than S1, no zoom, no key, no `request_access` or `list_granted_applications`, nobody at the PC.

## Bounded output

`count.py` prints at most 20 rows per answer and always the count; `row.py ans` at most 10 companies, 20 ledgers, 10 vouchers, 4 questions; `row.py box` one line per check and, at a difference, the first differing line cut at 120 characters; `boxtext.ps1` one line per window and control, each text escaped and cut at 160 characters with its length; `boxstate.ps1` one line per window; `boxwatch.ps1` one line per event and read, never per poll; `client.py` one log line per event and call; `ops.ps1` at most 200 files and 200-character errors; `run.py` stops at an answer above 2,000,000 bytes (kept, not used). No output is piped through a truncating reader; every `cat` reads a bounded file.

## What stays on the lab PC

Keep these local and list each in `kept-local.txt` by name, bytes and SHA-256: BK1 and every backup or restore listing (`local/`; no company number quoted in notes); `restore-plan.txt`; every Bridge answer under `run-L1/answers/` until scanned (evidence copies replace `company_number` with `redacted`); `reads-L1/L1-box-text.txt`, `reads-L1/L1-box-list.txt` and `reads-L1/L1-box-grade.txt` (the window's text holds the company number); every screenshot (S1 included); every `startinfo.ps1` output until scanned (paths outside `C:\bridge-lab` replaced by `<path>` in evidence copies); any file the pre-evidence scan finds holding a company number, a user name, a home path or data outside the synthetic lab family.

Besides the book, the row writes and leaves in place (nothing is deleted): `evidence/`, `local/`, `backups/BK1/`, `run-L1/` (the client's `client-log.txt`, `server.pid`, its copy of `launch-env.json`, the inbox, the answers, the server's error log), `data-L1/` (the server's own data folder, with arm B's batch file), `reads-L1/`, `run.py`'s `a-*` answers and `log-*` files, `stmt-R.csv` and `stmt-B.csv`, `restore-plan.txt`, `kept-local.txt`. `boxstate.ps1`, `boxtext.ps1` and `startinfo.ps1` compile C# with `Add-Type`, which may leave compiler files in the Windows account's temporary folder; the row does not read or remove them.

## Files

Byte-equal copies of row 2569-S's sheet (`lab/2569-s-sheet` at cd80f722, folder `lab/2569-s/`), equal by git blob: `.gitattributes` (79cd6402), `LAB-COMMON.md` (c4badf8c), `client.py` (b99c1bbf), `run.py` (9a1cdb56), `boxstate.ps1` (c3d6b747), `boxwatch.ps1` (d4c5a0e9), `ops.ps1` (33c10be1), `startinfo.ps1` (1a8f75f5), `startinfo.cs` (7d2b2a80).

Byte-equal copies of calls: `calls/01-list.json` and `calls/02-list_companies.json` (row 2569-S's own); `calls/03-marks.json`, `calls/08-marks.json`, `calls/12-marks.json`, `calls/20-marks.json` (row 1761-S4v4's marks call, `lab/1761-s4v4-cash-paid-to-someone-answers` at d9dcefbe).

New for this row:

- `row.py`: the statements (pinned by hash), the graded lines of an answer, the written calls, the window's expected text and its comparison, the helper's age, and a self-test.
- `count.py`: raw answers by an XML parser; its decoding, forbidden-character rule and `--before-write`/`--same-row` checks are row 2569-S's count8.py, its kinds this row's, every failed read exit 2.
- `boxtext.ps1`: the window's text by window messages (T above), with a self-test on a message box of its own.
- `check_sheet.py`: row 2569-S's, with this row's arms, launch, generated names and outputs.
- `M-marks.xml`, `L-fy25.xml`, `L-fy26.xml`, `K-petty.xml`: raw reads (the book's marks, extent and last voucher date; vouchers of the period 1-Apr-2025 to 31-Mar-2026 and of 1-Apr-2026 to 31-Mar-2027; the ledger `Petty Cash` by a name filter). `I-seed-m.xml`, `I-seed-v.xml`, `I-seed-n.xml`: the seed imports (Book). All UTF-16LE with a byte-order mark, as `run.py` sends them.
- `calls/05-parse-open-R.json`, `calls/09-parse-open-B.json`, `calls/17-vouchers.json`, `calls/18-move-cash.json`, `calls/19-move-petty.json`, `launch/L1-launch-env.json`.
- `RUN-SHEET.md`, `SHA256.txt` (sha256, size, path).

A period read (`L-fy25.xml`, `L-fy26.xml`) sets `SVFROMDATE` and `SVTODATE`, which choose the period Tally loads, not a filter on rows (reference §5.1, verified); both dates are day 1 or 31 (§5.3). `count.py` prints each row's date, so a row outside the period is seen, not assumed away.

## Self-checks before the sitting

Run at step 0 in `/c/bridge-lab/1761-s1b`. EXPECT, in order: three `OK` lines and `exit 0`; `exit 0` and nothing else; `PARSE boxstate.ps1 errors 0` and the same for `boxtext.ps1`, `boxwatch.ps1`, `ops.ps1`, `startinfo.ps1`, then `exit 0`; `selftest wrong 0` with `exit 0`; `selftest wrong 0` with `exit 0`; `parse cases 12, wrong 0`, `live cases 4, wrong 0`, `selftest wrong 0` and `exit 0`. Any other: STOP before step 1 and report the file; a helper is the run coordinator's to fix by a new commit. `boxtext.ps1`'s self-test shows one message box of its own for up to 20 s, closed by itself, which nothing answers: take no screenshot while it runs.

```bash
cd /c/bridge-lab/1761-s1b && python -I -X utf8 check_sheet.py > evidence/s0-check_sheet.txt 2>&1; echo "exit $?" >> evidence/s0-check_sheet.txt; cat evidence/s0-check_sheet.txt
cd /c/bridge-lab/1761-s1b && python -I -c "import ast,sys;[ast.parse(open(f,encoding='ascii').read()) for f in sys.argv[1:]]" row.py count.py check_sheet.py client.py run.py > evidence/s0-ast.txt 2>&1; echo "exit $?" >> evidence/s0-ast.txt; cat evidence/s0-ast.txt
cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/ops.ps1 -Op parse -Out C:/bridge-lab/1761-s1b/evidence/s0-parse.txt > evidence/s0-parse-out.txt 2>&1; echo "exit $?" >> evidence/s0-parse-out.txt; cat evidence/s0-parse-out.txt
cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py selftest > evidence/s0-row-selftest.txt 2>&1; echo "exit $?" >> evidence/s0-row-selftest.txt; cat evidence/s0-row-selftest.txt
cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/boxtext.ps1 -Mode selftest -Out C:/bridge-lab/1761-s1b/evidence/s0-boxtext-selftest.txt > evidence/s0-boxtext-out.txt 2>&1; echo "exit $?" >> evidence/s0-boxtext-out.txt; cat evidence/s0-boxtext-out.txt
cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/startinfo.ps1 -Mode selftest -Out C:/bridge-lab/1761-s1b/evidence/s0-startinfo-selftest.txt > evidence/s0-startinfo-out.txt 2>&1; echo "exit $?" >> evidence/s0-startinfo-out.txt; cat evidence/s0-startinfo-out.txt
```

No Tally request, launch or restore is part of these checks.

## Steps

Raw reads and imports use `run.py`, one file per line, in the order given and under the step's label: "Send `label`: `files`" means one `run.py` line per file, each with its own hash check, and a whole-window screenshot (C3) after each before the next line. Then `count.py` on each answer, or the comparison the step names. A STOP from either stops the row. Record each whole output. No raw request is sent between launch part 3 and the end of part 9.

**Prompt rule (C7, C8).** No prompt is expected except C5's and C6's. Any other dialog, message or half-entered screen: screenshot, copy its text, press no key, send nothing, STOP and report. Never Escape at Select Company or the Gateway. Never end a process. Nothing is restored after a STOP without the run coordinator's word.

**Path rule.** The screen after each key must be the one named. If not, screenshot and STOP with no further key. After a send or a screen act, five minutes with no answer or change is a STOP; never resend.

**The marks rule.** The book's marks (ALTVCHID V, ALTMSTID M) are read before and after every write, raw or by the post. Each EXPECT names the values; any other value is a STOP. Row by row: start V 1, M 214 (lab 1761-S4v4, verified); after `I-seed-m.xml` M 215 (one ledger created by raw import moved M by one in lab 2569-R, step 3); after `I-seed-v.xml` V 3; after `I-seed-n.xml` V 4 (one voucher moves V by one: reference §9.15, verified, and lab 1761-S4v4, V 1 to 5 for four posted vouchers); arm R and the reads of arm B move nothing; after arm B's post V 6, M 215 (lab 1761-S4v4: M did not move on posted vouchers); after the restore V 1, M 214.

0. **Before the sitting.**
   - Make the row folder and copy this sheet's folder into it byte for byte. In the second line replace `<CLONE>` (both places) with the Git Bash path of the lab's own Bridge clone, and `<SHEET>` with the 40-character commit the run coordinator's GO names; these are the only two values this sheet cannot write out. EXPECT `made`, then `exit 0 0`, then `made evidence local`. Any other (an empty second number means the fetch failed): STOP.
     ```bash
     if [ -e /c/bridge-lab/1761-s1b ]; then echo "STOP: /c/bridge-lab/1761-s1b exists"; else mkdir /c/bridge-lab/1761-s1b && echo "made /c/bridge-lab/1761-s1b"; fi
     git -C <CLONE> fetch origin && git -C <CLONE> archive <SHEET> lab/1761-s1b | tar -x -C /c/bridge-lab/1761-s1b --strip-components=2; echo "exit ${PIPESTATUS[0]} ${PIPESTATUS[1]}"
     cd /c/bridge-lab/1761-s1b && if [ -e evidence ] || [ -e local ]; then echo "STOP: evidence or local exists"; else mkdir evidence local && echo "made evidence local"; fi
     ```
   - Run every self-check above, in order. Any miss: STOP.
   - The build. EXPECT `: OK` and `exit 0`.
     ```bash
     cd /c/bridge-lab/1761-s1b && echo "1e3dd5402178d6ae5576d7c410cc54247e2faf0864d291f6b56cbdc91ff76b59  C:/bridge-lab/2569-r/exe-new/mcpb/bin/x86_64-pc-windows-msvc/bridge_mcp.exe" | sha256sum -c - > evidence/s0-build.txt 2>&1; echo "exit $?" >> evidence/s0-build.txt; cat evidence/s0-build.txt
     ```
   - The earlier backup exists. EXPECT `files 1` and the line `79be45dd05c25c1eeb16b94f4a9dc76de4e1dbc78f03a48b48909f16db26a9c0 25675`, then `exit 0`. The listing with the file name (it holds the company number) stays in `local/`. Any other: STOP and report; no write is made.
     ```bash
     cd /c/bridge-lab/1761-s1b && ls -la /c/bridge-lab/1761-s4v4/backups/BK1 > local/s0-s4v4-bk1.txt 2>&1; echo "files $(ls /c/bridge-lab/1761-s4v4/backups/BK1 | wc -l)" > evidence/s0-s4v4-bk1.txt 2>&1; for f in /c/bridge-lab/1761-s4v4/backups/BK1/*; do echo "$(sha256sum "$f" | cut -c1-64) $(stat -c '%s' "$f")"; done >> evidence/s0-s4v4-bk1.txt 2>&1; echo "exit $?" >> evidence/s0-s4v4-bk1.txt; cat evidence/s0-s4v4-bk1.txt
     ```
   - C2 step 0 with no company loaded. EXPECT the first screenshot to show Select Company with no company loaded and no dialog; one `tally.exe` line and its PID; a `LISTENING` line on `:9001` with that PID; `curl exit 0` and `200`; no `bridge_mcp.exe` line. Otherwise STOP.
     ```bash
     cd /c/bridge-lab/1761-s1b && tasklist //FI "IMAGENAME eq tally.exe" //FO CSV //NH > evidence/s0-tasklist.txt 2>&1; echo "exit $?" >> evidence/s0-tasklist.txt; cat evidence/s0-tasklist.txt
     cd /c/bridge-lab/1761-s1b && netstat -ano > evidence/s0-netstat.txt 2>&1; echo "exit $?" >> evidence/s0-netstat.txt; grep -E ':9001 |^exit' evidence/s0-netstat.txt
     cd /c/bridge-lab/1761-s1b && curl.exe -sS -w "%{http_code} %{size_download}\n" http://127.0.0.1:9001/status -o evidence/s0-status-body.txt > evidence/s0-status.txt 2>&1; echo "curl exit $?" >> evidence/s0-status.txt; cat evidence/s0-status.txt
     cd /c/bridge-lab/1761-s1b && tasklist //FI "IMAGENAME eq bridge_mcp.exe" //FO CSV //NH > evidence/s0-bridge-procs.txt 2>&1; echo "exit $?" >> evidence/s0-bridge-procs.txt; cat evidence/s0-bridge-procs.txt
     ```
   - **The grant.** `list_granted_applications`, with no exe running and no Bridge window open. Record every entry. EXPECT the EXE path of **Build** on the list (lab 2569-S). If it is not: ONE `request_access` for that path, now, recorded whole with its answer, and `list_granted_applications` again. Still not on the list (for example `user_denied`, as row 1761-S4v3 saw when it asked while a window was open): STOP and report; the row does not launch. No grant is asked for at any later point, and never while a window is open.
   - **The book exists.** At Select Company click the filter and type `BRIDGE`, space, `CASHPAY`, a zoom after each part. EXPECT exactly one line, BRIDGE CASHPAY LAB, highlighted. No line, or another: STOP; press nothing further. Leave it highlighted for step 1.
1. **Load and read.** Enter on the highlighted line. EXPECT the Gateway with BRIDGE CASHPAY LAB alone, period 1-Apr-25 to 31-Mar-26, current date 1-Apr-2025, last entry 1-Apr-25, no dialog (lab 1761-S4v4). Otherwise STOP. Send `s1`: `M-marks.xml K-petty.xml L-fy25.xml L-fy26.xml`. EXPECT: M one COMPANY row, `GUID is the book's: yes`, ALTVCHID 1, ALTMSTID 214, BOOKSFROM 20250401, LASTVOUCHERDATE 20250401, and `as expected`; K-petty `LEDGER rows: 0`; L-fy25 `VOUCHER rows: 1`, 20250401, Journal, narration `seed for row 1761-S4 v4`; L-fy26 `VOUCHER rows: 0` (all lab 1761-S4v4, except L-fy26: not shown). Any other value, or an exit 2: STOP before the backup.
   ```bash
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s1 M-marks.xml
   # screenshot of the whole Tally window now (C3), before the next line
   cd /c/bridge-lab/1761-s1b && grep '  K-petty.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s1 K-petty.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy25.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s1 L-fy25.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy26.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s1 L-fy26.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --marks a-s1-M-marks.xml 1 214 20250401 > evidence/s1-marks.txt 2>&1; echo "exit $?" >> evidence/s1-marks.txt; cat evidence/s1-marks.txt
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s1-M-marks.xml a-s1-K-petty.xml a-s1-L-fy25.xml a-s1-L-fy26.xml > evidence/s1-reads.txt 2>&1; echo "exit $?" >> evidence/s1-reads.txt; cat evidence/s1-reads.txt
   ```
2. **Back up BK1** (C5, the keys rows 2162-RC and 2569-S write out). Make the folder; then on Tally's screen: click the Gateway's left panel; Alt+Y: EXPECT the Data menu; Enter (Backup & Restore); Enter (Backup): EXPECT the Backup screen. In Backup Data Path press Backspace: EXPECT the List of Folders; Up three times, one at a time with a zoom after each, to `Specify Path` highlighted; Enter; type `C:\bridge-lab\1761-s1b\backups\BK1` (zoom: exact); Enter: EXPECT the list with that folder highlighted; Enter: EXPECT the path to read that folder. In the company filter type `BRIDGE`, space, `CASHPAY`: EXPECT one line, BRIDGE CASHPAY LAB, highlighted; Enter; click `End of List` (zoom: highlighted); Enter. EXPECT `Accept ?` showing that path and the one company: screenshot, record the company data path the screen shows as the backup's source (kept local), click inside the box, `y`. EXPECT the Gateway and no message. A line, list or prompt other than these: path rule. Then the listing (kept local) and the hash line: EXPECT `files 1` and one `<sha256> <bytes>` line above 0 bytes; record the Restore-list time at step 8. Then send `s1b`: `M-marks.xml` and compare: EXPECT `equal`.
   ```bash
   cd /c/bridge-lab/1761-s1b && if [ -e backups ]; then echo "STOP: backups exists"; else mkdir backups backups/BK1 && echo "made backups backups/BK1"; fi
   # the backup on Tally's screen, as written above; then:
   cd /c/bridge-lab/1761-s1b && ls -la backups/BK1 > local/s2-bk1.txt 2>&1; sha256sum backups/BK1/* >> local/s2-bk1.txt 2>&1; echo "files $(ls backups/BK1 | wc -l)" > evidence/s2-bk1.txt; for f in backups/BK1/*; do echo "$(sha256sum "$f" | cut -c1-64) $(stat -c '%s' "$f")"; done >> evidence/s2-bk1.txt 2>&1; echo "exit $?" >> evidence/s2-bk1.txt; cat evidence/s2-bk1.txt
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s1b M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --same-row a-s1-M-marks.xml a-s1b-M-marks.xml > evidence/s1b-same.txt 2>&1; echo "exit $?" >> evidence/s1b-same.txt; cat evidence/s1b-same.txt
   ```
3. **Seed the second cash ledger.** Send `s3m`: `M-marks.xml`; `--before-write` must pass. Send `s3`: `I-seed-m.xml`, once. EXPECT CREATED 1, every other counter 0, no LINEERROR, no dialog in the screenshot. Send `s3r`: `M-marks.xml K-petty.xml`. EXPECT V 1, M 215; K-petty one LEDGER row, `Petty Cash`, PARENT Cash-in-Hand. Anything else: STOP (the marks rule).
   ```bash
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s3m M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --before-write a-s1-M-marks.xml a-s3m-M-marks.xml > evidence/s3m-before.txt 2>&1; echo "exit $?" >> evidence/s3m-before.txt; cat evidence/s3m-before.txt
   cd /c/bridge-lab/1761-s1b && grep '  I-seed-m.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s3 I-seed-m.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s3-I-seed-m.xml > evidence/s3-import.txt 2>&1; echo "exit $?" >> evidence/s3-import.txt; cat evidence/s3-import.txt
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s3r M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  K-petty.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s3r K-petty.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --marks a-s3r-M-marks.xml 1 215 > evidence/s3r-marks.txt 2>&1; echo "exit $?" >> evidence/s3r-marks.txt; cat evidence/s3r-marks.txt
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s3r-K-petty.xml > evidence/s3r-petty.txt 2>&1; echo "exit $?" >> evidence/s3r-petty.txt; cat evidence/s3r-petty.txt
   ```
4. **Seed the cash on hand, in March 2026.** Send `s4m`: `M-marks.xml`; `--before-write` must pass. Send `s4`: `I-seed-v.xml`, once. EXPECT CREATED 2, every other counter 0, no LINEERROR. Send `s4r`: `M-marks.xml`. EXPECT V 3, M 215; record LASTVOUCHERDATE (EXPECT 20260320, not shown; recorded, not a STOP). V or M otherwise: STOP.
   ```bash
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s4m M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --before-write a-s1-M-marks.xml a-s4m-M-marks.xml > evidence/s4m-before.txt 2>&1; echo "exit $?" >> evidence/s4m-before.txt; cat evidence/s4m-before.txt
   cd /c/bridge-lab/1761-s1b && grep '  I-seed-v.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s4 I-seed-v.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s4-I-seed-v.xml > evidence/s4-import.txt 2>&1; echo "exit $?" >> evidence/s4-import.txt; cat evidence/s4-import.txt
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s4r M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --marks a-s4r-M-marks.xml 3 215 > evidence/s4r-marks.txt 2>&1; echo "exit $?" >> evidence/s4r-marks.txt; cat evidence/s4r-marks.txt
   ```
5. **The next-year voucher (measured, with a STOP).** Send `s5m`: `M-marks.xml`; `--before-write` must pass. Send `s5`: `I-seed-n.xml`, once: one Contra dated 6-Apr-2026, in the book's second financial year, the period unchanged. EXPECT (not shown; reference §9.16 is PARTIAL on a next-year import) CREATED 1, every other counter 0, no LINEERROR, no dialog. **Anything else, an exception included, is a FINDING and a STOP:** send `s5x`: `M-marks.xml L-fy26.xml` once to record the state (EXPECT V 3), then the safe close's last bullet and step 8 on the RESTORE word. Send `s5r`: `M-marks.xml L-fy25.xml L-fy26.xml`. EXPECT V 4, M 215, **LASTVOUCHERDATE 20260406** (not shown: the extent the build reads must reach the next year, or the window stays at 20260331); L-fy25 3 rows (the seed Journal and the two Receipts); L-fy26 1 row, 20260406, Contra, narration `1761 lab seed`, entries Petty Cash Yes -1000.00 and Cash No 1000.00. A different LASTVOUCHERDATE, V or M: a FINDING and a STOP before the launch (then step 8 on the RESTORE word).
   ```bash
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5m M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --before-write a-s1-M-marks.xml a-s5m-M-marks.xml > evidence/s5m-before.txt 2>&1; echo "exit $?" >> evidence/s5m-before.txt; cat evidence/s5m-before.txt
   cd /c/bridge-lab/1761-s1b && grep '  I-seed-n.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5 I-seed-n.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s5-I-seed-n.xml > evidence/s5-import.txt 2>&1; echo "exit $?" >> evidence/s5-import.txt; cat evidence/s5-import.txt
   # only if s5 did not hold: the two lines of s5x, then STOP
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5x M-marks.xml
   cd /c/bridge-lab/1761-s1b && grep '  L-fy26.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5x L-fy26.xml
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s5x-M-marks.xml a-s5x-L-fy26.xml > evidence/s5x-reads.txt 2>&1; echo "exit $?" >> evidence/s5x-reads.txt; cat evidence/s5x-reads.txt
   # when s5 held:
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5r M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy25.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5r L-fy25.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy26.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s5r L-fy26.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --marks a-s5r-M-marks.xml 4 215 20260406 > evidence/s5r-marks.txt 2>&1; echo "exit $?" >> evidence/s5r-marks.txt; cat evidence/s5r-marks.txt
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s5r-L-fy25.xml a-s5r-L-fy26.xml > evidence/s5r-reads.txt 2>&1; echo "exit $?" >> evidence/s5r-reads.txt; cat evidence/s5r-reads.txt
   ```
   The book now: the masters, Petty Cash, four vouchers (V 4, M 215), last entry 6 Apr 2026. It stays loaded at the Gateway; nothing is keyed or sent until the launch closes.
6. **Launch L1.** Its parts follow, each EXPECT checked before the next line. From part 3 to the end of part 9: no raw request, and no screenshot except S1 and those a STOP needs.
   - **Part 1: folders, the exe, the launch file, other Bridge processes.** EXPECT `made`, two `: OK` lines with `exit 0`, and `INFO: No tasks are running` with `exit 0`. A folder that exists, `FAILED`, or a `bridge_mcp.exe` line: STOP.
     ```bash
     cd /c/bridge-lab/1761-s1b && if [ -e run-L1 ] || [ -e data-L1 ] || [ -e reads-L1 ]; then echo "STOP: run-L1, data-L1 or reads-L1 exists"; else mkdir run-L1 run-L1/inbox run-L1/answers data-L1 reads-L1 && echo "made run-L1 run-L1/inbox run-L1/answers data-L1 reads-L1"; fi
     cd /c/bridge-lab/1761-s1b && echo "1e3dd5402178d6ae5576d7c410cc54247e2faf0864d291f6b56cbdc91ff76b59  C:/bridge-lab/2569-r/exe-new/mcpb/bin/x86_64-pc-windows-msvc/bridge_mcp.exe" | sha256sum -c - > evidence/run-L1-hashes.txt 2>&1; echo "exit $?" >> evidence/run-L1-hashes.txt; cp launch/L1-launch-env.json run-L1/launch-env.json && grep '  launch/L1-launch-env.json$' SHA256.txt | awk '{print $1"  run-L1/launch-env.json"}' | sha256sum -c - >> evidence/run-L1-hashes.txt 2>&1; echo "exit $?" >> evidence/run-L1-hashes.txt; cat evidence/run-L1-hashes.txt
     cd /c/bridge-lab/1761-s1b && tasklist //FI "IMAGENAME eq bridge_mcp.exe" //FO CSV //NH > evidence/run-L1-procs-before.txt 2>&1; echo "exit $?" >> evidence/run-L1-procs-before.txt; cat evidence/run-L1-procs-before.txt
     ```
   - **Part 2: the marks before the launch.** Send `pre`: `M-marks.xml`. EXPECT V 4, M 215, LASTVOUCHERDATE 20260406, `as expected`. Otherwise STOP.
     ```bash
     cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 pre M-marks.xml
     # screenshot (C3): the last one before the launch closes, unless a STOP needs one
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --marks a-pre-M-marks.xml 4 215 20260406 > evidence/pre-marks.txt 2>&1; echo "exit $?" >> evidence/pre-marks.txt; cat evidence/pre-marks.txt
     ```
   - **Part 3: start the client.** Start the first line whole by the shell tool's own background run (Launch). Then, within 60 s, type the second line until it shows `initialized`. EXPECT the exe hash `ok`, the launch file's hash equal to the table's, `BRIDGE_AGENT_ENABLE_WRITES present: True`, `launched pid <n>`, and `initialized` with version 0.7.0. A `stop:` line, or no `initialized` line in 60 s: STOP (safe close).
     ```bash
     ( cd /c/bridge-lab/1761-s1b && python -I -X utf8 client.py "C:/bridge-lab/1761-s1b/run-L1" "C:/bridge-lab/2569-r/exe-new/mcpb/bin/x86_64-pc-windows-msvc/bridge_mcp.exe" "1e3dd5402178d6ae5576d7c410cc54247e2faf0864d291f6b56cbdc91ff76b59" < /dev/null > evidence/run-L1-client-out.txt 2> evidence/run-L1-client-err.txt; echo "client exit $?" >> evidence/run-L1-launch.txt )
     cd /c/bridge-lab/1761-s1b && cat run-L1/client-log.txt
     ```
   - **Part 4: three opening calls**, one at a time. Each call has three lines: place it (EXPECT `: OK` and `placed`); type the second until `run-L1/answers/` lists it (five minutes without: STOP); then grade it. EXPECT `01` `tool ... present True` for all nine names; `02` `companies 1`, `company name [BRIDGE CASHPAY LAB] guid_is_book True`; `03` `marks master_alter_id 215 voucher_alter_id 4` and the ledger lines with `[Petty Cash] parent [Cash-in-Hand]` and `[Cash] parent [Cash-in-Hand]` (code: `ledger_masters` reads the book's own marks; values from step 5). Exit 2 from a grade line, typed after the answer arrived: a failed call, STOP.
     ```bash
     cd /c/bridge-lab/1761-s1b && cp calls/01-list.json run-L1/inbox/01-list.json.part && grep '  calls/01-list.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/01-list.json.part"}' | sha256sum -c - && mv run-L1/inbox/01-list.json.part run-L1/inbox/01-list.json && echo "placed 01-list.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/01-list.json > evidence/L1-ans-01.txt 2>&1; echo "exit $?" >> evidence/L1-ans-01.txt; cat evidence/L1-ans-01.txt
     cd /c/bridge-lab/1761-s1b && cp calls/02-list_companies.json run-L1/inbox/02-list_companies.json.part && grep '  calls/02-list_companies.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/02-list_companies.json.part"}' | sha256sum -c - && mv run-L1/inbox/02-list_companies.json.part run-L1/inbox/02-list_companies.json && echo "placed 02-list_companies.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/02-list_companies.json > evidence/L1-ans-02.txt 2>&1; echo "exit $?" >> evidence/L1-ans-02.txt; cat evidence/L1-ans-02.txt
     cd /c/bridge-lab/1761-s1b && cp calls/03-marks.json run-L1/inbox/03-marks.json.part && grep '  calls/03-marks.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/03-marks.json.part"}' | sha256sum -c - && mv run-L1/inbox/03-marks.json.part run-L1/inbox/03-marks.json && echo "placed 03-marks.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/03-marks.json > evidence/L1-ans-03.txt 2>&1; echo "exit $?" >> evidence/L1-ans-03.txt; cat evidence/L1-ans-03.txt
     ```
   - **Arm R: the refused build (part 5).** Write arm R's statement (EXPECT `wrote stmt-R.csv 473 bytes sha256 c0e0c8df025886737b236cc837aa429152cc685390a301e728b07d580527be64`; any other: STOP). Place `05`; EXPECT `rows 2 vouchers 0 open 2 over_limit 0 suspense 0`, two question lines `2026-03-25 deposit 7200.00` and `2026-03-27 deposit 3000.00` with their `printed_as` recorded, `proposals_id_shape True sha256_shape True` (code: a cash line is never mapped, it is returned in `cash_questions`; lab 1761-S4v4 for the shape, `cash_questions_open 2`). Write `06` from `05` (EXPECT `wrote ... sha256 <h>`; `STOP:` exit 2 names why); commit it by the printed hash; EXPECT `rows 2 vouchers 2 open 0 over_limit 0 suspense 0`. Write `07` from `06`; commit; EXPECT **`refused reason cash_projection_negative ledger Cash date 20260406 balance -200`** (code `agent_cash_projection.rs:274-359`, `:364-371`, `:476-494`; not shown with two ledgers or over a year end). Place `08`; EXPECT `marks master_alter_id 215 voucher_alter_id 4`. **Any other `07`** (built, `cash_projection_not_tied`, `cash_projection_balance_not_read`, `cash_book_already_negative`, another ledger, date or balance, `trial_balance_period_not_honoured` or any error): record it whole, place `08` and grade it, then a FINDING and a STOP: arm B is not run; part 9 (close), step 7's raw reads, then step 8 on the RESTORE word.
     ```bash
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py stmt R stmt-R.csv > evidence/L1-stmt-R.txt 2>&1; echo "exit $?" >> evidence/L1-stmt-R.txt; cat evidence/L1-stmt-R.txt
     cd /c/bridge-lab/1761-s1b && cp calls/05-parse-open-R.json run-L1/inbox/05-parse-open-R.json.part && grep '  calls/05-parse-open-R.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/05-parse-open-R.json.part"}' | sha256sum -c - && mv run-L1/inbox/05-parse-open-R.json.part run-L1/inbox/05-parse-open-R.json && echo "placed 05-parse-open-R.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/05-parse-open-R.json > evidence/L1-ans-05.txt 2>&1; echo "exit $?" >> evidence/L1-ans-05.txt; cat evidence/L1-ans-05.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py answers R run-L1/answers/05-parse-open-R.json run-L1/inbox/06-parse-ans-R.json.part > evidence/L1-write-06.txt 2>&1; echo "exit $?" >> evidence/L1-write-06.txt; cat evidence/L1-write-06.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-06.txt | awk '{print $2"  run-L1/inbox/06-parse-ans-R.json.part"}' | sha256sum -c - && mv run-L1/inbox/06-parse-ans-R.json.part run-L1/inbox/06-parse-ans-R.json && echo "placed 06-parse-ans-R.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/06-parse-ans-R.json > evidence/L1-ans-06.txt 2>&1; echo "exit $?" >> evidence/L1-ans-06.txt; cat evidence/L1-ans-06.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py build R run-L1/answers/06-parse-ans-R.json run-L1/inbox/07-build-R.json.part > evidence/L1-write-07.txt 2>&1; echo "exit $?" >> evidence/L1-write-07.txt; cat evidence/L1-write-07.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-07.txt | awk '{print $2"  run-L1/inbox/07-build-R.json.part"}' | sha256sum -c - && mv run-L1/inbox/07-build-R.json.part run-L1/inbox/07-build-R.json && echo "placed 07-build-R.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/07-build-R.json > evidence/L1-ans-07.txt 2>&1; echo "exit $?" >> evidence/L1-ans-07.txt; cat evidence/L1-ans-07.txt
     cd /c/bridge-lab/1761-s1b && cp calls/08-marks.json run-L1/inbox/08-marks.json.part && grep '  calls/08-marks.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/08-marks.json.part"}' | sha256sum -c - && mv run-L1/inbox/08-marks.json.part run-L1/inbox/08-marks.json && echo "placed 08-marks.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/08-marks.json > evidence/L1-ans-08.txt 2>&1; echo "exit $?" >> evidence/L1-ans-08.txt; cat evidence/L1-ans-08.txt
     ```
   - **Arm B: the admitted build (part 6).** Only after arm R held. The same lines with arm B's files. EXPECT `wrote stmt-B.csv 473 bytes sha256 6e776f865a188302dcc38228b0361ceb03cb9e3f9b2504f7b7e0ae7892603fb8`; `09` as `05` with `2026-03-25 deposit 6000.00`; `10` as `06`; **`11`** `batch_id_shape True voucher_count 2`, record `total_debit` and `total_credit` (EXPECT 9000 each, not shown), **`cash_projection from 20260325 to 20270331`**, **`lowest Cash 20260406 1000`** and **`lowest Petty Cash 20260327 2000`**, in that order (code as for `07`; `agent_cash_projection.rs:257-268`; not shown); `12` `marks master_alter_id 215 voucher_alter_id 4`. A refused or failed `11`, another window, ledger, date or balance, or a third `lowest` line: record it whole, a FINDING and a STOP: no post; part 9, step 7's raw reads, step 8 on the RESTORE word.
     ```bash
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py stmt B stmt-B.csv > evidence/L1-stmt-B.txt 2>&1; echo "exit $?" >> evidence/L1-stmt-B.txt; cat evidence/L1-stmt-B.txt
     cd /c/bridge-lab/1761-s1b && cp calls/09-parse-open-B.json run-L1/inbox/09-parse-open-B.json.part && grep '  calls/09-parse-open-B.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/09-parse-open-B.json.part"}' | sha256sum -c - && mv run-L1/inbox/09-parse-open-B.json.part run-L1/inbox/09-parse-open-B.json && echo "placed 09-parse-open-B.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/09-parse-open-B.json > evidence/L1-ans-09.txt 2>&1; echo "exit $?" >> evidence/L1-ans-09.txt; cat evidence/L1-ans-09.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py answers B run-L1/answers/09-parse-open-B.json run-L1/inbox/10-parse-ans-B.json.part > evidence/L1-write-10.txt 2>&1; echo "exit $?" >> evidence/L1-write-10.txt; cat evidence/L1-write-10.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-10.txt | awk '{print $2"  run-L1/inbox/10-parse-ans-B.json.part"}' | sha256sum -c - && mv run-L1/inbox/10-parse-ans-B.json.part run-L1/inbox/10-parse-ans-B.json && echo "placed 10-parse-ans-B.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/10-parse-ans-B.json > evidence/L1-ans-10.txt 2>&1; echo "exit $?" >> evidence/L1-ans-10.txt; cat evidence/L1-ans-10.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py build B run-L1/answers/10-parse-ans-B.json run-L1/inbox/11-build-B.json.part > evidence/L1-write-11.txt 2>&1; echo "exit $?" >> evidence/L1-write-11.txt; cat evidence/L1-write-11.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-11.txt | awk '{print $2"  run-L1/inbox/11-build-B.json.part"}' | sha256sum -c - && mv run-L1/inbox/11-build-B.json.part run-L1/inbox/11-build-B.json && echo "placed 11-build-B.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/11-build-B.json > evidence/L1-ans-11.txt 2>&1; echo "exit $?" >> evidence/L1-ans-11.txt; cat evidence/L1-ans-11.txt
     cd /c/bridge-lab/1761-s1b && cp calls/12-marks.json run-L1/inbox/12-marks.json.part && grep '  calls/12-marks.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/12-marks.json.part"}' | sha256sum -c - && mv run-L1/inbox/12-marks.json.part run-L1/inbox/12-marks.json && echo "placed 12-marks.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/12-marks.json > evidence/L1-ans-12.txt 2>&1; echo "exit $?" >> evidence/L1-ans-12.txt; cat evidence/L1-ans-12.txt
     ```
   - **Part 7: the post of arm B, through the window.** Start the watch (first line) by the shell tool's background run, like the client; type the second line until the watch log shows `watch start`. Write `13` from `11` and commit it; from this line on, the window frame holds (**The approval window**). Type the watch-log line until its last line is `FIRST READS DONE ...`, `NO_HELPER ...`, `HELPER_ENDED ...` or a failure line (90 s plus the reads). Only after `FIRST READS DONE` with `R1 graded` and R1 and R1b `iconic=False` in their log lines: T, G and the age line. Only if T exits 0, G prints `BOX PASS` with exit 0 and `age_s` is under 90: S1 (the two `now` lines around ONE screenshot), R2, the ONE click on Yes, then R3. Any condition missed: press nothing, take no S1, and go to the answers below.
     ```bash
     ( cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/boxwatch.ps1 -ServerPid $(cat run-L1/server.pid) -Dir C:/bridge-lab/1761-s1b/reads-L1 -Tag L1 -WaitS 90 < /dev/null > evidence/L1-watch-out.txt 2>&1; echo "watch exit $?" >> evidence/run-L1-launch.txt )
     cd /c/bridge-lab/1761-s1b && cat reads-L1/L1-watch.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py post run-L1/answers/11-build-B.json run-L1/inbox/13-post-1.json.part > evidence/L1-write-13.txt 2>&1; echo "exit $?" >> evidence/L1-write-13.txt; cat evidence/L1-write-13.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-13.txt | awk '{print $2"  run-L1/inbox/13-post-1.json.part"}' | sha256sum -c - && mv run-L1/inbox/13-post-1.json.part run-L1/inbox/13-post-1.json && echo "placed 13-post-1.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && cat reads-L1/L1-watch.txt
     # T: the window's text, no screen act
     cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/boxtext.ps1 -ProcId $(sed -n 's/.* HELPER pid \([0-9]*\) created .*/\1/p' reads-L1/L1-watch.txt) -Out C:/bridge-lab/1761-s1b/reads-L1/L1-box-list.txt -TextOut C:/bridge-lab/1761-s1b/reads-L1/L1-box-text.txt > reads-L1/L1-boxtext-out.txt 2>&1; echo "exit $?" >> reads-L1/L1-boxtext-out.txt; cat reads-L1/L1-boxtext-out.txt
     # G: the grade, then the age
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py box run-L1/answers/11-build-B.json reads-L1/L1-box-text.txt reads-L1/L1-box-list.txt > reads-L1/L1-box-grade.txt 2>&1; echo "exit $?" >> reads-L1/L1-box-grade.txt; cat reads-L1/L1-box-grade.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py age reads-L1/L1-watch.txt > reads-L1/L1-age.txt 2>&1; echo "exit $?" >> reads-L1/L1-age.txt; cat reads-L1/L1-age.txt
     # S1: only on BOX PASS (exit 0) and age_s under 90
     cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/ops.ps1 -Op now -Out C:/bridge-lab/1761-s1b/reads-L1/L1-S1-before.txt
     # ONE screenshot by the screen tool, whole screen, no zoom; saved in local/
     cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/ops.ps1 -Op now -Out C:/bridge-lab/1761-s1b/reads-L1/L1-S1-after.txt
     # R2, at once
     cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/boxstate.ps1 -ProcId $(sed -n 's/.* HELPER pid \([0-9]*\) created .*/\1/p' reads-L1/L1-watch.txt) -Out C:/bridge-lab/1761-s1b/reads-L1/L1-R2.txt > reads-L1/L1-R2-out.txt 2>&1; echo "exit $?" >> reads-L1/L1-R2-out.txt; cat reads-L1/L1-R2.txt reads-L1/L1-R2-out.txt
     # only if R2 shows the box line iconic=False with R1's rectangle: ONE left_click by the screen tool on Yes, as S1 shows it
     cd /c/bridge-lab/1761-s1b && sleep 10 && powershell -NoProfile -File C:/bridge-lab/1761-s1b/boxstate.ps1 -ProcId $(sed -n 's/.* HELPER pid \([0-9]*\) created .*/\1/p' reads-L1/L1-watch.txt) -Out C:/bridge-lab/1761-s1b/reads-L1/L1-R3.txt > reads-L1/L1-R3-out.txt 2>&1; echo "exit $?" >> reads-L1/L1-R3-out.txt; cat reads-L1/L1-R3.txt reads-L1/L1-R3-out.txt
     ```
     **The post's answers.** Wait for `13`'s answer (`ls run-L1/answers`), then grade it. Two shapes are expected (code `agent_import_post.rs:456`; lab 2569-S saw the first, lab 1761-L1 the second):
     - `approval state pending ... retry_after_s 15` and `dispatch state not_dispatched`: the window was open when the server answered. After the click and R3 `windows 0`, `sleep 15`, then write and commit `14` the same way and grade it.
     - `approval state approved ... retry_after_s 0` and `dispatch state not_dispatched`: the call waited for the answer. Write and commit `14` at once and grade it.
     - `dispatch state posted_verified` already in `13`: it is graded by `14`'s EXPECT below in `14`'s place, and no further post call is made; go to part 8.

     **EXPECT `14`** (code `agent_import_post.rs`; lab 1761-S4v4 for the shape, verified there): `isError False`, `dispatch state posted_verified created 2 errors 0`, `alter_id_delta before 4 after_seen 6 delta 2`, `counts posted_verified 2`. If `14` again reads pending: `sleep 15`, then `15` the same way, and no further post call. **STOP to report, after the safe close:** `import_approval_declined`, `import_approval_timed_out`, `import_review_too_large` (the window did not fit and closed itself), `cash_projection_stale`, any other error code, `created` other than 2, or a mark other than 6. Never more than three post calls.
     ```bash
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/13-post-1.json > evidence/L1-ans-13.txt 2>&1; echo "exit $?" >> evidence/L1-ans-13.txt; cat evidence/L1-ans-13.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py post run-L1/answers/11-build-B.json run-L1/inbox/14-post-2.json.part > evidence/L1-write-14.txt 2>&1; echo "exit $?" >> evidence/L1-write-14.txt; cat evidence/L1-write-14.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-14.txt | awk '{print $2"  run-L1/inbox/14-post-2.json.part"}' | sha256sum -c - && mv run-L1/inbox/14-post-2.json.part run-L1/inbox/14-post-2.json && echo "placed 14-post-2.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/14-post-2.json > evidence/L1-ans-14.txt 2>&1; echo "exit $?" >> evidence/L1-ans-14.txt; cat evidence/L1-ans-14.txt
     # only if 14 read pending: sleep 15, then the three lines of 15
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py post run-L1/answers/11-build-B.json run-L1/inbox/15-post-3.json.part > evidence/L1-write-15.txt 2>&1; echo "exit $?" >> evidence/L1-write-15.txt; cat evidence/L1-write-15.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-15.txt | awk '{print $2"  run-L1/inbox/15-post-3.json.part"}' | sha256sum -c - && mv run-L1/inbox/15-post-3.json.part run-L1/inbox/15-post-3.json && echo "placed 15-post-3.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/15-post-3.json > evidence/L1-ans-15.txt 2>&1; echo "exit $?" >> evidence/L1-ans-15.txt; cat evidence/L1-ans-15.txt
     ```
     Then the helper's end: EXPECT `GONE pid <n>` and exit 0 (`RUNNING` with exit 1: `sleep 15` and repeat with the `-Out` names `reads-L1/L1-helper-gone-2.txt`, `reads-L1/L1-helper-gone-3.txt`, up to 150 s after its creation, then report; exit 2: the query failed, the helper is not known to be gone).
     ```bash
     cd /c/bridge-lab/1761-s1b && powershell -NoProfile -File C:/bridge-lab/1761-s1b/ops.ps1 -Op gone -ProcId $(sed -n 's/.* HELPER pid \([0-9]*\) created .*/\1/p' reads-L1/L1-watch.txt) -Out C:/bridge-lab/1761-s1b/reads-L1/L1-helper-gone.txt; echo "exit $?"
     ```
   - **Part 8: verify and read back.** Write and commit `16` (verify) from `11`; place `17` to `20`, each graded. EXPECT `16` `dispatch state previous_attempt_reconciled` and `counts posted_verified 2` (lab 1761-L1, one voucher); `17` `state` complete, `total 5`: the two Receipts of 20 Mar, the Contra of 25 Mar (`BRIDGE Bank A` 6000, `Cash` 6000), the Contra of 27 Mar (`BRIDGE Bank A` 3000, `Petty Cash` 3000), each narrated `from <ledger> | CSV 5678 | <date>` (code `proposals.rs:1022-1027`), and the seed Contra of 6 Apr 2026; `18` Cash `opening 0 debit -8000 credit 7000 closing -1000` with 3 vouchers touching; `19` Petty Cash `opening 0 debit -6000 credit 3000 closing -3000` with 3 touching (Tally's sign: a debit negative, reference §12a.26, verified); `20` `marks master_alter_id 215 voucher_alter_id 6`. All but `20` are recorded results (not shown); `20` other than 215 and 6 is a STOP.
     ```bash
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py verify run-L1/answers/11-build-B.json run-L1/inbox/16-verify.json.part > evidence/L1-write-16.txt 2>&1; echo "exit $?" >> evidence/L1-write-16.txt; cat evidence/L1-write-16.txt
     cd /c/bridge-lab/1761-s1b && grep -oE 'sha256 [0-9a-f]{64}' evidence/L1-write-16.txt | awk '{print $2"  run-L1/inbox/16-verify.json.part"}' | sha256sum -c - && mv run-L1/inbox/16-verify.json.part run-L1/inbox/16-verify.json && echo "placed 16-verify.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/16-verify.json > evidence/L1-ans-16.txt 2>&1; echo "exit $?" >> evidence/L1-ans-16.txt; cat evidence/L1-ans-16.txt
     cd /c/bridge-lab/1761-s1b && cp calls/17-vouchers.json run-L1/inbox/17-vouchers.json.part && grep '  calls/17-vouchers.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/17-vouchers.json.part"}' | sha256sum -c - && mv run-L1/inbox/17-vouchers.json.part run-L1/inbox/17-vouchers.json && echo "placed 17-vouchers.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/17-vouchers.json > evidence/L1-ans-17.txt 2>&1; echo "exit $?" >> evidence/L1-ans-17.txt; cat evidence/L1-ans-17.txt
     cd /c/bridge-lab/1761-s1b && cp calls/18-move-cash.json run-L1/inbox/18-move-cash.json.part && grep '  calls/18-move-cash.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/18-move-cash.json.part"}' | sha256sum -c - && mv run-L1/inbox/18-move-cash.json.part run-L1/inbox/18-move-cash.json && echo "placed 18-move-cash.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/18-move-cash.json > evidence/L1-ans-18.txt 2>&1; echo "exit $?" >> evidence/L1-ans-18.txt; cat evidence/L1-ans-18.txt
     cd /c/bridge-lab/1761-s1b && cp calls/19-move-petty.json run-L1/inbox/19-move-petty.json.part && grep '  calls/19-move-petty.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/19-move-petty.json.part"}' | sha256sum -c - && mv run-L1/inbox/19-move-petty.json.part run-L1/inbox/19-move-petty.json && echo "placed 19-move-petty.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/19-move-petty.json > evidence/L1-ans-19.txt 2>&1; echo "exit $?" >> evidence/L1-ans-19.txt; cat evidence/L1-ans-19.txt
     cd /c/bridge-lab/1761-s1b && cp calls/20-marks.json run-L1/inbox/20-marks.json.part && grep '  calls/20-marks.json$' SHA256.txt | awk '{print $1"  run-L1/inbox/20-marks.json.part"}' | sha256sum -c - && mv run-L1/inbox/20-marks.json.part run-L1/inbox/20-marks.json && echo "placed 20-marks.json" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && ls run-L1/answers; tail -n 3 run-L1/client-log.txt
     cd /c/bridge-lab/1761-s1b && python -I -X utf8 row.py ans run-L1/answers/20-marks.json > evidence/L1-ans-20.txt 2>&1; echo "exit $?" >> evidence/L1-ans-20.txt; cat evidence/L1-ans-20.txt
     ```
   - **Part 9: close.** Type the first line. Then the second until `evidence/run-L1-launch.txt` holds a `client exit` line (within about 30 s of the stop file). Then the third. EXPECT the log's last line `session ended; server pid <n> exit code 0`, `client exit 0`, the server error log's size, and `INFO: No tasks are running`. Never end a process. `server did not exit within 30 s of stdin close; killed` (the client ends its own server, `client.py:111-115`) is a STOP and report. No `client exit` line in 60 s, any other exit, or a server that does not end: STOP and report.
     ```bash
     cd /c/bridge-lab/1761-s1b && touch run-L1/inbox/stop && echo "stop file placed" | tee -a evidence/run-L1-launch.txt
     cd /c/bridge-lab/1761-s1b && tail -n 1 run-L1/client-log.txt; cat evidence/run-L1-launch.txt; stat -c '%n %s' run-L1/server-stderr-*.log
     cd /c/bridge-lab/1761-s1b && tasklist //FI "IMAGENAME eq bridge_mcp.exe" //FO CSV //NH > evidence/run-L1-procs-after.txt 2>&1; echo "exit $?" >> evidence/run-L1-procs-after.txt; cat evidence/run-L1-procs-after.txt
     ```
7. **Raw reads after the launch.** C2 step 0 (screenshot first: no dialog). Send `after`: `M-marks.xml L-fy25.xml L-fy26.xml`. EXPECT, when arm B posted: V 6, M 215, LASTVOUCHERDATE 20260406; L-fy25 5 rows, the two posted Contra vouchers among them with the entries `17` showed; L-fy26 1 row, the seed Contra. When nothing was posted (a STOP in an arm): `count.py --same-row a-pre-M-marks.xml a-after-M-marks.xml` must pass (V 4, M 215), L-fy25 3 rows. A mark otherwise: STOP and report.
   ```bash
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 after M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy25.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 after L-fy25.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy26.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 after L-fy26.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --marks a-after-M-marks.xml 6 215 20260406 > evidence/after-marks.txt 2>&1; echo "exit $?" >> evidence/after-marks.txt; cat evidence/after-marks.txt
   # only when nothing was posted, in place of the line above:
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --same-row a-pre-M-marks.xml a-after-M-marks.xml > evidence/after-same.txt 2>&1; echo "exit $?" >> evidence/after-same.txt; cat evidence/after-same.txt
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-after-L-fy25.xml a-after-L-fy26.xml > evidence/after-reads.txt 2>&1; echo "exit $?" >> evidence/after-reads.txt; cat evidence/after-reads.txt
   ```
8. **Restore BK1, only on RESTORE.** Only if the run coordinator's GO for this row holds the word RESTORE; otherwise write "restore held" in the notes, leave the book loaded at the Gateway, and wait. Restore by C6, as rows 1761-S4v4 and 2569-S did: re-hash BK1 (EXPECT the line of `evidence/s2-bk1.txt`); write `restore-plan.txt` in the row folder by the lab's own editor, kept local (the source folder, the file's bytes and SHA-256, the Restore-list time recorded at step 2, the two expected prompts); Shut Company (the box lists BRIDGE CASHPAY LAB alone; Enter); Data, Backup & Restore, Restore; Restore Data Path by Specify Path, `C:\bridge-lab\1761-s1b\backups\BK1` typed in parts; EXPECT the list to show BRIDGE CASHPAY LAB at the time recorded at step 2; Enter; End of List; `Accept ?` captured, `y`; the "already exists ... Replace" prompt, `r`; EXPECT Select Company and no other prompt (lab 1761-S4v4: these two prompts only). A prompt not named here: STOP. Load the book alone as at step 1 (filter, then Enter). Send `s9`: `M-marks.xml K-petty.xml L-fy25.xml L-fy26.xml`. EXPECT `--same-row` against `s1` to pass (V 1, M 214); K-petty 0 rows; L-fy25 1 row (the seed Journal); L-fy26 0 rows. Otherwise STOP and report what the book holds.
   ```bash
   cd /c/bridge-lab/1761-s1b && echo "files $(ls backups/BK1 | wc -l)" > evidence/s9-bk1.txt; for f in backups/BK1/*; do echo "$(sha256sum "$f" | cut -c1-64) $(stat -c '%s' "$f")"; done >> evidence/s9-bk1.txt 2>&1; echo "exit $?" >> evidence/s9-bk1.txt; cat evidence/s9-bk1.txt; diff evidence/s2-bk1.txt evidence/s9-bk1.txt && echo "BK1 unchanged"
   # the restore on Tally's screen, as written above; then load the book alone; then:
   cd /c/bridge-lab/1761-s1b && grep '  M-marks.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s9 M-marks.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  K-petty.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s9 K-petty.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy25.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s9 L-fy25.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && grep '  L-fy26.xml$' SHA256.txt | awk '{print $1"  "$3}' | sha256sum -c - && python -I run.py http://127.0.0.1:9001 s9 L-fy26.xml
   # screenshot (C3)
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py --same-row a-s1-M-marks.xml a-s9-M-marks.xml > evidence/s9-same.txt 2>&1; echo "exit $?" >> evidence/s9-same.txt; cat evidence/s9-same.txt
   cd /c/bridge-lab/1761-s1b && python -I -X utf8 count.py a-s9-M-marks.xml a-s9-K-petty.xml a-s9-L-fy25.xml a-s9-L-fy26.xml > evidence/s9-reads.txt 2>&1; echo "exit $?" >> evidence/s9-reads.txt; cat evidence/s9-reads.txt
   ```
9. **Close (C10).** Shut Company by the keys of step 8; C2 a and b again (one `tally.exe` owning 9001); GET /status 200; a screenshot with no company loaded and Tally's current date as at step 0; no `bridge_mcp.exe` running. Send no XML after the shut. Write `kept-local.txt`.

**Safe close, for any STOP from launch part 3 on.** Press nothing, click nothing, place no further call. Then, in order:

- If no `run-L1/server.pid` exists: if `run-L1/inbox` exists, part 9's first line (the stop file), `sleep 60`, then part 9's third line; report, and wait for the run coordinator; end nothing. The bullets below are then not run.
- If a watch was started: wait until its log's last line is `FIRST READS DONE ...`, `NO_HELPER ...`, `HELPER_ENDED ...`, `SERVER_GONE`, `R1B_FAILED`, or a `WATCH_FAILED` or `BOXSTATE_FAILED` line, or until 90 s have passed since `watch start`. If it holds `HELPER pid`: part 7's `-Op gone` line, then while it prints `RUNNING`, `sleep 15` and the same line with the `-Out` names `reads-L1/L1-helper-gone-2.txt`, `reads-L1/L1-helper-gone-3.txt` and so on, until `GONE` (the window timed out) or 150 s after the helper's creation (then report and wait).
- Wait until every call in `run-L1/inbox` has its line in `client-log.txt` (no post call unanswered).
- Part 9, giving any read repeated there a new name (`evidence/run-L1-procs-after-2.txt`).
- Step 7's raw reads; then step 8 on the RESTORE word. Record every file and output, and report.

If a call stays unanswered 150 s after it was placed, or the server has not ended 60 s after the stop file: report and wait for the run coordinator; end nothing.

## Record

- Every raw answer whole with bytes and SHA-256, every `run.py` log, every `count.py` and `row.py` output whole, every C3 screenshot (local).
- The launch: the exe path and hash, the launch file's hash, the start lines and how they were started, the process lists, the whole `client-log.txt`, every answer under the kept-local rule, the server's error log size, every file under `reads-L1/`.
- The window: the watch log; R1, R1b, R2, R3 (`iconic`, `visible`, `topmost`, the rectangle, `foreground`, the FOCUS line); the listing's title, button ids and texts, and the rectangle of Yes; the grade's lines; `age_s`; the UTC times of the helper's creation, S1 before and after, the click and R3; the click's coordinates; the final post answer.
- A one-line table per arm: arm; the parse's open questions and vouchers; the build's state, reason or `cash_projection` (from, to, each lowest); the post's final `dispatch state`, `created` and marks before and after; or why it was not run.

## Decides

One book, one release, one Windows account, one sitting, one batch per arm: every reading is **partial** in the reference's terms; within the sitting each named EXPECT is verified or not.

- **Arm R refused `cash_projection_negative` at Cash, 20260406, -200, and arm B admitted with `to` 20270331 and the two lowest lines:** Q1 and Q2 hold for this book. With two cash ledgers in one batch the build projected each on its own and named the one that went below zero; the window ran past 31 March 2026 to the 31 March after the book's last entry, and Tally's day-ends across the two years tied (no `cash_projection_not_tied`). The -200 lies in the next financial year after both deposits, so only the window past the year end could find it.
- **Arm R built (not refused):** the projection did not see Cash at -200 on 6 Apr 2026. `07`'s own `cash_projection` shows the window it used: a `to` of 20260331 means the second read was not made, although step 5 and `pre` read LASTVOUCHERDATE 20260406; a `to` of 20270331 means the day-ends read did not hold the 6 Apr voucher. Either is a FINDING against `agent_cash_projection.rs:476-494`, reported with the answer whole.
- **Arm R refused `cash_projection_not_tied`:** the Trial Balance across the two years did not reach Tally's own closing, the case §12a.26 names as not measured; the build refused safely; the cause is not shown by this row. **`trial_balance_period_not_honoured`:** Tally answered the two-year read for another period. **Another ledger, date or balance:** the walk or its order differs from the code as read; reported. In each case arm B is not run, so Q3 is not answered.
- **Arm B posted `posted_verified`, `created` 2, marks V 4 to 6, and the read-backs as written:** Q3 holds: the two-ledger batch reached the window, the window showed exactly the text the code builds (`BOX PASS`), one Yes posted it once, and each Contra moved its own cash ledger. The day-ends `18` and `19` read are Tally's own, recorded beside the projection's lowest figures (the projection's lowest Cash, 1,000 on 6 Apr, is cash on hand; `18`'s closing to 30 Apr, -1000, is the same 1,000.00 Dr in Tally's sign).
- **The window not answered** (a check missed, `BOX DIFFERS`, `age_s` 90 or more, a minimised box): Q1 and Q2 stand from the builds; Q3 is not answered; the difference is the finding (for `BOX DIFFERS`, the first differing line).
- **Marks moved otherwise, a voucher not expected, or a post answer other than those named:** the row touched more than its design permits; STOP and report; no reading above is made from it.

## Not covered by this row

- Three or more cash ledgers; a deposit from a ledger with no earlier balance; a ledger already negative (`cash_book_already_negative`) with two ledgers.
- A span over two year ends, a book whose first year was split, or a period changed at the Gateway.
- A post-dated or optional voucher in the window; a voucher keyed by hand in the next year.
- Any cash Payment, so the s.40A(3) check in the new year (left open on purpose).
- `cash_projection_stale` with two ledgers; a refusal after the window; a window that did not fit the screen.
- Other releases, editions, books of real size, Windows accounts or MCP clients.

## Close and evidence

C10 at step 9 leaves one Tally with no company loaded. The synthetic book stays on the lab PC. C11 applies: evidence goes to a new branch `lab/1761-s1b-answers` only after the pre-evidence scan and the run coordinator's yes. Its RESULTS gives Q1, Q2 and Q3 first, each with its confidence word, then arm R, arm B, the window and the restore in order, and each step not run with its reason. Quote only grading lines from kept-local files.
