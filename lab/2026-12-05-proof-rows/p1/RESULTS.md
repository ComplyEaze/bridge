# Row P1 (notes proof), lab run 2026-12-05

Build: master a0d2940efa3a0377ea016aca72cbf67c88f183ed (carries #2729), `bridge_mcp.exe` release with the C runtime linked in, 37554176 bytes, sha256 258917bfce04869142e63097846f3d44b8a75e0613f3bd5b514319c7c9940a8e. Server reports bridge-tally 0.8.0. Driven over MCP stdio by the lab client script (not through the desktop app), posting on (`BRIDGE_AGENT_ENABLE_WRITES=true`), master writes off.

Tally: TallyPrime 7.2 Silver (licensed, as the build observed it). Book: synthetic BRIDGE PILOT LAB, GUID 6b43e498-430c-4d5c-bfef-d32e2ab93c85, books from 2026-04-01, loaded alone (list_companies: one company). Tally's current date 2026-09-15. The book's data folder was copied whole (20 files, hashes equal) before it was loaded.

Approval windows were answered by the lab's window helper (`box.ps1`, unchanged from the 2162-PA row) after the window's whole text was read from its log and found equal to the build; no screen-tool screenshot was taken while the server ran.

## Results

| cell | act | result |
|---|---|---|
| P1 pre | Credit Note built in the book's own `Credit Note` type (Automatic, Auto Retain) | refused `invoice_voucher_type_numbering_not_manual` (detail `Credit Note`); no file written |
| P1 setup | Voucher types created on Tally's screen: `BRIDGE CN Manual` (Credit Note) and `BRIDGE DN Manual` (Debit Note), both numbered Manual with duplicates prevented | saved; the build read them as Manual |
| P1 | Credit Note CN/26-27/0001, 2026-09-15, BRIDGE Walk-in (unregistered), against Sales invoice BP/26-27/0001 of 2026-08-01: Dr service 100.00, Dr CGST 2.50, Dr SGST 2.50, Cr party 105.00 | **pass**: build batch bridge-040a43d2-5b4c-4ca7-8521-d0397871cdfa (file sha256 36387def...6eb69); first post_import: approval window seen, its text equal to the build, Yes; answer `approved`; second post_import: `posted_verified`, created 1, altered/deleted/errors/exceptions 0, voucher mark 68 to 69, post location target only, verified 2026-12-05T11:50:16.207Z; round trip 44.0 s |
| P1 read-back | vouchers, Credit Note class, 2026-09-15 | one voucher: number CN/26-27/0001, type BRIDGE CN Manual, date 2026-09-15, reference BP/26-27/0001, reference date 2026-08-01, party BRIDGE Walk-in, registration Unregistered/Consumer, place of supply Rajasthan, master id 45, alter id 69 |
| N2 | Debit Note DN/26-27/0001 in BRIDGE DN Manual (Manual numbering), 2026-09-15, against BP/26-27/0002 of 2026-08-01: Dr party 52.50, Cr service 50.00, Cr CGST 1.25, Cr SGST 1.25 | **pass**: batch bridge-deb23e16-5d5b-4752-a601-b62f3e55a179; approval window text equal to the build, Yes; `posted_verified`, created 1, mark 69 to 70; read-back number DN/26-27/0001, type BRIDGE DN Manual, reference BP/26-27/0002 dated 2026-08-01, master id 46 |
| N8 | Credit Note CN/26-27/0002 to BRIDGE Regd Buyer (a synthetic ledger made for this cell: Sundry Debtors, Regular, GSTIN (a synthetic Rajasthan GSTIN, kept on the lab PC), synthetic) | **pass**: refused `note_registered_customer_not_supported` (detail BRIDGE Regd Buyer) before any write; no batch id, no file (imports folder unchanged), nothing posted |

Request and answer bytes of each post: the post answers carry the import request and Tally answer hashes (CN: request 82d4c003e550a8f6..., answer fdcd8435c6fcf95a..., 540 bytes; DN: request 74e8398acdd00df1..., answer 32e7a29b201c7735..., 540 bytes).

## Not covered
- A note dated after Tally's current date; an inter-state note; a note in voucher view; a note with bill allocations (the customer is not bill-wise).
- The desktop app choosing the tool from a plain request (this run calls the tools directly).
- The book is left holding the two notes, the two voucher types and the registered ledger; the pre-load copy of its folder is kept on the lab PC.
