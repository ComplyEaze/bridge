# cap1216 results, 2026-12-16

Row cap1216 of `../sheet.md` (sheet at ab3568f04, sha256 `74d617e91fb7fab2e1ea6ad8273fc23a120f398746702c55a62ff4a9de697194`), run on the lab PC on 2026-12-16 from 14:04Z to 14:33Z, on the recorded word. TallyPrime 7.2 Silver, licensed, port 9001.

- Part 1 keyed masters into one new synthetic book, `BRIDGE FEATURES LAB` (GUID `97b62ea6-ed02-43ca-939d-64194cff13a8`).
- No other company was loaded, keyed or altered. No voucher was entered.
- Part 2 sent only `Export` reads to that book.
- Part 3 shut the book. It was not deleted.

Kit:
- `cap1216.py`, saved from the sheet's block: 31372 bytes, sha256 `d977f6e857894b9f1b419075455342405e3963e7c0ff0efe6e524dd94389920f` (equal to the sheet).
- Python 3.10.11 and curl 8.15.0.
- `make` gave `MAKE OK`.

## Answers to the questions

| Feature | What this row shows | Confidence |
|---|---|---|
| Payroll | `ISPAYROLLON` reads Yes after the F11 setting (M0, F1, M9, MZ). `FORPAYROLL` reads Yes on both cost centres: the employee group `BFL STAFF` and the employee `BFL EMPLOYEE ONE` (C2, C3). On ledgers, it reads Yes on the pay head `BFL BASIC PAY` and No on the other 3 (L2, L3). `PAYTYPE` reads Earnings for Employees on the pay head and Not Applicable on the other 3. `CALCULATIONTYPE` reads Flat Rate on the pay head; on the other 3 ledgers it is absent in L2 and empty in L3. | verified for one value per field |
| Price levels and lists | `USEPRICELEVELS` reads Yes after the F11 setting. `PRICELEVEL.LIST` is absent in the narrow F1 read, and present with data (inner tag `PRICELEVEL`) in the wide CO read. `FULLPRICELIST.LIST` holds data on `BFL FINISHED` and is a placeholder on `BFL COMPONENT`. Its inner tags are `DATE`, `PRICELEVEL`, `PRICELEVELLIST.LIST` and `RATE` (S2), plus `ENDINGAT`, `STARTINGFROM` and `DISCOUNT` in the wide S4 read. | verified, one level, one item |
| Bill of materials | `ISBOMON` reads No, although the item carries a BoM: F11 on this release has no BoM switch, and the BoM is set in the item. `MULTICOMPONENTLIST.LIST` holds data on `BFL FINISHED` and is a placeholder on `BFL COMPONENT`. Its inner tags are `COMPONENTLISTNAME`, `COMPONENTBASICQTY`, `MULTICOMPONENTITEMLIST.LIST`, `NATUREOFITEM`, `STOCKITEMNAME` and `ACTUALQTY` (S3), plus `GODOWNNAME` and `ADDLCOSTALLOCPERC` in the wide S4 read. | verified, one BoM |
| Budgets | `PREVISBUDGETSON` reads No, and F11 on this release has no budget switch. A budget, `BFL BUDGET ONE`, was keyed through Create > Budget. No `LEDGER` row in L3 has any child whose tag names a budget, `BFL OFFICE EXPENSE` included. The only BUDGET tag in any answer is the header count `CMPINFO/BUDGET` 1 (L1, C3, L3). U1 and U2 (budget collections) were held and not sent. | budget shape: not measured |

## Per send

Bytes and sha256 are of the answer file. Times are curl's seconds to first byte and in total. The last column is the `PRIVATE` count.

Before every send, a check confirmed all of these, and passed each time (`log.txt`):
- port 9001 had only Tally's two `LISTENING` rows and 0 `ESTABLISHED`;
- the set of bridge, kimi and mcp processes equalled the baseline of 22;
- `bridge.exe` 16736 and `kimi-webbridge.exe` 6264 kept their PIDs and were not touched.

| ID | sent | answer bytes | answer sha256 | ttfb s | total s | VERDICT | ROWS by tag | PRIVATE |
|---|---|---|---|---|---|---|---|---|
| 00 | 14:27:24Z | 4012 | `449c90fbf770aae4444142feb2d46380c3f3dcf9ea22fa1972d137457cd76cc0` | 0.003989 | 0.004325 | ROWS 1 | COMPANY 1 | 2 |
| M0 | 14:27:37Z | 5740 | `0ed6f8bbf50fea02841ea7f94fbf9f05fdb7e0b1b1958bc1a4032eb63a9390eb` | 0.004243 | 0.004629 | ROWS 1 | COMPANY 1 | 2 |
| F1 | 14:27:42Z | 6060 | `83c6ef488206c5736716f99c9b15c45a832178a456808d96fcf46912ace7434e` | 0.003545 | 0.003865 | ROWS 1 | COMPANY 1 | 2 |
| CO | 14:27:46Z | 77910 | `a2dc11c599770afac2f107188daae290a3bb2553353482851e4995c84bbd0980` | 0.007399 | 0.007983 | ROWS 1 | COMPANY 1 | 23 |
| C1 | 14:27:52Z | 5570 | `4a6a51d83f6841fe31ce4ecc0dd750a6b01e765bb82db060c5b2d9743c5d50c4` | 0.003893 | 0.004318 | ROWS 2 | COSTCENTRE 2 | 1 |
| C2 | 14:27:56Z | 5770 | `95ac49a1ce767055a561b1b44432b09e8fdc18440daf69d1c8e082f80d794460` | 0.003419 | 0.003777 | ROWS 2 | COSTCENTRE 2 | 1 |
| L1 | 14:28:01Z | 7904 | `24c38c648eea077e59bb5c39f31b18bf35c18fb097157245ac8c837faf2de5f0` | 0.008715 | 0.009100 | ROWS 4 | LEDGER 4 | 1 |
| L2 | 14:28:05Z | 8906 | `9a4c13ddc10d232bdec187e42aa2237d26e1944a01c107f423c394b264b726f6` | 0.009074 | 0.009523 | ROWS 4 | LEDGER 4 | 1 |
| S1 | 14:28:09Z | 5694 | `bc2cc4d66b85882c5f0984ef66300658d1be4aa76aab1e37546870af6027c58f` | 0.006335 | 0.006698 | ROWS 2 | STOCKITEM 2 | 1 |
| S2 | 14:28:14Z | 6318 | `d0089e1da4fbe58081aa4430f1b19c334d59ea885b1d7a70ebf0dc113e10e727` | 0.005572 | 0.006108 | ROWS 2 | STOCKITEM 2 | 1 |
| S3 | 14:28:19Z | 6746 | `a15dd1831b87238fe4adc96cef2641ffaa152ab9e096694bab6a8bcb443107dd` | 0.005722 | 0.006133 | ROWS 2 | STOCKITEM 2 | 1 |
| C3 | 14:29:26Z | 14214 | `73f333261ad8167900d024854700019fdfa11b79868f3bb6d231bc90d7ac75fa` | 0.005963 | 0.006364 | ROWS 2 | COSTCENTRE 2 | 1 |
| L3 | 14:29:52Z | 127558 | `03c5fc0e57bfea4c488eee37c1649a5bb8b11e1545b517fb8603ba0e48134ded` | 0.015466 | 0.016398 | ROWS 4 | LEDGER 4 | 6 |
| S4 | 14:31:09Z | 28748 | `09bb9c7ac8aaffdc3fb8555395d73fad7e72d1bd3e8fc453a03bec6c38ba058b` | 0.007631 | 0.008259 | ROWS 2 | STOCKITEM 2 | 1 |
| M9 | 14:31:15Z | 5740 | `0ed6f8bbf50fea02841ea7f94fbf9f05fdb7e0b1b1958bc1a4032eb63a9390eb` | 0.005697 | 0.006097 | ROWS 1 | COMPANY 1 | 2 |
| U1 | not sent | | | | HELD | | | |
| U2 | not sent | | | | HELD | | | |
| MZ | 14:31:25Z | 5740 | `0ed6f8bbf50fea02841ea7f94fbf9f05fdb7e0b1b1958bc1a4032eb63a9390eb` | 0.004255 | 0.072120 | ROWS 1 | COMPANY 1 | 2 |

Every send answered with: curl exit 0, HTTP 200, `STATUS` 1, `LINEERROR` 0, `GATE PASS`, stops `[]`, notes `[]`.

Every row `GUID` prefix and every `BRIDGECOMPANYGUID` belongs to this book. C3, L3 and S4 were sent each on its own written go (`go-C3.txt`, `go-L3.txt`, `go-S4.txt`). U1 and U2 were held by `hold` (`o-U1.txt`, `o-U2.txt`).

### Marks

| read | NAME | GUID | ALTMSTID | ALTVCHID | LASTVOUCHERDATE |
|---|---|---|---|---|---|
| M0 | BRIDGE FEATURES LAB | `97b62ea6-ed02-43ca-939d-64194cff13a8` | 218 | (empty) | 20250401 |
| F1 | equal to M0 | | | | |
| M9 | equal to M0 | | | | |
| MZ | equal to M9 | | | | |

The M0, M9 and MZ answers are byte-identical (5740 bytes, the same sha256). Nothing in the book changed during Part 2.

### Collection attributes and the wide reads

- C1, C2 and C3: `MSTDEPTYPE` 32. L1, L2 and L3: `MSTDEPTYPE` 8. S1 to S4: `MSTDEPTYPE` 512. The Company reads carry none.
- C1 `CATEGORY` reads Primary Cost Category on 2 of 2 rows. `PARENT` reads BFL STAFF on 1 row and Primary on 1.
- L1 `PARENT` reads Indirect Expenses on 2 rows, Cash-in-Hand on 1 and Primary on 1.
- The wide reads list every child of each row (counts only):

  | read | rows | children per row | with data |
  |---|---|---|---|
  | CO | COMPANY 1 | 496 | 261 |
  | C3 | COSTCENTRE 2 | 81 each | 20 and 17 |
  | L3 | LEDGER 4 | 425, 425, 424 and 424 | |

  See each `o-` file's `STAR` lines.

## Answers kept on the lab PC

Every answer counts `PRIVATE` above 0, so no `a-` file is committed. `a-00.xml` and `a-CO.xml` stay by ID in any case. Each one kept is listed by bytes and sha256 in the per-send table above. The `o-` files print only tag names and the watched names' values.

## Screen findings (Part 1, TallyPrime 7.2 Silver)

`NOTES.md` has each step with times and the defaults seen. The main findings:

- **New company and F11:** a new company opens Company Features (F11) by itself, with GST at Yes by default. F11 has no budget switch and no BoM switch.
- **Price levels:** they are named under F11 > More Details > Price Levels, not at the F11 switch.
- **Bill of materials:** it is set under Stock Item > More Details > Show More > Components list (BoM).
- **Budget:** Create > Budget is listed only after the Create list's own Show More. The budget amount has no Dr/Cr marker.
- **Flat Rate pay head:** choosing Flat Rate opens a Calculation period field (Days, Fortnights, Months, Weeks; Days by default). Rounding Method defaults to Not Applicable.
- **Shut:** on the Company menu, Shut is Ctrl+F3. Alt+F3 is Select Company, and it lists every company in the data folder.

## Files

- **`log.txt`:** the check before each send, each send line, the U1 and U2 hold lines, and the port 9001 rows after the shut.
- **`r-<ID>.xml`:** the 18 request files. M0, F1, M9 and MZ are as filled with the book's GUID.
- **`o-<ID>.txt`:** the 18 count files.
- **`go-<ID>.txt`:** the go files for C3, L3 and S4.
- **`cap1216.py`:** the script as run.
- **`shots/`:** 34 screenshots.
  - Full-screen shots are cropped to the Tally window.
  - Three of them showed the company data path, and it is filled grey: `p1-1-company-accept.jpg`, `p1-2-f11-stop.jpg` and `p1-2-f11-after-before-accept.jpg`.
  - Three shots stay on the lab PC: Select Company as opened by Alt+F3, the Shut Company list, and Select Company after the shut. They show the data path, a company number or other books' names.
- **`SHA256.txt`:** the sha256 and bytes of every file in this folder, as committed. Git stores `log.txt` and the `o-` files with LF line ends; the lab PC copies use CRLF, so their bytes and sha256 differ from these.

## What this row does not measure

- No vouchers: no payroll voucher, no voucher with a price level, and no manufacturing journal.
- Any budget shape (U1 and U2 were held).
- Employee, PayHead and PriceLevel as collection types.
- More than one value per field.
- Gold, Education mode and other releases.
- Any client book.
