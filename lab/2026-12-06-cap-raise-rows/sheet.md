# Lab queue 2026-12-06: B0 the cap-raise build, I the published 0.9.0 package, R2 a Sales invoice posted on BRIDGE CORPUS DENSE

Not for merge. Written 6 Dec 2026 against master b1d01e1c1d4388317e3c05692561a93bd979fc90. Row G (a Purchase on a busy month) is a separate sheet, `sheet-g.md`, because it keys more masters and one voucher by hand and has its own backup cycle. Confidence of everything below until the rows run: unverified.

Owner's word (6 Dec 2026, D67 thread): the lab may install a build of current master for the busy-book Purchase row and the cap-rise row, and check the published 0.9.0 package. His standing grants of 17, 18 and 19 Nov cover lab acts and approval clicks on lab books.

## Rules for every row
- Synthetic lab books only: BRIDGE CORPUS DENSE for R2 and G, BRIDGE PILOT LAB (read only) for I. No client book.
- A licence, renewal or activation dialog in Tally is a STOP: report it, do not click it.
- No screen-tool screenshot while an ungranted exe runs (row 2569-S). Masters are keyed on Tally's screen with no Bridge server running, as P1 to P3 did.
- Every write row: backup first, restore after, and prove the restore by the file count and by the marks answer byte-equal to the one before any write.
- Every tool call and raw request: its answer goes to a file and is read from the file. Count structure, never substrings (AGENTS.md P5). "Nothing found" is never recorded for a call that failed.
- One Bridge process at a time. Before any raw send or any Bridge session, close every other Bridge process and every desktop client connected to Tally (Claude Desktop included, after row I).
- No absolute path, username, company number or GSTIN of a real party in anything for the public lab branch. Answers that carry the company number are redacted by the client as in P1 to P3, or kept on the lab PC by name, size and sha256.
- No AI trailer in lab commits.

## Order
1. B0: fetch and build (it takes the longest). Row I can run while it builds: I does not use the B0 build.
2. I: the published 0.9.0 package in Claude Desktop. Quit Claude Desktop fully when I ends.
3. R2 (this sheet), then G (`sheet-g.md`). Each restores DENSE before the next starts.

**Keep the data folders apart.** R2 and G each run with a new, empty `BRIDGE_AGENT_DATA_DIR` (`data-r2`, `data-g`), as 725-D1 and P1 to P3 did, never Claude Desktop's own data folder. The build of B0 carries #2735: once G saves a Purchase with a month read by the supplier's ledger only, release 0.9.0 refuses that import journal (`docs/changelog/unreleased/changed/628-busy-month-supplier-bills.md`, Downgrade). Row I's 0.9.0 extension must never be pointed at `data-r2` or `data-g`.

---

## B0. The build

**Source.** Branch `lab/2026-12-06-cap-raise-build`, one commit on master b1d01e1c1:

- commit `8aab0c8c3f9b3c0a11647d5f1778e6d927f7e693`, "Lab build only: admit an invoice build on a book with a voucher mark up to 35,000 (not for merge)";
- its whole diff, one line in `src-tauri/src/agent_import_invoice.rs`:

```
-const INVOICE_MAX_VOUCHER_MARK: u64 = 25_000;
+const INVOICE_MAX_VOUCHER_MARK: u64 = 35_000;
```

The branch is pushed by D67, not by the sheet's writer. Until it is on origin the lab cannot fetch it: STOP and ask.

**What the one constant changes.** `voucher_mark_refusal` is the only user of the constant. It gates the build of a Sales invoice, Credit Note, Debit Note and Purchase (`size_gate`), the endpoint queue's precheck before an approved post (`queued_precheck`), and the read-back after a post (`invoice_readback_book_too_large`). All three now admit a voucher mark up to 35,000. Nothing else changes. Left as they are, so that they disagree with this build:

- the doc comment above the constant;
- the model-facing text of `invoice_book_too_many_vouchers` in `src-tauri/src/agent.rs` ("a voucher mark of 25,000 or less");
- README, CHANGELOG and ADR 0004, which state 25,000.

`gst_status` and `gst_uncertain` keep their own constant (`STATUS_MAX_VOUCHER_MARK`, 25,000) and still refuse DENSE.

**What it breaks (run on macOS at 8aab0c8c3, `cargo test -p bridge --lib`: 5702 passed, 18 failed, 9 ignored).**

14 of the 18 are `tally::approved_import::test_seam::*`. Their panic text says the `approval_standin` example was missing: a `--lib` run does not build it. With it built, `cargo test -p bridge --lib test_seam` was run twice and gave 26 of 27 each time. A different single test failed each run, each with actual `Err("import_approval_declined")` against `Ok(())`. That is issue 2682's shape, and no seam test touches the constant.

The other 4 fail because they pin 25,000; each fails by design on this commit:

1. `agent::agent_import::invoice::tests::the_book_size_guard_admits_at_each_bound_and_refuses_one_past_it` (`agent_import_invoice_tests.rs`: 25,001 is now admitted).
2. `agent::agent_import::tests::invoice_admission_tests::the_queue_precheck_judges_the_currency_and_the_limits_before_any_read` (`agent_import_invoice_admission_tests.rs`: a mark of 25,001 is expected refused).
3. `agent::agent_import::tests::invoice_admission_tests::the_queue_refuses_a_plan_that_does_not_fit_before_judging_any_answer` (the same file: its answers carry a mark over 25,000 and expect `invoice_book_too_many_vouchers`).
4. `agent::agent_import::post::e2e_tests::a_book_over_the_voucher_mark_after_the_approval_is_refused_before_any_invoice_read` (`agent_import_post_e2e_tests.rs`: marks edited to 25,001).

Also at 8aab0c8c3: `cargo fmt --all -- --check` rc 0; the CI clippy line rc 0; `node scripts/release-wording.mjs` rc 0; the four node test files 71 of 71. The mutation record `src-tauri/tests/mutations/agent_import_invoice.json` names the constant by line and is not a test; the line numbers do not move.

**Steps (the lab PC, as P1 to P3 built: a source build, release, with the C runtime linked in).**

0. In the lab's source checkout: `git fetch origin lab/2026-12-06-cap-raise-build`, then check the branch out in a worktree of its own. EXPECT `git rev-parse HEAD` = `8aab0c8c3f9b3c0a11647d5f1778e6d927f7e693`, and `git diff --stat b1d01e1c1 HEAD` = one file, 1 insertion, 1 deletion. Anything else: STOP.
1. Build exactly as the release workflow builds the server (`.github/workflows/release-mcpb-preview.yml`), with its own `CARGO_TARGET_DIR`. In a shell with `RUSTFLAGS=-C target-feature=+crt-static`, run `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`. Record the exit code and the build's wall time.
2. `node scripts/check-no-test-seam.mjs <the built bridge_mcp.exe>` and `node scripts/check-static-runtime.mjs <the same file>`. EXPECT exit 0 from both. Otherwise: STOP, and use no build.
3. Record the exe in `b0/exe-SHA256.txt`, in P1's form: `<sha256>  bridge_mcp.exe (<bytes> bytes, built from 8aab0c8c3f9b3c0a11647d5f1778e6d927f7e693 on lab/2026-12-06-cap-raise-build)` (`certutil -hashfile bridge_mcp.exe SHA256`). Copy the exe to the row folders. The client's launch line checks this sha256 before every session, as in P1 to P3.

**How the build is told apart.** It reports `bridge-tally` **0.9.0**, the same as the published package: master's version is 0.9.0. Its identity is the exe sha256 alone, never the version string. Write the sha256 into every RESULTS.md that uses it. The first R2 build is the in-band proof that the cap moved: DENSE (voucher mark 29,900) is not refused `invoice_book_too_many_vouchers`.

---

## I. The published 0.9.0 package

No book write. Tally: BRIDGE PILOT LAB loaded alone, read only. Claude Desktop is used here and nowhere else in this queue.

**What GitHub recorded (read on 6 Dec 2026 with `gh release view mcp-v0.9.0`; a read, no write).** Release "ComplyEaze Bridge MCP 0.9.0", tag `mcp-v0.9.0` (commit 78ee901db438dc1590a28d002793d309dae547d7), published 2026-12-05T14:39:57Z, not a draft or a prerelease. Eight assets:

| asset | bytes | GitHub's sha256 digest |
|---|---:|---|
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb` | 17,295,585 | `8a94c211b1e47eab71e241159ca67a0f973056fdcbf962fb3a60503bc4795e53` |
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb.sha256` | 107 | `382d7a3df600c99a800e4853e6989fcd435a8e866c484c264cf93dbca8d5a6be` |
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb.provenance.json` | 352 | `3e9da93fd7acbc96ad94b5ebc055fb9facf1ffa5bcf40912a9cf40952752d72d` |
| `bridge-tally-mcp-v0.9.0-windows-x64.mcpb.smoke.json` | 710 | `e3aa7b6a65cf6831fe876c22e9370c1196ac99610940d5d4f81781361e78b37c` |
| `bridge-tally-mcp-v0.9.0-macos-arm64.mcpb` | 15,417,176 | `5afa64579fafd3f3593292e3f55eb65293b1b96bd3eb09f494c19489d7e7f978` |
| `bridge-tally-mcp-v0.9.0-macos-arm64.mcpb.sha256` | 107 | `bdd193a201d4895d7422411888bb04565438e7011938fb492baabf04fd15e12d` |
| `bridge-tally-mcp-v0.9.0-macos-arm64.mcpb.provenance.json` | 352 | `e3db18bdf09a61e7d51d64bed48fd8ef34fc2a47c28fbd1d372d8f0d9f26481c` |
| `bridge-tally-mcp-v0.9.0-macos-arm64.mcpb.smoke.json` | 689 | `8f31de2a4f622b3f954140731bf4725496805bf7ba905c8fb98a5893c6e33e34` |

**Steps.**

1. **Download.** Open `https://github.com/ComplyEaze/bridge/releases/tag/mcp-v0.9.0` in the lab PC's browser. Record the digest the page shows beside each asset, if it shows one. Download the four Windows assets and the macOS `.mcpb.sha256` into a new empty folder (`i/dl`). The macOS `.mcpb` itself is not needed. Record each file's name and bytes.
2. **Check the digests.** `certutil -hashfile "<file>" SHA256` on each of the five files, output to `i/hashes.txt`. EXPECT each equal to the table above, and to the page's digest where the page shows one.
3. **Check both `.sha256` files.** Open each in Notepad and copy its one line into `i/sha256-files.txt`. EXPECT each to start with the 64-character digest of its `.mcpb` from the table (Windows `8a94c211…`, macOS `5afa6457…`) followed by that `.mcpb`'s name. The Windows line must also equal step 2's hash of the downloaded Windows `.mcpb`. Any digest that differs, from the table, the page or a `.sha256` file: STOP, and do not install.
4. **Provenance and smoke files.** Record in `i/` the commit the provenance file names. EXPECT 78ee901db438dc1590a28d002793d309dae547d7, the tag's commit; another commit is a finding, not a stop. Record the `bridge_mcp.exe` sha256 the smoke file holds, if it holds one (725-D1 compared its exe with a CI `mcpb-smoke.json`; that the release's smoke file holds it is not checked here). If it holds none, open a copy of the `.mcpb` as a zip in a scratch folder and hash the `bridge_mcp.exe` inside it.
5. **Before installing.** Copy Claude Desktop's config file aside (`i/desktop-config-before.json`, kept on the lab PC: it may hold paths). Screenshot Settings, Extensions, and write down every ComplyEaze Bridge entry and its version.
6. **Install the documented way** (README "Install" steps 3 to 5; `docs/agent/INSTALL.md` Steps 3 to 5): Settings, Extensions, Advanced settings, Install Extension…, choose the downloaded Windows `.mcpb`, read the red notice, Install, then Install in the small box. Settings:
   - tick the Terms line;
   - Tally host `localhost`, unchanged;
   - Tally port: the lab's Tally port;
   - Response redaction `none`;
   - posting **off**, tax-audit runs off, creating ledgers off.

   Save. Quit Claude Desktop fully from the tray icon, and open it again. Record:
   - whether 0.9.0 replaced an older entry or sat beside it (INSTALL.md "Remove or update it" records both for earlier releases);
   - the version Settings shows;
   - any error.
7. **The server starts.** Find the `bridge_mcp.exe` the extension runs: process list, its image path, kept local. Record its sha256. EXPECT it equal to the hash from step 4. Record the number of `bridge_mcp` processes.
8. **`tally_status` answers.** BRIDGE PILOT LAB loaded alone. In a new chat type: "Call the ComplyEaze Bridge tool tally_status and show me its whole answer." Click **Allow once**. Save the answer as shown to `i/tally-status.txt`. EXPECT:
   - a `tally_status` answer, not a Terms or connection refusal;
   - the server name `bridge-tally` and version 0.9.0 where the answer carries them;
   - Tally reported reachable on the lab's port.

   Ask nothing else. Nothing in this row posts or builds.
9. **Disable, quit, and put the config back** (D67's ruling, 6 Dec). R2 and G must run on the lab build exactly as P1 to P3 did, with Claude Desktop playing no part.
   1. In Settings, Extensions, switch the ComplyEaze Bridge 0.9.0 entry **off**, leaving it installed. Screenshot the list. If the app offers no way to switch it off: do not uninstall it. Quit Claude Desktop, put the config back as in steps 2 and 3 below, and STOP before R2 for D67's word. The choices to put to D67:
      - uninstall it in Settings, Extensions, which may leave its data folder on the PC (INSTALL.md "Remove or update it");
      - or leave it installed and keep Claude Desktop quit until R2 and G end.
   2. Quit Claude Desktop fully from the tray icon. EXPECT no `claude` and no `bridge_mcp` process in the process list.
   3. Hash the config file as it now stands, and record whether it differs from step 5's copy (the install is expected to change it). Copy step 5's copy back over it.
   4. Hash the config file again. EXPECT it **byte-equal** to step 5's copy, by sha256. Not equal: STOP.
   5. Do not open Claude Desktop again until R2 and G have ended: an app start may rewrite the file.

**Stop rules.** A digest that disagrees anywhere (steps 2 and 3). A config file not byte-equal after step 9. No way to switch the extension off (step 9.1). An install error, or a red notice other than the one INSTALL.md Step 3 describes. A Tally dialog. Any tool call other than `tally_status`.

**Record.** The table of step 2 with the computed hashes; the two `.sha256` lines; the provenance commit; the installed exe's sha256; the Extensions list before and after, with the 0.9.0 entry switched off; the config file's sha256 at step 5, after the install, and after it was put back; the `tally_status` answer; the release and dates. Screens stay on the lab PC, listed by name, size and sha256.

---

## R2. One Sales invoice posted through Bridge on BRIDGE CORPUS DENSE (voucher mark 29,900), with the raised cap

**Question.** With the voucher-mark cap at 35,000, does one GST Sales invoice build, pass the approval window, post `posted_verified` and verify on a book past 25,000? How long does each call take?

The read-back alone was timed raw (`lab/2026-12-06-readback-timing`: R1a over the year at most 4.428 s a send). `why.md` there says the cap rises only after an invoice is posted end to end on a book above 25,000. This row is that post.

**Book.** BRIDGE CORPUS DENSE, GUID `d45bc1b0-e5e3-4261-b3b2-cce3915f42d3`, TallyPrime 7.2 Silver, loaded alone, Tally's current date 31-Mar-2026, books from 1-Apr-2025. EXPECT at m0: V 29,900, M 328, the marks answer 3,406 B, sha256 `fcc9086dfa112813c447d23e98eb4500c9a1badbe983d3f8d0c0ceff11dc8430` (readback-timing's m0 and mend). The data folder holds 20 files shut and 23 loaded. If the book is missing, has another GUID, or Tally is in Education mode: STOP.

**What DENSE holds (from earlier reads; re-read in R2.1).**
- Ledgers (1029 M0, 26 Oct; P3 s8, 5 Dec):
  - `Cash`;
  - `DN Sales` (Sales Accounts);
  - `DN Party 001` to `DN Party 120` (Sundry Debtors);
  - `Profit & Loss A/c`;
  - nothing under Duties & Taxes, Sundry Creditors or Purchase Accounts.
- Voucher types: Tally's 24 defaults, `Sales` numbered automatic (`auto_retain`), duplicates not prevented (725-D1's `masters` read; readback-timing `why.md`). The build refuses that type (`invoice_voucher_type_numbering_not_manual`).
- Vouchers: 29,900, all Sales class, FY 2025-26, 2,296 to 2,542 a month (2162-S7). Numbers are plain integers.

**Not known before this row, so read in R2.1:**
- the company's own GST registration (state, type, GSTIN);
- `DN Sales`'s GST rate and HSN/SAC;
- whether a `DN Party` is bill-wise.

The row keys its own ledgers, so it does not depend on the last two. For the first, R2.2b keys a registration if there is none.

**Kit.** From `lab/2026-12-06-readback-timing/kit/`, unchanged, checked against its `SHA256.txt`:
- `M-marks.xml`, 982 B, sha256 `040ac477…`;
- `timed.py`, 2,950 B, sha256 `d475f998…`.

Marks are sent raw (`python -I timed.py http://localhost:<port> <label> M-marks.xml`) only while no Bridge process runs. Bridge calls go through the lab's MCP stdio client script, as in P1 to P3. Its log line per call (`tool=… secs=… isError=…`) is the timing record. The approval window is answered by the lab's window helper (`box.ps1`, unchanged from the 2162-PA row), after the window's whole text is read from its log or capture and found equal to the build.

### Steps

**R2.0 Before anything.**
- Check the kit's sha256s.
- One tally.exe on the port. No other Bridge process. Claude Desktop quit, and its config file's sha256 still equal to the copy row I put back.
- Load DENSE alone. Count the data folder: EXPECT 23.
- Record Tally's release, Tally's date and the PC's date.

**R2.1 Read only.**
1. `m0`: raw marks. EXPECT as above. Another GUID, V or M: STOP.
2. LOOK ONLY, as 628-C0 step 1 did: open the company's GST registration screen (F11, or the Statutory Details screen as Tally offers it). Record the state, the registration type and the GSTIN as shown. Leave with Ctrl+Q after a screenshot; save nothing.
   - **GST on, and no registration shown:** go on. R2.2b keys one after the backup (D67's ruling, 6 Dec).
   - **A registration in Rajasthan, type Regular:** go on, and skip R2.2b. Record its GSTIN. G0 compares it with the supplier's.
   - **A registration in another state, or of another type:** STOP and ask. Nothing has been written yet, so no restore is needed.
   - **GST off for the company:** STOP and ask. Turning GST on is a company feature change that D67's ruling does not cover.
3. Session `s1`, posting off, `data-r2` new and empty:
   - `list_companies`;
   - `masters` kind `voucher_types`;
   - `ledger_masters` with `fields` `compliance` for group `Sales Accounts`, for `Sundry Debtors` and for `Duties & Taxes` (each `group_scope` `ancestry`).

   Record per call the seconds, the totals, and for `DN Sales` and `DN Party 001` the GST fields and the bill-wise flag. EXPECT nothing under Duties & Taxes, and the `Sales` type automatic. End the session.

**R2.2 Backup** (P3's whole-folder copy, not Tally's Backup and Restore: 725-D1's Tally restore left 17 files and an unexplained period change).
1. Shut DENSE with Tally's Shut Company. Count the folder: EXPECT 20.
2. Copy the data folder whole into a new empty folder `bk-r2`. Hash every file on both sides. EXPECT 20 files, every file equal. P3 recorded 151,994,880 bytes; record the size. Any difference: STOP.
3. Load DENSE alone. Count: EXPECT 23. `m0b`: raw marks, EXPECT byte-equal to m0.

**R2.2b Key the company's GST registration, only if R2.1 found none.** This is a **company master write on a synthetic book**, allowed by D67 on 6 Dec. It is made after the backup and before any other master, and the R2.7 restore undoes it; the restore check is unchanged. No Bridge server runs.

The fields:
- state **Rajasthan**;
- registration type **Regular**;
- GSTIN/UIN **`08ZZZZZ0000Z1ZQ`**;
- applicable from **1-4-2025**, the first day of the books, so it is in force on every date this row and G use;
- every other field as Tally fills it.

Tally's screen for this depends on the release. From TallyPrime 3.0 a registration is its own master (Create, then GST Registration), and the company's GST settings sit under F11. Write down the menu path and the keys used. If Tally offers none of the fields named, stop before saving and ask. Screenshot before saving. Save with Ctrl+A, and answer "Accept ?" Yes. Any other prompt: STOP, press nothing, ask, then R2.7. Then `mkc`: raw marks. EXPECT V 29,900 and M above 328.

**Why this GSTIN.** It is from the repo's synthetic family `08ZZZZZ0000Z<n>Z<check>`, and differs from both supplier GSTINs used in G (`08ZZZZZ0000Z3ZO`, `08ZZZZZ0000Z2ZP`). Bridge's own validator accepts it: `gstin_valid` in `src-tauri/src/agent_import_invoice.rs`, the public mod-36 scheme. It is the constant `GSTIN_RJ` that the test `gstin_check_digit_is_the_published_scheme` (`agent_import_invoice_tests.rs`) asserts valid. That test was run at 8aab0c8c3 and passed.

**The check character, computed as `gstin_valid` computes it.**
- Alphabet `0-9A-Z` gives the values 0 to 35.
- Each of the first 14 characters is weighted 1 at even positions and 2 at odd positions (from 0). Each product p adds p/36 + p%36.

| pos | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| char | 0 | 8 | Z | Z | Z | Z | Z | 0 | 0 | 0 | 0 | Z | 1 | Z |
| value x weight | 0x1 | 8x2 | 35x1 | 35x2 | 35x1 | 35x2 | 35x1 | 0x2 | 0x1 | 0x2 | 0x1 | 35x2 | 1x1 | 35x2 |
| p/36 + p%36 | 0 | 16 | 35 | 35 | 35 | 35 | 35 | 0 | 0 | 0 | 0 | 35 | 1 | 35 |

The sum is 262, and 262 mod 36 = 10. The check value is (36 - 10) mod 36 = 26, which is `Q`, the 15th character. The format rules also hold:
- two digits, five capitals, four digits, one capital;
- position 12 is not `0`;
- position 13 is `Z`.

The state code 08 is Rajasthan.

The mapping from each wrong setting to its refusal in R2.3b also covers this master: a registration Tally stores otherwise is refused at the build with an `invoice_company_registration_*` code (for example `_not_regular`, `_not_yet_in_force` or `_inconsistent`). It gets the same one correction.

**R2.3 Key the masters on Tally's screen, with no Bridge server running.** With R2.2b, these are the row's only master writes. Wording for the voucher type is row 2162-KC's step 7; the ledgers follow P3's table. For each master:
- set only the fields named and leave every other field as Tally fills it;
- screenshot the screen before saving, and write down every field it shows with its value;
- save with Ctrl+A, answering "Accept ?" Yes (the master's own accept);
- any other prompt: STOP, press nothing, and ask;
- if Tally does not offer a named field, stop before saving and ask.

| master | settings |
|---|---|
| Voucher type `BRIDGE Sales Manual` | Create, then Voucher Type. Select type of voucher `Sales`; Method of Voucher Numbering `Manual`; Prevent creating duplicate Voucher Nos. `Yes` |
| Ledger `BRIDGE CGST 2.5%` | Duties & Taxes; type of duty/tax GST; tax type Central Tax (CGST) |
| Ledger `BRIDGE SGST 2.5%` | Duties & Taxes; type of duty/tax GST; tax type State Tax (SGST/UTGST) |
| Ledger `BRIDGE Sales Svc 5%` | Sales Accounts; GST applicable; HSN/SAC details on the ledger: SAC `998313`, description `Lab service`; GST rate details on the ledger: taxable, IGST 5% (Tally fills CGST and SGST 2.5%); type of supply Services |
| Ledger `BRIDGE Walk-in` | Sundry Debtors; Maintain balances bill-by-bill **No**; state Rajasthan; registration type Unregistered/Consumer; no GSTIN |

Then `mk1`: raw marks. EXPECT V 29,900 and M above 328 (record it).

**R2.3b Read the keyed masters back before any build** (session `s1b`, posting off, `data-r2`). P3's keyed table never met a build: it was refused at the voucher-mark gate first. So the masters are checked here, as 2162-KC step 7 checked its type (`s7r`). Calls:
- `masters` kind `voucher_types`;
- `ledger_masters` `fields` `compliance` for `Sales Accounts`, `Sundry Debtors` and `Duties & Taxes` (`group_scope` `ancestry`).

EXPECT:
- `BRIDGE Sales Manual` present, of the Sales class, its one series' `series_numbering` Manual with duplicates prevented (725-D1 read `Sales` as `automatic` and `not_prevented`);
- `BRIDGE Sales Svc 5%` under Sales Accounts;
- `BRIDGE CGST 2.5%` and `BRIDGE SGST 2.5%` under Duties & Taxes, each with its `gst_duty_head` (Central Tax and State Tax);
- `BRIDGE Walk-in` under Sundry Debtors, not bill-wise, no GSTIN, Unregistered.

Where a field's value is not in the answer, record that it is absent; never infer it.

**A mis-keyed master gets one correction.** A field that reads otherwise than the table gets one correction on Tally's screen (Alter, the same field only, Ctrl+A), with no Bridge server running. Then read again. A second miss: STOP, and go to R2.7. Each wrong setting, and the refusal the build would give for it:

| master, wrong setting | the build's refusal |
|---|---|
| type numbered automatic, or duplicates not prevented | `invoice_voucher_type_numbering_not_manual`, or its duplicates code |
| `BRIDGE Walk-in` bill-wise | `invoice_party_bill_wise_not_supported` |
| `BRIDGE Sales Svc 5%` with no SAC | `invoice_sales_ledger_hsn_unresolved` |
| a tax ledger with no GST duty head, or the wrong one | a classification refusal of the build (its code is recorded as given) |
| the company registration keyed at R2.2b stored otherwise (type, state, date, GSTIN) | an `invoice_company_registration_*` code |

The same correction rule applies if the build at R2.4 refuses with one of these codes: end the session, correct once, read back, and build once more.

**R2.4 Build** (session `s2`, `BRIDGE_AGENT_ENABLE_WRITES=true`, `data-r2`, the B0 exe). One `build_import_xml` call:

```json
{"company_guid": "d45bc1b0-e5e3-4261-b3b2-cce3915f42d3",
 "vouchers": [{
   "bridge_txn_id": "lab-1206-r2-si1",
   "date": "20260331",
   "voucher_type": "Sales",
   "voucher_number": "BR/25-26/0001",
   "narration": "Lab row R2 sales invoice on a dense book",
   "invoice": {"voucher_type_name": "BRIDGE Sales Manual", "place_of_supply": "Rajasthan"},
   "entries": [
     {"ledger": "BRIDGE Walk-in", "amount": "105.00", "side": "Dr"},
     {"ledger": "BRIDGE Sales Svc 5%", "amount": "100.00", "side": "Cr"},
     {"ledger": "BRIDGE CGST 2.5%", "amount": "2.50", "side": "Cr"},
     {"ledger": "BRIDGE SGST 2.5%", "amount": "2.50", "side": "Cr"}]}]}
```

EXPECT:
- a batch id;
- `voucher_count` 1, total debit and total credit 105;
- no refusal, and in particular no `invoice_book_too_many_vouchers` (the cap moved);
- the file sha256.

The build reads the marks, the ledger listing and rates, the voucher types, a Sales-class number read for each of the 12 months of FY 2025-26, the company's registration and the HSN reads. S7 measured each month's number read at 0.5 to 3.1 s and about 7 MB, so the call is estimated at 15 to 60 s (not predicted).

Record: the seconds; the answer whole; `observed_profile`; `verification_preflight`; the warnings.

**R2.5 Post.** In the same session:
1. `post_import` with the company GUID and the batch id. The approval window opens. Read its whole text from the helper's log, or else from its capture. Compare it with the build:
   - the Sales invoice, number BR/25-26/0001;
   - type `BRIDGE Sales Manual`, date 31-Mar-2026;
   - party `BRIDGE Walk-in`;
   - the four lines and the totals;
   - the batch id;
   - the company DENSE and its GUID.

   Equal: click Yes. Not equal, or not readable: click No, record, end the session, and go to R2.8. Record when the window was seen and when Yes was clicked. EXPECT the call to answer `approval.state` `pending` or `approved`. P1's first call answered `approved`; P2's and 725-D1's answered `pending`.
2. `post_import` again, same arguments, **while the answer is `pending` or `approved`**. 725-D1 took three calls: `pending`, then `approved`, then the post. Rules for repeating:
   - at most four `post_import` calls in all;
   - never once an answer has `attempt_recorded` true, or `dispatch` other than `not_dispatched`;
   - once the post is dispatched, the next call is `verify_import` and never `post_import`.

   EXPECT the answer that posts to read:
   - `posted_verified`;
   - created 1; altered, deleted, errors and exceptions 0;
   - voucher mark 29,900 to 29,901;
   - post location target only.

   Record the seconds, the answer whole, and the import request and answer hashes it carries. This call repeats the number reads, sends the import, and reads the voucher back over the year twice. Not predicted.
3. `verify_import` with the batch id. EXPECT `posted_verified` 1. Record the seconds and the answer.

End the session. EXPECT exit code 0.

**R2.6 After.** `m2`: raw marks. EXPECT V 29,901 and M as at mk1. On Tally's screen (Display, Day Book for 31-Mar-2026), confirm one Sales voucher BR/25-26/0001 in `BRIDGE Sales Manual`, 105.00. Screenshot, then Esc to the Gateway; no key that alters.

**R2.7 Restore** (P3's step 5).
1. Shut DENSE. Count, then put the folder back from `bk-r2`.
2. Any file the copy does not hold goes to the Recycle Bin; list it by name.
3. Hash every file. EXPECT 20 files, every one equal to `bk-r2`.
4. Load DENSE alone. Count: EXPECT 23.
5. `mend`: raw marks. EXPECT **byte-equal to m0** (3,406 B, `fcc9086d…`: V 29,900, M 328). Not equal: STOP, keep everything, and report.
6. Shut DENSE. Tally at Select Company with no company loaded. One tally.exe on the port.

**R2.8 If the row stops after any write** (R2.2b or later): go straight to R2.7. The restore is never skipped.

### Expected refusals (the only ones that are not a stop)
- At R2.4: an `invoice_company_registration_*` code. Record it, make the one correction of R2.3b to the R2.2b master, and build once more. A second such refusal: take no further call, and restore. `invoice_company_gst_off` here is a stop, since R2.1 saw GST on.
- `invoice_sales_ledger_hsn_source_not_measured`: the SAC as keyed is a shape the build has not measured. Record it and the ledger's screen, take no further call, restore. It is a finding, not a fault in the lab.

Any other refusal at R2.4, R2.5 or verify is a stop.

### Stop rules
- **Any Tally dialog or prompt** other than a keyed master's own "Accept ?": press no key, screenshot, report.
- **Any send over 30 s.** The brief's rule is per request to Tally. The client log times only whole tool calls: P1's and P2's calls ran 40 to 58 s on a small book with no fault, and an answer's `evidence.duration_ms` is the call's total (34,386 on P1's first `post_import`, which sent nothing). So neither is used for this rule.

  What stands for it instead: Bridge's transport ends a request at 20 s. That is `DEFAULT_REQUEST_TIMEOUT`, the default of `TransportPolicy`, and `tally/connection.rs` builds its transport with `TransportPolicy::default()`, the one construction found outside tests. That it covers every read on these paths is not traced call by call. Measured live only for the import POST (725-D1: Bridge left at 19.985 s). A send that slow therefore shows as one of:
  - `import_dispatch_outcome_unknown` or `invoice_readback_failed` at the post;
  - `supplier_bills_month_too_slow`;
  - a read failure code at the build.

  Any of these is the stop. Do not call `post_import` again. Call `verify_import` once with the same batch (725-D1's path), record it, then restore.

  Observing each send directly needs 725-D1's capture relay (`lab/725-dense-200`, `relay.py`) in front of Tally. This sheet does not use it: the number reads alone would put about 7 MB a month through it at every build and post. A tool call over 10 minutes by the client log: press nothing, kill nothing, screenshot, ask.
- **Any refusal the sheet does not predict.**
- Education mode, a licence or renewal dialog, the book missing or another GUID.
- A restore whose `mend` is not byte-equal to m0, or whose folder is not 20 hash-equal files.

### Record (RESULTS.md, one line per call first)
- For each call:
  - label, tool, seconds (from the client log);
  - `isError`, the code or state;
  - bytes and sha256 of the saved answer.
- For the row:
  - B0's exe sha256;
  - the company registration as shown;
  - the masters keyed, with their screens listed;
  - m0, mk1, m2, mend (V, M, sha256);
  - the folder counts and the backup hashes;
  - the window's text as read, and its seen and Yes times;
  - the post counters and voucher marks;
  - the verify;
  - the restore.

Answers carrying the company number are redacted by the client, or kept local by name, size and sha256. Every stop is recorded with its figure.

### What this row does not measure
- A Sales invoice to a registered customer, an item invoice, a note.
- A dated-today invoice: Tally's date is 31-Mar-2026.
- A cold post.
- Any book other than DENSE, any release other than 7.2 Silver.
- The desktop app choosing the tools (the client calls them directly).

---

## Master writes, all rows
- **B0, I:** none.
- **R2** (DENSE, undone by the R2.7 restore):
  - voucher type `BRIDGE Sales Manual`;
  - ledgers `BRIDGE CGST 2.5%`, `BRIDGE SGST 2.5%`, `BRIDGE Sales Svc 5%` and `BRIDGE Walk-in`;
  - one Sales voucher posted through Bridge.

  Only if R2.1 finds none: the company's GST registration (Rajasthan, Regular, `08ZZZZZ0000Z1ZQ`, from 1-4-2025). This is a company master write on a synthetic book, allowed by D67 on 6 Dec, and the restore undoes it.
- **G:** see `sheet-g.md`.

## Push
Evidence goes to a new lab branch `lab/2026-12-06-cap-raise-rows`: folders `b0/`, `i/`, `r2/`, `g/`, each with RESULTS.md, answers, client logs, the exe sha256 and `SHA256.txt`. Send its sha to the run coordinator before any push; push only after D67's yes for that sha. Never push to `lab/2026-12-06-cap-raise-build`, which holds the source commit only.
