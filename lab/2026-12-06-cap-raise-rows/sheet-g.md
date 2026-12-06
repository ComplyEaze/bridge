# Lab row G, 2026-12-06: a GST Purchase on BRIDGE CORPUS DENSE, whose every month is too busy to read whole: does the supplier's-ledger read find a bill already booked?

Not for merge. Written 6 Dec 2026 against master b1d01e1c1. It runs with B0's build (`sheet.md`, B0: commit 8aab0c8c3 on `lab/2026-12-06-cap-raise-build`, the cap at 35,000), after row R2 has restored DENSE. This is a separate sheet from `sheet.md` because it keys five masters (six when the company has no GST registration) and one voucher on Tally's screen and posts through Bridge, with its own backup and restore. The rules of `sheet.md` ("Rules for every row") apply in full. Confidence of everything below until it runs: unverified.

## Question
PR 2735 (#628) reads a month of the supplier bill's financial year that its number read predicts too large to read whole only for the vouchers touching the supplier's ledger: the `outstandings` party-detail request (`src-tauri/src/agent_import_supplier_bills.rs`, module doc; `docs/changelog/unreleased/changed/628-busy-month-supplier-bills.md`). The PR could not measure it on a real Tally: the 25,000 cap refused every book with a busy month first. With the cap at 35,000:
1. Does the ledger-only read return the supplier's Purchase from a busy month, so that a second Purchase of the same bill is refused as possibly booked?
2. Does a clean bill pass, and post, with all twelve months read ledger-only?
3. How long does each call take?

## Why DENSE, and not another book
- **Every month of DENSE is past the bound.** The bound is `WINDOW_READ_BUDGET_BYTES` (`XML_RESPONSE_MAX_BYTES / 2` = 16 MiB) over `SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER` (16 KiB): 1,024 vouchers a month (`month_bound`). DENSE's months hold 2,296 to 2,542 vouchers each (2162-S7), so the build should predict all twelve months of FY 2025-26 over the bound and read every one by the supplier's ledger.
- **What else is known on DENSE:** its masters, its marks, and a restore by folder copy that came back hash-equal (P3); its number reads timed month by month (S7); its read-back timed (readback-timing).
- **Its Sales vouchers touch none of the ledgers keyed here,** so the supplier's ledger holds only this row's vouchers.
- **BRIDGE LARGE LAB** (voucher mark 30,168, M 211, Tally's date 31-Mar-2027) is the only other book past 25,000. Its month counts, its GST setup and its masters are not known to this sheet. No folder-copy restore of it is recorded in the lab branches this sheet read (852-C2 restored it with Tally's own Backup and Restore). It would need the same masters and an unknown number of others.

**The cost on DENSE:** five masters and one voucher keyed by hand, and one Purchase posted through Bridge. Every one is undone by the restore.

## Book, kit and client
As `sheet.md` R2:
- DENSE alone, GUID `d45bc1b0-e5e3-4261-b3b2-cce3915f42d3`, m0 EXPECT V 29,900, M 328, 3,406 B, sha256 `fcc9086d…`;
- 20 files shut, 23 loaded;
- the kit's `M-marks.xml` and `timed.py`;
- the lab's MCP stdio client with the B0 exe (sha256 checked at each launch);
- the window helper `box.ps1`;
- a new empty `BRIDGE_AGENT_DATA_DIR`, `data-g`, never used by any other release. Release 0.9.0 refuses a journal holding this row's Purchase (the changelog fragment's Downgrade).

**The supplier's name passes the read's name rule.** `BRIDGE Supplier RJ2` is ASCII letters, digits and single spaces, with no formula word, so `LedgerScopeName` admits it (`bridge-tally-protocol/src/ledger_scope.rs`). A name it refused would turn every month into `purchase_supplier_bills_not_checked`.

## Steps

**G0 Before anything.**
- Check the kit. One tally.exe; no other Bridge process; Claude Desktop quit, its config file's sha256 still equal to the copy row I put back.
- Load DENSE alone. Count: EXPECT 23.
- `m0`: raw marks, EXPECT as above. Another GUID, V or M: STOP. If R2's `mend` was not byte-equal to its m0, G does not start.
- LOOK ONLY at the company's GST registration (as `sheet.md` R2.1 step 2). Record the state, type and GSTIN.
  - **GST on, and no registration shown** (expected, if R2 keyed one: R2's restore took it away): G1b keys one after the backup.
  - **A registration in Rajasthan, type Regular:** skip G1b. If its GSTIN is `08ZZZZZ0000Z3ZO`, give the supplier `08ZZZZZ0000Z2ZP` below instead. The supplier's GSTIN must never equal the company's.
  - **A registration in another state, or of another type:** STOP and ask.
  - **GST off for the company:** STOP and ask.

**G1 Backup.**
1. Shut DENSE. Copy the folder whole into new empty `bk-g`. Hash both sides: EXPECT 20 files, all equal.
2. Load DENSE alone. `m0b`: EXPECT byte-equal to m0.

**G1b Key the company's GST registration, only if G0 found none.** This is a **company master write on a synthetic book**, allowed by D67 on 6 Dec. It is made after the backup and before any other master, and G9's restore undoes it; the restore check is unchanged. Do exactly what `sheet.md` R2.2b does:
- Rajasthan, Regular, GSTIN `08ZZZZZ0000Z1ZQ`, applicable from 1-4-2025;
- the same screen rules;
- then `mkc`, raw marks: EXPECT V 29,900, M above 328.

The GSTIN, with its check character computed as Bridge's `gstin_valid` computes it, is in R2.2b. It differs from both supplier GSTINs, so the supplier keeps `08ZZZZZ0000Z3ZO`.

**What each GSTIN's check character works out to, by `gstin_valid`'s scheme.** The first 13 characters are equal across the three, `08ZZZZZ0000Z` followed by `<n>Z`, so each position's term is as in R2.2b's table except position 12, which adds `n`:

| GSTIN | sum | sum mod 36 | (36 - mod) mod 36 | check character | role |
|---|---:|---:|---:|---|---|
| `08ZZZZZ0000Z1ZQ` | 262 | 10 | 26 | Q | the company, keyed if absent |
| `08ZZZZZ0000Z2ZP` | 263 | 11 | 25 | P | the supplier, if the company already holds Z3ZO |
| `08ZZZZZ0000Z3ZO` | 264 | 12 | 24 | O | the supplier |

Bridge's own tests assert all three valid with `gstin_valid`:
- `08ZZZZZ0000Z1ZQ` as `GSTIN_RJ` in `gstin_check_digit_is_the_published_scheme`;
- `08ZZZZZ0000Z3ZO` and `08ZZZZZ0000Z2ZP` in `a_customer_made_sez_on_screen_is_refused_from_the_date_of_its_new_entry`.

Both tests are in `agent_import_invoice_tests.rs`, and both passed at 8aab0c8c3.

**G2 Key the masters on Tally's screen** (no Bridge server running). P3's table, word for word, with an SAC added to the Purchase ledger so the build does not refuse `purchase_ledger_hsn_unresolved` (P3 never reached that check). The keying rules are `sheet.md` R2.3's:
- set only the fields named;
- screenshot before saving;
- Ctrl+A, and "Accept ?" Yes;
- any other prompt: STOP.

| master | settings |
|---|---|
| Voucher type `BRIDGE Purchase Manual` | type of voucher Purchase; Method of Voucher Numbering `Manual`; Prevent creating duplicate Voucher Nos. `Yes` |
| Ledger `BRIDGE CGST 2.5%` | Duties & Taxes; type of duty/tax GST; tax type Central Tax (CGST) |
| Ledger `BRIDGE SGST 2.5%` | Duties & Taxes; type of duty/tax GST; tax type State Tax (SGST/UTGST) |
| Ledger `BRIDGE Purchase Svc 5%` | Purchase Accounts; GST applicable; HSN/SAC on the ledger: SAC `998313`, description `Lab service`; taxable, IGST 5%; type of supply Services |
| Ledger `BRIDGE Supplier RJ2` | Sundry Creditors; Maintain balances bill-by-bill **No**; state Rajasthan; registration type Regular; GSTIN `08ZZZZZ0000Z3ZO` (or `08ZZZZZ0000Z2ZP`, G0) |

`mk1`: raw marks. EXPECT V 29,900; M above 328.

**G2b Read the keyed masters back** (session `s0`, posting off, `data-g`). Calls:
- `masters` kind `voucher_types`;
- `ledger_masters` `fields` `compliance` for `Purchase Accounts`, `Sundry Creditors` and `Duties & Taxes` (`group_scope` `ancestry`).

EXPECT:
- `BRIDGE Purchase Manual` of the Purchase class, its one series Manual with duplicates prevented;
- `BRIDGE Purchase Svc 5%` under Purchase Accounts;
- the two tax ledgers with their `gst_duty_head`;
- `BRIDGE Supplier RJ2` under Sundry Creditors: not bill-wise, Regular, the GSTIN keyed, state Rajasthan.

Where a field is not in the answer, record it absent. A field that reads otherwise gets one correction on screen, as in `sheet.md` R2.3b, then a re-read. A second miss: G9. The same rule holds if G3 or G4 is refused with one of these codes:

| master, wrong setting | the build's refusal |
|---|---|
| type not Manual, or duplicates not prevented | `invoice_voucher_type_numbering_not_manual`, or its duplicates code |
| supplier bill-wise | `purchase_supplier_bill_wise_not_supported` |
| supplier not Regular | `purchase_supplier_not_regular` |
| supplier unregistered | `purchase_supplier_unregistered` |
| supplier in another state | `purchase_supplier_other_state` |
| supplier holding the company's GSTIN | `purchase_supplier_gstin_is_company_own` |
| purchase ledger with no SAC | `purchase_ledger_hsn_unresolved` |
| the company registration keyed at G1b stored otherwise | an `invoice_company_registration_*` code, or its Purchase form |

**G3a Key the planted bill on Tally's screen** (no Bridge server). This is the copy G3 must find. It is keyed by hand, so Bridge's own import journal knows nothing of it: a refusal can come only from what Tally's answer holds. The form is 628-C0 step 5.
- One Purchase in `BRIDGE Purchase Manual`, Accounting Invoice mode:
  - Vch No. `PU/25-26/0101`, date **15-9-2025** (a busy month: September 2025 held 2,460 vouchers in S7);
  - Supplier Invoice No. `SB/2526/0101`, Date `12-9-2025`;
  - party `BRIDGE Supplier RJ2`;
  - `BRIDGE Purchase Svc 5%` 100.00, then `BRIDGE CGST 2.5%` 2.50 and `BRIDGE SGST 2.5%` 2.50;
  - total 105.00.
- The supplier is not bill-wise, so EXPECT no bill-wise screen.
- If Tally fills a tax amount by itself, record it, and accept only 2.50 and 2.50. Otherwise leave the voucher unsaved with Ctrl+Q after a screenshot, and go to G9.
- "'SB/2526/0101' has been used earlier!" or any other prompt: STOP, press nothing (the bill is new on this book), screenshot, go to G9.
- Screenshot before accepting.

`mk2`: raw marks. EXPECT V **29,901**; M as at mk1.

**G3 The planted duplicate must be refused** (session `s1`, `BRIDGE_AGENT_ENABLE_WRITES=true`, `data-g`). One `build_import_xml`:

```json
{"company_guid": "d45bc1b0-e5e3-4261-b3b2-cce3915f42d3",
 "vouchers": [{
   "bridge_txn_id": "lab-1206-g-dup",
   "date": "20260331",
   "voucher_type": "Purchase",
   "voucher_number": "PU/25-26/0102",
   "reference": "SB/2526/0101",
   "narration": "Lab row G the same supplier bill again",
   "invoice": {"voucher_type_name": "BRIDGE Purchase Manual", "place_of_supply": "Rajasthan", "supplier_bill_date": "20250912"},
   "entries": [
     {"ledger": "BRIDGE Purchase Svc 5%", "amount": "100.00", "side": "Dr"},
     {"ledger": "BRIDGE CGST 2.5%", "amount": "2.50", "side": "Dr"},
     {"ledger": "BRIDGE SGST 2.5%", "amount": "2.50", "side": "Dr"},
     {"ledger": "BRIDGE Supplier RJ2", "amount": "105.00", "side": "Cr"}]}]}
```

A new voucher number and transaction id, so the number check passes (P2 b2 shows a repeated number is refused first, as `purchase_number_already_used`).

EXPECT:
- **refused `purchase_supplier_bill_possibly_booked`**, the only refusal;
- detail naming `Purchase No. PU/25-26/0101 dated 20250915`;
- no batch id, and the imports folder unchanged (count it before and after).

Why "possibly", not "already": the supplier's-ledger read carries no `REFERENCEDATE`, so a bill found on `REFERENCE` is never more than possibly booked (module doc).

Record the seconds and the answer whole.
- **`purchase_supplier_bill_already_booked`:** STOP. The month was read whole, or the read carried a bill date, so the ledger-only path did not run as the code says.
- **`purchase_supplier_bills_not_checked`:** record the detail. It names the month and why (`supplier_bills_month_too_large` with the predicted count, a `ledger_scope_name_*` code, or `supplier_bills_month_too_slow`). STOP, then G9.
- **A build that passes (a batch id):** the read missed the planted copy. This is the row's main finding. Do not post it. Record the answer whole, end the session, and go to G9.

**G4 The clean bill must pass.** Same session. A different bill, built now that the supplier's ledger holds a voucher, so September is read with a row in it and not only empty answers. Its number and its value both differ from the plant's. `compare` (`bridge-tally-core/src/supplier_invoice.rs`) calls two bills possibly the same on a loose match of the number only with a second signal, the same invoice date or the same value. Here neither the number's loose forms nor the date nor the value is shared, so the plant compares `Different`:

```json
{"company_guid": "d45bc1b0-e5e3-4261-b3b2-cce3915f42d3",
 "vouchers": [{
   "bridge_txn_id": "lab-1206-g-clean",
   "date": "20260331",
   "voucher_type": "Purchase",
   "voucher_number": "PU/25-26/0001",
   "reference": "SB/2526/0777",
   "narration": "Lab row G clean supplier bill",
   "invoice": {"voucher_type_name": "BRIDGE Purchase Manual", "place_of_supply": "Rajasthan", "supplier_bill_date": "20260330"},
   "entries": [
     {"ledger": "BRIDGE Purchase Svc 5%", "amount": "200.00", "side": "Dr"},
     {"ledger": "BRIDGE CGST 2.5%", "amount": "5.00", "side": "Dr"},
     {"ledger": "BRIDGE SGST 2.5%", "amount": "5.00", "side": "Dr"},
     {"ledger": "BRIDGE Supplier RJ2", "amount": "210.00", "side": "Cr"}]}]}
```

EXPECT:
- a batch id; `voucher_count` 1; debit and credit 210;
- no refusal;
- `supplier_bill_ledger_only_months` listing **12 months**, 2025-04 to 2026-03, each by its first day, written as the answer writes it;
- a warning beginning "Supplier bill checked by the supplier's ledger only in some months." (`PURCHASE_SUPPLIER_LEDGER_ONLY_WARNING`, `agent_import.rs`);
- the saved file carrying REFERENCE `SB/2526/0777`, REFERENCEDATE `20260330`, and no bill allocation.

Record the seconds, the answer whole, and the file's sha256. The number reads were each 0.5 to 3.1 s in S7. The ledger reads are not measured.

Fewer than 12 months: record which months were read whole. Those months were predicted under 1,024 vouchers, which S7's counts contradict. STOP, then G9.

**G5 Post the clean bill.** Same session.
1. `post_import`. The window opens. Read its whole text and compare it with the build:
   - Purchase invoice PU/25-26/0001, type, date;
   - supplier and GSTIN;
   - "Bill allocation: none (supplier not bill-wise)";
   - the four lines and the totals;
   - the batch id;
   - supplier bill SB/2526/0777 dated 30-Mar-2026;
   - **the checked line beginning `12 mo. by supplier ledger only, may miss copies of this bill.`** (`purchase_checked_ledger_only_line`, `agent_import_post.rs`). It may be followed by " HSN/SAC: N to check."

   Equal: Yes. Otherwise: No, record, and go to G9. Record the seen and Yes times. EXPECT `pending` or `approved`.
2. `post_import` again **while the answer is `pending` or `approved`**: at most four calls in all, never once `attempt_recorded` is true or the post is dispatched (`sheet.md` R2.5). EXPECT the answer that posts to read:
   - `posted_verified`;
   - created 1; the other counters 0;
   - voucher mark 29,901 to 29,902;
   - `supplier_bill_ledger_only_months` with 12 entries again, as approved. A month that changed between approval and post is refused as a change (`supplier_ledger_months`); not expected here.

   Record the seconds and the answer whole. The call repeats the number and supplier reads, posts, and reads back over the year twice; not predicted.
3. `verify_import` with that batch. EXPECT `posted_verified` 1.

**G6 The posted bill, built again, must be refused.** Same session. G4's arguments with `bridge_txn_id` `lab-1206-g-clean-again` and `voucher_number` `PU/25-26/0002`.

EXPECT:
- refused `purchase_supplier_bill_possibly_booked`, detail `Purchase No. PU/25-26/0001 dated 20260331`;
- this time found in March 2026, a busy month, on a voucher Bridge itself posted;
- no batch id.

A refusal naming a missing control instead (the March answer did not show the Purchase this computer posted and verified: `purchase_number_control_missing` or the supplier-bill control) is a finding: the ledger read missed a Bridge-posted copy. Record it whole, STOP, then G9.

End the session. EXPECT exit code 0.

**G7 After.** `m2`: raw marks. EXPECT V 29,902 and M as at mk1. Day Book for 15-9-2025 and for 31-3-2026, display only: one Purchase each, PU/25-26/0101 and PU/25-26/0001. Screenshot each, then Esc to the Gateway.

**G9 Restore. Always, after any write from G1b on** (`sheet.md` R2.7, with `bk-g`):
1. Shut DENSE and put the folder back.
2. Any extra file goes to the Recycle Bin, listed.
3. EXPECT 20 files, all hash-equal to `bk-g`.
4. Load DENSE; count 23.
5. `mend`: EXPECT **byte-equal to m0**.
6. Shut. Tally at Select Company with nothing loaded.

## Stop rules
`sheet.md` R2's, and:
- **`purchase_supplier_bill_already_booked` at G3,** or any result at G3, G4 or G6 other than the EXPECT. Each is recorded whole first. A pass at G3 is the row's main finding: record it and do not post it.
- **Any Tally prompt while keying,** other than "Accept ?".
- **Any send over 30 s.** As in `sheet.md` R2's stop rules, and with the same limits: Bridge's transport gives up a request at 20 s, so such a send shows as a failed read, `supplier_bills_month_too_slow`, `import_dispatch_outcome_unknown` or `invoice_readback_failed`. `evidence.duration_ms` is a whole call's total and is not used. Then call `verify_import` once if a post was sent, record it, and restore.

## Expected refusals that are not a stop
Each is recorded whole. Then no further call is made, and the row goes to G9.
- G3's `purchase_supplier_bill_possibly_booked`, and G6's (the EXPECTs).
- At G4: an `invoice_company_registration_*` code, or its Purchase form, about the registration keyed at G1b. It gets the one correction of G2b, then one more build. A second such refusal: record it, then G9.
- `purchase_ledger_hsn_source_not_measured`: the SAC as keyed is a shape the build has not measured.

## Record
- RESULTS.md: one line per call first (label, tool, seconds from the client log, `isError`, the code or state, the answer's bytes and sha256).
- Then:
  - m0, mk1, mk2, m2, mend;
  - the folder counts and backup hashes;
  - every master and the planted voucher as keyed, with their screens listed;
  - G3's detail;
  - G4's ledger-only months and warning;
  - the window's text, with its checked line word for word, and the seen and Yes times;
  - the post counters and marks; the verify;
  - G6's detail;
  - the restore.
- Per call, `evidence.duration_ms` where the answer gives it.

## What this row does not measure
The changelog fragment lists the copies the narrower read can miss. None is planted here:
- a copy under another ledger tied to the supplier only by GSTIN;
- a copy under a second or renamed ledger;
- a bill number written another way.

Also not measured:
- a month the ledger read itself finds too large;
- whether the answer holds every voucher of the ledger (not controlled by the code; one voucher a month here);
- an inter-state or bill-wise supplier;
- another book or release.

## Master writes this row needs (all on DENSE, all undone by G9)
- Voucher type `BRIDGE Purchase Manual`.
- Ledgers `BRIDGE CGST 2.5%`, `BRIDGE SGST 2.5%`, `BRIDGE Purchase Svc 5%` and `BRIDGE Supplier RJ2`.
- One Purchase voucher keyed by hand (PU/25-26/0101, the plant).
- One Purchase posted through Bridge (PU/25-26/0001).
- Only if G0 finds none: the company's GST registration (Rajasthan, Regular, `08ZZZZZ0000Z1ZQ`, from 1-4-2025, G1b). This is a company master write on a synthetic book, allowed by D67 on 6 Dec.
