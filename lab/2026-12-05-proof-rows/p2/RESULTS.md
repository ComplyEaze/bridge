# Row P2 (Purchase proof), lab run 2026-12-05

Build: the same as row P1: master a0d2940efa3a0377ea016aca72cbf67c88f183ed, `bridge_mcp.exe` sha256 258917bfce04869142e63097846f3d44b8a75e0613f3bd5b514319c7c9940a8e (see `exe-SHA256.txt`), server bridge-tally 0.8.0. Driven over MCP stdio by the lab client script, posting on (`BRIDGE_AGENT_ENABLE_WRITES=true`), master writes off.

Tally: TallyPrime 7.2 Silver. Book: synthetic BRIDGE PILOT LAB, GUID 6b43e498-430c-4d5c-bfef-d32e2ab93c85, books from 2026-04-01, loaded alone, Tally's current date 2026-09-15. No screen-tool screenshot was taken while the server ran; every master below was made on Tally's own screen with no server running.

## Setup on Tally's screen

| item | settings |
|---|---|
| Voucher type `BRIDGE Purchase Manual` | type of voucher Purchase; numbering Manual; prevent duplicate voucher numbers Yes |
| Ledger `BRIDGE Supplier RJ2` | Sundry Creditors; bill-by-bill No; state Rajasthan; registration Regular; GSTIN 08ZZZZZ0000Z3ZO (approved synthetic family; Tally accepted it) |

The supplier was first saved with another approved-family GSTIN; that one is the GSTIN the book itself holds, and the build refused it (cell P2 pre below). The ledger was then altered to 08ZZZZZ0000Z3ZO. The book's older supplier `BRIDGE Supplier RJ` was not used: it is bill-wise.

## Results

| cell | act | result |
|---|---|---|
| P2 pre | Purchase built with the supplier holding the company's own GSTIN | refused `purchase_supplier_gstin_is_company_own` (detail BRIDGE Supplier RJ2); no batch id; imports folder unchanged (20 files before and after); build call 18.2 s |
| P2 (a) build | Purchase PU/26-27/0001 in BRIDGE Purchase Manual, 2026-09-15, supplier BRIDGE Supplier RJ2, supplier bill SB/2627/0001 dated 2026-09-10, place of supply Rajasthan: Dr BRIDGE Purchase Svc 5% 100.00, Dr CGST 2.50, Dr SGST 2.50, Cr supplier 105.00 | batch bridge-203e5939-df68-40d3-8bd5-a7de078e7b06, file sha256 462a9b5f...8d439b, debit 105, credit 105, 1 voucher; build call 22.1 s. The file carries REFERENCE SB/2627/0001, REFERENCEDATE 20260910, PARTYGSTIN of the supplier, GSTREGISTRATIONTYPE Regular, Invoice Voucher View and no bill allocation |
| P2 (a) post | post_import twice | first call: the approval window opened (title "ComplyEaze Bridge — post this voucher?"); its text was read from the window helper's own capture and found equal to the build (Purchase invoice, number, type, date, supplier and GSTIN, "Bill allocation: none (supplier not bill-wise)", the four lines, totals, batch id, supplier bill SB/2627/0001 dated 10-Sep-2026); Yes. The first call returned `approval.state` `pending` after 40.1 s (window seen 12:07:11.8Z, Yes clicked 12:07:36.4Z, 24.6 s after it was seen). Second call: `posted_verified`, created 1, altered/deleted/errors/exceptions 0, voucher mark 70 to 71, Tally's last voucher id 47; call 57.9 s, of which the verifying read was 57.8 s (8566158 bytes) |
| P2 (a) read-back | vouchers, Purchase class, 2026-09-15, with GST details | one voucher: number PU/26-27/0001, type BRIDGE Purchase Manual, date 2026-09-15, reference SB/2627/0001, reference date 2026-09-10, party BRIDGE Supplier RJ2, party GSTIN 08ZZZZZ0000Z3ZO, registration Regular, party state and place of supply Rajasthan, master id 47, alter id 71. `bill_allocations` is empty on all four lines. The row has no `gst_status` field (the answer holds no `gst_status` and no "uncertain" anywhere) |
| P2 (b) | The same supplier bill built again: same supplier, bill SB/2627/0001, bill date 2026-09-10, new transaction id, voucher number PU/26-27/0002 | **pass**: refused `purchase_supplier_bill_already_booked`, detail "Purchase No. PU/26-27/0001 dated 20260915"; no batch id; build call 14.3 s |
| P2 (b2) | The first request sent again byte for byte (same voucher number PU/26-27/0001) | refused `purchase_number_already_used` (detail PU/26-27/0001), the only refusal listed; no batch id; build call 7.6 s |
| P2 (b) write check | imports folder before (b) and after (b2) | unchanged (30 files before and after); nothing posted |
| P2 (c) wall clock | build request queued 12:05:59Z; posted_verified answered 12:08:47Z | 2 min 48 s in all: build 22.1 s; first post call 40.1 s; the window answered 24.6 s after it was seen; second post call 57.9 s; the rest is the lab's own steps between calls |

Request and answer bytes of the post: the second post answer carries the import request and Tally answer hashes (request 5db78004a16096aa..., answer f8384a874e1d8a6b..., 540 bytes).

## Observations
- The window helper's log for this post holds no window text (no rect, child or text lines), unlike row P1's two logs from the same helper; it logged the window, its capture and the click. The text was read from the capture instead, which stays on the lab PC.
- In the read-back, the Purchase line's Cess rate shows `valuation_type` as U+FFFD followed by `#4; Not Applicable`. The leading character looks like a decoding of Tally's own control character in that value.

## Not covered
- A Purchase dated after Tally's current date; an inter-state Purchase; a Purchase with bill allocations (the supplier is not bill-wise); a supplier found by GSTIN under a second ledger.
- The desktop app choosing the tool from a plain request (this run calls the tools directly).
- The book is left holding the Purchase, the voucher type and the supplier ledger; the pre-load copy of its folder is kept on the lab PC.
