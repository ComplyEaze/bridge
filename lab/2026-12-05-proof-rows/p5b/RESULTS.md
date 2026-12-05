# Row P5b (#2399 census reuse, #2069 bill_already_opened), lab run 2026-12-05

Build: the same as rows P1 to P5: master a0d2940efa3a0377ea016aca72cbf67c88f183ed, `bridge_mcp.exe` sha256 258917bfce04869142e63097846f3d44b8a75e0613f3bd5b514319c7c9940a8e (see `exe-SHA256.txt`), server bridge-tally 0.8.0. Driven over MCP stdio by the lab client script in one session, s15, posting off (`BRIDGE_AGENT_ENABLE_WRITES` absent). Nothing was written.

Tally: TallyPrime 7.2 Silver. Book: synthetic BRIDGE PILOT LAB, GUID 6b43e498-430c-4d5c-bfef-d32e2ab93c85, loaded alone, marks 254 and 71 throughout. No screen-tool screenshot was taken while the server ran. The book was shut after s15.

The four `vouchers` answers carry a supplier GSTIN outside the approved synthetic set and stay on the lab PC. `answers/s15-vouchers-extract.json` holds, for each, the request, the call time, the answer file's sha256, and the evidence, snapshot, total, state and window fields copied unchanged. The two `gst_by_counter_ledger` answers are committed whole.

## #2399: a repeated `vouchers` read reuses its census

| call | request | census | `census_reused` | result |
|---|---|---|---|---|
| 1 | `vouchers` 2026-08-01 to 2026-08-31 | requests=1, ms=644 | none | complete, total 40; one part, rows=40, bytes=2491550, ms=997; marks requests=1, ms=523; evidence 5198152 bytes in 2255 ms; call 2.416 s |
| 2 | the same, sent again | requests=0, ms=0 | read_at 2026-12-05T12:45:28.208Z | complete, total 40; the same part (rows=40, bytes=2491550, ms=999); marks requests=1, ms=546; evidence 4997888 bytes in 1875 ms; call 1.937 s |
| 3 | `vouchers` 2026-08-01 to 2026-08-30 (other dates) | requests=1, ms=643 | none | complete, total 40; part rows=40, bytes=2491550, ms=962; evidence 5198152 bytes in 2606 ms; call 2.663 s |
| 6 | call 1's request again, after calls 3 to 5 (16 s after call 1) | requests=0, ms=0 | read_at 2026-12-05T12:45:28.208Z | complete, total 40; part rows=40, bytes=2491550, ms=947; evidence 4997888 bytes in 1961 ms; call 2.041 s |

**Pass**, as the agent README describes it: the same question on unchanged marks took call 1's count (no census request; `census_reused.read_at` names call 1's count), and a call with other dates counted its own. A count made by call 3 did not replace call 1's, since its dates differ. The census here was one request of 644 ms, so the saving on this book is that request: 200264 bytes of evidence, and the evidence time fell from 2255 ms to 1875 ms and 1961 ms.

Not covered: a reused count that no longer describes the book (`census_reused_mismatch`); expiry after 10 minutes; a write through this server dropping the count; a large book with many census reads.

## #2069: `gst_by_counter_ledger` sets a copy aside as `bill_already_opened`

| cell | request | result |
|---|---|---|
| August | `gst_by_counter_ledger` 2026-08-01 to 2026-08-31 (call 4) | complete; 40 vouchers observed, 5 without a GST entry, 2 cancelled, optional or post-dated. Counted: BRIDGE Purchase Svc 5% (Purchase Accounts), 1 voucher, debit-side CGST -25 and SGST -25. Set aside as **`bill_already_opened`**: 1 voucher, Purchase "2" dated 2026-08-04 (type Purchase), CGST -25 and SGST -25, the same tax as the counted one. Set aside as `class_not_admitted`: the month's Sales. `agst_ref_purchase` total 0. Call 4.884 s; evidence 5738564 bytes in 4832 ms |
| September | `gst_by_counter_ledger` 2026-09-01 to 2026-09-15 (call 5) | complete; 4 vouchers observed. Counted: BRIDGE Purchase Svc 5%, 1 voucher (row P2's PU/26-27/0001), CGST -2.5 and SGST -2.5. Set aside: `class_not_admitted` 2 (BP/26-27/0020 Sales, CN/26-27/0001 Credit Note); `sales_ledger_present` 1 (DN/26-27/0001 Debit Note). No `bill_already_opened`. Call 4.722 s; evidence 1003860 bytes in 4615 ms |

**Pass** on the one pair this window holds: by the tool's rule, Purchase "2" is an Agst Ref to a bill that another counted Purchase of the window opened for the same party, with equal counter-ledger amount and tax; it is set aside as a copy, and its tax is not added to the counter ledger. The two vouchers' own entries were not read on Tally's screen.

Not covered: an Agst Ref Purchase whose figures differ from the opener's (it should be counted and listed under `agst_ref_purchase`); the opener and the copy in different windows; a party with two open bills.

## Observations
- Row P1's debit note DN/26-27/0001 is set aside as `sales_ledger_present` (it carries a ledger under Sales Accounts).
- In August's `class_not_admitted`, the credit-side CGST is 463.34 and SGST 463.3. Not looked into here.
