# Row cap1216: key one synthetic book with payroll, price levels, BOM and budgets, then read their shapes

Not for merge. Written 16 Dec 2026 against master `d09f3f237`. Section §12a.35 and its fixtures are cited from branch `d67/master-feature-field-names` at `6665e3a5d`, which is not merged yet. Part 1 keys masters on the screen into one new company. Part 2 sends `Export` reads only. Part 3 shuts the company. Nothing in this sheet imports, alters an existing company, deletes, backs up, restores or restarts anything. P1: these answers are the first evidence of these data shapes. No code is written from them until they are back and counted.

## Question

Row cap1215 read two books where payroll, price levels, BOM and budgets were off. It showed that most field names resolve. It could not show what the data looks like. This row asks: what does TallyPrime 7.2 Silver answer when the data exists?
1. payroll: an employee group, an employee and a pay head;
2. price levels and a price list;
3. a bill of materials on a stock item;
4. a budget with one amount.

The budget is keyed in Part 1 but **not read in this row**. No Tally document names `Budget` as a collection `TYPE`, and IMPLEMENTATION_GUIDE §5.3a (verified) says object names come only from Tally's documentation or screens, never from trying a name live. U1 and U2 are held. The budget stays in the book so a later row can read it once a source is found.

## Release and the book

- **Release:** TallyPrime 7.2 Silver, licensed, port 9001, as in row cap1215. If the title band shows Education mode, or a licence or activation prompt appears: STOP.
- **The book:** a NEW company, `BRIDGE FEATURES LAB`, made in Part 1. It is synthetic. It holds no real person, firm, PAN, GSTIN or address.
- **Never touch any other company.** Never load, key or alter `BRIDGE COST KEY LAB`, `BRIDGE SHAPE LAB` or any other existing company. Never shut a company this sheet did not load.
- **Never delete `BRIDGE FEATURES LAB`.** It is the evidence source for this row and for later rows. Never alter it after Part 2 starts.
- Its company GUID is not known yet. Send 00 reads it. The script then checks every later answer against it.

## Part 1: key the book (the only writes in this sheet)

**Every screen step below is UNVERIFIED.** Field names and the order of fields come from vendor knowledge, not from a measured screen on 7.2. If a screen differs from this sheet, or any field or prompt is not described here: STOP, take one screenshot, and ask the coordinator. Do not guess a value.

Rules for all of Part 1:
- No XML import, no `Import` or `Execute` request, no curl send. Keying is on Tally's screen only.
- Key one thing at a time. After each save, take one screenshot of the saved master (re-open it in Alter, look, then Esc out without changing anything) and note the time.
- Use only the names and amounts below. Leave every other field at its default or blank. Write down any default you see that this sheet does not name.
- No voucher is keyed.

**1.0 Preconditions.**
- Tally is at the Gateway with **no company loaded**. If any company is loaded: STOP and ask the coordinator.
- Open Select Company and look at the list. If `BRIDGE FEATURES LAB` is already there: STOP. Esc out without loading anything.

**1.1 Create the company.** Alt+K (Company) then Create. Every field below is UNVERIFIED: the list is what Tally is expected to ask for. Leave every field not named here at its default.
- Directory (data path): leave Tally's default. Never type a path, and never accept one that names a person.
- Company name: `BRIDGE FEATURES LAB`. Mailing name: as Tally fills it.
- Address, pincode, phone, mobile, e-mail, website: blank.
- Maintain: `Accounts with Inventory` (1.4 needs stock items). If the screen does not offer this choice, note what it shows.
- Statutory compliance: India. Leave GST and TDS off unless the screen will not go on without them; if it forces either, STOP and ask.
- State: blank if Tally allows it. If Tally will not save without a State, choose `Rajasthan` (the State the lab's synthetic books already use) and note it.
- Country: India (the default).
- Financial year beginning from: `1-4-2025`. Books beginning from: `1-4-2025`.
- Base currency: leave the default (expected `₹`, Indian Rupees). Note what it shows.
- No TallyVault password, no security control.
- Accept. If Tally then shows the Company Features (F11) screen on its own, go to 1.2 there.
- Screenshot the saved company. The data path and the company number stay on the lab PC. Do not write them into any committed file.

**1.2 F11 Company Features.** Turn on exactly these four. Leave every other feature as Tally shows it, and screenshot the whole F11 screen before and after.
- **Payroll:** `Maintain Payroll` Yes. Leave `Enable Payroll Statutory` (if shown) No.
- **Price levels (UNVERIFIED):** `Enable multiple Price Levels` Yes. In its sub-screen key one price level, `BFL WHOLESALE`. Price levels are company-wide and set under F11 (vendor help on exporting a price list). If F11 offers no place to name a price level: STOP. Do not look for another menu.
- **Bill of materials:** the BOM switch, if F11 shows one (the label is not known; it may be under `Show more features`). If F11 has none, note it; the BOM is then set in the stock item (1.4).
- **Budgets:** `Maintain Budgets and Controls` Yes (it may be under `Show more features`).
- GST: leave it off (No).
- Cost centres may turn on by themselves with payroll. Do not change them; note what the screen shows.
- If payroll, price levels or budgets cannot be found on F11: STOP.

**1.3 Unit.** Create, Unit.
- Type: Simple. Symbol: `Nos`. Formal name: `Numbers`. Number of decimal places: 0.
- A UQC field, if shown: `Not Applicable`.

**1.4 Two stock items, one with a BOM.** Create, Stock Item.
- `BFL COMPONENT`: Under `Primary`, Units `Nos`. No opening quantity.
- `BFL FINISHED`: Under `Primary`, Units `Nos`. No opening quantity.
  - `Set Components (BoM)`: Yes. (The field may sit behind F12 in the item screen. Unverified.)
  - BoM name: `BFL BOM ONE`. Unit of manufacture: 1.
  - One component row: item `BFL COMPONENT`, quantity 2. A godown column may appear: use the default `Main Location`. Type of item, if asked: `Component`.
- Screenshot each item after saving, and the BoM sub-screen.

**1.5 Price list.** Create, Price List (this menu item appears only with price levels on).
- Stock group: `Primary` or `All Items`, whichever the screen offers first. Price level: `BFL WHOLESALE`. Applicable from: `1-4-2025`.
- One row: `BFL FINISHED`, quantity limits blank, rate `100`, discount 0.
- Screenshot the saved price list.

**1.6 Employee group and employee.** Create, Employee Group; then Create, Employee.
- Group: `BFL STAFF`, under `Primary`. Category, if asked: the default (`Primary Cost Category`).
- Employee: `BFL EMPLOYEE ONE`, under `BFL STAFF`, Date of joining `1-4-2025`.
- Leave every personal field blank: no PAN, Aadhaar, bank, address, phone, e-mail, date of birth or father's name.

**1.7 Pay head with a non-default calculation type.** Create, Pay Head.
- Name: `BFL BASIC PAY`. Pay head type: `Earnings for Employees`. Income type, if asked: `Fixed`. Under: `Indirect Expenses`.
- Affect net salary: Yes. Use for gratuity: No. Income tax details, if asked: No.
- **Calculation type:** first note which option Tally highlights as the default. Then choose `As User Defined Value`. If `As User Defined Value` is the highlighted default, choose `Flat Rate` instead.
- Rounding: leave the default.
- Screenshot the saved pay head, with the calculation type visible.

**1.8 Ledger for the budget line.** Create, Ledger.
- `BFL OFFICE EXPENSE`, under `Indirect Expenses`. If asked whether cost centres apply: No. No opening balance.
- This ledger exists only so the budget has a line.

**1.9 Budget with one amount.** Create, Budget (this menu item appears only with budgets on). This row does not read the budget (see Question). It is keyed now so a later row can read it.
- Name: `BFL BUDGET ONE`. Under: `Primary`. Period: from `1-4-2025` to `31-3-2026`.
- Set budgets of ledgers: Yes. The kind, if asked: `On Nett Transactions`. One row: `BFL OFFICE EXPENSE`, type `On Nett Transactions`, amount `1000` Dr.
- Groups and cost centres: No.
- Screenshot the saved budget and its ledger sub-screen.

**1.10 End of keying.** Back to the Gateway with `BRIDGE FEATURES LAB` still loaded, and no other company. Press nothing more on Tally until Part 2 ends. Part 2 starts from here.

## Kit

One file, `cap1216.py`, Python 3 standard library only, printed at the end of this sheet.
- It holds every request body as text and the expected byte count and sha256 of each encoded body.
- It encodes each body as UTF-16LE with a BOM. Send 00 equals the committed `note-days/shape_lab_company_list_request.utf16le.xml` byte for byte (2524 bytes, `9df2a53f…`).
- Four bodies (M0, F1, M9, MZ) hold the placeholder GUID `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`. `make` checks these templates but writes no request file for them. At send time the script takes the company GUID that 00 read, checks it is a plain lowercase GUID, puts it in place of the placeholder, writes `r-<ID>.xml`, and logs its bytes and sha256. The byte count does not change; the sha256 does.

Steps:
1. Preflight: `python --version` must print Python 3.7 or later, and `curl.exe --version` must print a version. If either is missing: STOP (no installs in this row).
2. In a new empty folder `cap1216\`, save the script from the block at the end of this sheet as UTF-8. Saved with LF line ends it is 31372 bytes, sha256 `d977f6e857894b9f1b419075455342405e3963e7c0ff0efe6e524dd94389920f`. A copy that differs only in CRLF line ends is acceptable. `make` is the gate for the request bodies.
3. Run `python -I cap1216.py make`. Every line must say `OK` and the last line `MAKE OK`, with byte counts and sha256 equal to the table below. Anything else: STOP.
4. Commands, one per line, in the order of the table below:
   - `python -I cap1216.py send <ID>` sends one request.
   - `python -I cap1216.py hold <ID>` records a GO send as held and sends nothing. Use it only when the coordinator holds that ID (see "GO sends").
   - `python -I cap1216.py count <file> <ID>` recounts a saved answer and sends nothing.
   - Every file (`r-`, `a-`, `o-`, `go-`, `log.txt`, `.pending`) is read and written in the script's own folder.
5. What `send` does:
   - It sends with `curl.exe -sS -H "Content-Type: text/xml; charset=utf-16" --data-binary @r-<ID>.xml -o a-<ID>.xml` to `http://127.0.0.1:9001`, with no client time limit. A client timeout does not cancel Tally's work.
   - Before the send it creates `.pending` with exclusive create. It removes `.pending` only on curl exit 0 with HTTP 200, an answer file present and the count written.
   - It appends one line to `log.txt` with UTC start and end, curl exit, HTTP code, time to first byte, total seconds, bytes and the request's sha256.
   - It counts the answer and keeps the count in `o-<ID>.txt`. The last line is a `RESULT` line: verdict, rows, MARKS and any STOP reasons.
   - It exits 0 only when the answer passes every check. Otherwise it prints `STOP:` and exits non-zero.
6. The script refuses to send, printing `STOP:`:
   - while `.pending` exists;
   - an ID that already has `a-<ID>.xml` or `o-<ID>.txt` (never resend);
   - an ID while any earlier ID lacks a `RESULT` line, or ended other than `ROWS` or `EMPTY`, or has a STOP reason. A held GO send counts as done;
   - M0, F1, M9 or MZ without a clean company GUID from 00;
   - a GO send without its GO file;
   - U1 or U2, ever: they are held in this row (§5.3a). Run `hold U1` and `hold U2`;
   - a request file that is missing or differs from the sheet.

Watch Tally's screen during every send. Look at it again before the next one.

## How an answer is counted (P5)

The script never searches for substrings in the answer. It reads the whole file, records its bytes and sha256, decodes it as UTF-16LE, blanks control-character references such as `&#4;`, drops raw control characters, parses the XML and counts elements by their place in the tree.

It prints:
- `ROOT`, `STATUS`, the number of `LINEERROR` elements, and the number of `COLLECTION` elements (for CO, the Object read: `TALLYMESSAGE` elements);
- `CONTAINER attrs` (`MSTDEPTYPE` and the like);
- `ROWS`: the direct children of the `COLLECTION` (for CO, of the one `TALLYMESSAGE`), counted by tag;
- the `BRIDGECOMPANYGUID` values and each row's GUID prefix, with counts;
- on 00: NAME, GUID, BOOKSFROM, PRODUCTNAME, EDUMODE, SILVER, GOLD and the release. Never the company number;
- `PRIVATE n`: how many elements the answer holds that may identify the licensee or a person (see Record);
- on M0, F1, M9 and MZ: `MARKS` (NAME, GUID, ALTVCHID, ALTMSTID, LASTVOUCHERDATE) and `FLAGS` (each `IS…`, `USE…` and `PREV…` value);
- `ADDED` for each watched name: rows, present, with data, placeholder-only, up to 40 inner tags and up to 20 values;
- `STAR` for CO, C3, L3 and S4: for up to 12 rows, each row's child count and the tag names that hold data (up to 80), and for each `.LIST` child with data, the inner tag names (up to 40). Tag names only, never values, because these answers may hold the company number;
- a `VERDICT`.

| VERDICT | Meaning |
|---|---|
| `ROWS n` | complete envelope, `STATUS` 1, no `LINEERROR`, exactly one `COLLECTION` (CO: one `TALLYMESSAGE`) holding n rows |
| `EMPTY` | the same, with an empty container. A real "none" |
| `FAILED` | a bare envelope, no `STATUS` 1, a `LINEERROR`, or not exactly one container. Never "none" |
| `UNPARSED` | the bytes do not decode or parse. Never 0 rows |

A curl failure, a non-200 answer, a missing answer file or a `.pending` left behind is a failed send. It is never 0 rows.

**Each watched name on a send with rows has one of three outcomes.** A send with no rows says `NO ROWS TO CARRY IT`.

| Outcome | What the answer shows | What it means |
|---|---|---|
| (a) `RESOLVED WITH DATA` | the element, or something inside it, has text on some row | the name resolves; for a logical field the value is the data |
| (b) `RESOLVED, NO DATA` | the element is present with no text on every row (for example five spaces, as `FULLPRICELIST.LIST` was on cap1215's book) | the name resolves; nothing is set |
| (c) `NOT ESTABLISHED` | the element is absent on every row | never "empty". A collection `FETCH` leaves unset values out (§8.1), so an unset field and an unknown name may look the same |

The counter was dry-run in a scratch folder through the whole order against a stub that stands in for curl, and on the committed pilot-lab Company Object answer (85,890 bytes) under ID CO: `ROWS 1`, 480 children, `PRICELEVEL.LIST` outcome (b), and a STOP for the other book's GUID, as it should.

## Stop rules (any one ends the sheet; report, resend nothing)

Rules 1 to 3 and 7 are the person's. Rules 4 to 6 are also enforced by the script: it prints `STOP:`, exits non-zero, writes the reason into `o-<ID>.txt`, and refuses every later send.

1. **Any dialog or message box on Tally's screen** during Part 2. A collection naming an object type Tally does not have gets no HTTP answer and a modal on Tally's screen instead (IMPLEMENTATION_GUIDE §5.3a). Press no key and click nothing. Take one screenshot of Tally's window. Send nothing more, and report. A person clears the dialog on the coordinator's word; the gateway stays blocked until then.
2. **A send still running after 30 s:** do not kill it. Let it finish, record it, then send nothing more.
3. **No answer after 15 minutes:** press nothing and kill nothing. Take one screenshot and ask the coordinator.
4. **A failed send (script):** curl exit not 0, HTTP not 200, no answer file, VERDICT `FAILED` or `UNPARSED`, an unexpected `LINEERROR`, a `.pending` left behind, or an `o-<ID>.txt` with no `RESULT` line.
5. **A wrong book (script):**
   - 00 must be exactly one `COMPANY` row: NAME `BRIDGE FEATURES LAB`, a plain GUID, EDUMODE `No`, SILVER `Yes`. Anything else means another company is loaded, or the licence is not the expected one. A BOOKSFROM other than `20250401` is printed as a `NOTE`; report it.
   - Every later row's `BRIDGECOMPANYGUID` (where the body computes it) must equal the 00 GUID, and every row's `GUID` must start with it. A row without a `GUID` is a STOP where the body asks for one.
   - M0, F1, CO, M9 and MZ must be exactly one `COMPANY` row with that GUID. M0, F1, M9 and MZ need a non-empty `ALTMSTID`. `ALTVCHID` may be absent on a book with no voucher; it is still compared.
6. **The book changed during Part 2 (script):** MARKS at F1 differ from M0, at M9 from M0, or at MZ from M9. Report a possible write. A write during CO to S4 is caught only at M9.
   - Also a STOP: an extension that comes back `EMPTY` while its control had rows (F1 against M0; C2 and C3 against C1; L2 and L3 against L1; S2, S3 and S4 against S1).
7. Education mode, a licence or activation prompt, a second company loaded, a second Bridge process or client sending to 9001, a restart of Tally or Windows, or anything this sheet does not describe.

Never retry automatically, never change a request in the lab, never edit or delete an `o-`, `a-` or `.pending` file, and never restart Tally or the lab session.

## Part 2: the reads, in order (the script enforces the order)

**Precondition, before 00.** Open Task Manager, or run `tasklist`, and look for the Bridge app, `bridge_mcp`, or any other program that could send to port 9001. If one is running: STOP and ask the coordinator. Do not close it yourself.

`BRIDGE FEATURES LAB` stays loaded alone from Part 1. Bytes and sha256 are of the encoded request (UTF-16LE with BOM). For M0, F1, M9 and MZ they are of the template; the filled body has the same byte count and its sha256 is in `log.txt`.

| ID | Read | Bytes | sha256 | Confidence |
|---|---|---|---|---|
| 00 | company identity: the loaded company list | 2524 | `9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8` | byte-equal to committed `shape_lab_company_list_request` |
| M0 | marks m0: Company features, GUID-filtered | 1894 | `6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736` | PARTIAL (§12a.18); company name and GUID changed |
| F1 | M0 plus `ISBOMON, USEPRICELEVELS, PREVISBUDGETSON, PRICELEVEL.LIST`; MARKS must equal M0 | 2012 | `2f3a937ea43612078f7bf3d4eae004fe7e40469a7183466d658d00ca5d151ff3` | PARTIAL (§12a.35, 7.2, features off); company and GUID changed |
| CO | Company Object export, `FETCH *` | 762 | `f7dcb25dc09a518e029c71da4ba295815e1b3e8f10894511042ca1aacb18a1e4` | committed pilot-lab capture (7.1); company name changed |
| C1 | cost centres (control) | 1156 | `fa4792ee52d5303609957d10359093e1aab3ea711d5bee85661068c6de0b39cc` | PARTIAL (§12a.17); company changed |
| C2 | C1 plus `FORPAYROLL` | 1180 | `67627fe82fee3bb44707ecf10495134f0d29b6b969510a7440313ae4dcbdd0ce` | PARTIAL (§12a.35, 7.2); company changed |
| L1 | ledgers (control) | 1284 | `87f1a55540fb4a129eafeb02332613f92e4dea0c981f9e770cf8ede261178386` | committed pilot-lab capture, same names; **no reference entry**; company and dates (2025-26) as cap1215 |
| L2 | L1 plus `PAYTYPE, CALCULATIONTYPE, FORPAYROLL` | 1360 | `818be1d101c128db25f5f4bf95f2a2aef421a13b7975e7acfef99f5da04bff2c` | PARTIAL (§12a.35, 7.2); company changed |
| S1 | stock items (control) | 1198 | `304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1` | PARTIAL (§12a.22); company changed |
| S2 | S1 plus `FULLPRICELIST.LIST` | 1238 | `c0e3d868d76e8871f53ba9e688882d5fafcbc341fdfaf42bc1e4d7e815e22c88` | PARTIAL (§12a.35, 7.2); company changed |
| S3 | S1 plus `MULTICOMPONENTLIST.LIST` | 1248 | `e3b312b75991263904360a6800e1c5875bbef57ca10151484201f87fd94d76a0` | PARTIAL (§12a.35, 7.2); company changed |
| C3 | C1 with `NATIVEMETHOD *` in place of `FETCH` | 1092 | `491ef933ece42d8c5daaf512f48bd5a9b8b6c751124894e81ce43673063f5a9b` | UNVERIFIED on this type (§12a.19 form). **GO** |
| L3 | L1 with `NATIVEMETHOD *` in place of `FETCH` | 1094 | `7be52a62e6286379c6277141d441de44f36399c572fb5bb8d02c8074ef72e55d` | UNVERIFIED on this type (§12a.19 form). **GO** |
| S4 | S1 with `NATIVEMETHOD *` in place of `FETCH` | 1086 | `ed963e7206deee954260caa0e1ea25f553499b674757e7c9810fbbbda03d1074` | UNVERIFIED on this type (§12a.19 form). **GO** |
| M9 | marks mend (same bytes as M0) | 1894 | `6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736` | as M0 |
| U1 | budgets: a `Budget` collection, common master fields | 1108 | `93444275fada9eb00bbca6d4b180525a143dc99f7d6f3894b6552a6d1e46fe5d` | **HELD**: unsourced type (§5.3a); `hold U1`, never sent |
| U2 | U1 with `NATIVEMETHOD *` in place of `FETCH` | 1064 | `11ed9287ff4d18e0214f4b8a902da71961fe1c231f310f90dbc8d84bd94a03e3` | **HELD**: unsourced type (§5.3a); `hold U2`, never sent |
| MZ | marks at the end (same bytes as M0) | 1894 | `6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736` | as M0 |

Dates: L1, L2 and L3 carry `SVFROMDATE` 20250401 and `SVTODATE` 20260331, the dates of the committed L2 request (`ledgers-payroll-fields`, cap1215) and this book's first year. The committed L1 request (`pilot-lab-audit-ledgers`) carries 20260401 to 20270331; L1 differs from it in the dates only, so all three ledger reads share one date window (P6). The other reads carry no dates, as their committed requests.

**One variable at a time (P6).** Each extension reads the same collection as its control and differs only in the names it adds. C3, L3 and S4 replace the control's `FETCH` with `<NATIVEMETHOD>*</NATIVEMETHOD>` and keep the same ID, name, `COMPUTE` and dates. F1 adds four names in one send, as cap1215's A01 did; each name is reported on its own line.

**Rows against the control.** An extension's `ROWS` should equal its control's. An `EMPTY` extension whose control had rows is a STOP. Any other difference prints a `NOTE`: report it, with both counts. It is not a STOP.

**Where each name sent comes from.**

| Name sent | Where it is sourced |
|---|---|
| `TYPE` Company; `NATIVEMETHOD` NAME, GUID, COMPANYNUMBER, BOOKSFROM, PRODUCTNAME and the four `COMPUTE`s (00) | committed capture `note-days/shape_lab_company_list_request.utf16le.xml`, byte-equal |
| `TYPE` Company; the M0 `FETCH` list and the GUID filter (M0, M9, MZ) | committed capture `company_features_shape_lab_request.utf16le.xml`; reference §12a.18 and §12a.7 |
| `ISBOMON`, `USEPRICELEVELS`, `PREVISBUDGETSON`, `PRICELEVEL.LIST` (F1) | committed capture `agent/pilot-lab/pilot-lab-company-object.utf16le.xml` (7.1); reference §12a.35 (7.2, lab-reported answers, not committed) |
| `SUBTYPE` Company, `FETCH *` (CO) | committed capture `agent/pilot-lab/pilot-lab-company-object.request.utf16le.xml`; only the company name changed |
| `TYPE` CostCentre and the C1 `FETCH` list | committed capture `masters_cost_centres_request.utf16le.xml`; reference §12a.17 |
| `FORPAYROLL` on CostCentre (C2) | committed capture `native/master-feature-fields/cost-centres-forpayroll` (7.2); reference §12a.35 |
| `TYPE` Ledger and the L1 `FETCH` list | committed capture `agent/audit-read-pilot-lab/pilot-lab-audit-ledgers.request.utf16le.xml` (same names; dates changed as above); no reference entry |
| `PAYTYPE`, `CALCULATIONTYPE`, `FORPAYROLL` on Ledger (L2) | committed captures `native/master-feature-fields/ledgers-payroll-fields` (7.2) and `native/master_fields_lab_partial_alter_before.response.xml`; reference §12a.35 |
| `TYPE` StockItem and the S1 `FETCH` list | committed capture `masters_stock_items_request.utf16le.xml`; reference §12a.22 |
| `FULLPRICELIST.LIST` (S2), `MULTICOMPONENTLIST.LIST` (S3) | committed captures `native/master-feature-fields/stock-items-fullpricelist` and `-multicomponentlist` (7.2); reference §12a.35 |
| `NATIVEMETHOD *` on CostCentre, Ledger, StockItem (C3, L3, S4) | the form is in reference §12a.19 (Company and TaxUnit collections, 7.1). **Unmeasured on these types. GO send** |
| `TYPE` Budget, with the common master `FETCH` names (U1) and with `NATIVEMETHOD *` (U2) | **unsourced** as a collection type: no Tally document names it, and the reference says "budgets — never probed". **HELD in this row (§5.3a); never sent** |

Paths of committed captures are under `src-tauri/crates/bridge-tally-protocol/tests/fixtures/`. The `master-feature-fields` captures and §12a.35 are on branch `d67/master-feature-field-names` at `6665e3a5d`; the rest are on master `d09f3f237`. Employee, PayHead and PriceLevel collection types are not sent: no source names them.

## GO sends: C3, L3 and S4; holds: U1 and U2

- When the next ID is a GO send, stop and ask the coordinator for that ID's GO. Wait. Do not go on to a later ID.
- On a GO, write a file `go-<ID>.txt` in the script's folder holding the line `GO <ID>` (for example `GO C3`), then `send <ID>`. One GO file covers one ID only.
- If the coordinator holds that ID, run `hold <ID>`. It writes `o-<ID>.txt` with the verdict `HELD`, sends nothing, and lets the order go on. A held ID can never be sent later in this folder.
- A GO send is watched: a person stays at Tally's screen for it.

### The budget reads (U1, U2): held in this row

After M9, run `python -I cap1216.py hold U1`, then `python -I cap1216.py hold U2`, then send MZ. Do not ask for a GO. The script refuses `send U1` and `send U2` whatever GO file exists.

Why: IMPLEMENTATION_GUIDE §5.3a (verified) says object names come only from Tally's documentation or screens, never from trying a name live. A wrong collection `TYPE` raises a modal on Tally's screen with no HTTP answer, and the gateway is blocked until a person acts there (P7). No Tally document names `Budget` as a collection `TYPE`; the only sources seen are third-party import templates, which use a `BUDGET` object with `BUDGETPERIODS.LIST`. That is not a Tally source.

The two bodies stay in the script, pinned by bytes and sha256, so a later row can send them once a Tally source names the type. The budget keyed in 1.9 stays in the book for that row.

## EXPECT (all UNVERIFIED: no answer from this book exists yet)

- **00:** `ROWS 1`, NAME `BRIDGE FEATURES LAB`, BOOKSFROM `20250401`, EDUMODE `No`, SILVER `Yes`. Record the GUID and the release it prints.
- **M0:** `ROWS 1` with MARKS. `LASTVOUCHERDATE` and `ALTVCHID` may be absent (no vouchers).
- **F1:** MARKS equal to M0. `ISPAYROLLON`, `ISBOMON`, `USEPRICELEVELS`, `PREVISBUDGETSON` each outcome (a). Report each value: `Yes` would be the first sighting of these flags following their F11 setting. `PRICELEVEL.LIST` (a) with `BFL WHOLESALE`, or (c) as on cap1215's books.
- **CO:** `ROWS 1`. Record the `STAR` lines and the `ADDED` values. `PRICELEVEL.LIST` should now hold `BFL WHOLESALE`.
- **C1, C2, C3:** about 2 `COSTCENTRE` rows (`BFL STAFF` and `BFL EMPLOYEE ONE`), if payroll employees are cost centres. That is vendor knowledge only. `FORPAYROLL` should read `Yes` on them. A different count is a finding, not a STOP.
- **L1, L2, L3:** about 4 `LEDGER` rows (`Cash`, `Profit & Loss A/c`, `BFL BASIC PAY`, `BFL OFFICE EXPENSE`). On `BFL BASIC PAY`: `PAYTYPE` should name the earnings type. `CALCULATIONTYPE`: §12a.35 found it absent or empty on ledgers with no pay head set; this row checks whether a set value (the type keyed in 1.7) appears. Record per name: (a), (b) or (c). Whether L3 shows any budget detail on `BFL OFFICE EXPENSE` is not known.
- **S1 to S4:** 2 `STOCKITEM` rows. On `BFL FINISHED`: `FULLPRICELIST.LIST` and `MULTICOMPONENTLIST.LIST` outcome (a), with their inner tags. These inner tags are the first evidence of the price-list and BOM shapes.
- **M9:** MARKS equal to M0.
- **U1, U2:** `HELD` (nothing sent).
- **MZ:** MARKS equal to M9.

## Part 3: shut the company

- After MZ (or after any STOP, once the coordinator says so), shut `BRIDGE FEATURES LAB`: Alt+F3 or the Company menu, Shut. Back to Select Company, with no company loaded.
- If the Shut box lists any other company: STOP, with no key pressed.
- **Never delete `BRIDGE FEATURES LAB`.** Never alter it again. It is the source of this row's evidence and of later rows on these features.

## Record

Commit these to a lab branch `lab/cap1216-answers`. Push only after the coordinator's yes per commit sha.
- `log.txt`, every `r-<ID>.xml` (the filled M0, F1, M9 and MZ included), every `o-<ID>.txt`, every `a-<ID>.xml` allowed by the next bullet, and every `go-<ID>.txt`.
- The `cap1216.py` used, with its sha256.
- The Part 1 screenshots and the note of defaults seen, with times. Crop or leave out any part of a screen that shows the data path, the company number, the licence, a serial number, an e-mail address or an account.
- **Answers that stay on the lab PC.**
  - `a-00.xml` and `a-CO.xml` stay, by ID, whatever their count. The Company Object holds licence and contact fields.
  - Any other `a-<ID>.xml` whose count shows `PRIVATE` above 0 stays too. `PRIVATE n` counts these elements: `COMPANYNUMBER`, `CMPNUMSTR`, `ADMINEMAILID`, `ACCOUNTID`, `SERIALNUMBER`, `USERACCOUNTIDS.LIST`, `EMAIL`, `PHONENUMBER`, and any tag starting `PERSONRESPONSIBLE`. It counts them when present, even if empty. Expect M0, F1, M9 and MZ to stay (they fetch `CompanyNumber`), and possibly C3, L3 and S4.
  - Report each kept file by bytes and sha256. The `o-` files print tag names and the watched names' values only, never a value of those elements, and may be committed.

For each send, the report gives: ID, bytes, sha256; seconds to first byte and in total; VERDICT, `ROWS` by tag and the container attributes; for each watched name, the outcome with inner tags and values; the `STAR` lines; MARKS at M0, F1, M9 and MZ.

## What this row does not measure

- **Voucher-side use:** no payroll voucher, no voucher with a price level, no manufacturing journal with the BOM. Those are later write rows.
- **Payslips, attendance and payroll reports.** No attendance type is keyed.
- **Employee, PayHead and PriceLevel as collection types.** No source names them, so none is sent.
- **Any budget shape.** U1 and U2 are held (§5.3a). Whether L3 shows budget detail on a ledger is not known.
- **Names that come back (c).** Absent does not prove a name unknown, nor a field unset.
- **Whether an F11 flag follows its screen setting** beyond the one `Yes` this book gives each flag.
- Gold, Education mode, other releases, a client book, and more than one value per field.

## `cap1216.py` (save as UTF-8; the bodies and their sha256 are checked by `make`)

```python
# cap1216.py: one-file kit for the read sheet cap1216 (part 2: Export reads only). Python 3.7+ stdlib only.
#   python -I cap1216.py make              writes r-<ID>.xml (UTF-16LE with BOM) and checks bytes and sha256
#   python -I cap1216.py send <ID>         one POST with curl.exe; answer to a-<ID>.xml; count kept in o-<ID>.txt
#   python -I cap1216.py hold <ID>         records a GO-gated send as held (sends nothing), so the order can go on
# U1 and U2 (TYPE Budget) are never sent by this script: no Tally source names the type (IMPLEMENTATION_GUIDE 5.3a); hold them.
#   python -I cap1216.py count <file> [ID] count an answer (no send); with an ID it also runs that ID's answer checks
# Every file is read and written in this script's own folder, whatever the current folder is.
# Bodies holding the placeholder GUID (M0, F1, M9, MZ) get the company GUID that send 00 read, at send time.
import hashlib, json, os, re, subprocess, sys, time, xml.etree.ElementTree as ET
HERE = os.path.dirname(os.path.abspath(__file__))
def P(name): return os.path.join(HERE, name)
URL = 'http://127.0.0.1:9001'
COMPANY = 'BRIDGE FEATURES LAB'
BOOKSFROM = '20250401'
PH = 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'   # 36 characters, as a GUID; never sent
B = {
    '00': r'''<ENVELOPE>
    <HEADER>
        <VERSION>1</VERSION>
        <TALLYREQUEST>Export</TALLYREQUEST>
        <TYPE>Collection</TYPE>
        <ID>BridgeCompanyExtent</ID>
    </HEADER>
    <BODY>
        <DESC>
            <STATICVARIABLES>
                <SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>
            </STATICVARIABLES>
            <TDL>
                <TDLMESSAGE>
                    <COLLECTION NAME="BridgeCompanyExtent" ISMODIFY="No" ISINITIALIZE="Yes">
                        <TYPE>Company</TYPE>
                        <NATIVEMETHOD>NAME</NATIVEMETHOD>
                        <NATIVEMETHOD>GUID</NATIVEMETHOD>
                        <NATIVEMETHOD>COMPANYNUMBER</NATIVEMETHOD>
                        <NATIVEMETHOD>BOOKSFROM</NATIVEMETHOD>
                        <NATIVEMETHOD>PRODUCTNAME</NATIVEMETHOD>
                        <COMPUTE>EduMode : $$LicenseInfo:IsEducationalMode</COMPUTE>
                        <COMPUTE>Silver : $$LicenseInfo:IsSilver</COMPUTE>
                        <COMPUTE>Gold : $$LicenseInfo:IsGold</COMPUTE>
                        <COMPUTE>BridgeRelease : @@VersionReleaseString</COMPUTE>
                    </COLLECTION>
                </TDLMESSAGE>
            </TDL>
        </DESC>
    </BODY>
</ENVELOPE>''',
    'M0': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>BridgeCompanyFeaturesV1</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeCompanyGuidFilter">$GUID = "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"</SYSTEM><COLLECTION NAME="BridgeCompanyFeaturesV1" ISMODIFY="No"><TYPE>Company</TYPE><FETCH>Name, GUID, CompanyNumber, BooksFrom, LastVoucherDate, ALTVCHID, ALTMSTID, CURRENCYNAME, ISACCOUNTINGON, ISINVENTORYON, ISINTEGRATED, ISBILLWISEON, ISALLBILLWISEON, ISCOSTCENTRESON, ISBATCHWISEON, ISGSTON, ISGSTCLASSIFON, ISTDSON, ISTCSON, ISPAYROLLON, ISEDITLOGON, ISJOBCOSTINGON, ISCOSTTRACKINGON, ISTRACKVOUCHERSON, ISISOCURRENCYAPPLICABLE</FETCH><FILTERS>BridgeCompanyGuidFilter</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'F1': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>BridgeCompanyFeaturesV1</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeCompanyGuidFilter">$GUID = "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx"</SYSTEM><COLLECTION NAME="BridgeCompanyFeaturesV1" ISMODIFY="No"><TYPE>Company</TYPE><FETCH>Name, GUID, CompanyNumber, BooksFrom, LastVoucherDate, ALTVCHID, ALTMSTID, CURRENCYNAME, ISACCOUNTINGON, ISINVENTORYON, ISINTEGRATED, ISBILLWISEON, ISALLBILLWISEON, ISCOSTCENTRESON, ISBATCHWISEON, ISGSTON, ISGSTCLASSIFON, ISTDSON, ISTCSON, ISPAYROLLON, ISEDITLOGON, ISJOBCOSTINGON, ISCOSTTRACKINGON, ISTRACKVOUCHERSON, ISISOCURRENCYAPPLICABLE, ISBOMON, USEPRICELEVELS, PREVISBUDGETSON, PRICELEVEL.LIST</FETCH><FILTERS>BridgeCompanyGuidFilter</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'CO': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Object</TYPE><SUBTYPE>Company</SUBTYPE><ID TYPE="Name">BRIDGE FEATURES LAB</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><FETCHLIST><FETCH>*</FETCH></FETCHLIST></DESC></BODY></ENVELOPE>',
    'C1': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Centres</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Centres" ISMODIFY="No"><TYPE>CostCentre</TYPE><FETCH>NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'C2': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Centres</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Centres" ISMODIFY="No"><TYPE>CostCentre</TYPE><FETCH>NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID, FORPAYROLL</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'L1': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Audit Ledgers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250401</SVFROMDATE><SVTODATE TYPE="Date">20260331</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Audit Ledgers" ISMODIFY="No"><TYPE>Ledger</TYPE><FETCH>NAME, GUID, MASTERID, PARENT, OPENINGBALANCE, ISBILLWISEON, PARTYGSTIN, INCOMETAXNUMBER, LEDGSTREGDETAILS.LIST</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'L2': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Audit Ledgers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250401</SVFROMDATE><SVTODATE TYPE="Date">20260331</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Audit Ledgers" ISMODIFY="No"><TYPE>Ledger</TYPE><FETCH>NAME, GUID, MASTERID, PARENT, OPENINGBALANCE, ISBILLWISEON, PARTYGSTIN, INCOMETAXNUMBER, LEDGSTREGDETAILS.LIST, PAYTYPE, CALCULATIONTYPE, FORPAYROLL</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'S1': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'S2': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST, FULLPRICELIST.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'S3': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST, MULTICOMPONENTLIST.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'C3': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Centres</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Centres" ISMODIFY="No"><TYPE>CostCentre</TYPE><NATIVEMETHOD>*</NATIVEMETHOD><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'L3': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Audit Ledgers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250401</SVFROMDATE><SVTODATE TYPE="Date">20260331</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Audit Ledgers" ISMODIFY="No"><TYPE>Ledger</TYPE><NATIVEMETHOD>*</NATIVEMETHOD></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'S4': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><NATIVEMETHOD>*</NATIVEMETHOD><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'U1': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Budgets</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Budgets" ISMODIFY="No"><TYPE>Budget</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'U2': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Budgets</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE FEATURES LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Budgets" ISMODIFY="No"><TYPE>Budget</TYPE><NATIVEMETHOD>*</NATIVEMETHOD><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
}
B['M9'] = B['M0']; B['MZ'] = B['M0']
SAMEBYTES = {'M9': 'M0', 'MZ': 'M0'}
SHA = {
    '00': (2524, '9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8'),
    'M0': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'F1': (2012, '2f3a937ea43612078f7bf3d4eae004fe7e40469a7183466d658d00ca5d151ff3'),
    'CO': (762, 'f7dcb25dc09a518e029c71da4ba295815e1b3e8f10894511042ca1aacb18a1e4'),
    'C1': (1156, 'fa4792ee52d5303609957d10359093e1aab3ea711d5bee85661068c6de0b39cc'),
    'C2': (1180, '67627fe82fee3bb44707ecf10495134f0d29b6b969510a7440313ae4dcbdd0ce'),
    'L1': (1284, '87f1a55540fb4a129eafeb02332613f92e4dea0c981f9e770cf8ede261178386'),
    'L2': (1360, '818be1d101c128db25f5f4bf95f2a2aef421a13b7975e7acfef99f5da04bff2c'),
    'S1': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'S2': (1238, 'c0e3d868d76e8871f53ba9e688882d5fafcbc341fdfaf42bc1e4d7e815e22c88'),
    'S3': (1248, 'e3b312b75991263904360a6800e1c5875bbef57ca10151484201f87fd94d76a0'),
    'C3': (1092, '491ef933ece42d8c5daaf512f48bd5a9b8b6c751124894e81ce43673063f5a9b'),
    'L3': (1094, '7be52a62e6286379c6277141d441de44f36399c572fb5bb8d02c8074ef72e55d'),
    'S4': (1086, 'ed963e7206deee954260caa0e1ea25f553499b674757e7c9810fbbbda03d1074'),
    'U1': (1108, '93444275fada9eb00bbca6d4b180525a143dc99f7d6f3894b6552a6d1e46fe5d'),
    'U2': (1064, '11ed9287ff4d18e0214f4b8a902da71961fe1c231f310f90dbc8d84bd94a03e3'),
}
ORDER = ['00', 'M0', 'F1', 'CO', 'C1', 'C2', 'L1', 'L2', 'S1', 'S2', 'S3', 'C3', 'L3', 'S4', 'M9', 'U1', 'U2', 'MZ']
FILL = ['M0', 'F1', 'M9', 'MZ']          # bodies that get the GUID from send 00 at send time
# names whose presence on each row is reported (the variable each send adds, or the names a NATIVEMETHOD * read should show)
FEAT = ['ISBOMON', 'USEPRICELEVELS', 'PREVISBUDGETSON', 'PRICELEVEL.LIST', 'ISPAYROLLON', 'ISCOSTCENTRESON']
ADDED = {'F1': FEAT, 'CO': FEAT, 'C1': ['CATEGORY', 'PARENT'], 'C2': ['FORPAYROLL'], 'C3': ['FORPAYROLL', 'CATEGORY', 'PARENT'],
         'L1': ['PARENT'], 'L2': ['PAYTYPE', 'CALCULATIONTYPE', 'FORPAYROLL'], 'L3': ['PAYTYPE', 'CALCULATIONTYPE', 'FORPAYROLL', 'PARENT'],
         'S2': ['FULLPRICELIST.LIST'], 'S3': ['MULTICOMPONENTLIST.LIST'], 'S4': ['FULLPRICELIST.LIST', 'MULTICOMPONENTLIST.LIST'],
         'U1': ['PARENT'], 'U2': ['PARENT']}
STAR = ['CO', 'C3', 'L3', 'S4', 'U2']    # print each row's tags that hold data (tag names only, never values)
OBJECT = ['CO']                          # an Object export: rows are the children of one TALLYMESSAGE
MARKS = ['NAME', 'GUID', 'ALTVCHID', 'ALTMSTID', 'LASTVOUCHERDATE']
GO = ['C3', 'L3', 'S4', 'U1', 'U2']      # sent only on a coordinator's GO
NEVER = ['U1', 'U2']                     # held in this row: Budget as a TYPE has no Tally source (5.3a); send refuses them
KEEP = ['00', 'CO']                      # answers that stay on the lab PC whatever their count
# names that may identify the licensee or a person: any answer holding one stays on the lab PC
PRIVATE = ('COMPANYNUMBER', 'CMPNUMSTR', 'ADMINEMAILID', 'ACCOUNTID', 'SERIALNUMBER', 'USERACCOUNTIDS.LIST', 'EMAIL', 'PHONENUMBER')
CONTROL = {'F1': 'M0', 'C2': 'C1', 'C3': 'C1', 'L2': 'L1', 'L3': 'L1', 'S2': 'S1', 'S3': 'S1', 'S4': 'S1', 'U2': 'U1'}
ONE_ROW = ['00', 'M0', 'F1', 'CO', 'M9', 'MZ']    # Company rows: exactly one, this company's
MARK_IDS = ['M0', 'F1', 'M9', 'MZ']               # Company rows that must carry the marks
SAME_MARKS = {'F1': 'M0', 'M9': 'M0', 'MZ': 'M9'}  # the company must not change during part 2
LOCK = '.pending'
GUIDRE = re.compile(r'^([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})(-[0-9a-f]+)?$')
UUIDRE = re.compile(r'^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')

def enc(s): return b'\xff\xfe' + s.encode('utf-16-le')
def h(b): return hashlib.sha256(b).hexdigest()
def now(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(line):
    with open(P('log.txt'), 'a', encoding='utf-8') as f: f.write(line + '\n')
    print(line)

def make():
    bad = 0
    for k in ORDER:
        b = enc(B[k]); n, s = SHA[SAMEBYTES.get(k, k)]
        ok = len(b) == n and h(b) == s
        if k in FILL:
            ok = ok and B[k].count(PH) == 1
            print(k, len(b), h(b), 'OK (template; the GUID is filled at send time)' if ok else 'MISMATCH'); bad += not ok
            continue
        p = P('r-%s.xml' % k)
        if not os.path.exists(p):
            with open(p, 'wb') as f: f.write(b)
        with open(p, 'rb') as f: ok_file = f.read() == b
        bad += (not ok) + (not ok_file)
        print(k, len(b), h(b), 'OK' if ok and ok_file else 'MISMATCH')
    print('MAKE', 'OK' if not bad else 'FAILED: STOP')

def result(k):
    """The RESULT line of o-<k>.txt, or None if there is no complete count."""
    p = P('o-%s.txt' % k)
    if not os.path.exists(p): return None
    with open(p, encoding='utf-8') as f: lines = [x for x in f.read().splitlines() if x.startswith('RESULT ')]
    return json.loads(lines[-1][7:]) if lines else None

def company_guid():
    """The company GUID read by send 00, or None."""
    r = result('00')
    g = r.get('guid') if r and r['verdict'] == 'ROWS' and not r['stops'] else None
    return g if g and UUIDRE.match(g) else None

def body(k):
    """The exact bytes to send for k: the sheet's body, with the GUID from 00 filled in where the body asks for it."""
    if k not in FILL: return enc(B[k])
    g = company_guid()
    if not g: sys.exit('STOP: no company GUID from send 00; send nothing more')
    b = enc(B[k].replace(PH, g))
    if len(b) != SHA[SAMEBYTES.get(k, k)][0] or B[k].count(PH) != 1: sys.exit('STOP: the filled body of %s has the wrong length' % k)
    return b

CTRL = re.compile(r'&#(x[0-9A-Fa-f]+|[0-9]+);')
RAWCTRL = re.compile('[\x01-\x08\x0b\x0c\x0e-\x1f]')  # raw C0 controls, e.g. U+0003 in PARENTSTRUCTURE (reference §1.1); a raw NUL still fails
def blank(m):
    v = m.group(1); c = int(v[1:], 16) if v[0] in 'xX' else int(v)
    return '' if c < 32 and c not in (9, 10, 13) else m.group(0)
def has_text(e): return any((d.text or '').strip() for d in e.iter())

def count(path, k=None):
    res = {'id': k, 'verdict': None, 'rows': 0, 'tags': {}, 'marks': [], 'stops': [], 'notes': []}
    def stop(why): res['stops'].append(why); print('STOP:', why)
    def note(why): res['notes'].append(why); print('NOTE:', why)
    with open(path, 'rb') as f: raw = f.read()
    res['bytes'] = len(raw); res['sha256'] = h(raw)
    print('FILE', os.path.basename(path), 'bytes', len(raw), 'sha256', h(raw))
    try:
        t = raw[2:].decode('utf-16-le') if raw[:2] == b'\xff\xfe' else raw.decode('utf-16-le')
        root = ET.fromstring(RAWCTRL.sub('', CTRL.sub(blank, t)))
    except Exception as e:
        print('VERDICT UNPARSED (never 0 rows):', type(e).__name__, str(e)[:120])
        res['verdict'] = 'UNPARSED'; stop('UNPARSED answer'); return res
    obj = k in OBJECT
    st = root.find('HEADER/STATUS'); cols = root.findall('BODY/DATA/TALLYMESSAGE' if obj else 'BODY/DATA/COLLECTION')
    le = len(list(root.iter('LINEERROR')))
    print('ROOT', root.tag, 'STATUS', None if st is None else (st.text or '').strip(), 'LINEERROR', le, 'TALLYMESSAGES' if obj else 'COLLECTIONS', len(cols))
    if root.tag != 'ENVELOPE' or st is None or (st.text or '').strip() != '1' or le or len(cols) != 1:
        print('VERDICT FAILED (bare envelope, no STATUS 1, a LINEERROR, or not exactly one %s)' % ('TALLYMESSAGE' if obj else 'COLLECTION'))
        res['verdict'] = 'FAILED'; stop('FAILED answer'); return res
    col = cols[0]; rows = list(col)
    print('CONTAINER attrs', dict(col.attrib))
    tags = {}
    for r in rows: tags[r.tag] = tags.get(r.tag, 0) + 1
    print('ROWS', len(rows), 'by tag', tags)
    res['rows'] = len(rows); res['tags'] = tags; res['verdict'] = 'ROWS' if rows else 'EMPTY'
    bod = B.get(k, '')
    want_cg = 'BRIDGECOMPANYGUID' in bod
    asked = [x.strip().upper() for x in ','.join(re.findall(r'<FETCH>(.*?)</FETCH>', bod) + re.findall(r'<NATIVEMETHOD>(.*?)</NATIVEMETHOD>', bod)).split(',')]
    want_g = 'GUID' in asked or '*' in asked
    g = {}; no_cg = no_g = 0; pre = {}
    for r in rows:
        x = r.find('BRIDGECOMPANYGUID')
        if x is None: no_cg += 1
        else: g[(x.text or '').strip()] = g.get((x.text or '').strip(), 0) + 1
        m = GUIDRE.match((r.findtext('GUID') or '').strip())
        if m: pre[m.group(1)] = pre.get(m.group(1), 0) + 1
        else: no_g += 1
    if g: print('BRIDGECOMPANYGUID', g)
    if pre: print('ROW GUID PREFIX', pre)
    if k == '00':
        for r in rows:
            print('COMPANY', {m: (r.findtext(m) or '').strip() for m in ('NAME', 'GUID', 'BOOKSFROM', 'PRODUCTNAME', 'EDUMODE', 'SILVER', 'GOLD', 'BRIDGERELEASE')})
    elif rows and rows[0].tag == 'COMPANY' and not obj:
        for r in rows:
            mk = {m: (r.findtext(m) or '').strip() for m in MARKS}; res['marks'].append(mk); print('MARKS', mk)
            print('FLAGS', {c.tag: (c.text or '').strip() for c in r if c.tag.startswith(('IS', 'USE', 'PREV'))}, 'BOOKSFROM', (r.findtext('BOOKSFROM') or '').strip())
    for name in ADDED.get(k, []):
        pres = full = ph = 0; vals = {}; sub = {}
        for r in rows:
            for e in r.findall(name):
                pres += 1
                kids = list(e); txt = (e.text or '').strip()
                if has_text(e): full += 1
                else: ph += 1
                if txt and not kids and len(vals) < 20: vals[txt] = vals.get(txt, 0) + 1
                for d in e.iter():
                    if d is not e and len(sub) < 40: sub[d.tag] = sub.get(d.tag, 0) + 1
        verdict = 'NOT ESTABLISHED (absent on every row)' if pres == 0 else 'RESOLVED WITH DATA' if full else 'RESOLVED, NO DATA (present, empty)'
        print('ADDED', name, 'rows', len(rows), 'present', pres, 'with data', full, 'placeholder', ph, '->', verdict if rows else 'NO ROWS TO CARRY IT')
        if vals: print('   values', vals)
        if sub: print('   inner tags', sub)
    if k in STAR:   # tag names only: an Object or NATIVEMETHOD * answer may hold the company number
        for i, r in enumerate(rows[:12]):
            kids = list(r); data = [c.tag for c in kids if has_text(c)]
            print('STAR row', i + 1, r.tag, 'children', len(kids), 'with data', len(data), data[:80])
            for c in [c for c in kids if c.tag.endswith('.LIST') and has_text(c)][:20]:
                print('   ', c.tag, 'inner tags with data', sorted({d.tag for d in c.iter() if d is not c and (d.text or '').strip()})[:40])
        if len(rows) > 12: print('STAR rows after the 12th not printed:', len(rows) - 12)
    priv = sum(1 for e in root.iter() if e.tag in PRIVATE or e.tag.startswith('PERSONRESPONSIBLE'))
    res['private'] = priv
    if priv or k in KEEP: print('PRIVATE', priv, '(keep a-%s.xml on the lab PC; never commit it)' % k)
    else: print('PRIVATE 0 (no private element)')
    print('VERDICT', 'EMPTY (complete envelope, empty %s)' % ('TALLYMESSAGE' if obj else 'COLLECTION') if not rows else 'ROWS %d' % len(rows))
    if k in B:   # gates for a send of the sheet (stop rules 4 to 6)
        if k == '00':
            r = rows[0] if len(rows) == 1 else None
            if r is None or tags != {'COMPANY': 1}: stop('00 must be exactly one COMPANY row: load %s alone' % COMPANY)
            else:
                v = {m: (r.findtext(m) or '').strip() for m in ('NAME', 'GUID', 'BOOKSFROM', 'EDUMODE', 'SILVER')}
                if v['NAME'] != COMPANY: stop('the loaded company is %r, not %s' % (v['NAME'], COMPANY))
                if not UUIDRE.match(v['GUID']): stop('company GUID %r is not a plain GUID' % v['GUID'])
                if v['EDUMODE'] != 'No': stop('EDUMODE is %r, not No: Education mode or an unknown licence state' % v['EDUMODE'])
                if v['SILVER'] != 'Yes': stop('SILVER is %r, not Yes: not the licensed Silver release this sheet is for' % v['SILVER'])
                if v['BOOKSFROM'] != BOOKSFROM: note('BOOKSFROM is %r, not %s: report it; the ledger reads keep their dates' % (v['BOOKSFROM'], BOOKSFROM))
                if not res['stops']: res['guid'] = v['GUID']; print('COMPANY GUID', v['GUID'])
        else:
            guid = company_guid()
            if not guid: stop('no company GUID from send 00')
            else:
                if want_cg and no_cg: stop('BRIDGECOMPANYGUID missing on %d of %d rows' % (no_cg, len(rows)))
                if want_g and no_g: stop('GUID missing or malformed on %d of %d rows' % (no_g, len(rows)))
                if rows and not want_cg and not want_g: print('GUID NOT CHECKED (this read carries no GUID)')
                elif rows: print('GUID CHECKED against', guid)
                for v, n in g.items():
                    if v != guid: stop('BRIDGECOMPANYGUID %s on %d rows; this company is %s' % (v, n, guid))
                for v, n in pre.items():
                    if v != guid: stop('row GUIDs of company %s on %d rows; this company is %s' % (v, n, guid))
                if k in ONE_ROW:
                    if len(rows) != 1 or tags != {'COMPANY': 1}: stop('%s must be exactly one COMPANY row' % k)
                    elif (rows[0].findtext('GUID') or '').strip() != guid: stop('company row GUID is not %s' % guid)
                for mk in res['marks'] if k in MARK_IDS else []:
                    blank_marks = [m for m in ('GUID', 'ALTMSTID') if not mk[m]]   # a book with no voucher may leave ALTVCHID out
                    if blank_marks: stop('company row has no %s, so the company cannot be compared' % ', '.join(blank_marks))
                    if mk['NAME'] != COMPANY: stop('company row NAME is %r, not %s' % (mk['NAME'], COMPANY))
        if k in SAME_MARKS:
            base = result(SAME_MARKS[k])
            if base is None or base['marks'] != res['marks']: stop('MARKS differ from %s: the company may have been written' % SAME_MARKS[k])
        if k in CONTROL:
            c = result(CONTROL[k])
            if c is None: stop('control %s has no count' % CONTROL[k])
            elif not rows and c['rows']: stop('EMPTY, but control %s had %d rows' % (CONTROL[k], c['rows']))
            elif c['rows'] != len(rows): note('ROWS %d, control %s had %d' % (len(rows), CONTROL[k], c['rows']))
    print('GATE', 'STOP' if res['stops'] else 'PASS')
    return res

def gate(k, sending):
    """Refuse unless every earlier send in ORDER passed (or a GO send was held)."""
    if k not in ORDER: sys.exit('STOP: unknown ID %s' % k)
    if os.path.exists(P(LOCK)): sys.exit('STOP: %s exists; a send did not finish. Send nothing more.' % LOCK)
    for e in ORDER[:ORDER.index(k)]:
        r = result(e)
        if r is None: sys.exit('STOP: %s has no complete count yet (o-%s.txt with a RESULT line)' % (e, e))
        if r['verdict'] == 'HELD' and e in GO: continue
        if r['verdict'] not in ('ROWS', 'EMPTY') or r['stops']: sys.exit('STOP: %s ended %s %s; send nothing more' % (e, r['verdict'], r['stops']))
    if os.path.exists(P('a-%s.xml' % k)) or os.path.exists(P('o-%s.txt' % k)): sys.exit('STOP: %s already has an answer or a record; never resend' % k)
    if sending and k in NEVER: sys.exit('STOP: %s (TYPE Budget) is held in this row: no Tally source names the type (IMPLEMENTATION_GUIDE 5.3a). Run hold %s' % (k, k))
    if sending and k in GO:
        gp = P('go-%s.txt' % k)
        lines = []
        if os.path.exists(gp):
            with open(gp, 'rb') as f: raw = f.read()
            t = raw.decode('utf-16') if raw[:2] in (b'\xff\xfe', b'\xfe\xff') else raw.decode('utf-8-sig', 'replace')
            lines = [x.strip() for x in t.splitlines()]
        if ('GO %s' % k) not in lines: sys.exit('STOP: %s needs a coordinator GO: go-%s.txt holding the line "GO %s"' % (k, k, k))
        if k == 'U1':
            a, b = result('M0'), result('M9')
            if not a or not b or not a['marks'] or a['marks'] != b['marks']: sys.exit('STOP: U1 needs MARKS in o-M9 equal to o-M0')
        if k == 'U2':
            u = result('U1')
            if not u or u['verdict'] != 'ROWS': sys.exit('STOP: U2 is sent only after U1 answered ROWS; hold U2')

class Tee:
    def __init__(self, f): self.f = f
    def write(self, x): sys.__stdout__.write(x); self.f.write(x)
    def flush(self): sys.__stdout__.flush(); self.f.flush()

def record(k, fn):
    with open(P('o-%s.txt' % k), 'w', encoding='utf-8') as f:
        sys.stdout = Tee(f)
        try:
            res = fn()
            print('RESULT ' + json.dumps(res, sort_keys=True))
        finally: sys.stdout = sys.__stdout__
    return res

def hold(k):
    if k not in GO: sys.exit('STOP: only a GO send can be held')
    gate(k, False)
    record(k, lambda: {'id': k, 'verdict': 'HELD', 'rows': 0, 'tags': {}, 'marks': [], 'stops': [], 'notes': ['held: no GO']})
    log('%s held at %s (nothing sent)' % (k, now()))

def send(k):
    gate(k, True)
    req, ans = P('r-%s.xml' % k), P('a-%s.xml' % k)
    want = body(k)
    if k in FILL and not os.path.exists(req):
        with open(req, 'xb') as f: f.write(want)
        log('%s filled with the company GUID from 00: bytes %d sha256 %s' % (k, len(want), h(want)))
    if not os.path.exists(req): sys.exit('STOP: r-%s.xml is missing; run make first' % k)
    with open(req, 'rb') as f:
        if f.read() != want: sys.exit('STOP: r-%s.xml differs from the sheet' % k)
    try: fd = os.open(P(LOCK), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
    except FileExistsError: sys.exit('STOP: another send holds %s' % LOCK)
    t0 = now(); os.write(fd, ('%s %s\n' % (k, t0)).encode()); os.close(fd)
    if os.path.exists(ans) or os.path.exists(P('o-%s.txt' % k)):
        os.remove(P(LOCK)); sys.exit('STOP: %s was sent by another process; never resend' % k)
    p = subprocess.run(['curl.exe', '-sS', '-H', 'Content-Type: text/xml; charset=utf-16', '--data-binary', '@' + req, '-o', ans,
                        '-w', '%{http_code} %{time_starttransfer} %{time_total} %{size_download}', URL],
                       capture_output=True, encoding='utf-8', errors='replace')
    log('%s start %s end %s curl %d http/ttfb/total/size %s err %s request sha256 %s' % (k, t0, now(), p.returncode, p.stdout.strip(), ' '.join(p.stderr.split())[:200], h(want)))
    if p.returncode != 0 or not p.stdout.startswith('200 ') or not os.path.exists(ans):
        sys.exit('STOP: curl failure, non-200 or no answer file; %s kept; send nothing more' % LOCK)
    res = record(k, lambda: count(ans, k))
    os.remove(P(LOCK))
    if res['stops']: sys.exit('STOP: this answer fails a check; send nothing more and report o-%s.txt' % k)

if __name__ == '__main__':
    sys.stdout.reconfigure(errors='backslashreplace')
    a = sys.argv[1:]
    if a[:1] == ['make'] and len(a) == 1: make()
    elif a[:1] == ['send'] and len(a) == 2: send(a[1])
    elif a[:1] == ['hold'] and len(a) == 2: hold(a[1])
    elif a[:1] == ['count'] and len(a) in (2, 3):
        f = a[1] if os.path.isabs(a[1]) else P(a[1])
        if not os.path.isfile(f): sys.exit('STOP: no file %s' % f)
        res = count(f, a[2] if len(a) == 3 else None); print('RESULT ' + json.dumps(res, sort_keys=True))
    else: sys.exit('usage: make | send ID | hold ID | count FILE [ID]')
```
