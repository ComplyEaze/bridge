# cap1223 results, 2026-12-22

Row cap1223 of `../sheet.md` (sheet at ed563113, sha256 `e915178886cfee00a2bfc7839b1d7430f3809630ef8262809b7d75cfb5c4d13e`), run on the lab PC on 2026-12-22, on the recorded word. The build ran from about 07:26Z to 07:51Z. The Tally steps ran from 11:47Z to 11:53Z. TallyPrime 7.2 Silver, licensed, port 9001.

- The only book loaded was `BRIDGE FEATURES LAB` (GUID head `97b62ea6-`). It was loaded alone through Select Company, three times: at step 3, after the backup and after the restore. No other company was loaded.
- Phase 1 (steps 1 to 8) and phase 2 (step 9) both ran to the end. No stop rule fired. Every kit send was answered, and no `.pending` file was kept.
- Step 10, the restore, ran. MR reads `ALTMSTID` 218, the mark at M0. The book was then shut. The backup stays on the lab PC.

## Deviations allowed on the recorded word, for this row only

1. **The desktop MCP host stayed open.** Step 3 asks to quit the desktop app that can start `bridge_mcp.exe`. That app stayed open. The process check below stood in for quitting it: it showed no `bridge_mcp.exe` and no other new process before each send.
2. **The Bridge desktop app (`bridge.exe`, one process) stayed running, untouched.** It was not opened or used while the row ran. In place of the sheet's "no other sender" rule:
   - A process baseline was taken for this row at 2026-12-22T07:19:43Z. It held 22 bridge, kimi and mcp processes, and port 9001 showed only Tally's two `LISTENING` rows.
   - A check ran before every kit send, every import, the backup, the restore, and before sessions A and B started. That is 46 checks (`precheck` lines in `log.txt`), and all 46 passed. Each check required:
     - 0 `ESTABLISHED` rows on port 9001;
     - only Tally listening on that port;
     - the PIDs of `bridge.exe`, `kimi-webbridge.exe` and `tally.exe` unchanged;
     - the process set equal to the baseline.
   - After each of the 42 kit sends, port 9001 was checked again for `ESTABLISHED` rows (`after-send` lines in `log.txt`). All 42 showed 0.
   - No kit send ran while the row's own `bridge_mcp.exe` ran. That process was the only one allowed to differ from the baseline, and only during sessions A and B. Each session's process had exited before the next send.
   - **The check is a snapshot.** A short read by the desktop app between two checks is not excluded.

`TIME_WAIT` rows in the checks are this row's own closed curl sends. As in cap1222, the Gateway showed a "Try Now" panel and the side buttons "N: Manage Rental License" and "U: Upgrade to Latest Release". All were left untouched. The sheet's hold before step 5 (backup, creates, restore) was answered yes on the recorded word, for this commit of the sheet and this book only.

## Build (step 1)

- Worktree detached at `38ed0a999f51e946eb79e83a90c7415032140b3d`, confirmed with `git rev-parse HEAD`. The build used its own `CARGO_TARGET_DIR` and `RUSTFLAGS=-C target-feature=+crt-static`: `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`.
- **Build environment note.** The first attempt ended with exit 101 in the vendored OpenSSL build (`openssl-sys`): the shell's own Perl lacks the module `Locale::Maketext::Simple`. The second attempt passed in 25m 32s. It used the same flags, the same commit and the same target folder, with Strawberry Perl first on `PATH` and `PERL` set to it. Nothing in the source tree was changed.
- `bridge_mcp.exe`: 37629952 bytes, sha256 `2830ab53f8780ab6aeaf023f8b1a946cdccce893c5ffe68aa5fd69c810e0fcb4`.
- `node scripts/check-no-test-seam.mjs` exited 0 ("no test-only code in 1 path(s)"). `node scripts/check-static-runtime.mjs` exited 0 ("0 runtime imports").
- At `initialize` the server reported the name `bridge-tally` and version `0.9.0`.

## Kit (step 2)

- `cap1223.py`: 33236 bytes, sha256 `23fb2eee9edbd0f21b73846efc4fa24dc08c6b78bdf209dbe69af7e05d6a2da7` (equal to the sheet's LF copy). It was alone in a new folder when `make` ran. `make` printed `MAKE OK 42 bodies`.
- Python 3.10.11 and curl 8.15.0.

## Bridge sessions (steps 4 and 8)

- Both sessions used the lab's MCP stdio client `client.py`, copied unchanged: sha256 `8d3729ea3ab3c5c272ddad1d1c7eb034b9c6fbdb6293b8b9620c190481b969fa`. It starts the exe only after checking its sha256, and it removes every inherited `BRIDGE_*` variable.
- The launch settings were exactly `BRIDGE_TALLY_HOST=127.0.0.1`, `BRIDGE_TALLY_PORT=9001`, `BRIDGE_TERMS_ACCEPTED=true` and `BRIDGE_AGENT_DATA_DIR`. The data folder was a new empty one for each session. No `BRIDGE_AGENT_ENABLE_*` setting was present, and neither were `BRIDGE_AGENT_MAX_ROWS`, `BRIDGE_AGENT_MAX_BYTES` or `BRIDGE_AGENT_REDACTION`.
- Each session made 13 calls in the sheet's order, each once:
  - `list_companies` first, which returned one company, this book;
  - then `masters` and `egress_log` (limit 4) for godowns, units, stock_groups, stock_items, cost_centres and cost_categories.
- Every call answered with `isError` false. The server's stderr file was empty in both sessions. After each session the client was stopped and `bridge_mcp.exe` was gone before the next step.

The client's `secs=` for each `masters` call:

| kind | session A (below the mark) | session B (past the mark) |
|---|---|---|
| godowns | 0.637 | 0.755 |
| units | 0.651 | 0.668 |
| stock_groups | 0.638 | 0.677 |
| stock_items | 0.650 | 0.660 |
| cost_centres | 0.613 | 0.646 |
| cost_categories | 0.642 | 0.656 |

## Answers: phase 1

Every kind, in both sessions, is `EXPECT MET` (`table-1.txt`, and the last table `table-last.txt`):

| kind | below the mark: Bridge total = raw rows | past the mark: raw count = raw list = Bridge total | GUIDs equal to the raw list | sends in the trail below the mark | sends in the trail past the mark | order past the mark |
|---|---|---|---|---|---|---|
| godowns | 1 | 3 | yes | 22 | 23 | count, read, read |
| units | 1 | 3 | yes | 22 | 23 | count, read, read |
| stock_groups | 0 | 3 | yes | 22 | 23 | count, read, read |
| stock_items | 2 | 3 | yes | 22 | 23 | count, read, read |
| cost_centres | 2 | 2 | yes | 22 | 23 | count, read, read |
| cost_categories | 1 | 1 | yes | 22 | 23 | count, read, read |

- **Below the mark** (`ALTMSTID` 218): each `masters` call answered `state` `observed`, one whole page (`offset` 0, `next_offset` null). Its trail shows two list requests of the kind and no count request. The answer's snapshot reads `master_alter_id` 218.
- **Past the mark** (`ALTMSTID` 1300 after the creates): each call answered `observed`, one whole page. Its trail shows one count request of the kind, then two list requests, in that order. The total is one send more than below the mark. The snapshot reads `master_alter_id` 1300.
- **Request sizes in the trail include the 2-byte byte-order mark** (the kit's `bom` is 0 in both sessions). Each count and list request in the trail has the sheet's byte size for its kind, for example stock_items count 1286 and list 1198.
- No call was refused, and no `failed` or `omitted` send appears in any trail. The `stock_groups` read below the mark returned 0 rows as an `observed` answer. The raw read T0 was empty too.
- MB equals M3 (`ALTMSTID` 1300, the same answer sha256), so the mark did not move during session B.
- None of the sheet's conditions that would rule the feature out occurred.

Creates in step 6: every `CREATED` count was exact (2, 3, 1, 2, 10, 1064), and every other counter was 0. The marks were M1 226, M2 236 and M3 1300, each exactly as expected. I6 (1064 ledgers, 368816 request bytes) took 11.7 s.

## Answers: phase 2

`phase2.txt`: all 14 checks are `MET`, 0 `NOT MET`, 0 `NOT RUN`.

- J1 created 650 stock items in one request (183972 bytes, 6.9 s). MC read `ALTMSTID` 1950 (MB + 650). MD equals MC.
- Q1, the count request: 653 rows. Q2, the whole list: 653 rows, 818152 bytes. Q2 was sent because its estimate was under the sheet's limit. The census equals the list by GUID.
- Q3 `(0, 1700]`: 403 rows. Q4 `(1300, 1789]`: 489 rows. Q5 `(1789, 2278]`: 161 rows.
  - Every `ALTERID` lies inside its span.
  - Every row is byte-identical to its row in Q2.
  - Q4 and Q5 together equal the census of the same range (650 GUIDs), with no GUID in both.
- Q6 (inside the mark) and Q7 (above it) hold no row. They are the same 3008 bytes, sha256 `9ef1b28a7889233e0190d4eaaa66efe61ded9d433bec406be1d62ad7a5d8f89c`.

## Backup and restore (steps 5 and 10)

- **Step 5.** The book was shut with Ctrl+F3, with one zoom before any further key. Its folder (22 files, no subfolder) was copied to a new folder outside Tally's data path. Tree sha256 for both: `f8afa190c7845d27aff94a35f4477a06a593eb176c0ed355257ee9ceea1ce47f`. The backup check printed `SAME AS book True`. MA read 218.
- **Step 10.** The book was shut again. `backup2` printed `SAME AS book True`. The book folder then held 21 files: Tally's side file `TUPDATE.TSF`, present at the backup, was gone. All 21 were moved to the Recycle Bin, and the 22 backup files were copied in. `restored` printed `SAME AS book True`.
- The book was loaded alone. MR read `ALTMSTID` 218, with an answer byte-identical to M0's and MA's (sha256 `99142b67197c5cbd39f9e9c5d4f6736e8ffa9aad356239fbd150cd2196b5fb7c`). The book was then shut. Tally was left at Select Company, with no company loaded.

## Files

Committed:
- `table-1.txt`, `phase2.txt` and `table-last.txt` (the last `table`), each whole as the kit printed it;
- `log.txt`, the kit's log, with the precheck and after-send lines;
- `kept-local.txt`;
- `SHA256.txt`.

The lab PC copies of the three tables are CRLF. `log.txt` mixes CRLF and LF lines. `.gitattributes` keeps all of them byte for byte.

Kept on the lab PC, by sha256 and bytes in `kept-local.txt`:
- every `a-`, `r-` and `o-` file (raw answers, requests and kit results; the phase 2 answers carry the company GUID);
- every `b-` and `e-` file (Bridge answers);
- every `tree-` file.

The backup, the session folders and the screenshots also stay on the lab PC. No screenshot is committed.

## Checked, assumed, not checked

- **Checked:**
  - the exe's sha256 and byte size, and both node checks;
  - the kit's sha256;
  - every `GATE` and `EXPECT` line;
  - the 46 checks and 42 after-send counts in `log.txt`;
  - that `list_companies` returned this book's GUID only, and no excluded book;
  - the three tree comparisons;
  - that MR equals M0;
  - that `bridge_mcp.exe` was gone after each session;
  - that the committed text has no GUID, user name, folder path, licence name or serial.
- **Assumed:**
  - that no other program sent to port 9001 between two checks (the snapshot caveat above);
  - that the `egress_log` record the kit compares is the call just made. Each kind's trail sizes match that kind's requests, which supports this.
- **Not checked:**
  - a build of plain master;
  - more than one count slice;
  - a book with a mark above 4,000;
  - a second Tally release.
