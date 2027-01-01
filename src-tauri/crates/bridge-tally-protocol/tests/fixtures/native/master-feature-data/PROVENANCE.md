# `master-feature-data/` — provenance

Live captures of six master Collection requests, each with the request that was sent, on a book that holds payroll, price-list and bill-of-materials data. The captures in `../master-feature-fields/` ask four of the six questions of books without it; the two every-field reads (`cost-centres-every-field`, `stock-items-every-field`) have no counterpart there. The reference entry is §12a.36 of `docs/tally/TALLY_PROTOCOL_REFERENCE_MEASUREMENTS_AND_OPEN_QUESTIONS.md`.

## Provenance

- **Host / gateway:** TallyPrime **Silver (licensed)**, 7.2, `http://127.0.0.1:9001` (a lab instance).
- **Date:** 2026-12-16, between 14:27Z and 14:32Z, attended, one request at a time (lab row cap1216).
- **Book:** `BRIDGE FEATURES LAB`, a synthetic lab company made for this row, loaded alone. Its masters were keyed on Tally's screen: no import, no voucher. The employee is a made-up name with the joining date Tally offered by default; the every-field answer also carries that name in `EMPDISPLAYNAME` and `COUNTRYISDCODE` `+91` on that row, and no other personal field is filled.
- **Sender:** a lab capture script sending each request with curl, not `bridge_mcp`. It checked each request's bytes against the run sheet before sending.
- **Encoding:** requests are UTF-16LE with a BOM; responses are **BOM-less UTF-16LE**, exactly as received. `.gitattributes` marks this tree `-text`.
- **Marks:** the company marks (`ALTMSTID`, `ALTVCHID`, `LASTVOUCHERDATE`) were read before and after these reads and were byte-equal. Those answers, the wide Company and Ledger answers of the same row, and its three plain reads of cost centres, ledgers and stock items are not committed here.
- **What the captures show:** each answer is `STATUS` 1 with one `COLLECTION` and no `LINEERROR`. The values are in §12a.36.
- **Not established:** see the last bullet of §12a.36. Every value rests on one row of one kind.
- **One answer here is parsed by a test in this crate:** `cost-centres-forpayroll.utf16le.xml`, by `src/native_masters_tests.rs`. The same tests compare the request Bridge writes with `cost-centres-forpayroll.request.utf16le.xml`. The other answers are reference evidence only, named with a stated reason in `tests/captured_parse_record.rs`.

| file | bytes | sha256 | content |
|---|---|---|---|
| `cost-centres-forpayroll.request.utf16le.xml` | 1180 | `67627fe82fee3bb44707ecf10495134f0d29b6b969510a7440313ae4dcbdd0ce` | the `CostCentre` collection fetching `FORPAYROLL` |
| `cost-centres-forpayroll.utf16le.xml` | 5770 | `95ac49a1ce767055a561b1b44432b09e8fdc18440daf69d1c8e082f80d794460` | its answer: 2 rows, `FORPAYROLL` `Yes` on each |
| `cost-centres-every-field.request.utf16le.xml` | 1092 | `491ef933ece42d8c5daaf512f48bd5a9b8b6c751124894e81ce43673063f5a9b` | the `CostCentre` collection with `NATIVEMETHOD` `*` |
| `cost-centres-every-field.utf16le.xml` | 14214 | `73f333261ad8167900d024854700019fdfa11b79868f3bb6d231bc90d7ac75fa` | its answer: 2 rows, `ISEMPLOYEEGROUP` `Yes` on the group and `No` on the employee |
| `ledgers-payroll-fields.request.utf16le.xml` | 1360 | `818be1d101c128db25f5f4bf95f2a2aef421a13b7975e7acfef99f5da04bff2c` | the `Ledger` collection fetching `PAYTYPE`, `CALCULATIONTYPE` and `FORPAYROLL` |
| `ledgers-payroll-fields.utf16le.xml` | 8906 | `9a4c13ddc10d232bdec187e42aa2237d26e1944a01c107f423c394b264b726f6` | its answer: 4 rows, one of them a pay head |
| `stock-items-fullpricelist.request.utf16le.xml` | 1238 | `c0e3d868d76e8871f53ba9e688882d5fafcbc341fdfaf42bc1e4d7e815e22c88` | the `StockItem` collection fetching `FULLPRICELIST.LIST` |
| `stock-items-fullpricelist.utf16le.xml` | 6318 | `d0089e1da4fbe58081aa4430f1b19c334d59ea885b1d7a70ebf0dc113e10e727` | its answer: 2 rows, one with a rate |
| `stock-items-multicomponentlist.request.utf16le.xml` | 1248 | `e3b312b75991263904360a6800e1c5875bbef57ca10151484201f87fd94d76a0` | the `StockItem` collection fetching `MULTICOMPONENTLIST.LIST` |
| `stock-items-multicomponentlist.utf16le.xml` | 6746 | `a15dd1831b87238fe4adc96cef2641ffaa152ab9e096694bab6a8bcb443107dd` | its answer: 2 rows, one with a bill of materials |
| `stock-items-every-field.request.utf16le.xml` | 1086 | `ed963e7206deee954260caa0e1ea25f553499b674757e7c9810fbbbda03d1074` | the `StockItem` collection with `NATIVEMETHOD` `*` |
| `stock-items-every-field.utf16le.xml` | 28748 | `09bb9c7ac8aaffdc3fb8555395d73fad7e72d1bd3e8fc453a03bec6c38ba058b` | its answer: 2 rows, with both lists and their zero and empty members |
