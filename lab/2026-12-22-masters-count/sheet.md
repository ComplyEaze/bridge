# Lab sheet cap1223: does `masters` count first, and is the count right, for six kinds?

Not for merge. Written 22 Dec 2026 for PR 2754 (issue #2753), branch `d67/masters-counted-admission`, commit `38ed0a999f51e946eb79e83a90c7415032140b3d`. Every EXPECT below was written before the run. It is an expectation, not a result.

**Question.** On a book whose master mark (`ALTMSTID`) is past the size mark, does ComplyEaze Bridge's MCP tool `masters` first count the kind and then return the whole list? Is the counted number equal to the rows returned and to an independent count? Kinds: `godowns`, `units`, `stock_groups`, `stock_items`, `cost_centres`, `cost_categories`.

**Phase 2 (step 9)** adds 650 stock items and saves raw answers for a later read of books with more than 489 stock items. No Bridge call is made in it. Nothing in it can change phase 1's result.

**Why this mark.** Counting starts above a mark of 1,152 / 1,168 / 1,160 / 489 / 1,037 / 1,264 for those kinds. This sheet raises the book from 218 to 1,300 with plain ledgers, so all six are past it. Phase 2 takes it to 1,950. The book is then restored.

**Release and book.** TallyPrime 7.2 Silver, gateway `127.0.0.1:9001`, licensed (not Education). Book: `BRIDGE FEATURES LAB`, synthetic, loaded alone. Never `REGISTER LAB`. No client book.

> **Hold before step 5.** Rows cap1216 and cap1222 say never to alter this book. Steps 6 and 9 alter it, and step 10 puts it back byte for byte. Start step 5 only with the coordinator's written yes for this row.

## Stop rules

1. **Any window, dialog or error on Tally's screen:** press nothing, take one screenshot, send nothing more, report.
2. **The kit prints `STOP`:** send nothing more. If I1 has been sent, go to step 10, unless rule 1, 3 or 4 applies.
3. **Slow sends** (every step but 9, which has rule 9). Any ID except I6 that has not answered after 30 s, or I6 after 15 minutes: press nothing, let it run, and ask the coordinator. Send nothing more, even if it answers later. I6 answering inside 15 minutes is normal: record the time and go on.
4. **The kit says `.pending` is kept** (every step but 9, which has rule 9)**:** Tally may still be working on that request. Do not start step 10. Report, and wait for the coordinator's written word. Only then rename `.pending` to `pending-kept.txt` and do step 10. The kit then lets only MR through.
5. **Education mode, a licence prompt, a second company, a second program sending to Tally, or a Tally restart:** stop and ask.
6. **After I1 has been sent, the restore (step 10) always happens.** Rules 1, 3, 4, 5 and 9 can delay it until the coordinator answers. They never cancel it.
7. **Raw sends and Bridge never overlap.** No Bridge process runs during a kit `send`. No kit `send` runs while a Bridge process runs.
8. **A Bridge call that has not answered after 2 minutes, or that reports a timeout or a failed connection:** make no further call, leave Tally alone, and ask. A refusal that comes back promptly is a result: go on to the next kind.
9. **Step 9 only: 60 seconds per request, the import included, or the gateway stops answering.** Phase 2 ends there. Send nothing more in it, record which request it was, and go to step 10.
   - Do not touch Tally until `curl.exe` has ended. The kit prints `STOP` for a late answer.
   - If `.pending` is kept: once `curl.exe` has ended and Tally shows its Gateway menu with no box, rename `.pending` to `pending-kept.txt` and go to step 10.
   - If `curl.exe` has not ended after 15 minutes, or Tally does not respond: ask.

## Steps

**1. Build.** In a worktree of its own:

- `git fetch origin d67/masters-counted-admission`, check out `38ed0a999f51e946eb79e83a90c7415032140b3d`, and confirm `git rev-parse HEAD` prints `38ed0a999f51e946eb79e83a90c7415032140b3d`.
- With `RUSTFLAGS=-C target-feature=+crt-static` and its own `CARGO_TARGET_DIR`: `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`
- `node scripts/check-no-test-seam.mjs <exe>` and `node scripts/check-static-runtime.mjs <exe>` must both exit 0.
- Record `certutil -hashfile bridge_mcp.exe SHA256` and the byte size. That hash identifies the build, not its version text.

**2. Kit.** `cap1223.py` lies beside this sheet. Put it alone in a new empty folder: 33236 bytes with LF line ends, sha256 `23fb2eee9edbd0f21b73846efc4fa24dc08c6b78bdf209dbe69af7e05d6a2da7`. A copy with CRLF line ends is 33679 bytes, sha256 `d6d21bbeeaade89a25e7ba91ec484e12fa0e7a541efee72a8624dafb17163db1`, and is also fine. Any other hash: stop and fetch it again. Python must be 3.7 or later and `curl.exe --version` must work. Run `python -I cap1223.py make`. It must end `MAKE OK 42 bodies`.

**3. Raw reads below the mark.** Quit Claude Desktop, and check in Task Manager that no `bridge_mcp.exe` or other sender runs. In Tally, load `BRIDGE FEATURES LAB` alone. Then run each of these, one at a time, reading each `GATE` line:

`python -I cap1223.py send 00`, then `send M0`, `send G0`, `send U0`, `send T0`, `send S0`, `send C0`, `send K0`

**4. Bridge below the mark (session A).** Start the built `bridge_mcp.exe` through the lab's MCP stdio client with:

- `BRIDGE_TALLY_HOST=127.0.0.1`, `BRIDGE_TALLY_PORT=9001`, `BRIDGE_AGENT_DATA_DIR` = a new empty folder, `BRIDGE_TERMS_ACCEPTED=true`. If the Bridge terms were never accepted for this lab, ask before setting it
- every `BRIDGE_AGENT_ENABLE_…` setting, `BRIDGE_AGENT_MAX_ROWS`, `BRIDGE_AGENT_MAX_BYTES` and `BRIDGE_AGENT_REDACTION` unset

Call `list_companies` once and take the `company_guid`. Then, for the kinds in this order, make two calls each and save each whole answer as UTF-8 JSON in the kit folder:

| Letter | `masters` with `company_guid` and `kind` | Save as | then `egress_log` with `limit` 4, save as |
| --- | --- | --- | --- |
| G | `godowns` | `b-A-G.json` | `e-A-G.json` |
| U | `units` | `b-A-U.json` | `e-A-U.json` |
| T | `stock_groups` | `b-A-T.json` | `e-A-T.json` |
| S | `stock_items` | `b-A-S.json` | `e-A-S.json` |
| C | `cost_centres` | `b-A-C.json` | `e-A-C.json` |
| K | `cost_categories` | `b-A-K.json` | `e-A-K.json` |

Record the client's `secs=` for each `masters` call. End the Bridge process. Then run `python -I cap1223.py bridge A G`, and the same for U, T, S, C, K. If any says `EXPECT NOT MET`, stop here and report: the book is still untouched.

**5. Backup** (coordinator's yes needed, see the hold). Shut the company in Tally (Ctrl+F3). Its data folder is the numbered folder `<book>` under Tally's data path.

- `python -I cap1223.py tree "<book>" book`
- Copy the whole folder into a new empty folder `<backup>`, outside Tally's data path.
- `python -I cap1223.py tree "<backup>" backup` must print `SAME AS book True`.
- Load `BRIDGE FEATURES LAB` alone, then `python -I cap1223.py send MA`.

**6. Creates.** Masters only, no voucher. One at a time:

| ID | Creates | EXPECT `CREATED` | Evidence for the shape |
| --- | --- | --- | --- |
| I1 | 2 units, `Kgs` and `Pcs` | 2 | same fields imported live from Tally's Import menu; not through the gateway |
| I2 | 3 stock groups at the root | 3 | builder tests only; never seen live |
| I3 | 1 stock item, unit `Nos`, at the root | 1 | accepted on 7.1; on 7.2 with more fields |
| I4 | 2 godowns at the root | 2 | accepted on 7.1 only |
| M1 | reads the marks | mark 226 | one step per create is measured for ledgers and stock items only |
| I5 | 10 ledgers under Sundry Creditors | 10 | measured on 7.2 (reference §9.4k) |
| M2 | reads the marks | M1 + 10 | §9.4k |
| I6 | 1,064 ledgers, same shape, one request | 1064 | more than ten in one request is not measured |
| M3 | reads the marks | M2 + 1,064 (1,300) | as I6 |

The kit stops unless `CREATED` is exact and `ALTERED`, `DELETED`, `COMBINED`, `IGNORED`, `ERRORS`, `CANCELLED` and `EXCEPTIONS` are each present once and 0. A mark at M1 slightly above 226 is noted, not a stop. At M2 and M3 any difference is a stop.

**7. Raw reads past the mark.** Send `G1 U1 T1 S1 C1 K1`, then `G2 U2 T2 S2 C2 K2`, one at a time. The first six are the same count request that Bridge should send. The second six read the whole list and are the independent count.

**8. Bridge past the mark (session B).** Repeat step 4 exactly: same exe, same order, `list_companies` first, another new empty data folder. Save as `b-B-…` and `e-B-…`. End the Bridge process, then run `python -I cap1223.py bridge B G`, and U, T, S, C, K. A `NOT MET` here is a result: finish the other kinds. Then `python -I cap1223.py send MB`, and `python -I cap1223.py table > table-1.txt`. That file is phase 1's result: keep it whatever happens next.

**9. Phase 2: raw captures with 653 stock items.** No Bridge process runs. Skip this step if phase 1 stopped. MB is the "before" reading of the marks. One at a time, in this order:

| ID | Sends | EXPECT |
| --- | --- | --- |
| J1 | imports 650 stock items `CAP1223 S0001` to `S0650`, same shape as I3, one request (183,972 bytes) | `CREATED` 650, every other counter 0 |
| MC | reads the marks | MB + 650 (1,950) |
| Q1 | stock item count request, `(0, MC]`. One slice, because the mark is below 4,000 | 653 rows |
| Q2 | whole stock item list, no span | 653 rows |
| Q3 | list with a span, `(0, M3 + 400]` | 403 rows |
| Q4 | list with a span, `(M3, M3 + 489]` | 489 rows |
| Q5 | list with a span, `(M3 + 489, M3 + 978]` | 161 rows |
| Q6 | list with a span, `(M2, M3]`: only ledgers have those AlterIDs | no row |
| Q7 | list with a span, `(MC, MC + 10]`: above the mark | no row |
| MD | reads the marks | equal to MC |

- The kit goes on after J1 only if `CREATED` is exactly 650. It fills in the bounds from the marks. If MC is up to 978 above MB, it notes that and the spans still cover the new items. Any other difference is a stop.
- **Q2 is sent only if its estimated size is under 16,000,000 bytes.** The estimate is S2's bytes per row, envelope included, times the rows Q1 counted. Expected estimate: about 1.5 MB. The answer should be nearer 0.9 MB, since cap1222 measured about 1,334 bytes per row. At or over the limit the kit prints `SKIPPED` and sends nothing; go on with Q3.
- An `EXPECT NOT MET` on a Q answer is a result, not a stop.
- Then run `python -I cap1223.py phase2 > phase2.txt`, also when phase 2 ended early. It prints 14 checks from the saved answers, listed under EXPECT.

**10. Restore.**

- Shut the company (Ctrl+F3).
- `python -I cap1223.py tree "<backup>" backup2` must print `SAME AS book True`. If not, touch nothing and ask.
- Move everything inside `<book>` to the Recycle Bin and copy the contents of `<backup>` into it.
- `python -I cap1223.py tree "<book>" restored` must print `SAME AS book True`.
- Load the company alone, then `python -I cap1223.py send MR`. The mark must be 218 again and the other marks as at M0.
- Shut the company. Keep `<backup>` until the coordinator says otherwise.

**11. Report.** `table-1.txt`, `phase2.txt`, and a last `python -I cap1223.py table`, each copied whole.

**Raw shapes that are not in cap1222's kit.** The rest are cap1222's.

- `T0`/`T2`, the stock group list: same bytes as the product's committed request, apart from the company name. That request's type name is `StockGroup`.
- `T1`, the stock group count, and `S1`, the stock item count: cap1222's count shape with the type and fields the product sends. The product has sent both before.
- `I1` to `I6`, the imports: the envelope is that of a create answered live on 7.2. The evidence for each master is in step 6. `J1` is `I3`'s shape with 650 items.
- `Q3` to `Q7`: cap1222's `S1` request with only the two AlterID bounds changed. `Q2` is its `S0`. `Q1` is `S1` of this sheet with the new mark.

## EXPECT

| Kind | Rows below (raw = Bridge) | Rows past (raw count = raw list = Bridge) | Count request bytes | List request bytes |
| --- | --- | --- | --- | --- |
| `godowns` | 1 | 3 | 1268 | 1108 |
| `units` | 1 | 3 | 1256 | 1166 |
| `stock_groups` | 0 (inferred: cap1216 made none) | 3 | 1292 | 1136 |
| `stock_items` | 2 | 3 | 1286 | 1198 |
| `cost_centres` | 2 | 2 | 1292 | 1156 |
| `cost_categories` | 1 | 1 | 1304 | 1238 |

- **Below the mark:** each call answers `observed`. Its trail shows two list requests and no count request.
- **Past the mark:** each call answers `observed`. Its trail shows one count request, then two list requests, in that order, and one send more than the same call below the mark.
- **Byte sizes** include the 2-byte byte-order mark. If the trail leaves those out, every size is 2 less; session A shows which, and session B must match it.
- **The counted number is not in Bridge's answer.** Bridge refuses if its count and the rows differ, so an `observed` answer means they agreed. The kit's G1 to K1 sends give the number itself.
- **A kind with no rows past the mark** would be refused as `masters_census_refused` with a cause such as `stock_group_span_census_empty`. The creates avoid that. If a read finds a kind empty past the mark, that refusal is the expected answer.

**Phase 2**, every line `MET`. `NOT RUN` means an answer is missing; it is never a pass.

| `phase2` checks | What is compared |
| --- | --- |
| census = full list | GUIDs of Q1 and Q2 |
| spans = census of the same range | GUIDs of Q4 and Q5 together, against Q1 less phase 1's S1. Count answers carry no `ALTERID`, so the range is taken from the two counts |
| no GUID in two spans | Q4 and Q5 |
| `ALTERID` inside its span (3 lines) | every row of Q3, Q4, Q5 |
| rows byte-identical (3 lines) | every row of Q3, Q4, Q5 against the same GUID's row in Q2 |
| wide span (2 lines) | Q3 holds 1 to 489 rows, and exactly Q2's rows in its range |
| empty answers (3 lines) | Q6 holds no row; Q7 holds no row; the two are the same bytes. Their bytes, sha256 and data are printed. Cap1222's two empty godown answers, one inside the mark and one above, were the same bytes |

## What would rule the feature out

For any kind past the mark:

- no count request in the trail, or one sent after the list requests
- rows returned that differ, by number or by GUID, from the raw list
- a raw count that differs from the raw list: the filter then misses or adds rows, and the count cannot be trusted
- a refusal although rows exist: `masters_too_large`, `masters_census_refused`, or `masters_bound_premise_violated` (record `code`, `cause` and any `reason`). The README names one known limit: after a count of 1 or 2, a very large row can be refused. The rows here are small, so a refusal still counts against the feature
- the mark moving during session B (MB differs from M3)

## What this sheet does not measure

- A comparison with a build of plain master, below or past the mark.
- More than one count slice. Slices are 4,000 wide, so a mark above 4,000 would need two.
- Bridge on a book with more than 489 stock items: phase 2 sends raw requests only.
- Lists above 653 rows, items with GST or HSN details (these have none, so their rows are small), or a list too big to admit after the count.
- `cost_centres` and `cost_categories` beyond 2 rows and 1 row. Equality at 1 means little. No create shape for them was found, so none is sent.
- The refusal of an empty kind, a book changed during the read, Gold, Education, or other releases.

## Record

- `table-1.txt`, `phase2.txt`, the last `table`, `log.txt`, the `secs=` of the 12 `masters` calls, the exe's sha256, and any screenshot. The kit makes 32 raw sends without phase 2 and 42 with it; the Bridge sends are in the table.
- **Everything else stays on the lab PC:** every `a-`, `b-`, `e-`, `o-`, `r-` and `tree-` file, and the backup. They hold the company GUID, and `a-00` and the marks answers may hold the licensee's name or serial. Report them by byte count and sha256, which `table` prints.
- Phase 2's `a-` and `r-` files are the captures for the later read. Keep them until the coordinator says otherwise.
- Read `log.txt`, the tables and `phase2.txt` before they go on a branch: no GUID, user name, folder path, licence name or serial. Push only to `lab/cap1223-answers`, and only after the coordinator's yes for that commit.
