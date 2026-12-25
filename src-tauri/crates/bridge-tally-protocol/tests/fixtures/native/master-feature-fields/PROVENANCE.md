# `master-feature-fields/` — provenance

Live captures of four master Collection requests, each with the request that was sent. Each request adds one or more payroll, price-list or bill-of-materials field names to a master `FETCH`, to see which names Tally answers. The reference entry is §12a.35 of `docs/tally/TALLY_PROTOCOL_REFERENCE_MEASUREMENTS_AND_OPEN_QUESTIONS.md`.

## Provenance

- **Host / gateway:** TallyPrime **Silver (licensed)**, 7.2, `http://127.0.0.1:9001` (a lab instance).
- **Date:** 2026-12-15, between 17:56Z and 18:02Z, attended, one request at a time.
- **Books:** `BRIDGE COST KEY LAB` (the cost-centre and ledger reads) and `BRIDGE SHAPE LAB` (the stock-item reads), synthetic lab companies, each loaded alone for its reads. On both books the payroll, price-level, budget and bill-of-materials flags read `No`, and the lab recorded no such data on either.
- **Sender:** a lab capture script sending each request with curl, not `bridge_mcp`. It checked each request's bytes against the run sheet before sending.
- **Encoding:** requests are UTF-16LE with a BOM; responses are **BOM-less UTF-16LE**, exactly as received. `.gitattributes` marks this tree `-text`.
- **Marks:** each book's company marks (`ALTMSTID`, `ALTVCHID`, `LASTVOUCHERDATE`) were read before and after the book's reads and were byte-equal. Those marks answers carry the company number and are not committed.
- **What the captures show:** each answer is `STATUS` 1 with one `COLLECTION` and no `LINEERROR`.
  - Cost centres: 4 `COSTCENTRE` rows, each with `FORPAYROLL` `No` (`TYPE="Logical"`).
  - Ledgers: 4 `LEDGER` rows. Each has `FORPAYROLL` `No` (`TYPE="Logical"`) and `PAYTYPE` `&#4; Not Applicable` (`TYPE="String"`). None has a `CALCULATIONTYPE` element.
  - Stock items: 11 `STOCKITEM` rows in each answer. Each row has the added list (`FULLPRICELIST.LIST` or `MULTICOMPONENTLIST.LIST`), holding five spaces of text and no attributes or child elements.
- **Not established:** what any of these fields holds when its feature is on; whether an absent `CALCULATIONTYPE` means an unset field or a name this collection does not answer; other releases; a client book.
- **One file here is parsed by a test in this crate:** `cost-centres-forpayroll.utf16le.xml`, by `tests/captured_parse_record.rs`. The others are reference evidence only, named with a stated reason in `tests/captured_parse_record.rs`.

| file | bytes | sha256 | content |
|---|---|---|---|
| `cost-centres-forpayroll.request.utf16le.xml` | 1180 | `bbf6830196638430b7ba9a0194a73fa8397f4452e9b25e613e38d280a5dcf533` | a `CostCentre` collection on `BRIDGE COST KEY LAB` fetching `FORPAYROLL` |
| `cost-centres-forpayroll.utf16le.xml` | 8464 | `ecaa7000f4b4deb317e6323c5f476781677635a1ac67d9906942a59eb5b54a38` | its answer: 4 rows, `FORPAYROLL` `No` on each |
| `ledgers-payroll-fields.request.utf16le.xml` | 1360 | `123df9b49818473c0007ca167dbd2ff93435c613acfb558f8cfdc8a9046e5840` | a `Ledger` collection on `BRIDGE COST KEY LAB` fetching `PAYTYPE`, `CALCULATIONTYPE` and `FORPAYROLL` |
| `ledgers-payroll-fields.utf16le.xml` | 8974 | `38cc119410fc0586a49f3b84ef2da1816ba3200d0f7333104a2eba3fd839ce67` | its answer: 4 rows, `FORPAYROLL` and `PAYTYPE` on each, no `CALCULATIONTYPE` |
| `stock-items-fullpricelist.request.utf16le.xml` | 1232 | `43b2fb806dcb137341a3e626f01be171512106b555d749b63d7b56d6fc3bbb2f` | a `StockItem` collection on `BRIDGE SHAPE LAB` fetching `FULLPRICELIST.LIST` |
| `stock-items-fullpricelist.utf16le.xml` | 20616 | `260a7ba255d9b5531c9195e6fd55711109afc21e38ce70d143bfff0bed5c70bc` | its answer: 11 rows, an empty `FULLPRICELIST.LIST` on each |
| `stock-items-multicomponentlist.request.utf16le.xml` | 1242 | `8594b98eaeb2e043e7940e8c030656a708a6d3683e4157aad16c3e7a70c488cb` | a `StockItem` collection on `BRIDGE SHAPE LAB` fetching `MULTICOMPONENTLIST.LIST` |
| `stock-items-multicomponentlist.utf16le.xml` | 20836 | `a2a3013bdfe19c743751cb787fe8d6aa92e08e09f79a522616186eb6829e6f2e` | its answer: 11 rows, an empty `MULTICOMPONENTLIST.LIST` on each |
