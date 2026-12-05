# Row 2026-12-06-readback-timing: how long does the invoice read-back take on BRIDGE CORPUS DENSE, over the year and over one month?

Not for merge. Written 5 Dec 2026 against master a0d2940e. Results go to a new branch `lab/2026-12-06-readback-timing`, pushed only after D67's yes for that sha. Confidence of everything here until the row runs: unverified.

## Question
Every invoice build is refused above voucher mark 25,000 (`INVOICE_MAX_VOUCHER_MARK`, PROVISIONAL). Rows S6 and S7 timed the number reads on BRIDGE CORPUS DENSE (mark 29,900): each month under 3.1 s. Not timed: the read-back a post sends after the import, `render_invoice_readback_request`, which reads the whole financial year filtered on number and voucher type. Its retired predecessor over the year (S6's `N1-year`) took 24.81 s once, over the 20 s request deadline. This row sends:
- **R3**: the number month read for April 2025, as Bridge sends it today. The yardstick, already measured in S7 (c01a 3.07 s, c01b 2.26 s).
- **R1b**: the read-back for Sales voucher `1` of 1 Apr 2025, over April 2025 only (the same builder with the month's dates passed in).
- **R1a**: the same read-back over the whole year, 1 Apr 2025 to 31 Mar 2026, as a post sends it.

`why.md` beside this sheet says what each result would mean for the cap.

## Book
Synthetic only: `BRIDGE CORPUS DENSE` and no other. **No client book.** GUID `d45bc1b0-e5e3-4261-b3b2-cce3915f42d3`, TallyPrime 7.2 Silver, on 9001, loaded alone. EXPECT V 29,900 and M 328, the marks answer byte-equal to S7's b0 and cend (3,406 B, sha256 `fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430`). The data folder holds 20 files while the company is shut and 23 while it is loaded. If the book is not on the PC, has another GUID, or Tally is in Education mode: stop, the row has no book.

**Read only.** No write, no backup, no restore, no Bridge build. No key is pressed in Tally beyond loading and shutting the company. Any prompt when the company opens: press no key, screenshot, stop, and report its words.

## Kit
Raw requests, one at a time, through S6's and S7's `timed.py`, unchanged (curl.exe, `Content-Type: text/xml; charset=utf-16`, no time limit on curl, each answer written by curl to a file). Close every other Bridge process and every desktop client connected to Tally first. The kit is one flat folder: timed.py writes each answer beside itself, so the requests, timed.py and count_rb.py sit together, and the run happens in that folder. Check `SHA256.txt` first.

| file | what |
|---|---|
| `M-marks.xml` | S6's and S7's marks request for this book, byte-equal to `lab/2162-s7-answers:lab/2162-s7/M-marks.xml` |
| `R3-numbers-month.xml` | `render_invoice_window_numbers_request`, class Sales, 20250401 to 20250430 |
| `R1b-readback-month.xml` | `render_invoice_readback_request`, number `1`, the Sales type GUID, 20250401 to 20250430 |
| `R1a-readback-year.xml` | the same, 20250401 to 20260331 (`financial_year_window` of 20250401) |
| `timed.py` | byte-equal to `lab/2162-s7-answers:lab/2162-s7/timed.py` |
| `count_rb.py` | new: counts each answer's rows with expat and prints at most three rows per answer (below) |

The three requests were written by the build's own builders at master a0d2940e, encoded by `encode_tally_xml_request_utf16le` (UTF-16LE with a byte-order mark): the bytes Bridge sends. **Checked when the sheet was written:**
- `R3-numbers-month.xml` is byte-equal to S7's `C-Y0-2025-04.xml` (and so to S7's `B-Y0-month.xml` and S6's `Y0-month.xml`), sha256 `4ba0e96e…`.
- `R1b-readback-month.xml` is `R1a-readback-year.xml` with `20260331` replaced by `20250430` twice, and nothing else.
- `M-marks.xml` and `timed.py` are byte-equal to S7's (sha256 `040ac477…` and `d475f998…`, as in S7's `SHA256.txt`).

`SHA256.txt`:

| sha256 | bytes | file |
|---|---:|---|
| `040ac47754c40a4e2e736f8be2b3f37cac924213ea66c8c4f0074222f9a00280` | 982 | `M-marks.xml` |
| `85c0a77160e517f554d18909ffc3fa51f348b4947cad7a095bf7fb30e73fac11` | 2,314 | `R1a-readback-year.xml` |
| `1ab1154140863840af3a456d7ec77b0378db910a0e6fb0be38013a2843d3d18b` | 2,314 | `R1b-readback-month.xml` |
| `4ba0e96e06cb07b10e6d122b483ab87c01b4eed97b77b16fee681b8a922875df` | 1,668 | `R3-numbers-month.xml` |
| `7ee936deb7acc00be21f90d087eefa20be408cf92a4a95860cc133edb9bb74cb` | 3,776 | `count_rb.py` |
| `d475f998013117d7904ec4c8ebeeda47ce65a58c3317ab094a65d6a7034bf5a9` | 2,950 | `timed.py` |

**Where the voucher's facts come from.**
- Number `1`, date 20250401, type name `Sales`, voucher GUID ending `-00000001`: S7's c0 answer (`lab/2162-s7-answers`, `run/a-c0-C-N1-2025-04.xml`), byte-equal to S6's `N1-year` answer, so it is the one voucher numbered `1` in the whole year.
- The Sales type's GUID, `d45bc1b0-e5e3-4261-b3b2-cce3915f42d3-0000002c` (master id 44, AlterID 46): 725-D1's `masters` read of the voucher types, 4 Nov 2026 (`lab/725-dense-200-answers`, `answers/003-s3-vchtypes.json`). M was 328 at that read and is 328 in S7's b0 and cend, so no master has changed since.

**count_rb.py** reads each answer with expat, never a text search. For each: bytes, sha256, the rows (a `VOUCHER` directly under `COLLECTION`), and at most three rows with GUID, number, date, type and the count of `ALLLEDGERENTRIES.LIST` under the row. An answer that does not parse is UNPARSED, a `.pending` answer is NO ANSWER: never 0 rows. Its last line says whether the answers given together are byte-equal. Tally writes control characters as numeric references XML 1.0 refuses; count_rb.py blanks them with spaces before expat reads, as count7.py does. It was run, when the sheet was written:
- on S7's c0 (1 row, voucher `1`) and c01a (2,430 rows, the same count as S7's count7.py);
- on four committed read-back answers of `BRIDGE PILOT LAB` (`src-tauri/crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/`): `pilot-lab-invoice-readback-after-post`, `-item-line` and `pilot-lab-credit-note-readback` read 1 row each with 6, 5 and 6 ledger entries; `-before-post` read 0 rows. Before the blanking was added, three of them read UNPARSED, not 0 rows.

## Steps
One send at a time. After each send read timed.py's printed line before the next: it holds curl's first-byte and total seconds. Record the wall clock at each send. Run `count_rb.py` after each pair and keep its whole output.

0. Check `SHA256.txt`. Load `BRIDGE CORPUS DENSE` alone. Count the folder: EXPECT 23. **Screenshot.** Record Tally's release, Tally's date and the PC's date.
1. **m0.** `python3 -I timed.py http://localhost:9001 m0 M-marks.xml`. EXPECT the GUID, V 29,900, M 328, byte-equal to S7's b0. **Another GUID, V or M: STOP**, send nothing more, and report the three values (the book is not the one the requests were written for).

### Set 1
2. **R3, twice.** `timed.py URL r3-1a R3-numbers-month.xml`, then `timed.py URL r3-1b R3-numbers-month.xml`. Then `python3 -I count_rb.py a-r3-1a-R3-numbers-month.xml a-r3-1b-R3-numbers-month.xml`. EXPECT 2,430 rows each, byte-equal to each other and to S7's c01a (6,792,322 B, sha256 `9262740a99747d24b5dca947cef3e5224160032a15e8ba7be3923a120a40aaa9`).
3. **R1b, twice.** `timed.py URL r1b-1a R1b-readback-month.xml`, then `r1b-1b` the same. Then count_rb.py on both. EXPECT 1 row: GUID `…-00000001`, number `1`, date 20250401, type `Sales`, one or more ledger entries; the two byte-equal. **0 rows, another row, or a pair that differs: STOP** (a filter that matches nothing is fast for the wrong reason).
4. **R1a, twice.** `timed.py URL r1a-1a R1a-readback-year.xml`, then `r1a-1b` the same. Then count_rb.py on both, and on `a-r1b-1a-R1b-readback-month.xml a-r1a-1a-R1a-readback-year.xml` together. EXPECT the same one row, and R1a byte-equal to R1b. Same STOP as step 3.

### Pause
5. Send nothing for 2 minutes, by the clock. Record the start and end of the pause.

### Set 2
6. Steps 2, 3 and 4 again, with labels `r3-2a`, `r3-2b`, `r1b-2a`, `r1b-2b`, `r1a-2a`, `r1a-2b`. Run count_rb.py on each pair, and once on all four R3 answers and once on all eight read-back answers.

### Close
7. **mend.** `timed.py URL mend M-marks.xml`. EXPECT byte-equal to m0. Shut the company by Tally's own Shut Company and write down the path and keys. Count the folder: EXPECT 20. **Screenshot**: no company loaded. One tally.exe owns 9001.

## Stop rules
S7's stop rules, and two of this row's own:
- **A send whose curl total is over 30 s.** Do not kill it: a read given up by its client keeps the gateway busy. Let it finish and record it, then send nothing more, not even the closing marks. Screenshot and report.
- **Any read-back answer with no row, a row that is not voucher `1`, or a pair that is not byte-equal.** Send nothing more; record and report.
- **Any dialog or prompt:** press no key, screenshot, and send the screenshot and answers to the run coordinator. Ask before anything else.
- **No answer in 15 minutes:** press nothing and kill nothing, curl included. Screenshot and ask.
- **The gateway stops answering,** a curl failure, an HTTP code other than 200, or an Unknown Request: timed.py stops itself. Record it and ask; resend nothing.
- **Education mode,** or the book not on the PC.
- **A closing mark not byte-equal to its opening mark:** record both and report.

## Record
For each send: label, request, bytes, sha256, rows, curl's first-byte and total seconds, the wall clock, and whether it completed (`completed`, or `not completed` with the reason; a `.pending` answer is not completed, never 0 rows).

For the row: the marks at m0 and mend, the folder counts, the release and dates, the pause's start and end, and every stop with its figure. Then for each request: its four totals (two per set), the largest, and each set's pair sum (the pair is what a post pays: Bridge sends the read-back twice back to back).

## Expected
Estimates, not predictions.
- **m0, mend:** 3,406 B, sha256 `fcc9086d…`, V 29,900, M 328.
- **R3:** 2,430 rows, 6,792,322 B, about 1.5 to 3.1 s a send (S7 b1-b4, c01a, c01b).
- **R1b, R1a:** one row. Size and times not predicted. The committed pilot-lab read-backs of one invoice are 65,050 to 94,548 B; DENSE's vouchers may be smaller. The nearest timings: S7's number read for `1` over April (c0) took 1.27 s; S6's over the year took 24.81 s once, sent fifth in its sitting after two April month reads (S6 `notes.txt`, step 6), so not on a cold start.

## Decides
See `why.md`. In short: R1a at most about 10 s on every send in both sets means the year-wide read-back fits this book; R1a over 20 s with R1b fast means the read-back is narrowed to the invoice's month by a code change with its own lab row; R1b slow too means the filter, not the window, is the cost.

## Code admits the trigger (a0d2940e)
- **R1a, R1b:** `render_invoice_readback_request` (`src-tauri/src/agent_import_invoice_wire.rs:804`), wrapped by `invoice_readback_read` (`agent_read_profiles.rs:763`). A post sends it from `agent_import_invoice.rs:2582` with `financial_year_window` of the invoice date (`:2845`), through `post_read`, which sends it paired between identity reads (`tally/runtime.rs:227`, `fetch_native_report_paired_with_evidence`). R1b changes only the two dates; no caller passes a month today.
- **R3:** `render_invoice_window_numbers_request` (`agent_import_invoice_wire.rs:481`), wrapped by `invoice_window_numbers_read` (`agent_read_profiles.rs:744`), sent for each calendar month of the year.
- **No write is possible:** no request here is an import, and no Bridge build runs.

## Keep
On `lab/2026-12-06-readback-timing`, with `SHA256.txt`:
- every answer whole (the R3 answers are about 6.8 MB each), with each log, except a read-back answer whose `PARTYGSTIN` or `CMPGSTIN` is not empty: keep that one on the lab PC and list its name, size and sha256 in `kept-local.txt` (the read-back fetches both; a pilot-lab read-back answer holding a GSTIN was not committed either);
- count_rb.py's whole output after each pair;
- a RESULTS.md with one line per send first, then the stops and the per-request totals;
- a notes file with UTC times, one line per step.

Screens stay on the lab PC, listed by name, size and sha256. Send the sha to the run coordinator before any push; push only after D67's yes for that sha.
