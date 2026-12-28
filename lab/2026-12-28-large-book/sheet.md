# LB. One Sales invoice posted through Bridge on a book past 30,000 vouchers

**Question.** With the voucher-mark limit at 35,000 instead of 30,000, does one GST Sales invoice build, pass the approval window, post `posted_verified` and verify on BRIDGE LARGE LAB (voucher mark 30,168 when last read)? How long does each call take?

This repeats row R2 of 6 December (BRIDGE CORPUS DENSE, mark 29,900; `lab/2026-12-06-cap-raise-rows`, `r2/RESULTS.md`) on a larger book, with the corrections that row taught. **No Bridge call has posted on a book past 29,900, so every time past that is unknown.**

Every EXPECT below was read from the code at the two commits in LB.0, not from R2's answers. Where only R2 measured a thing, the line says so.

## Rules
- Synthetic lab book only: BRIDGE LARGE LAB. No client book. Never REGISTER LAB.
- A licence, renewal or activation dialog in Tally is a STOP: report it, do not click it.
- **On a voucher screen leave with Ctrl+Q, never Escape.**
- End no process on the lab PC. Close an app only by its own Quit. An idle desktop connector server that this row does not call is recorded by name and left alone.
- One Bridge process of this row at a time. Send raw marks only while none of this row's Bridge processes runs, and nothing else calls Tally during the row. Key masters with no Bridge process of this row running.
- No screen-tool screenshot while an ungranted exe runs: it can minimise the approval window. Launch the exe from a path already granted, or read the window's whole text before any screenshot.
- Every answer goes to a file and is read from the file. Count structure, never substrings. A failed call is never recorded as "nothing found".
- Nothing with an absolute path, a username, a company number or a real party's GSTIN goes in a committed file. The client redacts the company number, or the file stays on the lab PC by name, size and sha256.
- No AI trailer in lab commits.
- The backup comes before the first write. The restore is never skipped after one.

## LB.0 Two builds from source
Both builds use one worktree and one `CARGO_TARGET_DIR`, so the second recompiles little. They differ in one number.

1. `git fetch origin lab/2026-12-28-cap-raise-build`. Add a worktree of its own at that branch. EXPECT HEAD `97c0fe1db71f8df0efdeabea4f7a71e75d5304f7`. EXPECT `git diff --stat d76ee37b3381eddc551c93ce888035bf44c9d64b HEAD` to show one file, 1 insertion, 1 deletion (`INVOICE_MAX_VOUCHER_MARK` 30,000 to 35,000). Anything else: STOP.
2. **Stock build.** Check out `d76ee37b3381eddc551c93ce888035bf44c9d64b` (detached). In PowerShell set `$env:RUSTFLAGS="-C target-feature=+crt-static"`, then run `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --bin bridge_mcp`. Record the exit code and wall time. Copy the exe to `b0-stock/`.
3. **Raised build.** Check out `97c0fe1db71f8df0efdeabea4f7a71e75d5304f7`. Same command and flags. Copy the exe to `b0-raised/`.
4. For each exe: `node scripts/check-no-test-seam.mjs <exe>` and `node scripts/check-static-runtime.mjs <exe>`. EXPECT exit 0 from all four. Otherwise STOP.
5. Record each exe in its folder's `exe-SHA256.txt`: `<sha256>  bridge_mcp.exe (<bytes> bytes, built from <commit>)`. EXPECT two different sha256s. **Both report version 0.9.0, so the sha256 is the only way to tell them apart.** Check it before every session.

On a Mac, `--lib` at `97c0fe1db` gave 5,819 passed, 5 failed, 9 ignored. The five are the tests that hold the limit at 30,000.

**Launch environment for every session**, as in R2: `BRIDGE_TERMS_ACCEPTED=true`, `BRIDGE_TALLY_HOST=127.0.0.1`, `BRIDGE_TALLY_PORT=<port from LB.1>` (unset means 9000), `BRIDGE_AGENT_DATA_DIR=<this session's own new empty folder>` (unset means the machine's default folder). `BRIDGE_AGENT_ENABLE_WRITES=true` only where a step says so. The stdio client and `box.ps1` are the lab PC's own copies used in R2; record the sha256 of each.

**`ledger_masters` answers come in pages.** Read on with `offset` and `snapshot_id` until the rows read equal the total. A name is missing only when every page has been read.

## LB.1 Before anything
- Kit: check `kit/SHA256.txt`. `M-marks.xml` is the request of 6 December with only the company name changed. `timed.py` is unchanged.
- One tally.exe. Record its port (last known 9001), Tally's release (last known 7.2 Silver, licensed), Tally's current date and the PC's date. EXPECT the PC's date on or after 1-Dec-2026: Bridge refuses a voucher dated after the PC's own date (`voucher_date_outside_company_extent`). Earlier, or Education mode: STOP.
- Load BRIDGE LARGE LAB alone. EXPECT GUID `2ba6df28-d1e3-4e81-b6d2-eb50f0a693ab`, books from 1-Apr-2026. Another GUID, or the book missing: STOP.
- Record the count of files in its data folder while loaded (`n-loaded`).

## LB.2 Read only
1. `m0`: `python -I timed.py http://localhost:<port> m0 M-marks.xml`. Record V, M, bytes, sha256.
   - **GATE: V above 30,000 and at most 34,990.** 30,168 and M 211 were read on 5 November; other values inside the gate are not a stop. Outside it: STOP, since the row would prove nothing.
   - Every later comparison is with **this** m0.
2. LOOK ONLY: F11 (is GST on?) and the list of GST registrations. Record each registration's state, type, GSTIN and effective date. Also record the company's HSN/SAC settings as the screen shows them: classification on or off, which master comes first, the minimum code length, and the date they apply from. The build reads all of these and ignores any row dated after the invoice. Then open the Day Book with its period set to 1-Dec-2026 only and record how many vouchers that day holds (the read-back's load depends on it). Leave every screen without saving, with Ctrl+Q. Then `m0c`, EXPECT byte-equal to m0. Which case is it?
   - **A.** One registration, Rajasthan, Regular, a GSTIN, in force on 1-Dec-2026. Skip LB.4.
   - **B.** GST on, and either no registration, or one with state Not Applicable and no GSTIN (what DENSE had). Do LB.4.
   - **C.** GST off. Do LB.4, turning GST on first.
   - **D.** Anything else: another state or type, a GSTIN that is not Rajasthan's, or two or more registrations. STOP and ask. Nothing is written, so no restore.
3. Session `s1`, stock exe, posting off, new empty data folder `data-s1`:
   - `list_companies`;
   - `masters`, kind `voucher_types`;
   - `ledger_masters` with `fields` `compliance`, `group_scope` `ancestry`, for `Sales Accounts`, `Sundry Debtors` and `Duties & Taxes`.

   Record seconds and totals. EXPECT none of the five names in LB.5. A name already there: STOP and ask.

## LB.3 Backup
A whole-folder copy, not Tally's own Backup.
1. Shut the company with Shut Company. Count its folder (`n-shut`).
2. Copy the folder whole to a new empty folder. Hash every file on both sides. EXPECT the same names, count, total bytes and hashes. Any difference: STOP.
3. Load the company alone. EXPECT `n-loaded` files. `m0b`: EXPECT byte-equal to m0.

## LB.4 The company's GST registration (cases B and C only)
A company master write on a synthetic book, undone by LB.10.

Set state **Rajasthan**, registration type **Regular**, GSTIN/UIN **`08ZZZZZ0000Z1ZQ`** (synthetic; `gstin_valid` accepts it), effective from **1-4-2026**. Leave every other field as Tally fills it, and write each one down. In case C, first set Enable Goods and Services Tax to Yes in F11, and change no other F11 setting.

Screenshot before saving. Save with Ctrl+A. On DENSE, Tally asked "Effective Date for revised GST details", saved with no further prompt and renamed the master "Rajasthan Registration". Any other prompt, a named field missing, or a state Tally will not accept: press nothing, ask, then LB.10.

`mkc`: EXPECT V equal to m0's and M above it. A changed V: STOP, then LB.10.

## LB.5 Five masters, keyed on Tally's screen
Set the fields named and leave the rest as Tally fills them. **At any "Effective Date" or "Applicable from" prompt, here or in a correction, enter 1-4-2026 and write down the date Tally offered.** Bridge ignores GST and HSN details dated after the invoice (1-Dec-2026), and Tally's own date on this book is later than that. On DENSE the rows were dated from the start of the books. Screenshot each before saving. Save with Ctrl+A. Any prompt not named here: press nothing, ask, then LB.10. (On DENSE there was no "Accept ?". Leaving the blank form that follows a save asked "Quit ?": answer Yes.)

| master | settings |
|---|---|
| Voucher type `BRIDGE Sales Manual` | Type of voucher Sales; numbering Manual; Prevent creating duplicate Voucher Nos. Yes |
| Ledger `BRIDGE CGST 2.5%` | Duties & Taxes; type GST; tax type CGST; **Percentage of calculation 2.5; Rounding method Not Applicable**; no GST rate of its own |
| Ledger `BRIDGE SGST 2.5%` | Duties & Taxes; type GST; tax type SGST/UTGST; **Percentage of calculation 2.5; Rounding method Not Applicable**; no GST rate of its own |
| Ledger `BRIDGE Sales Svc 5%` | Sales Accounts; GST applicable; SAC `998313`, description `Lab service`, on the ledger; rate details on the ledger: Taxable, **GST rate 5** (IGST 5, CGST and SGST 2.5); type of supply Services |
| Ledger `BRIDGE Walk-in` | Sundry Debtors; bill-by-bill **No**; state Rajasthan; Unregistered/Consumer; no GSTIN |

**The three rate fields are where R2 went wrong.** Its first run left Percentage of calculation at 0 and was refused `invoice_tax_ledger_rate_mismatch`. Its second stopped because a bold 5 read as a 6 in a small zoom. Look at the rate fields at full resolution. LB.6 settles the sales ledger's rates. The two percentages and rounding methods are in no answer, so the full-resolution screen is their only record. Tally fills Rounding method blank: choose Not Applicable. (R2: no rounding-limit field shows after that.)

`mk1`: EXPECT V equal to m0's, M above mkc's (above m0's in case A).

## LB.6 Read the masters back
Session `s1b`, stock exe, posting off, new empty `data-s1b`:
- `masters`, kind `voucher_types`. EXPECT `BRIDGE Sales Manual`: Sales class, manual numbering, duplicates prevented.
- `ledger_masters`, `group` `Sales Accounts`, `group_scope` `ancestry`, `fields` `compliance`, `include_gst_details` true. EXPECT `BRIDGE Sales Svc 5%`: IGST 5, CGST 2.50, SGST/UTGST 2.50. Without `include_gst_details` no rate is returned. EXPECT `applicable_from` 20260401; any date after 20261201 is a wrong field. The SAC and type of supply are never in this answer: take them from the full-resolution screen.
- The same for `Duties & Taxes`. EXPECT both tax ledgers, one CGST head, one SGST/UTGST head. Neither the percentage nor the rounding is in this answer (R2).
- The same for `Sundry Debtors`. EXPECT `BRIDGE Walk-in`, Unregistered, no GSTIN. The bill-wise flag is not in the answer: take it from the screen.

A wrong field gets one correction on screen, with the session ended, and one more read. Wrong again: LB.10. Record an absent value as absent.

**After any correction on screen, here or after LB.8 step 1**, take new marks (`mk2`, then `mk3`): EXPECT V equal to m0's and M above the last. **The baseline** below means the newest of mk1, mk2 and mk3.

## LB.7 Control: the stock build must refuse
Session `s2-stock`, **stock exe**, `BRIDGE_AGENT_ENABLE_WRITES=true`, new empty `data-stock`. One call: `kit/build-si.json`.

EXPECT `isError` false, `state` `refused`, `reason` `invoice_not_admitted`, one entry in `refusals` with `code` `invoice_book_too_many_vouchers` and the mark (m0's V) in its detail, and no batch id. (Its advice text says "30,000 or less" in both builds; that text was not changed.) Never call `post_import` in this session.
- A batch id instead: STOP, then LB.10. The limit is not what this row thinks it is.
- Another refusal: STOP, then LB.10.

End the session. `mctl`: EXPECT byte-equal to the baseline.

## LB.8 Build and post with the raised build
Session `s2`, **raised exe**, `BRIDGE_AGENT_ENABLE_WRITES=true`, new empty `data-lb`.

1. **Build:** the same `kit/build-si.json`. EXPECT a batch id, `voucher_count` 1, total debit and credit 105. (R2: 44 s.) Record the whole answer.
2. **`post_import`** with the company GUID and batch id. The approval window opens; `box.ps1` reads its whole text. Compare: Sales invoice BR/26-27/0001, `BRIDGE Sales Manual`, 1-Dec-2026, `BRIDGE Walk-in`, the four lines and totals, the batch id, BRIDGE LARGE LAB and its GUID. Equal: Yes. Not equal or not readable: No, then LB.10. Record when it was seen and when Yes was clicked.
3. **`post_import` again**, same arguments, only while the answer's `approval.state` is `pending` or `approved`, `attempt_recorded` is not true and `dispatch.state` is `not_dispatched`. At most four calls in all. EXPECT the one that posts: `dispatch.state` `posted_verified`; created 1; altered, deleted, errors, exceptions 0; mark V to V+1. (R2: 49 s, then 145 s.)
4. **`verify_import`** with the company GUID and batch id. EXPECT `counts.posted_verified` 1. (R2: 40 s.)

End the session.

**Do not call `gst_status` or `gst_uncertain_vouchers`.** This row does not test them, and `gst_status` stops at a mark of 25,000.

## LB.9 After
`m2`: EXPECT V equal to m0's plus 1, and M equal to the baseline's. On screen, Day Book with its period set to 1-Dec-2026 only: one Sales voucher BR/26-27/0001, 105.00. EXPECT one voucher more than LB.2 counted. Screenshot, then Ctrl+Q. Open nothing for alteration.

## LB.10 Restore (always, after any write)
1. End this row's Bridge session. Shut the company. Count the folder.
2. Put the folder back from the copy. A file the copy does not hold goes to the Recycle Bin; list it by name.
3. Hash every file. EXPECT every one equal to the copy, and `n-shut` files.
4. Load the company alone. EXPECT `n-loaded` files. `mend`: **EXPECT byte-equal to m0.** Not equal: STOP, keep everything, report.
5. Shut the company. Tally at Select Company. Keep the copy until the results are accepted.

## Refusals that are not a stop
At the raised build only (LB.8 step 1). End the session, make the one correction, read back, take new marks (LB.6), and build once more in a new session with a new empty data folder. A second refusal: LB.10.

| code | wrong master |
|---|---|
| `invoice_company_registration_*` | the registration (LB.4) |
| `invoice_voucher_type_numbering_not_manual` | the voucher type |
| `invoice_party_bill_wise_not_supported` | `BRIDGE Walk-in` |
| `invoice_sales_ledger_hsn_unresolved` | the SAC on `BRIDGE Sales Svc 5%` |
| `invoice_tax_ledger_rate_mismatch` | the percentage on a tax ledger |
| `invoice_tax_ledger_rounding_unsupported` | the rounding method on a tax ledger |
| `invoice_tax_ledger_gst_rate_unmeasured` | a GST rate of its own on a tax ledger |

`invoice_sales_ledger_hsn_source_not_measured` is a finding about the company's or the ledger's HSN settings, recorded in LB.2: no further call, LB.10. If one correction was already spent in LB.6 on the same master, there is no second.

## Stop rules
- **A send that Tally answers too slowly.** Bridge ends one request to Tally at 20 seconds. At the post it shows as the error code `import_dispatch_outcome_unknown`, or as `invoice_readback_failed` among the differences of an answer that is not `posted_verified`. At the build it shows as a read-failure code. At the post: **never call `post_import` again**; call `verify_import` once with the same company GUID and batch, record it, then LB.10. At the build: record it, then LB.10. This is a result of the row, not a fault in the lab.
- `post_queue_read_failed` with cause `request_deadline_exceeded`: a read before the send was too slow and nothing was sent. Record it, take marks (EXPECT the baseline), no further call, LB.10. Also a result.
- `invoice_book_too_many_vouchers` or `invoice_readback_book_too_large` from the raised build: STOP, then LB.10.
- A tool call over 10 minutes: press nothing, end nothing, screenshot, ask.
- Any refusal, Tally prompt or changed V not predicted above.

After a stop with a write made, LB.10 still runs, unless Tally shows a dialog: then ask first.

## Record (`RESULTS.md`, first line: did the raised build post `posted_verified`, yes or no)
- Each call: label, tool, seconds from the client log, `isError`, code or state, bytes and sha256 of the saved answer.
- Both exe sha256s; the registration case and fields; the masters and their screens; every mark (m0, m0c, m0b, mkc, mk1, any mk2 or mk3, mctl, m2, mend) with V, M and sha256; folder counts and hashes; the window's text and its two times; the post counters; the verify; the restore.
- Every departure from this sheet, and why.

## What this row does not show
- **A heavy month of sales.** Almost every voucher in this book is a Journal, so the number reads for Sales carry few rows. DENSE covers that at 29,900.
- A Purchase, a note, a registered customer, an item invoice, a second book, or a release other than the one recorded.
- That 35,000 itself is safe: the row proves one mark, near 30,170.

## Push
Evidence goes on a new branch `lab/2026-12-28-large-book-rows`, folder `lab/2026-12-28-large-book-rows/`, with `RESULTS.md`, answers, client logs, the two `exe-SHA256.txt` and `SHA256.txt`. Send its commit to the run coordinator and push only after a yes for that commit. Never push to the build branch or to this sheet's branch.
