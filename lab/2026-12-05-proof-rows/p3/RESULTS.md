# Row P3 (dense-book Purchase build timing), lab run 2026-12-05

Build: the same as rows P1 and P2: master a0d2940efa3a0377ea016aca72cbf67c88f183ed, `bridge_mcp.exe` sha256 258917bfce04869142e63097846f3d44b8a75e0613f3bd5b514319c7c9940a8e (see `exe-SHA256.txt`), server bridge-tally 0.8.0. Driven over MCP stdio by the lab client script. Sessions s8 and s10 ran with posting off; s9 ran with `BRIDGE_AGENT_ENABLE_WRITES=true` because `build_import_xml` needs it. Nothing was posted.

Tally: TallyPrime 7.2 Silver. Book: synthetic BRIDGE CORPUS DENSE, GUID d45bc1b0-e5e3-4261-b3b2-cce3915f42d3, books from 2025-04-01, loaded alone, Tally's current date 2026-03-31. No screen-tool screenshot was taken while the server ran; every master below was keyed on Tally's own screen with no server running.

## Order of the row

1. With the book shut, its data folder was copied whole and both sides hashed: 20 files, 151994880 bytes, every file equal (12:19:14Z).
2. s8 (posting off), book loaded: the book's marks and masters read before any keying.
3. Masters keyed on Tally's screen (below). No voucher was entered.
4. s9 (writes on): one Purchase build.
5. Book shut. Its folder was put back from the copy (12:26:24Z); one file that the keying had added and the copy did not hold went to the Recycle Bin. After that, every one of the 20 files equalled the copy, and there were 20 files only.
6. s10 (posting off), book loaded again: marks and masters read again. Book shut; Tally left at Select Company with no company loaded.

## Masters keyed for the build (step 3, all undone in step 5)

| item | settings |
|---|---|
| Voucher type `BRIDGE Purchase Manual` | type of voucher Purchase; numbering Manual; prevent duplicate voucher numbers Yes |
| Ledger `BRIDGE CGST 2.5%` | Duties & Taxes; type of duty GST; tax type CGST |
| Ledger `BRIDGE SGST 2.5%` | Duties & Taxes; type of duty GST; tax type SGST/UTGST |
| Ledger `BRIDGE Purchase Svc 5%` | Purchase Accounts; GST applicable; taxable, 5%, services |
| Ledger `BRIDGE Supplier RJ2` | Sundry Creditors; bill-by-bill No; state Rajasthan; registration Regular; GSTIN 08ZZZZZ0000Z3ZO (approved synthetic family) |

The CGST and SGST ledgers were keyed because s8 found no ledger at all under Duties & Taxes.

## Results

| cell | act | result |
|---|---|---|
| P3 before | s8 reads, book as found | master mark 328, voucher mark 29900. 24 voucher types, all Tally's own defaults; no ledger under Sundry Creditors, Duties & Taxes or Purchase Accounts; GST on. Per call: list_companies 0.116 s; voucher types 0.763 s; creditors 1.384 s; Duties & Taxes 3.116 s; purchase ledgers 1.423 s; one-day Purchase-class vouchers 5.372 s |
| P3 before, one-day read | vouchers, 2026-03-31, Purchase class | total 0. Census 4 requests, 2529 ms; marks 2 requests, 1032 ms; day parts: rows=42, bytes=1491926, ms=840 (through mark 29860) and rows=40, bytes=1421026, ms=819 (through mark 29900); evidence 6270912 bytes in 5335 ms |
| P3 build | Purchase PU/25-26/0001 in BRIDGE Purchase Manual, 2026-03-31, supplier BRIDGE Supplier RJ2, supplier bill SB/2526/0001 dated 2026-03-30, place of supply Rajasthan: Dr BRIDGE Purchase Svc 5% 100.00, Dr BRIDGE CGST 2.5% 2.50, Dr BRIDGE SGST 2.5% 2.50, Cr supplier 105.00 | refused, reason `invoice_not_admitted`, one refusal: `invoice_book_too_many_vouchers`, detail "voucher mark 29900". No batch id; no file written; imports folder unchanged (30 files before and after). Build call 1.733 s in all; its one Tally read was 324675 bytes in 1673 ms |
| P3 asked values | month bound refusal, predicted count and MiB, month, number-read time and size | **not reached**. The company-size check (voucher mark over 25,000) runs before the master checks, the voucher-number reads and the supplier-bill month reads, so on this book the build stops there. No `purchase_supplier_bills_not_checked`, no predicted count or MiB, no month, and no voucher-number read time or size exist in the answer |
| P3 restore | folder put back from the copy, then s10 reads | master mark 328, voucher mark 29900. 24 default voucher types (no BRIDGE Purchase Manual); no ledger under Sundry Creditors, Duties & Taxes or Purchase Accounts. The one-day read's Tally answer hash equals the s8 one (response sha256 35613880...1b349, 6270912 bytes), in 6135 ms. Per call: list_companies 0.078 s; one-day vouchers 6.199 s; voucher types 1.266 s; creditors 1.731 s; Duties & Taxes 1.943 s; purchase ledgers 1.927 s |

One run only: the result is the same at any repeat while the book's voucher mark is above 25,000 (the refusal's own text says so).

## Observations
- On this book the month bound of the supplier-bill check cannot be measured. A book with a voucher mark of 25,000 or less but a month of more than about 1,024 vouchers would be needed for it.
- In both one-day reads (asked for the Purchase class), `voucher_types.in_scope` lists the Sales type with rows 82, while `total` is 0. Not looked into further here.
- The first s10 launch stopped in the lab client itself (its answers folder had not been made); the server it had launched was already gone when checked by its pid. The folder was made and s10 launched again. That first try's logs stay on the lab PC.

## Not covered
- The supplier-bill month bound and its timing (not reachable on this book, above).
- A dense book that holds Purchase vouchers on the day read.
- The desktop app choosing the tool from a plain request (this run calls the tools directly).
- The data-folder listings and the copy stay on the lab PC; only their counts are given here.
