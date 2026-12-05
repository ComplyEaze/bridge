# Row P5 (no-write reads), lab run 2026-12-05

Build: the same as rows P1 to P3: master a0d2940efa3a0377ea016aca72cbf67c88f183ed, `bridge_mcp.exe` sha256 258917bfce04869142e63097846f3d44b8a75e0613f3bd5b514319c7c9940a8e (see `exe-SHA256.txt`), server bridge-tally 0.8.0. Driven over MCP stdio by the lab client script, posting off (`BRIDGE_AGENT_ENABLE_WRITES` absent) in sessions s11, s12 and s13. Nothing was written.

Tally: TallyPrime 7.2 Silver. Book: synthetic BRIDGE PILOT LAB, GUID 6b43e498-430c-4d5c-bfef-d32e2ab93c85, books from 2026-04-01, loaded alone, Tally's current date 2026-09-15, holding rows P1 and P2's vouchers. Tally's Gateway showed "(e) Data exceptions exist" for the book on loading. No screen-tool screenshot was taken while the server ran. The book was shut after s13.

## Results

| cell | act | result |
|---|---|---|
| P5 gst window | `gst_status` and `gst_uncertain_vouchers`, 2026-04-01 to 2026-09-15 (168 days), BRIDGE Purchase Manual and Sales (s11) | all four refused `gst_status_window_too_long` before any Tally read (evidence 0 bytes, 3 to 6 ms; `company.state` `not_company_scoped`); message "ComplyEaze Bridge refused this operation." The limit is 93 days (`STATUS_MAX_WINDOW_DAYS`, `agent_gst_status.rs`). Calls 0.074 to 0.096 s |
| P5 gst, P2's Purchase | `gst_status`, BRIDGE Purchase Manual, 2026-06-16 to 2026-09-15 (s12) | complete, total 1: PU/26-27/0001, master id 47, alter id 71, `gst_status` **included**, `accepted_as_it_stands` false; uncertain 0. Call 1.250 s; evidence 27520 bytes in 1192 ms |
| P5 gst uncertain, P2's Purchase | `gst_uncertain_vouchers`, same type and window (s12) | complete, total 1, items none; counts included 1, uncertain 0; `pre_filing_line` withheld `gst_uncertain_none_marked_uncertain`. Call 2.346 s; evidence 48056 bytes in 2263 ms |
| P5 gst, P1's notes | `gst_status`, BRIDGE CN Manual and BRIDGE DN Manual, same window (s13) | each complete, total 1, **included**, not accepted as it stands: CN/26-27/0001 (master id 45, alter id 69) and DN/26-27/0001 (master id 46, alter id 70). Calls 1.245 s and 1.688 s; evidence 27472 bytes each, in 1206 ms and 1653 ms |
| P5 gst, older lab Sales | `gst_status`, BRIDGE Sales, same window (s13) | complete, total 33: included 26 (5 of them accepted as they stand), uncertain 5, cancelled 1, optional 1. Call 1.708 s; evidence 238296 bytes in 1636 ms |
| P5 gst, Sales type | `gst_status` and `gst_uncertain_vouchers`, the type named Sales, same window (s12) | complete, total 0 each. Calls 1.744 s and 2.293 s; evidence 20832 bytes in 1613 ms and 26876 bytes in 2204 ms |
| P5 open bills (#2377) | `outstandings`, party BRIDGE Supplier RJ (bill-wise), `open_bills`, as of 2026-09-15 (s13) | `observed`: one bill, reference SUP/0001, bill and due date 2026-08-04, closing 2100.00, 42 days overdue; `bills_sum_to_ledger_closing` tied; `company_marks_unchanged` checked; ledger matched exactly, no similar ledgers. Call 2.971 s; evidence 138838 bytes in 2918 ms |
| P5 stock by godown (#2017) | `stock_by_godown`, as of 2026-08-31 (s13) | `not_established`, reason `godown_totals_not_comparable`; godowns and root items null; both totals null with no empty amounts. Call 1.254 s; evidence 16378 bytes in 1178 ms. The book's stock was not read otherwise, so whether it holds any stock is not checked here |

## Observations
- The answer to "does the Purchase carry gst_status uncertain?" (row P2): no. Tally holds it as included, and the same is true of row P1's credit and debit notes. The tool's own limitation text says "the lab's keyed Purchase invoices read uncertain"; the Purchase built and posted by Bridge in row P2 reads included.
- The 93-day limit on `gst_status` and `gst_uncertain_vouchers` is not stated in either tool's input schema (the `from` and `to` descriptions name only the date format), and the refusal's message does not give it.
- s11 also read the book's voucher types (31; BRIDGE CN Manual, BRIDGE DN Manual, BRIDGE Purchase Manual, BRIDGE Sales, BRIDGE Sales Two, BRIDGE Sales Z0 and BRIDGE Sales Z1 beside Tally's defaults).

## Not covered
- `gst_status` on a window that starts before 2026-06-16 (the book's April and May); the list of `gst_uncertain_vouchers` for BRIDGE Sales.
- `stock_by_godown` on a book with godowns.
- The other P5 candidates in the queue (#2717, #2399, #2069) were not run in this row.
