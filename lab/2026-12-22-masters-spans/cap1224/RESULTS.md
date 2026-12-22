# cap1224 results, 2026-12-22

Row cap1224 of `../sheet.md` (sheet at d8c68d61, sha256 `c73624ceba31ce000a19f10b59e4e4ce5a45c98c9a3e9f66e229055ca00d9a76`), run on the lab PC on 2026-12-22, on the recorded word. The build ran from 13:14Z to 13:45Z. The Tally steps ran from 13:18Z to 13:51Z. TallyPrime 7.2 Silver, licensed (00 and N0: `EDUMODE` No, `SILVER` Yes), port 9001.

- Steps 1 to 10 ran to the end. Step 11, the held read of `BRIDGE COST KEY LAB`, ran after MR had passed, on the recorded word.
- No stop rule fired. Every kit send was answered, no `.pending` file was kept, and no Tally window or dialog appeared.
- The restore (step 9) ran. MR reads `ALTMSTID` 218, with an answer byte-identical to M0's. Both books were shut at the end, and Tally was left at Select Company with no company loaded.

| Q | Answer | Counts |
|---|---|---|
| Q1 | MET | 652 stock items at mark 868, in 2 pages (326 and 326); 652 GUIDs equal to S1's, none twice; 31 sends in the planned order |
| Q2 | MET | 662 stock items at mark 4167, in 3 pages (326, 326 and 10); 662 GUIDs equal to S6's, none twice; 64 sends, 32 left out of the trail |
| Q3 | MET | refused `masters_too_large`; `size`: `master_alter_id` 4167, `counted_items` 1161, `limit_items` 1160, `limit_master_alter_id` 1160, `limit_bytes` 16000000, `estimated_bytes` 16007868; 17 sends, no list request |
| Q4 | MET | refused `masters_census_refused`, cause `stock_group_span_census_empty`, no `size`; T2 0 rows; 16 sends, no list request |
| Q5 | NOT RUN, as the sheet expects | 2 cost centres, `for_payroll` `yes` and `yes`, equal to raw `FORPAYROLL` by GUID; 24 sends. Every line is `MET` except "a no row was compared": `NOT RUN`, since the book has no `No` row |
| N5 (step 11) | NOT RUN, the mirror of Q5 | 4 cost centres at mark 215, `for_payroll` `no` four times, equal to raw `FORPAYROLL` by GUID; 22 sends. Every line is `MET` except "a yes row was compared": `NOT RUN` |

Q5 and N5 together compare both values: 2 `yes` rows and 4 `no` rows, each equal to Tally's own value for the same GUID.

None of the sheet's conditions that would rule the feature out occurred. MB equals M6 (`ALTMSTID` 4167, the same answer sha256), so the book did not move during session 3.

## Deviations allowed on the recorded word, for this row only

1. **The desktop MCP host and the Bridge desktop app (`bridge.exe`, one process) stayed open**, untouched, as in cap1223. Neither was used while the row ran. In place of quitting them:
   - A process baseline was taken at 2026-12-22T13:14:41Z. It held 22 bridge, kimi and mcp processes, the same set as cap1223's baseline. Port 9001 showed only Tally's two `LISTENING` rows.
   - The lab's own check ran before every kit send (24), and before and after each of the four Bridge sessions (8). All 32 passed (`precheck` lines in `log.txt` that carry a `netstat 9001` line). Each check required:
     - 0 `ESTABLISHED` rows on port 9001;
     - only Tally listening on that port;
     - the PIDs of `bridge.exe`, `kimi-webbridge.exe` and `tally.exe` unchanged;
     - the process set equal to the baseline.
   - The kit's own checks passed as well: 24 before a send, 24 after a send and 8 `check` runs around the sessions.
   - After each of the 24 kit sends, port 9001 was checked again for `ESTABLISHED` rows. All 24 showed 0.
   - No kit send ran while the row's own `bridge_mcp.exe` ran. Each session's process had exited before the next send.
   - **Each check is a snapshot.** A short read by another program between two checks is not excluded.
2. The holds before step 4 and step 11 were answered yes on the recorded word, for this commit of the sheet only.

As in cap1223, the Gateway showed a "Try Now" panel and the side buttons "N: Manage Rental License" and "U: Upgrade to Latest Release". All were left untouched.

## Build (step 1)

- Worktree detached at `16668342ac977d93c6f408eca723a64f59522eef`, confirmed with `git rev-parse HEAD`. The build used its own `CARGO_TARGET_DIR` and `RUSTFLAGS=-C target-feature=+crt-static`, with Strawberry Perl first on `PATH` and `PERL` set to it: `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`. It passed at the first attempt, in 30m 55s.
- `bridge_mcp.exe`: 37679616 bytes, sha256 `37f7c298dad86f64856b93390b9df14d858739423e4d8c4eaccdd80a489ab4bd`.
- `node scripts/check-no-test-seam.mjs` exited 0 ("no test-only code in 1 path(s)"). `node scripts/check-static-runtime.mjs` exited 0 ("0 runtime imports").
- At `initialize` the server reported the name `bridge-tally` and version `0.9.0`.

## Kit (step 2)

- `cap1224.py`, alone in a new folder: 49899 bytes, sha256 `ef301499154d17f63b986e7c102dc1e2e4f4943598c81625308b21ad09d48122`. The sheet's check printed `49867 aded85464e5728e7f9a2f470d202a356ba42eb721a03c8ddb4a1b4c79875d1c3`, as required.
- `make` printed `BUILD 16668342ac977d93c6f408eca723a64f59522eef OK` and `MAKE OK 21 bodies and 3 held`. `selftest` printed `SELFTEST OK 126 cases`.
- Python 3.10.11 and curl 8.15.0.

## Raw sends

Every `GATE` line is `PASS`, and every `EXPECT` line is `EXPECT MET` (`table-last.txt`):

| ID | Result | Seconds |
|---|---|---|
| M0, MA | mark 218 | |
| J1 | `CREATED` 650, every other counter 0 | 12.1 |
| M1 | 868 | |
| S1 | 652 rows, `EXPECT MET` | |
| J2 | `CREATED` 1064 | 11.5 |
| M2 | 1932 | |
| T2 | 0 rows, `EXPECT MET` | |
| J3 | `CREATED` 1064 | 11.4 |
| M3 | 2996 | |
| J4 | `CREATED` 600 stock groups | 2.5 |
| M4 | 3596 | |
| J5 | `CREATED` 561 stock groups | 2.2 |
| M5 | 4157 | |
| J6 | `CREATED` 10 | 0.4 |
| M6, MB | 4167 | |
| S6 | 662 rows, `EXPECT MET` | |
| C6 | 2 rows, both `Yes`, `EXPECT MET` | |
| MR | 218 | |
| N0 | `BRIDGE COST KEY LAB` (GUID head `ddf3a557-`), Silver, not Education | |
| NM | mark 215 (not known before the run) | |
| NC | 4 rows, all `No`, `EXPECT MET` | |

Each create moved the mark by exactly one, also for the 600 and 561 stock groups in one request each: their time was not known before (sheet stop rule 3), and both took under 3 s.

## Bridge sessions (steps 5, 6, 7 and 11)

- Four sessions used the lab's MCP stdio client `client.py`, unchanged from cap1223: sha256 `8d3729ea3ab3c5c272ddad1d1c7eb034b9c6fbdb6293b8b9620c190481b969fa`. It starts the exe only after checking its sha256, and it removes every inherited `BRIDGE_*` variable.
- The launch settings were exactly `BRIDGE_TALLY_HOST=127.0.0.1`, `BRIDGE_TALLY_PORT=9001`, `BRIDGE_TERMS_ACCEPTED=true` and `BRIDGE_AGENT_DATA_DIR`. The data folder was a new empty one for each session. No `BRIDGE_AGENT_ENABLE_*` setting was present, and neither were `BRIDGE_AGENT_MAX_ROWS`, `BRIDGE_AGENT_MAX_BYTES` or `BRIDGE_AGENT_REDACTION`.
- Each session called `list_companies` once. It returned one company, the loaded book, with the GUID read at 00 (or N0).
- Each `masters` call was made once. `egress_log` (limit 4) followed each first call at once, and for Q1 and Q2 once more after the last page. The later pages used `offset` = the previous `next_offset` and the first page's `snapshot.id`.
- Q3 and Q4 answered `isError` true, as refusals. Every other call answered `isError` false. All answers came within 2 s. The server's stderr file was empty in all four sessions. After each session `bridge_mcp.exe` was gone before the next step.

The client's `secs=` for each `masters` call:

| Q | first call | later pages |
|---|---|---|
| Q1 | 0.929 | 0.651 |
| Q4 | 0.652 | |
| Q2 | 1.296 | 0.683, 0.630 |
| Q3 | 0.757 | |
| Q5 | 0.656 | |
| N5 | 0.668 | |

### What the trails show

- **Q1** (mark 868): 11 opening sends, one stock item count of 1284 bytes, the company item count twice (1646 bytes, a status after each), spans `(0, 489]` at 1434 bytes and `(489, 868]` at 1438 bytes, each read twice with a status after each, then 7 closing sends. The later page made 10 sends, with no count and no list among them.
- **Q2** (mark 4167): 64 sends. The trail holds the last 32: spans `(1956, 2445]` to `(4000, 4167]`, each at 1442 bytes, read twice with a status after each, then 7 closing sends. The first 32, with the two counts, are left out of the trail, as the sheet expects. The later pages made 10 sends each, with no count and no list.
- **Q3**: two stock group counts, 1292 and 1298 bytes, then 4 closing sends. No list request of 1136 bytes.
- **Q4**: one stock group count of 1292 bytes, then 4 closing sends. No list request.
- **Q5**: two cost centre counts, 1292 and 1298 bytes, then the list twice at 1180 bytes, then 7 closing sends.
- **N5** (mark 215, at most 1,030): no count. The list twice at 1180 bytes, then 7 closing sends: 22 sends.

## Backup and restore (steps 4 and 9)

- **Step 4.** The book was shut with Ctrl+F3, with one zoom before any further key. Its folder (22 files, no subfolder) was copied to a new folder outside Tally's data path. Tree sha256 for both: `c73c06f5ba006f903cb95c22f6af3e8afee281546fa7dcaa87da304c84a46fe9`. The backup check printed `SAME AS book True`. MA read 218.
- **Step 9.** The book was shut again. `backup2` printed `SAME AS book True`. The book folder then held 21 files: Tally's side file `TUPDATE.TSF`, present at the backup, was gone, as in cap1223. All 21 were moved to the Recycle Bin, and the 22 backup files were copied in. `restored` printed `SAME AS book True`.
- The book was loaded alone. MR read `ALTMSTID` 218, with an answer byte-identical to M0's and MA's (sha256 `99142b67197c5cbd39f9e9c5d4f6736e8ffa9aad356239fbd150cd2196b5fb7c`). The book was then shut.
- **Step 11.** `BRIDGE COST KEY LAB` was found by name in one data folder, without the excluded book's GUID, and loaded alone. It was only read: no backup, no change. It was then shut.

## Files

Committed:
- `table-1.txt` (after MB) and `table-last.txt` (after step 11), each whole as the kit printed it;
- `log.txt`, the kit's log, with the lab's own precheck and after-send lines;
- `kept-local.txt`;
- `SHA256.txt`.

The lab PC copies of the two tables are CRLF. `log.txt` mixes CRLF and LF lines. `.gitattributes` keeps all of them byte for byte.

Kept on the lab PC, by sha256 and bytes in `kept-local.txt`:
- every `a-`, `r-` and `o-` file (raw answers, requests and kit results);
- every `b-`, `e-` and `f-` file (Bridge answers);
- every `tree-` file;
- `table-10.txt`, the table written at step 10, before step 11.

The backup, the session folders and the screenshots also stay on the lab PC. No screenshot is committed.

## Checked, assumed, not checked

- **Checked:**
  - the exe's sha256 and byte size, and both node checks;
  - the kit's check value, `make` and `selftest`;
  - every `GATE` and `EXPECT` line, and every Bridge check line of the kit;
  - the 32 lab checks, the 56 kit checks and the 24 after-send counts in `log.txt`;
  - that `list_companies` returned the loaded book's GUID only, and no excluded book;
  - the three tree comparisons;
  - that MR equals M0;
  - that `bridge_mcp.exe` was gone after each session;
  - that the committed text has no GUID, user name, folder path, licence name or serial.
- **Assumed:**
  - that no other program sent to port 9001 between two checks (the snapshot caveat above);
  - Q2's two counts and its first spans, which fall in the 32 sends left out of the trail. Only the total of 64 implies them;
  - the span bounds, which the trail gives as sizes only. The rows were compared by GUID.
- **Not checked:**
  - `Yes` and `No` cost centres in one book, and a cost centre with no `FORPAYROLL`;
  - a raw list of the 1,161 stock groups (their number rests on T2's 0 rows and the two `CREATED` counts);
  - stock items with GST or HSN details, more than 662 items, a book changed during a read;
  - Gold, Education or another Tally release.
