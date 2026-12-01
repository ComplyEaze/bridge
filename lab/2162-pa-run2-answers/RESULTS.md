# Row 2162-PA, second run: results

**About (step 0, F1 at Select Company, then the About screen; one Escape back):** Application TallyPrime; Release 7.2 (Latest); Edition Silver Rental; Rental Validity: Expires on 31-Dec-2026. The screen has no line named application status; the License Information block shows Edition Silver Rental with that date, and no licence error or Educational Mode. Licensed Silver, as the GO expects.

Sheet `lab/2162-pa-sheet` at f682a6aa154247693b5de6f1b182ab0c72a5e2ca, folder `lab/2162-pa/`. Run 1 Dec 2026, 09:28Z to 09:49Z, in one sitting, on TallyPrime 7.2 Silver (Tally's current date Tuesday 15-Sep-2026, period 1-Apr-26 to 31-Mar-27, no date or period key pressed), book BRIDGE PILOT LAB, GUID 6b43e498-430c-4d5c-bfef-d32e2ab93c85 (synthetic), loaded alone. One launch, LPA, of **build 6f541ae4** (exe sha256=9096eeedab9180d19c80b62ebe6c50917ddf7c9e9302a8e026f1b6b6679cc9cc, `: OK`; bridge-tally 0.7.0), by `client.py` with the sheet's launch file (`: OK`), started whole as a background run of the operator's shell tool (Git Bash; no window, standard input from /dev/null). The post line (`pa.py`) was started the same way. The first run's row folder was moved aside before step 0 and not opened.

## Q1 and Q2: the answers

**Q1 (build 6f541ae4): yes. In the grown state, the build's whole post path went through and ended `posted_verified`.** The rate state just before the post (`PA-pre`) was grown, 30,626 B, sha256=d7f5db99170ea9a643fab195a9465bd20d1f1af1102b76fbefaefe6673a12257 `: OK`, with no key, load or screen act since G's read. One `post_import` call (43.821 s): the approval box came up (title `ComplyEaze Bridge — post this voucher?`, class #32770, topmost, z-order place 0); the guard passed (7 PASS) and `boxcheck.py` passed all 27 lines against the invoice the build made; `box.ps1` clicked Yes 1.7 s after the box was seen; the call answered dispatch state `posted_verified`, created 1, altered, deleted, cancelled, ignored, errors and exceptions 0, line errors 0, verification status `posted_verified`. `rbcmp.py` on the post answer: `PASS dispatch.state posted_verified`, `PASS dispatch.counters.created 1`, `PASS alter_id_delta.delta 1`, `PASS post_location.target_voucher_step.step 1`, `PASS post_span_binding.state bound`, `PASS one voucher in the answer`. `verify_import` then answered `verification_status posted_verified` (11.002 s). Marks went from V 68, M 245 to V 69, M 245 (`07` and `PA-post`). Confidence: partial (one book, one release, one sitting, one invoice, one post). The re-reads inside the call (before the box, after the answer, and the queue's own re-read) are not told apart by the answer; that the call ended `posted_verified` shows that none of them refused.

**Q2 (build 6f541ae4): equal. The status the build read straight after the post (inferred from its verdict) equals what the same read-back request read raw at about +5 s and +60 s.** `ITEM 2 EQUAL`, exit 0, with no FINDING line. Both raw reads (R5 sent +5.000 s, R60 sent +60.015 s after the post answer was read whole at 09:41:16Z): `ROWS 1`; DATE 20260801, VOUCHERNUMBER BP/26-27/0074, VOUCHERTYPENAME BRIDGE Sales, ALTERID 69; ISINVOICE Yes, ISCANCELLED No, ISOPTIONAL No, ISPOSTDATED No, VCHGSTSTATUSISINCLUDED Yes, VCHGSTSTATUSISUNCERTAIN No, VCHGSTSTATUSISEXCLUDED No, ISGSTOVERRIDDEN No; the ties (GUID, ALTERID 69, the number) yes; `status equal to the build's own read: yes`. `BYTES a-R5-rb.xml and a-R60-rb.xml: equal` (94,748 B each, sha256=57ad15fffa0c15f2a09428eec1f6a0779b6984cca622f466659d17de3328c581), no structural difference, `STATUS FIELDS, ALTERID and GUID of the two reads: equal`. `PA-post`'s read-back, after the launch closed, gave the same bytes. Confidence: partial (as Q1; and the build's own read is inferred from its verdict, its request is the sheet's port `rbreq.py`, equal to the build's by the pinned self-test and the same inputs, and its time inside the call is not given).

## P0, G, PA-pre and R

- **P0:** on step 1's load, `A0-first` and `A0-second` (no key between) both plain: 29,114 B, sha256=a6197d9082955c5b3fc8fe9a95d2edf385b801b51a6f756c463b6cd3af215b62 `: OK`, no structural difference, all six ledgers SHAPE measured; marks equal to the start. A0-third not sent.
- **G:** Shut Company and a load; `G-pre` and `G-pre2` plain and with no structural difference from each other or from A0-second; then the W1 walk (GSTR-1, period 1-Aug-26 to 31-Aug-26, the 24 lines in the sheet's order, HSN Summary - 12 (B2B - B2C Supplies), the voucher registers of 998313 and 998314, Escapes back to the Gateway). `G` grown: 30,626 B, sha256=d7f5db99… `: OK`; against A0-second added 28, removed 0, text changed 0, 14 paths under each service ledger, those two SHAPE unmeasured and the other four measured; marks equal to the start.
- **PA-pre** (between `05` and the post): grown, 30,626 B `: OK`, added 28 against A0-second.
- **PA-post** (after the launch closed): marks V 69, M 245 against the start's V 68, M 245 (V one more, M unchanged); the read-back `ROWS 1`, ALTERID 69, the same status values and bytes as R60. The rate answer is recorded, not graded: 29,116 B, sha256=88a4c38ecdc7f6423de1a13cfb6f812516d1766a374e1f7850b3436ed9a83a15. As an extra look kept on the lab PC (the sheet does not grade it), `ratecmp.py` A0-second against PA-post printed all six ledgers SHAPE measured and `added 0, removed 0, text changed 5`, the five being CMPINFO count lines (CURRENCY 0 to 1, LEDGER 0 to 11, TAXUNIT 0 to 1, VOUCHERNUMBERSERIES 0 to 1, VOUCHER 0 to 2). So after the import the two service ledgers no longer read in the grown shape.
- **R** (the GO holds RESTORE; run after the launch closed and PA-post was read): C6 restore of BK1 (90,051 B, sha256=6aad920dd636753a983fc667239aa4e06af43088a15b378ef2f80515b94615cc, re-hashed equal, its folder one file; the Restore list showed the book alone at 1-Dec-26 (3:03 pm), the time of BK1). Only the two expected prompts came up: `Accept ?` = Yes; the folder-exists prompt naming the book's own folder = Replace. Back at Select Company with no other prompt; the book loaded alone, 15-Sep-2026. `restored`: marks equal to the start (the pinned GUID, V 68, M 245); the read-back `ROWS 0`, status part `invoice_not_found`. By the Decides, the restore returned the book to BK1, and the book did not hold the invoice before the post.

## The arm table

| arm | state before | act | result | marks before and after |
|---|---|---|---|---|
| P0 | step 1's load: A0-first and A0-second plain, byte-equal | none launched; two raw rate reads | both plain | 68/245, 68/245 |
| G | Shut Company and load; G-pre and G-pre2 plain | the W1 walk | G grown (d7f5db99…) | 68/245, 68/245 |
| PA | grown (G; PA-pre grown, d7f5db99…) | build 6f541ae4 (LPA): `05` admitted voucher_count 1; one post, the box answered Yes; R5 and R60; `verify_import` | `posted_verified`, created 1; `ITEM 2 EQUAL`; verify `posted_verified` | 68/245, 69/245 |
| R | after LPA closed; PA-post read | C6 restore of BK1 | marks back; read-back ROWS 0 | 69/245, 68/245 |

Marks are ALTVCHID/ALTMSTID by `count19.py` against `start`. No arm was skipped.

## The launch

| part | call | time | answer |
|---|---|---|---|
| 1 to 4 | launch | 09:38:55Z | pid 10024; launch file b5f91562…, equal to `SHA256.txt`; WRITES present; no `bridge_mcp.exe` before |
| 5 | `01` list | 0.012 s | `tools: 37; missing of this row's: []` |
| 5 | `02` list_companies | 0.085 s | one company, BRIDGE PILOT LAB, the pinned GUID |
| 5 | `03` ledger_masters | 0.699 s | M 245, V 68, reused False |
| 6 | `05` build_import_xml | 14.927 s | `VERDICT admitted voucher_count 1, no refusal`; batch bridge-88dc891d-9b8f-4a98-b8c4-7399277fd24f; batch file 2,421 B, sha256=b667dfb091b2e8991ad6a97426f69c464fef2153391311c2fa0bdfc9879b28af, equal to the answer's; evidence 1,983,638 B |
| 7 | `pa1-post-1` post_import | 43.821 s | `posted_verified`, created 1; one call; approval box seen 09:40:50.049Z, Yes clicked 09:40:51.724Z |
| 9 | `08` verify_import | 11.002 s | `verification_status posted_verified` |
| 10 | `07` ledger_masters | 0.904 s | M 245, V 69, reused False |
| 12 | close | 09:43:13Z | `session ended; server pid 10024 exit code 0`; client exit 0; server error file 0 B; no `bridge_mcp.exe` after |

`rb.xml` from `rbreq.py`: 2,332 B, sha256=5a72bf7d4243238b4e7b81ccee66edaa79cad950caee414865791e6cd3cb9547, as the sheet expects (type GUID the book's followed by -000000ce, number BP/26-27/0074, date 20260801). The replay of the box check: `REPLAY ALL PASS`, exit 0.

## Each step's EXPECT

| step | EXPECT | met |
|---|---|---|
| 0 | the sheet's commit; the nine self-checks; build 6f541ae4's exe `: OK`; the grant list read (the exe's path not on it; no request made, GO D-3); C2 with no company loaded: one tally.exe, pid 20428, on 9001, `/status` status=200, bytes=51; the About screen licensed Silver | met |
| 1 | the Gateway, 15-Sep-2026, the period; `start` one row, the pinned GUID, V 68, M 245; BK1 one file; `setup` marks equal; `LEDGER ROWS 6`; `rates.xml` 2,874 B `: OK` | met |
| 2 | P0: both plain, no structural difference | met |
| 3 | G: G-pre and G-pre2 plain; the walk; G grown; marks equal | met |
| 4 | PA: `05` admitted; PA-pre grown; the box guarded and checked; `posted_verified`, created 1; `ITEM 2 EQUAL`; verify `posted_verified`; the launch closed cleanly; PA-post V 69, M 245 | met |
| 5 | R: the restore with only the two prompts; marks V 68, M 245; read-back ROWS 0 | met |
| 6 | `close` V 68, M 245 (the after-R block); C10: Shut Company by the Gateway, Alt+K, SHut (mouse), Enter; no company loaded; one tally.exe (pid 20428) owning 9001; `/status` 200; no `bridge_mcp.exe`; no XML after the shut | met |

## Deviations and notes, each recorded in the notes

1. **Screenshots from steps 1 to 4** were not copied into the row's local folder as they were taken. After the sitting they were copied there from the screen tool's own saved copies, picked by their time stamps (105 images from 09:29Z to 09:49Z, none between 09:38:17Z and 09:43:23Z, so none while the exe ran). They stay on the lab PC, listed by hash.
2. **The book's data folder after the restore** held 17 files against 24 before: seven side files fewer, the restore's known effect on this book. The book loaded and every read after it was answered.
3. **The label `(e) Data exceptions exist`** shows under the company on the Gateway at every load of this book (step 1 too); a label, not a dialog. It was not looked into, and no read depended on it.
4. **Select Company shows no current date,** so C10's date check is the Gateway's date at the last load (15-Sep-2026, as at step 1).
5. **The grant:** build 6f541ae4's exe path was not on the screen tool's grant list and none was asked for (GO D-3). No screen-tool screenshot was taken while the exe ran.

## Not covered

As the sheet states: the build's own read-back bytes and answer (not kept by the build; the raw request is a port, and the build's status is inferred from its verdict); the build's marks read before its read-back and its month reads after it; the exact time of the build's own read inside the call; a raw read-back before the post (none sent; R's ROWS 0 and V 68 at the start stand for it); the box between the guard's read and the click (relied on, not checked: nobody acted at the PC); whether `box.ps1`'s own screen copy before the window read affects the box; whether the post changes the rate state (recorded at PA-post, and looked at once more on the lab PC, not graded); a post in the plain state; another invoice, book, release or sitting; a goods or tax ledger in the grown state; how long the grown state lasts; the approval box under the screen tool.

## The record

Tally's raw answers and `run.py` logs (`reads/`, the company number as X at equal length), the generated `rates.xml` and `rb.xml`, every `count19.py`, `ratecmp.py`, `rbreq.py`, `rbcmp.py`, `calls.py`, `grade05.py` and `pa.py` output, the replay, the self-checks, the C2 and C10 checks and the notes (`evidence/`), and the launch's client log, launch file, requests and answers (`run-pa/`, `company_number` redacted). The `01` answer holds the product's own tool descriptions and stays on the lab PC; its grading line is quoted above. The four raw read-back answers hold the party's GSTIN field and stay on the lab PC, listed by hash; `rbcmp.py`'s lines are in `evidence/`. Screenshots, BK1, the restore plan and listings, `box/` (the box's text holds the company number), `data-pa/`, the process and port listings and the `/status` captures stay on the lab PC, listed by size and sha256 in `kept-local.txt`. `substitutions.txt` lists every text replacement with its count.
