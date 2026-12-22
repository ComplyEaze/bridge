# Lab sheet cap1224: stock items read in AlterID spans, the two refusals, and the payroll mark

Not for merge. Written 22 Dec 2026 for PRs 2754, 2759 and 2761 (Part of #2753), branch `d67/cost-centre-payroll`, commit `16668342ac977d93c6f408eca723a64f59522eef`. Every EXPECT below was worked out from the code at that branch and from cap1223's committed results, before the run. It is an expectation, not a result. Nothing in this sheet has been run against Tally.

**Questions**, all answered by ComplyEaze Bridge's own MCP tool `masters`:

| | At master mark | Question |
| --- | --- | --- |
| Q1 | 868 | Does `stock_items` list a book with 652 stock items (over 489, the most that one read may hold), all pages together, with exactly the GUIDs of a raw whole-list read, none twice? |
| Q2 | 4,167 | The same with 662 items and a mark past 4,000, where two counting requests are needed |
| Q3 | 4,167 | Is `stock_groups`, with 1,161 groups against a limit of 1,160, refused as `masters_too_large` with its `size` fields, without a list request? |
| Q4 | 1,932 | Is `stock_groups`, with no stock group in the book, refused as `masters_census_refused` with cause `stock_group_span_census_empty`? |
| Q5 | 4,167 | Does each `cost_centres` row carry `for_payroll`, equal to Tally's `FORPAYROLL` for the same GUID? |

**Q5 has a gap.** This book's two cost centres both read `FORPAYROLL` `Yes` (reference §12a.36), so the `No` case cannot be tested on it. No import that creates a cost centre is recorded in the evidence read for this sheet, so none is sent. The only book measured with `No` rows is `BRIDGE COST KEY LAB` (§12a.35: four rows, all `No`). Reading it is step 11. It is held, and is not in the totals.

**Release and book.** TallyPrime 7.2 Silver, gateway `127.0.0.1:9001`, licensed (not Education). Book: `BRIDGE FEATURES LAB`, synthetic, loaded alone. Never `REGISTER LAB`. No client book.

**Totals.** 21 raw sends, of which 6 are imports. Bridge: 5 questions in 3 sessions, 152 sends for the first calls, 10 more for each later page of Q1 and Q2 (at least one each), and the sends of 3 `list_companies` calls, which are not counted here.

> **Hold before step 4.** From J1 on, this book is changed: 660 stock items, 2,128 ledgers and 1,161 stock groups. Step 9 puts it back byte for byte. Start step 4 only with the coordinator's written yes for this row.
>
> **Second hold, step 11.** It reads another synthetic book, `BRIDGE COST KEY LAB`, and changes nothing. Skip it unless the coordinator has said yes to it in writing.

## Stop rules

1. **Any window, dialog or error on Tally's screen:** press nothing, take one screenshot, send nothing more, report.
2. **The kit prints `STOP`:** send nothing more. If J1 has been sent, go to step 9, unless rule 1, 3, 4, 5 or 8 applies. "Not sent" from the precheck is a stop too: report what it named.
3. **Slow sends.** The kit prints `STOP` for any send over 60 s, imports included. If `curl.exe` has not ended, do not touch Tally or `curl.exe`; after 15 minutes, ask. J4 and J5 are the first bulk creates of stock groups (cap1223 sent 3), so their time is not known. 1,064 ledgers took 11.7 s and 650 stock items 6.9 s.
4. **The kit says `.pending` is kept:** Tally may still be working on that request. Do not start step 9. Report, and wait for the coordinator's written word. Only then rename `.pending` to `pending-kept.txt` and do step 9. The kit then lets only MR through.
5. **Education mode, a licence prompt, a second company, a second program sending to Tally, or a Tally restart:** stop and ask.
6. **After J1 has been sent, the restore (step 9) always happens.** Rules 1, 3, 4, 5 and 8 can delay it until the coordinator answers. They never cancel it.
7. **Raw sends and Bridge never overlap, and there is one request at a time.** No Bridge process runs during a kit `send`; the kit refuses if it sees `bridge_mcp.exe`. One MCP call at a time, the next only after the answer.
8. **A Bridge call that has not answered after 2 minutes, or that reports a timeout or a failed connection:** make no further call, leave Tally alone, and ask. A refusal that comes back promptly is a result: save it and go on.
9. **`NOT MET`, `EXPECT NOT MET` and `NOT RUN` are results, not stops.** Go on.

Never resend an ID and never make a `masters` call twice.

## Steps

**1. Build.** In a worktree of its own:

- `git fetch origin d67/cost-centre-payroll`, check out `16668342ac977d93c6f408eca723a64f59522eef`, and confirm `git rev-parse HEAD` prints `16668342ac977d93c6f408eca723a64f59522eef`.
- With `RUSTFLAGS=-C target-feature=+crt-static` and its own `CARGO_TARGET_DIR`: `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`. In cap1223 this needed Strawberry Perl first on `PATH`, with `PERL` set to it.
- `node scripts/check-no-test-seam.mjs <exe>` and `node scripts/check-static-runtime.mjs <exe>` must both exit 0.
- Record `certutil -hashfile bridge_mcp.exe SHA256` and the byte size. That hash identifies the build.

**2. Kit.** `cap1224.py` lies beside this sheet. Put it alone in a new empty folder, and there run:

`python -I -c "import hashlib;b=open('cap1224.py','rb').read().replace(b'\r\n',b'\n').replace(b'16668342ac977d93c6f408eca723a64f59522eef',b'@@'+b'HEAD'+b'@@');print(len(b),hashlib.sha256(b).hexdigest())"`

It must print `49867 aded85464e5728e7f9a2f470d202a356ba42eb721a03c8ddb4a1b4c79875d1c3`. This is the kit with LF line ends and the build commit taken out again, so it holds for either line ending and any commit. Python must be 3.7 or later and `curl.exe --version` must work. Then:

- `python -I cap1224.py make` must print `BUILD`, the commit of step 1 and `OK`, and end `MAKE OK 21 bodies and 3 held`.
- `python -I cap1224.py selftest` must end `SELFTEST OK 126 cases`. It uses made-up answers in a temporary folder and sends nothing.

**3. First reads.** Quit Claude Desktop and any other program that can send to Tally. If the coordinator allows in writing that it and `bridge.exe` stay open, as for cap1223, first list the running bridge, kimi and mcp processes with their PIDs, and check before each send and each session that the list is unchanged. In Tally, load `BRIDGE FEATURES LAB` alone. Then, one at a time, reading each `GATE` line:

`python -I cap1224.py send 00`, then `send M0`

Before every send the kit itself checks that only `tally.exe` listens on port 9001, that it is the same process as at `00`, that no connection to the port is open and that no `bridge_mcp.exe` runs. It checks again after the send. Each check is a snapshot: a short read by another program between two checks is not excluded.

**4. Backup, then J1** (coordinator's yes needed, see the hold). Shut the company in Tally (Ctrl+F3). Its data folder is the numbered folder `<book>` under Tally's data path.

- `python -I cap1224.py tree "<book>" book`
- Copy the whole folder into a new empty folder `<backup>`, outside Tally's data path.
- `python -I cap1224.py tree "<backup>" backup` must print `SAME AS book True`.
- Load `BRIDGE FEATURES LAB` alone. Then `send MA`, `send J1`, `send M1`, `send S1`.

**5. Bridge session 1: Q1.** Follow "A Bridge session" below. Then `send J2`, `send M2`, `send T2`.

**6. Bridge session 2: Q4.** Then `send J3`, `send M3`, `send J4`, `send M4`, `send J5`, `send M5`, `send J6`, `send M6`, `send S6`, `send C6`.

**7. Bridge session 3: Q2, Q3, Q5**, in this order, in one session.

**8. Close.** `send MB`, then `python -I cap1224.py table > table-1.txt`.

**9. Restore.**

- Shut the company (Ctrl+F3).
- `python -I cap1224.py tree "<backup>" backup2` must print `SAME AS book True`. If not, touch nothing and ask.
- Move everything inside `<book>` to the Recycle Bin and copy the contents of `<backup>` into it. Tally's side file `TUPDATE.TSF` may be gone from `<book>` by now, as in cap1223; the backup brings it back.
- `python -I cap1224.py tree "<book>" restored` must print `SAME AS book True`.
- Load the company alone, then `send MR`. The mark must be 218 again and the other marks as at M0.
- Shut the company. Keep `<backup>` until the coordinator says otherwise.

**10. Report.** `python -I cap1224.py table > table-last.txt`, copied whole.

**11. Held: the `No` case.** Only with the coordinator's written yes, and only after MR has passed. Load `BRIDGE COST KEY LAB` alone. `send N0`, `send NM`, `send NC` (3 raw reads, no import). Then one Bridge session with question `N5`, kind `cost_centres`. Shut the company and repeat step 10. This book is only read: no backup, no change.

### A Bridge session

1. `python -I cap1224.py check` must print `PASS`.
2. Start the built `bridge_mcp.exe` through the lab's MCP stdio client with `BRIDGE_TALLY_HOST=127.0.0.1`, `BRIDGE_TALLY_PORT=9001`, `BRIDGE_TERMS_ACCEPTED=true` and `BRIDGE_AGENT_DATA_DIR` = a new empty folder. If the Bridge terms were never accepted for this lab, ask before setting that. Leave unset: every `BRIDGE_AGENT_ENABLE_…` setting, `BRIDGE_AGENT_MAX_ROWS`, `BRIDGE_AGENT_MAX_BYTES` and `BRIDGE_AGENT_REDACTION`.
3. Call `list_companies` once and take the `company_guid`.
4. For each question of the session, save each whole answer as UTF-8 JSON in the kit folder:
   - `masters` with `company_guid` and the `kind`, nothing else: save as `b-<Q>-1.json` and note the client's `secs=`.
   - **At once**, before any second page: `egress_log` with `limit` 4. Save as `e-<Q>.json`. Later calls push this record down.
   - Q1 and Q2 only: while the last answer's `next_offset` is not null, call `masters` again with the same `company_guid` and `kind`, `offset` = that `next_offset` and `snapshot_id` = the first page's `snapshot.id`. Save as `b-<Q>-2.json`, `b-<Q>-3.json` and so on.
   - Q1 and Q2 only: after the last page, `egress_log` with `limit` 4 once more. Save as `f-<Q>.json`.
5. End the Bridge process. `python -I cap1224.py check` must print `PASS` again.
6. For each question: `python -I cap1224.py bridge <Q> <secs of the first masters call>`. It sends nothing. If it says a file is not here, correct the file's name and run it again.

The kit will not send J2 without Q1's result, J3 without Q4's, or MB without Q2's, Q3's and Q5's.

## EXPECT: raw sends

| ID | Sends | EXPECT |
| --- | --- | --- |
| 00 | reads the company's name, GUID and licence | `BRIDGE FEATURES LAB`, not Education, Silver |
| M0, MA | reads the marks | 218 |
| J1 | imports 650 stock items `CAP1224 S0001` to `S0650`, unit `Nos` (183,972 bytes) | `CREATED` 650 |
| M1 | marks | 868 |
| S1 | whole stock item list | 652 rows: the 2 old ones and J1's, AlterIDs 211, 213 and 219 to 868 |
| J2 | imports 1,064 ledgers under Sundry Creditors (368,816 bytes) | `CREATED` 1064 |
| M2 | marks | 1,932 |
| T2 | whole stock group list | no row. Inferred: §12a.36 lists what was keyed in this book, with no stock group, and cap1223 read none at mark 218 |
| J3 | imports 1,064 more ledgers | `CREATED` 1064 |
| M3 | marks | 2,996 |
| J4 | imports 600 stock groups at the root (141,072 bytes) | `CREATED` 600 |
| M4 | marks | 3,596 |
| J5 | imports 561 stock groups (131,946 bytes) | `CREATED` 561 |
| M5 | marks | 4,157 |
| J6 | imports 10 stock items | `CREATED` 10 |
| M6, MB | marks | 4,167 |
| S6 | whole stock item list | 662 rows: S1's and J6's, AlterIDs 4,158 to 4,167 |
| C6 | whole cost centre list with `FORPAYROLL` | 2 rows, AlterIDs 214 and 215, both `Yes` |
| MR | marks, after the restore | 218 |
| N0, NM, NC (held) | company, marks and cost centre list of `BRIDGE COST KEY LAB` | mark not known; 4 rows, all `No` |

- For an import, every other counter must be there once and 0. For marks, only `ALTMSTID` may differ from M0. Anything else is a STOP.
- Each create moves the mark by one: measured in cap1223 for these three shapes. For more than 3 stock groups in one request it is not measured.
- **No raw list of the 1,161 stock groups is read.** Their number rests on T2's 0 rows and the two `CREATED` counts.

**Request shapes.** All are in cap1223's kit, which ran on this release, with new names and counts, except:

- C6 adds `FORPAYROLL` to cap1223's cost centre list. It is byte for byte the request committed as `native/master-feature-data/cost-centres-forpayroll.request.utf16le.xml`, sent to this book in cap1216, and is the product's own.
- NC is the same request for `BRIDGE COST KEY LAB`, sent in cap1215 (`native/master-feature-fields/`). N0 and NM are 00 and M0 for that book.

`make` checks every body against its recorded size and sha256.

## EXPECT: Bridge

The kit builds the whole planned list of sends from the raw reads, and compares it with the request trail in Bridge's own egress record. The trail keeps the last 32 sends, with the size of each request.

| Q | Answer | Sends of the first call | In this order |
| --- | --- | --- | --- |
| Q1 | `observed`, `total` 652 | 31, all in the trail | 11 opening, 1 count of (0, 868], 4 for the company's own item count, spans (0, 489] and (489, 868] at 4 each, 7 closing |
| Q4 | refused `masters_census_refused`, cause `stock_group_span_census_empty`, no `size` | 16, all in the trail | 11 opening, 1 count of (0, 1932], 4 closing |
| Q2 | `observed`, `total` 662 | 64, first 32 left out of the trail | 11 opening, 2 counts, (0, 4000] and (4000, 4167], 4 for the item count, 10 spans at 4 each, 7 closing |
| Q3 | refused `masters_too_large` | 17, all in the trail | 11 opening, 2 counts, 4 closing |
| Q5 | `observed`, `total` 2 | 24, all in the trail | 11 opening, 2 counts, the list twice (4), 7 closing |
| N5 (held) | `observed`, `total` 4, all `no` | 22 if the mark is at most 1,030; past it 22 and one for each 4,000 of the mark, begun or whole | as Q5 |

"4" is one read made twice, with a status check after each. A count is sent once.

- **Q2's ten spans:** (0, 489], (489, 978], (978, 1467], (1467, 1956], (1956, 2445], (2445, 2934], (2934, 3423], (3423, 3912], (3912, 4000] and (4000, 4167]. They hold 273, 379, seven times 0, and 10 items. A span with no row should be accepted, because the totals are compared at the end. That is a reading of the code; this is its first live test.
- **Request sizes, with the 2-byte byte-order mark:** stock item count 1284 at Q1, 1286 and 1292 at Q2; spans 1434 to 1442; stock group count 1292, and 1298 for the second slice; cost centre count 1292 and 1298; stock group list 1136, which must not appear at Q3 or Q4; cost centre list 1180.
- **Q3's `size`:** `master_alter_id` 4167, `counted_items` 1161, `limit_items` 1160, `limit_master_alter_id` 1160, `limit_bytes` 16000000, `estimated_bytes` 16007868 (1,161 rows at 13,788).
- **Q1 and Q2, all pages:** the GUIDs are exactly those of S1 and S6; none twice; `total`, rows returned and raw rows are equal; each `offset` is the `next_offset` before it, and the last is null; one snapshot id; the snapshot's `master_alter_id` is the raw mark. A later page makes 10 sends and no count or list request.
- **Pages:** the number is not known. It is at least 2, since a page holds at most 500 rows, and a byte limit can cut it shorter.
- **Seconds:** not known. They are recorded for each first call.
- **Q5:** the marks equal the raw values by GUID, and a `yes` row was compared: both `MET`. "A `no` row was compared" will print `NOT RUN`, so Q5 as a whole prints `NOT RUN`. N5 is the mirror image: its `yes` line prints `NOT RUN`. Together they cover both values.

## What would rule the feature out

- Q1 or Q2: a GUID missing, extra or repeated; a refusal; no count request at Q1; spans in another order or of another size; the whole list requested.
- Q2: 64 sends not reached or passed, or an error at a span with no row.
- Q3 or Q4: a list request in the trail, another code or cause, or a wrong or missing `size` field at Q3.
- Q5: a row with no `for_payroll`, or one that differs from the raw value.
- MB different from M6: the book moved during session 3.

## What this sheet does not measure

- **Q2's two counts are not seen directly.** They fall in the 32 sends left out of the trail. Only the total of 64 implies them. Two counts are seen directly at Q3 and Q5, at the same mark.
- **The trail gives sizes, not bounds.** A span with other bounds of the same number of digits looks the same. The bounds are inferred from the number of spans and the sizes. The rows are compared by GUID.
- The opening and closing sends are checked by number and for the absence of a count or list request, not one by one.
- `FORPAYROLL` `No` through Bridge, unless step 11 runs. Yes and No in one book. A cost centre with no `FORPAYROLL` at all.
- Two small neighbouring slices joined into one span: neither book state has them.
- Stock items with GST or HSN details or other large rows, more than 662 items, a book changed during the read, Gold, Education, or other releases.

## Record

- `table-1.txt`, `table-last.txt`, `log.txt`, the `secs=` of every `masters` call, the exe's sha256, and any screenshot.
- **Everything else stays on the lab PC:** every `a-`, `b-`, `e-`, `f-`, `o-`, `r-` and `tree-` file, and the backup. They hold the company GUID, and `a-00`, `a-N0` and the marks answers may hold the licensee's name or serial. Report them by byte count and sha256; `table` prints them for the raw answers.
- Read `log.txt` and the tables before they go on a branch: no GUID, user name, folder path, licence name or serial. Push only to `lab/cap1224-answers`, and only after the coordinator's yes for that commit.
