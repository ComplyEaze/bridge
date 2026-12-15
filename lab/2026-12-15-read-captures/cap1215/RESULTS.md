# cap1215 results, 2026-12-15

Row cap1215 of `../sheet.md` (sheet at d2f2dbee6, sha256 `2877bcbae17c5f7dad4aecf83b3a759d858a85602126c430d90fd7dc1778c822`), run on the lab PC on 2026-12-15 from 17:56Z to 18:02Z, on the recorded word. TallyPrime 7.2 Silver, licensed, port 9001. Every send was an `Export`. Nothing was keyed, imported, posted, backed up, restored or restarted, and no setting was changed.

Kit: `cap1215.py` saved from the sheet's block with LF, 26010 bytes, sha256 `db03ad2024ec7b587bf89912ebd8168c0618eb2d55d38ca58dce34280e9bfb6b` (equal to the sheet). Python 3.10.11; curl 8.15.0. `make`: 18 lines OK, `MAKE OK`.

## Answers to the questions

| Read | What this row shows | Confidence |
|---|---|---|
| 1. Cost-centre profitability | The cost side reads as the sheet expects: 4 centres, 2 categories, 2 vouchers in 2025-05 with 3 category and 4 centre allocations, and each allocated ledger's group. No income entry carries an allocation, so no profit per centre. | verified (A02 to A06) |
| 2. Payroll | `ISPAYROLLON` No on both books. `FORPAYROLL` resolves on cost centres (No on 4 of 4) and on ledgers (No on 4 of 4). `PAYTYPE` resolves on ledgers ("Not Applicable" on 4 of 4). `CALCULATIONTYPE` is absent on every ledger: not established. | verified for the names; no employee or pay head on either book |
| 3. Budgets | `PREVISBUDGETSON` No on both books. B90 (a `Budget` collection) was held on the recorded word and never sent. | budgets: not measured |
| 4. Price lists and levels | `USEPRICELEVELS` No on both books. `PRICELEVEL.LIST` on the Company collection is absent: not established. `FULLPRICELIST.LIST` on stock items is present and empty on 11 of 11 items: the name resolves. | verified for the names; no price data |
| 5. Bill of materials | `ISBOMON` No on both books. `MULTICOMPONENTLIST.LIST` on stock items is present and empty on 11 of 11 items: the name resolves. | verified for the names; no BOM data |

## Per send

Bytes and sha256 are of the answer file. Times are curl's seconds to first byte and in total. Every request file equals the sheet: `make` checked bytes and sha256, and `send` checked the bytes again.

| ID | answer bytes | answer sha256 | ttfb s | total s | VERDICT | ROWS by tag | committed |
|---|---|---|---|---|---|---|---|
| A02 | 8072 | `e236b0e4fe1a3553e5e9791fb869cdf3a14fae8582f0aa1258c46336a01efdeb` | 0.004843 | 0.005363 | ROWS 4 | COSTCENTRE 4 | yes |
| A00 | 5830 | `b28c624f2e446aed0af7553d75a05c57e6ac7580694a09b8eae235243d530e5d` | 0.002868 | 0.003230 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |
| A03 | 5870 | `8c687ccfb1402e5d23ac7700d91c2a8478fc48b7aa986fbc170927ab25496ab0` | 0.003249 | 0.003625 | ROWS 2 | COSTCATEGORY 2 | yes |
| A04 | 83186 | `a83e5592698545a8f0ca8a29014f23ad668ffbb7a0818260983752dd8a91345b` | 0.055152 | 0.055710 | ROWS 2 | VOUCHER 2 | yes |
| A05 | 8110 | `9b5d3bbc1a610b88c066f1929cf6ee765caf5e235415c31fb38ba96efd0ff10d` | 0.007467 | 0.007904 | ROWS 4 | LEDGER 4 | yes |
| A06 | 54280 | `240fcbbbc9bfca42db70d24d6c03f0ca4ee5c2453402c6232a6a841f65972b94` | 0.006048 | 0.006607 | ROWS 28 | GROUP 28 | yes |
| A01 | 6148 | `4ef3b0f69cd8686d8688edc47a16f2f2e43996db61c2b6386884284229d9a415` | 0.003143 | 0.003553 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |
| A07 | 8464 | `ecaa7000f4b4deb317e6323c5f476781677635a1ac67d9906942a59eb5b54a38` | 0.003808 | 0.004899 | ROWS 4 | COSTCENTRE 4 | yes |
| A08 | 8974 | `38cc119410fc0586a49f3b84ef2da1816ba3200d0f7333104a2eba3fd839ce67` | 0.011872 | 0.012391 | ROWS 4 | LEDGER 4 | yes |
| A99 | 5830 | `b28c624f2e446aed0af7553d75a05c57e6ac7580694a09b8eae235243d530e5d` | 0.002613 | 0.003119 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |
| B00 | 5822 | `99bcf1117b79addf9312840f4341fb609b9abbca0f542dbdf265b7a9b518d87c` | 0.002900 | 0.003336 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |
| B02 | 19450 | `7038532ed86f7b924fe537d42b241eab93576d471787627e42f96837833c8a92` | 0.007733 | 0.008064 | ROWS 11 | STOCKITEM 11 | yes |
| B01 | 6140 | `4cb77ecca3514a05dc6525a85e5dee09a28cd0d8c331a244393e942ec2d50d9c` | 0.002969 | 0.003412 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |
| B03 | 20616 | `260a7ba255d9b5531c9195e6fd55711109afc21e38ce70d143bfff0bed5c70bc` | 0.019094 | 0.019462 | ROWS 11 | STOCKITEM 11 | yes |
| B04 | 20836 | `a2a3013bdfe19c743751cb787fe8d6aa92e08e09f79a522616186eb6829e6f2e` | 0.006335 | 0.006839 | ROWS 11 | STOCKITEM 11 | yes |
| B98 | 5822 | `99bcf1117b79addf9312840f4341fb609b9abbca0f542dbdf265b7a9b518d87c` | 0.002998 | 0.003351 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |
| B90 | not sent | | | | HELD | | o-, r- only |
| B99 | 5822 | `99bcf1117b79addf9312840f4341fb609b9abbca0f542dbdf265b7a9b518d87c` | 0.002909 | 0.003361 | ROWS 1 | COMPANY 1 | no (CompanyNumber; kept on the lab PC) |

Every send: curl exit 0, HTTP 200, `STATUS` 1, no `LINEERROR`, one `COLLECTION`, `GATE PASS`, stops `[]`. No `NOTE` was printed: every extension's `ROWS` equals its control's.

### Collection attributes and rows

- A02 `MSTDEPTYPE` 32, COSTCENTRE 4. `CATEGORY`: Primary Cost Category on 3 rows, CK Region on 1. `PARENT`: Primary on 3, CK North on 1.
- A03 `MSTDEPTYPE` 16, COSTCATEGORY 2.
- A04 `CMPDEPTYPE` 64, `CMPLOCUS` 4, VOUCHER 2. `DEEP`: `CATEGORYALLOCATIONS.LIST` 3 (per row 1, 2); `COSTCENTREALLOCATIONS.LIST` 4 (per row 2, 2). This agrees with the two committed day answers: Payment 1 category and 2 centres; Journal 2 categories.
- A05 `MSTDEPTYPE` 8, LEDGER 4. `PARENT`: Cash-in-Hand, Bank Accounts, Indirect Expenses, Primary (one each). Primary is the default Profit & Loss A/c ledger.
- A06 `MSTDEPTYPE` 4, GROUP 28.
- A07 `MSTDEPTYPE` 32, COSTCENTRE 4 (A02 had 4).
- A08 `MSTDEPTYPE` 8, LEDGER 4 (A05 had 4).
- B02, B03, B04 `MSTDEPTYPE` 512, STOCKITEM 11 each.
- The Company reads (A00, A01, A99, B00, B01, B98, B99) carry no collection attributes.
- Every `BRIDGECOMPANYGUID`, and every row `GUID` prefix, is the book's own: book A `ddf3a557-704c-4f61-ae8d-46a3380062a1`, book B `3a6bd6e1-b835-4bff-89dd-8a6af138c346`.

### Added names

| send | name | outcome | values or shape |
|---|---|---|---|
| A01 | `ISBOMON` | (a) resolved with data | No (TYPE Logical) |
| A01 | `USEPRICELEVELS` | (a) | No (TYPE Logical) |
| A01 | `PREVISBUDGETSON` | (a) | No (TYPE Logical) |
| A01 | `PRICELEVEL.LIST` | (c) not established | absent |
| A01 | `ISPAYROLLON`, `ISCOSTCENTRESON` | (a) | No, Yes |
| A07 | `FORPAYROLL` (CostCentre) | (a) | No on 4 of 4 |
| A08 | `PAYTYPE` (Ledger) | (a) | Not Applicable on 4 of 4 |
| A08 | `CALCULATIONTYPE` (Ledger) | (c) not established | absent on 4 of 4 |
| A08 | `FORPAYROLL` (Ledger) | (a) | No on 4 of 4 |
| B01 | `ISBOMON`, `USEPRICELEVELS`, `PREVISBUDGETSON` | (a) | No, No, No |
| B01 | `PRICELEVEL.LIST` | (c) not established | absent |
| B01 | `ISPAYROLLON`, `ISCOSTCENTRESON` | (a) | No, No |
| B03 | `FULLPRICELIST.LIST` (StockItem) | (b) resolved, no data | present on 11 of 11: five spaces of text, no attributes, no child elements |
| B04 | `MULTICOMPONENTLIST.LIST` (StockItem) | (b) resolved, no data | present on 11 of 11, the same shape |

Silent names: A01 and B01 each answered with the company row's 25 children of A00 plus the three added logicals (28 against 25), and nothing else changed. `PRICELEVEL.LIST` and `CALCULATIONTYPE` came back absent with no error, no `LINEERROR` and no dialog. Per the sheet, (c) does not show a name unknown or a field unset.

### Marks

| book | m0 | mend | equal |
|---|---|---|---|
| A, BRIDGE COST KEY LAB | A00: ALTVCHID 2, ALTMSTID 215, LASTVOUCHERDATE 20250516 | A99: the same | yes; A99 is byte-equal to A00 |
| B, BRIDGE SHAPE LAB | B00: ALTVCHID 126, ALTMSTID 300, LASTVOUCHERDATE 20260520 | B98 and B99: the same | yes; B98 and B99 are byte-equal to B00 |

Book A's GUID is read from the company itself here for the first time. It equals the value the sheet derived from the keyed voucher answers.

## Findings

- B02 has 11 stock items. The sheet expects 12 or more: 12 at the last recorded capture, 11 at the 14 Oct baseline. Recorded per the sheet, not a stop. B03 and B04 are counted against these 11.
- `CALCULATIONTYPE` is absent on the ledger rows of A08. The committed fixture shows it as `<CALCULATIONTYPE/>` on ledger rows, read through a different request. On this collection read it is not established.
- `PRICELEVEL.LIST` is absent on the Company collection on both books. The committed Company Object export with `FETCH *` shows it holding an empty `PRICELEVEL`.

## GO sends

| ID | decision | file |
|---|---|---|
| A01 | GO | `go-A01.txt` |
| A07 | GO | `go-A07.txt` |
| A08 | GO on the condition that A07 was clean (it was) | `go-A08.txt` |
| B01 | GO | `go-B01.txt` |
| B03 | GO on the condition that B01 was clean (it was) | `go-B03.txt` |
| B04 | GO on the condition that B03 was clean (it was) | `go-B04.txt` |
| B90 | held: `hold B90` at 18:02:03Z, nothing sent | none; `o-B90.txt` holds the `HELD` record |

Each go file holds its one line, written only after the GO for that ID.

## Loads, shuts and the screen

- Start, 17:55Z. The TallyPrime screen grant had lapsed; access was asked for again and granted. One tally.exe on 9001 with 0 established connections. No bridge_mcp. A resident `bridge.exe` (installed app, started 2026-11-19) was left untouched, as in earlier rows. `claude_desktop_config.json` absent at both paths.
- BRIDGE PILOT LAB, left loaded from row GST1-A, was shut on the recorded word: Ctrl+F3, the list showed it only, one Enter, screenshot of Select Company with nothing loaded.
- Sitting 1: BRIDGE COST KEY LAB loaded alone. The filter was typed in pieces with a zoom after each; one match; Enter. Gateway: period 1-Apr-25 to 31-Mar-26, current date Friday 16-May-2025.
- After A99, it was shut the same way.
- Sitting 2: BRIDGE SHAPE LAB loaded alone, the same way. Gateway: period 1-Apr-26 to 31-Mar-27, current date Wednesday 20-May-2026.
- After B99, it was shut the same way, back to Select Company with nothing loaded.
- Before every send, a check recorded 0 established connections on 9001, bridge.exe 16736 only, and no bridge_mcp. All passed.
- After every send, a screenshot showed the Gateway with the row's book alone and no Tally dialog.
- After B01 and after B99, a Windows notification from the Claude app showed at the screen's bottom right. It was outside Tally and nothing was pressed.
- No screenshot is committed. The Select Company screens list other books.
- Row end, 18:02:27Z: no bridge_mcp, the resident bridge.exe untouched, one tally.exe on 9001 with 0 established connections, config absent at both paths.
- Deviation: Claude Desktop was not quit, because this lab session runs inside it. No extension is installed and the config is absent.

## Kept on the lab PC

These seven features answers fetch `CompanyNumber` and are not committed. A search for the two books' numbers in UTF-8 and UTF-16LE finds them only in these seven files. Every committed file holds neither number in either encoding.

| file | bytes | sha256 |
|---|---|---|
| a-A00.xml | 5830 | `b28c624f2e446aed0af7553d75a05c57e6ac7580694a09b8eae235243d530e5d` |
| a-A01.xml | 6148 | `4ef3b0f69cd8686d8688edc47a16f2f2e43996db61c2b6386884284229d9a415` |
| a-A99.xml | 5830 | `b28c624f2e446aed0af7553d75a05c57e6ac7580694a09b8eae235243d530e5d` |
| a-B00.xml | 5822 | `99bcf1117b79addf9312840f4341fb609b9abbca0f542dbdf265b7a9b518d87c` |
| a-B01.xml | 6140 | `4cb77ecca3514a05dc6525a85e5dee09a28cd0d8c331a244393e942ec2d50d9c` |
| a-B98.xml | 5822 | `99bcf1117b79addf9312840f4341fb609b9abbca0f542dbdf265b7a9b518d87c` |
| a-B99.xml | 5822 | `99bcf1117b79addf9312840f4341fb609b9abbca0f542dbdf265b7a9b518d87c` |

## Checked, assumed, not checked

**Checked:**
- The sheet and script hashes, and `make`.
- Each answer's count, by the script's structural parse.
- The book GUID on every row.
- MARKS m0 against mend on both books, byte for byte.
- The connection and process check before each send.
- A screenshot after each send.
- The empty-list placeholder shape in B03 and B04, by the same structural parse.
- The company numbers, searched in both encodings.

**Assumed:**
- That no change outside MARKS happened in either book. MARKS show voucher and master writes, not every change in what Tally answers.

**Not checked:**
- The data shape of payroll, budgets, price lists and BOMs: neither book holds any.
- Whether `Budget` is accepted as a collection type (B90 held).
- Why the stock-item count is 11, not 12.
- Profit per centre: no income allocation exists on book A.
