# Why time the read-back, and what each result would mean

Written 5 Dec 2026 against master a0d2940e. Every statement about timings below is a reading rule for results not yet measured; confidence of every outcome: unverified until the row runs.

## What the cap guards

Every Sales invoice, note and Purchase build and post is refused when the company's voucher mark is above 25,000 (`INVOICE_MAX_VOUCHER_MARK`, `src-tauri/src/agent_import_invoice.rs:521`, marked PROVISIONAL in its own comment). The read-back makes the same check first and answers `invoice_readback_book_too_large` above it (`agent_import_invoice.rs:2567`).

After a post, Bridge reads the voucher back with `render_invoice_readback_request` (`agent_import_invoice_wire.rs:804`) over the whole financial year of the invoice date (`financial_year_window`, `agent_import_invoice.rs:2845`), filtered on number and voucher type GUID. The read goes through `post_read` to `fetch_admitted_agent_read` (`tally/runtime.rs:227`), which sends it **twice back to back** (`fetch_native_report_paired_with_evidence`) between two identity reads. The transport's default per-request timeout is 20 s (`DEFAULT_REQUEST_TIMEOUT`, `crates/bridge-tally-transport/src/lib.rs:95`); that this path uses the default was not traced further than the runtime and is taken from the brief. If either send fails after a real post, the read-back answers `invoice_readback_failed` (`agent_import_invoice.rs:2589`). That the post is then recorded unverified and the company stop trips is the brief's statement; it was not traced here.

Measured so far on BRIDGE CORPUS DENSE (mark 29,900, all Sales, FY 2025-26, TallyPrime 7.2 Silver): every month of the number read under 3.1 s in S7. The read-back itself has never been sent to this book. Its retired predecessor, the number read for number `1` over the whole year (S6's `N1-year`), took 24.81 s once in S6. It was not a cold send: it came fifth in its sitting, after a day read and two April month reads of the same book (S6 `notes.txt`, step 6). The same answer over April alone took 1.27 s in S7 (byte-equal answer). The year-wide formula filter has so far been slow on this book even warm; whether the read-back, which adds a type term to the same date-and-number filter, follows the year figure or the month figure is the open question.

## The three requests

- **R3**, the number month read for April 2025: the cost already measured, sent again in the same sitting as a yardstick. The answer should be byte-equal to S7's c01a (6,792,322 B, sha256 `9262740a99747d24b5dca947cef3e5224160032a15e8ba7be3923a120a40aaa9`).
- **R1b**, the read-back over April 2025 only: the same builder with the month's first and last day passed in. No caller passes a month today; no new request shape is needed.
- **R1a**, the read-back as a post sends it: 1 Apr 2025 to 31 Mar 2026.

## Reading the results

A time below is curl's total for one send (`time_total` in timed.py's log). "Both sittings" means the first set and the set after the 2-minute pause. Since Bridge sends the read-back paired, the post pays two sends in a row; a pair is what each set sends.

1. **R1a at most about 10 s on every send, in both sittings.** The year-wide read-back fits the 20 s deadline on this book with a margin of about half. The cap can rise to the largest mark on which an invoice has been run clean end to end: this row alone does not raise it to 29,900. DENSE has not run an invoice post end to end, and its Sales type cannot take one as it stands (below). The code change that raises the cap cites this row and that end-to-end run.
2. **R1a over 20 s on any send, and R1b fast (about R3's figure or less).** The year is what costs. Narrow the read-back to the invoice's month: a code change (the caller passes the month holding the invoice date in place of `financial_year_window`), with its own lab row that sends the narrowed request on DENSE and on a mixed book before it ships. The cap stays at 25,000 until that row and an end-to-end post pass.
3. **R1a between about 10 s and 20 s.** It fits, but with too little margin for a book that grows or a slower PC: treat it as case 2 if R1b is fast, otherwise as case 4.
4. **R1b slow too (over about 10 s).** The read-back's filter costs on its own, whatever the window; narrowing the dates does not help. The cap stays where it is, and the read-back's shape (the voucher-type GUID term, per row) is the next thing to measure, one variable at a time.
5. **R1a or R1b answers with no row, or any row that is not voucher `1` (GUID ending `-00000001`), or the two are not byte-equal.** The timing is void: a filter that matched nothing is fast for the wrong reason. Stop; the type GUID or the rendered filter is wrong for this book.
6. **Any dialog, or any send over 30 s.** The row stops (sheet's stop rules). Report; nothing about the cap changes.

## What this row does not measure

- **A just-posted voucher.** Voucher `1` of 1 Apr 2025 is a proxy: the first voucher of the book, keyed long ago. Whether Tally answers a voucher made a moment earlier at the same speed is not measured.
- **A cold read-back.** The sheet sends R3 first in each set, so R1a is never the first scan of a sitting: its figure is one after other reads. How warm a post's read-back is, after the post's own reads and import, is not measured.
- **A post.** No import precedes the read. The cost of the post itself on a book of this size (725-D1: 23.2 s for a 200-Journal import, past the deadline) is a separate question.
- **Other books and PCs.** One book, one PC, one release.

## Why DENSE cannot run an invoice end to end as it stands

725-D1's `masters` read of the voucher types (4 Nov 2026, `lab/725-dense-200-answers`, `answers/003-s3-vchtypes.json`, master mark 328 then and in S7) shows the book's `Sales` type with series numbering `automatic` (`auto_retain`) and duplicates `not_prevented`. The build admits only a type whose one series is Manual with duplicates prevented (`agent_import_invoice_wire.rs`, the `match target.series` arm), so by a reading of that code it would refuse this type with `invoice_voucher_type_numbering_not_manual` (not sent). An end-to-end post on a book above 25,000 needs a type with a Manual series that prevents duplicates. On DENSE that is a master change, a write, which this row does not make.
