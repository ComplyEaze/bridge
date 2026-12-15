# Row cap1215: read-only captures for five reads Bridge does not have yet

Not for merge. Written 15 Dec 2026 against master `f0febb9c`. Every send is an `Export`; nothing in this sheet imports, alters, creates, deletes, backs up, restores or restarts anything. Confidence is marked per send below. Where the protocol reference has no entry, the sheet says **no reference entry**. P1: these answers are the first evidence for four of the five reads. No code is written from them until they are back and counted.

## Question

What does TallyPrime 7.2 Silver answer, on two synthetic lab books, for:
1. cost-centre profitability;
2. payroll (employees and pay heads);
3. budgets;
4. price lists (price levels);
5. bill of materials (stock-item components)?

For 2 to 5 the books hold no such data. On those reads this row can only show that a name resolves, or that it does not. It cannot show the data's shape (see "What this row does not measure").

## Books and release

- **Release:** TallyPrime 7.2 Silver, licensed, port 9001, as in row lab1206. If the title band shows Education mode, or a licence or activation prompt appears: STOP.
- **Book A:** `BRIDGE COST KEY LAB` (made in the lab 27 Oct 2026, provenance `VOUCHER_COST_CENTRE_KEYED_CAPTURE_PROVENANCE.md`).
  - Cost Centres Yes; 2 categories and 4 centres.
  - A keyed Payment on 2025-05-15 and a keyed Journal on 2025-05-16.
  - Company GUID expected `ddf3a557-704c-4f61-ae8d-46a3380062a1`. This value is derived from the GUID prefix of the vouchers in the two committed keyed answers (`voucher_cost_centre_allocations_keyed_payment_live` and `_journal_live`). It has never been read from the company itself. Every send checks it, starting with A02 (stop rule 5).
- **Book B:** `BRIDGE SHAPE LAB`, GUID `3a6bd6e1-b835-4bff-89dd-8a6af138c346`.
  - Read on 7.2 on 2 Nov 2026 (row 2160-L1).
  - 12 stock items at the last recorded capture (11 at the 14 Oct baseline); Cost Centres No.
- **Load and shut:**
  - Each book is loaded alone, from Select Company with no company loaded.
  - If either book is not in the Select Company list: STOP. Restoring a book is not part of this sheet.
  - If a company other than the row's book is loaded at any time: STOP.
  - The sheet never shuts a company it did not load. In any Shut Company box that lists another company: STOP, with no key pressed.

## Kit

One file, `cap1215.py`, Python 3 standard library only, printed at the end of this sheet.
- It holds every request body as text and the expected byte count and sha256 of each encoded body.
- It encodes each body as UTF-16LE with a BOM. The encoder reproduces the committed fixtures byte for byte: `r-B00.xml` equals `company_features_shape_lab_request.utf16le.xml` and `r-B02.xml` equals `masters_stock_items_request.utf16le.xml` (checked before writing).

Steps:
1. Preflight: `python --version` must print Python 3.7 or later, and `curl.exe --version` must print a version. If either is missing: STOP (no installs in this row).
2. In a new empty folder `cap1215\`, save the script from the block at the end of this sheet as UTF-8. Saved with LF line ends it is 26010 bytes, sha256 `db03ad2024ec7b587bf89912ebd8168c0618eb2d55d38ca58dce34280e9bfb6b`. A copy that differs only in CRLF line ends is acceptable. `make` is the gate for the request bodies.
3. Run `python -I cap1215.py make`. Every line must say `OK` and the last line `MAKE OK`, with byte counts and sha256 equal to the table below; anything else: STOP.
4. Commands, one per line, in the order of the table below:
   - `python -I cap1215.py send <ID>` sends one request.
   - `python -I cap1215.py hold <ID>` records a GO send as held and sends nothing. Use it only when the coordinator says that ID is held (see "GO sends").
   - `python -I cap1215.py count <file> <ID>` recounts a saved answer and sends nothing.
   - Every file (`r-`, `a-`, `o-`, `go-`, `log.txt`, `.pending`) is read and written in the script's own folder, whatever the current folder is.
5. What `send` does:
   - It sends with `curl.exe -sS -H "Content-Type: text/xml; charset=utf-16" --data-binary @r-<ID>.xml -o a-<ID>.xml` to `http://127.0.0.1:9001`, with no client time limit. A client timeout does not cancel Tally's work.
   - Before the send it creates the file `.pending` with exclusive create, so a second process cannot also send. It removes `.pending` only on curl exit 0 with HTTP 200, an answer file present and the count written.
   - It appends one line to `log.txt` with UTC start and end, curl exit, HTTP code, time to first byte, total seconds and bytes.
   - It counts the answer, prints the count and keeps it in `o-<ID>.txt`. The last line of `o-<ID>.txt` is a `RESULT` line: the verdict, rows, MARKS and any STOP reasons.
   - It exits 0 only when the answer passes every check below. Otherwise it prints `STOP:` and exits non-zero.
6. The script refuses to send, printing `STOP:`:
   - while `.pending` exists;
   - an ID that already has `a-<ID>.xml` or `o-<ID>.txt` (never resend);
   - an ID while any earlier ID in the order lacks an `o-<ID>.txt` with a `RESULT` line, or has one whose verdict is not `ROWS` or `EMPTY`, or has one with a STOP reason. A held GO send counts as done;
   - a GO send without its GO file (see "GO sends"); B90 also needs MARKS in `o-B98.txt` equal to those in `o-B00.txt`;
   - a request file that is missing or differs from the sheet.

Watch Tally's screen during every send. Look at it again before the next one.

## How an answer is counted (P5)

The script never searches for substrings in the answer. It:
1. reads the whole file;
2. records its bytes and sha256;
3. decodes it as UTF-16LE;
4. blanks control-character references such as `&#4;`;
5. parses it as XML and counts elements by their place in the tree.

It prints:
- `ROOT`, `STATUS`, the number of `LINEERROR` elements and the number of `COLLECTION` elements;
- the `COLLECTION` attributes (`ISMSTDEPTYPE`, `MSTDEPTYPE`; vouchers: `CMPDEPTYPE`);
- `ROWS`: the direct children of `COLLECTION`, counted by tag;
- the `BRIDGECOMPANYGUID` values with their counts;
- on Company rows, `MARKS`: NAME, GUID, ALTVCHID, ALTMSTID, LASTVOUCHERDATE;
- `ADDED` for each name the send adds: rows, present, with data, placeholder-only, the inner tags seen and up to 20 values;
- `DEEP`: nested counts for the voucher read;
- a `VERDICT`.

| VERDICT | Meaning |
|---|---|
| `ROWS n` | complete envelope, `STATUS` 1, no `LINEERROR`, one `COLLECTION` holding n rows |
| `EMPTY` | complete envelope, `STATUS` 1, no `LINEERROR`, one present, empty `COLLECTION`. This is a real "none". It is the shape the reference records for an empty masters collection (§12a.17: `MSTDEPTYPE` 32 on an empty cost-centre book). |
| `FAILED` | a bare envelope, no `STATUS` 1, a `LINEERROR`, or not exactly one `COLLECTION`. This is never "none". |
| `UNPARSED` | the bytes do not decode or parse. This is never 0 rows. |

A curl failure, a non-200 answer, a missing answer file, or a `.pending` left behind is a failed send. It is never 0 rows. The counter was checked on these committed answers:
- the 2-row and 0-row cost-centre answers: `ROWS 2` and `EMPTY`;
- the keyed Payment answer: `ROWS 1`, `DEEP` 1 category and 2 centre allocations; the keyed Journal answer: `ROWS 1`, `DEEP` 2 and 2;
- three List of Groups answers, which carry raw U+0003 in `PARENTSTRUCTURE` (reference §1.1): `ROWS 28`, `28` and `29`. The counter drops raw control characters before parsing; a raw NUL still ends `UNPARSED`;
- the pilot-lab ledger answer (`ROWS 18`) and the SHAPE LAB cost-category answer (`ROWS 2`), counted under A05 and A03: the only STOPs were the wrong-book ones, since those are other books;
- the stock-item baseline answer: `ROWS 11`;
- the SHAPE LAB features answer: `ROWS 1`, `ISPAYROLLON` value `No`;
- a bare `<ENVELOPE></ENVELOPE>`: `FAILED`;
- junk bytes: `UNPARSED`.

**Each added name on a send that has rows has one of three outcomes.** A send with no rows says `NO ROWS TO CARRY IT` and tells nothing about the name.

| Outcome | What the answer shows | What it means |
|---|---|---|
| (a) `RESOLVED WITH DATA` | the element, or something inside it, has text on some row | For a logical field (`TYPE="Logical"`), the value is the data: `No` shows the name resolves and is off. |
| (b) `RESOLVED, NO DATA` | the element is present but holds no text on every row: a whitespace placeholder, as `GSTDETAILS.LIST` is on an item with no GST entry (§12a.22), or a list holding only empty children, as `PRICELEVEL.LIST` holds an empty `PRICELEVEL` in the committed pilot-lab company Object export (see "Where the added names come from") | the name resolves |
| (c) `NOT ESTABLISHED` | the element is absent on every row | Never read this as "empty" or "none". §12a.7 (Company collection) records an unset field as an absent element, and one added `FETCH` name (`Address.List`) that left the answer byte-identical, with no error, on one sample. So an unset field and an unknown name may look the same. |

## Stop rules (any one ends the sheet; report, resend nothing)

Rules 1 to 3 and 7 are the person's. Rules 4 to 6 are also enforced by the script: it prints `STOP:`, exits non-zero, writes the reason into `o-<ID>.txt`, and refuses every later send.

1. **Any dialog or message box on Tally's screen.** A collection naming an object type Tally does not have gets no HTTP answer and a modal on Tally's screen instead (IMPLEMENTATION_GUIDE §5.3a, VERIFIED 2026-07-30).
   - Press no key and click nothing.
   - Take one screenshot of Tally's window, from a granted path only: no screen-tool screenshot while an ungranted exe window is up.
   - Send nothing more, and report. A person clears the dialog; the gateway stays blocked until then.
2. **A send still running after 30 s:** do not kill it. Let it finish, record it, then send nothing more.
3. **No answer after 15 minutes:** press nothing and kill nothing. Take one screenshot and ask the coordinator.
4. **A failed send (script):** curl exit not 0, HTTP not 200, no answer file, VERDICT `FAILED` or `UNPARSED`, a `.pending` left behind, or an `o-<ID>.txt` with no `RESULT` line.
5. **A wrong book (script):** on every send, each row's `BRIDGECOMPANYGUID` (where the body computes it) and each row's `GUID` must belong to the book:
   - Book A `ddf3a557-704c-4f61-ae8d-46a3380062a1`; book B `3a6bd6e1-b835-4bff-89dd-8a6af138c346`.
   - A company row's `GUID` must equal the book's GUID. Any other row's `GUID` must start with it. Every body fetches `GUID`, so a row without one is also a STOP.
   - The prefix rule has no reference entry. It was measured for this sheet on the committed answers: 376 collections with 4,812 non-company rows, none mixing two companies' prefixes; and 1,879 rows carrying both, each `GUID` starting with the same row's `BRIDGECOMPANYGUID`.
   - A00, A99, B00, B98 and B99 must be exactly one `COMPANY` row (`ROWS 1`), with a non-empty `GUID`, `ALTVCHID` and `ALTMSTID`.
   - Report the GUIDs the count printed. The sheet is reissued, never edited in the lab.
6. **The book changed during the sitting (script):** MARKS (NAME, GUID, ALTVCHID, ALTMSTID, LASTVOUCHERDATE) at A99 differ from A00, at B98 from B00, or at B99 from B98. Report a possible write.
   - Also a STOP: an extension that comes back `EMPTY` while its control had rows (A01 against A00, A07 against A02, A08 against A05, B01 against B00, B03 and B04 against B02).
7. Education mode, a licence or activation prompt, a second Bridge process or client sending to 9001, or a restart of Tally or Windows.

Never retry automatically, never change a request in the lab, never edit or delete an `o-`, `a-` or `.pending` file, and never restart Tally or the lab session.

## The sends, in order (the script enforces the order)

Bytes and sha256 are of the encoded request (UTF-16LE with BOM). Every confidence marker cited below was recorded on TallyPrime 7.1 Silver; the lab now runs 7.2, on which none of these shapes is recorded in the reference.

| ID | Book | Read | Bytes | sha256 | Confidence |
|---|---|---|---|---|---|
| A02 | A | cost centres (control) | 1156 | `a00d2744eae3e8aae2b843eca6460d326d3336368fd18c5bff9426865c99baa1` | PARTIAL (§12a.17: one run on 7.1, committed `masters_cost_centres_request`); company changed only |
| A00 | A | marks m0: Company features, GUID-filtered | 1894 | `4ad9a82ab8acddd112beedf79a1b41461d67286620b4ea2b8c73440b9c7e6ca5` | PARTIAL (§12a.18: the shape verified on two committed captures); company and GUID changed |
| A03 | A | cost categories (control) | 1238 | `18c5be06da1f3873984ff68fe43a47f4e6d1b2288a8b97bcf225fd4d16726254` | PARTIAL (§12a.17); company changed |
| A04 | A | vouchers, May 2025, with allocations | 1746 | `65295bb38ffeb288bb183e810d368a308b165ddb84ed2ea1a92672efe10a26d2` | VERIFIED for a one-day window only (§8.2g: 7.1, one synthetic book, committed keyed request). The month window sent here is not measured |
| A05 | A | ledgers (control) | 1284 | `cc8ca8765871a7d4faf3f7e434bf7831641351b57e9d72c998d8e5ab1832ac1a` | **no reference entry**; one committed live capture (`agent/audit-read-pilot-lab`, `pilot-lab-audit-ledgers.request`, 7.1). Company and the FY dates changed |
| A06 | A | List of Groups | 1072 | `99bb554098d8821ace867025d7cf9e013de52016c886b1368ff91612ccc89ff2` | VERIFIED, single captured profile only (§8.2; committed `statement_groups_fy_request`); company changed |
| A01 | A | features plus `ISBOMON, USEPRICELEVELS, PREVISBUDGETSON, PRICELEVEL.LIST` | 2012 | `7cf6693c0a91aad28e2acfdf534733d2e93f2b1bb72b1893bcd7d3cfdb5bcb6e` | UNVERIFIED; **no reference entry**. GO send. Source of the four names: see "Where the added names come from" |
| A07 | A | cost centres plus `FORPAYROLL` | 1180 | `bbf6830196638430b7ba9a0194a73fa8397f4452e9b25e613e38d280a5dcf533` | UNVERIFIED; **no reference entry**; `FORPAYROLL` was seen on ledgers only, never on a cost centre. GO send |
| A08 | A | ledgers plus `PAYTYPE, CALCULATIONTYPE, FORPAYROLL` | 1360 | `123df9b49818473c0007ca167dbd2ff93435c613acfb558f8cfdc8a9046e5840` | UNVERIFIED; **no reference entry**. GO send. Source: see "Where the added names come from" |
| A99 | A | marks mend (= A00 bytes) | 1894 | `4ad9a82a…` as A00 | as A00 |
| B00 | B | marks m0 (= committed `company_features_shape_lab_request`) | 1888 | `4551fc700d0d7070a39f37b812dad9a4b0a30456bedc205ddd77ed7e7bd31caa` | PARTIAL (§12a.18), byte-equal to the fixture |
| B02 | B | stock items (control, = committed `masters_stock_items_request`) | 1192 | `c90cfcc238cf308b58fc160e6ecd78affa691729a3dbc2ff963f4d777e82d075` | PARTIAL (§12a.22: three committed captures of one synthetic book), byte-equal to the fixture |
| B01 | B | features plus the same four names as A01 | 2006 | `c767d0123873ec67f1e02723d5b9118ef536d5321954309229caa97ddce74d50` | UNVERIFIED, as A01. GO send |
| B03 | B | stock items plus `FULLPRICELIST.LIST` | 1232 | `43b2fb806dcb137341a3e626f01be171512106b555d749b63d7b56d6fc3bbb2f` | UNVERIFIED; **no reference entry**; **unsourced**: the name is in no fixture or doc. GO send |
| B04 | B | stock items plus `MULTICOMPONENTLIST.LIST` | 1242 | `8594b98eaeb2e043e7940e8c030656a708a6d3683e4157aad16c3e7a70c488cb` | UNVERIFIED; **no reference entry**; **unsourced**: the name is in no fixture or doc. GO send |
| B98 | B | marks mend (= B00 bytes) | 1888 | `4551fc70…` as B00 | as B00 |
| B90 | B | budgets: a `Budget` collection | 1102 | `3831ccd3008bdd3fa1be813de2e229de6bb981464758f602e88a24a498e4e017` | UNVERIFIED; the reference says "budgets — never probed"; the type name is **unsourced** in the repository. **Dialog risk**, see section 3. GO send |
| B99 | B | marks after B90 (= B00 bytes) | 1888 | `4551fc70…` as B00 | as B00 |

Masters reads carry no dates. The voucher read (A04) carries the date window. The ledger read (A05, A08) keeps the dates its committed shape has, moved to the lab book's year. Each UNVERIFIED send follows its control within the same sitting. The control and the extension differ only in the added `FETCH` names (P6). A01 and B01 add four names in one send: each name is reported on its own row of the count, but a dialog on that send would not say which name caused it.

**Rows against the control.** An extension reads the same collection as its control: A01 against A00, A07 against A02, A08 against A05, B01 against B00, B03 and B04 against B02. Its `ROWS` should equal the control's. An `EMPTY` extension whose control had rows is a STOP (rule 6; the script enforces it). Any other difference is not a STOP: the count prints a `NOTE`; report it as a finding, next to both counts.

**Where the added names come from.** The repository has no reference entry for any of them. A byte search of the repository for these names finds nothing in the UTF-16LE answers; decode them first.
- `ISBOMON`, `USEPRICELEVELS`, `PREVISBUDGETSON` and `PRICELEVEL.LIST` (A01, B01): the committed fixture `src-tauri/crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-object.utf16le.xml` (85,890 bytes, UTF-16LE). Its provenance (`agent/pilot-lab/PROVENANCE.md`) gives the lab answer as `answers/aw16-company-object-0.xml`, sent as `workorder/w14-company-object.xml`. That request is a Company Object export with `FETCH *`, not §9.11e's audit template, whose `FETCHLIST` is only GUID, NAME, BOOKSFROM and ISINTEGRATED. The answer holds `ISBOMON` `No`, `USEPRICELEVELS` `No`, `PREVISBUDGETSON` `No`, `ISPAYROLLON` `No` and a `PRICELEVEL.LIST` holding an empty `PRICELEVEL`. TallyPrime 7.1 Silver.
- `PAYTYPE`, `CALCULATIONTYPE` and `FORPAYROLL` (A08): the committed fixture `src-tauri/crates/bridge-tally-protocol/tests/fixtures/native/master_fields_lab_partial_alter_before.response.xml` (215,611 bytes, UTF-8), three `LEDGER` rows holding `<PAYTYPE/>`, `<CALCULATIONTYPE/>` and `FORPAYROLL` `No`. Its provenance (`native/PROVENANCE.md`, "Master fields lab — 2026-08-28") records no lab folder path for it.
- `FORPAYROLL` on a cost centre (A07), `FULLPRICELIST.LIST` (B03), `MULTICOMPONENTLIST.LIST` (B04) and the collection type `Budget` (B90): **unsourced** in the repository; vendor knowledge only.

## GO sends: A01, A07, A08, B01, B03, B04 and B90

These send names that have no documentation (IMPLEMENTATION_GUIDE §5.3a says names come from documentation). The only evidence that an unknown `FETCH` name is silent is one sample on the Company collection (§12a.7). An unknown object type (B90) is measured to raise a dialog. So each is sent only on the coordinator's GO. The other sends run in order without waiting for the coordinator; a person still stays at the lab PC for the whole sitting and looks at Tally's screen after every send (stop rule 1).
- When the next ID in the order is a GO send, stop and ask the coordinator for that ID's GO. Wait for the answer; do not go on to a later ID.
- On a GO, write a file `go-<ID>.txt` in the script's folder holding the line `GO <ID>` (for example `GO A07`), then `send <ID>`. The script refuses a GO send without that file and line. One GO file covers one ID only.
- If the coordinator holds that ID, run `hold <ID>`. It writes `o-<ID>.txt` with the verdict `HELD`, sends nothing, and lets the order go on. A held ID can never be sent later in this folder.
- A GO send is watched: a person stays at Tally's screen for it.

## Sitting 1: Book A, `BRIDGE COST KEY LAB`

Load it alone, then send in order: A02, A00, A03, A04, A05, A06, A01, A07, A08, A99. A01, A07 and A08 are GO sends: ask the coordinator for each GO and wait (see "GO sends"). Shut it, back to Select Company.

### 1. Cost-centre profitability (A02, A03, A04, A05, A06)

Bridge would compute this, per centre, from the vouchers' allocations and the ledgers' groups. No built-in report is requested. A custom report export is AVOID (reference §2.2); Tally's own reports addressed by name do work (§12a.1), but no report name for a cost-centre break-up is recorded, and names come only from documentation, never from trying them live (IMPLEMENTATION_GUIDE §5.3a). Every send here is a committed shape with only the company or the dates changed. Their markers differ; see the table: A04 is VERIFIED for a one-day window only (§8.2g), A02 and A03 are PARTIAL (§12a.17), A05 has no reference entry, and A06 is VERIFIED on a single captured profile (§8.2).

A04's body:
```xml
<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Agent Vouchers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250501</SVFROMDATE><SVTODATE TYPE="Date">20250531</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeAgentWindow">$Date &gt;= $$Date:"20250501" AND $Date &lt;= $$Date:"20250531"</SYSTEM><COLLECTION NAME="Bridge Agent Vouchers" ISMODIFY="No"><TYPE>Voucher</TYPE><FETCH>DATE,VOUCHERNUMBER,VOUCHERTYPENAME,PARTYLEDGERNAME,NARRATION,GUID,ALTERID,MASTERID,ISCANCELLED,ISOPTIONAL,ISPOSTDATED,ALLLEDGERENTRIES.*,REFERENCE,ISINVOICE,PARTYGSTIN,REFERENCEDATE</FETCH><FILTERS>BridgeAgentWindow</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>
```

EXPECT (all from the 27 Oct capture):
- **A02:** `ROWS 4` (COSTCENTRE), every `BRIDGECOMPANYGUID` `ddf3a557-…`, `MSTDEPTYPE` 32.
- **A03:** `ROWS 2` (COSTCATEGORY).
- **A04:** `ROWS 2` (one Payment, one Journal), `DEEP` 3 category allocations and the centre allocations of both vouchers. Compare with the two committed day answers: Payment 1 category, 2 centres; Journal 2 categories.
- **A05, A06:** record `ROWS` and the `PARENT` values. These give each allocated ledger's group, which decides income against expense.

A different count is not a STOP. Record it and carry on, unless a stop rule applies (the script enforces rules 4 to 6).


### 2. Payroll: employees and pay heads (A07, A08; payroll flag on A00 and A01)

**No reference entry for payroll objects.** Two things suggest how Tally holds them, and neither has been measured:
- The `CMPINFO` block in every answer lists master kinds. It lists `ATTENDANCETYPE`, but no employee or pay-head kind.
- Vendor knowledge (assumed): an employee is a cost centre marked for payroll, and a pay head is a ledger with a pay type.

So the payroll extensions are on CostCentre and Ledger:
- **A07** is A02 plus `FORPAYROLL`. `FORPAYROLL` was seen on ledger rows only; on a cost centre it is unsourced.
- **A08** is A05 plus `PAYTYPE, CALCULATIONTYPE, FORPAYROLL`. These three names were seen on the ledger rows of the committed `native/master_fields_lab_partial_alter_before.response.xml` (see "Where the added names come from"). They have never been sent in a collection `FETCH`.

A07:
```xml
<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Centres</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Centres" ISMODIFY="No"><TYPE>CostCentre</TYPE><FETCH>NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID, FORPAYROLL</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>
```
A08:
```xml
<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Audit Ledgers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250401</SVFROMDATE><SVTODATE TYPE="Date">20260331</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Audit Ledgers" ISMODIFY="No"><TYPE>Ledger</TYPE><FETCH>NAME, GUID, MASTERID, PARENT, OPENINGBALANCE, ISBILLWISEON, PARTYGSTIN, INCOMETAXNUMBER, LEDGSTREGDETAILS.LIST, PAYTYPE, CALCULATIONTYPE, FORPAYROLL</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>
```

EXPECT:
- **A00:** `ISPAYROLLON` expected `No`. Payroll is believed off on this book, but `No` was measured only on book B.
- **A07:** `FORPAYROLL` on the cost centres. Either outcome (a) with the value `No` on every row, so the name resolves on CostCentre; or (c), not established.
- **A08:** `PAYTYPE` and `CALCULATIONTYPE` on the ledgers. Outcome (a), (b) or (c); record which, per name.

There are no employees and no pay heads on this book, so no row here can show their data.

## Sitting 2: Book B, `BRIDGE SHAPE LAB`

Load it alone, then send in order: B00, B02, B01, B03, B04, B98, B90, B99. B01, B03, B04 and B90 are GO sends: ask the coordinator for each GO and wait (see "GO sends"). B90 also follows section 3. Shut it, back to Select Company.

EXPECT:
- **B00:** `ROWS 1`, with MARKS (anything else is a STOP, rule 5).
- **B02:** `ROWS` 12 or more (STOCKITEM; 12 at the last recorded capture), `MSTDEPTYPE` 512, every `BRIDGECOMPANYGUID` `3a6bd6e1-…`. A different count is recorded, not a STOP.

B01 (and A01 on book A) is the committed `company_features_shape_lab_request` with `, ISBOMON, USEPRICELEVELS, PREVISBUDGETSON, PRICELEVEL.LIST` added after `ISISOCURRENCYAPPLICABLE` in `FETCH`. A01 also has book A's name and GUID. The exact text is in the script.

### 4. Price lists and price levels (B01, B03)

**No reference entry.**
- **Price levels:** the company's price levels were seen, empty, as `PRICELEVEL.LIST` with an empty `PRICELEVEL`, and `USEPRICELEVELS` as `No`, in the committed pilot-lab Company Object export with `FETCH *` (`agent/pilot-lab/pilot-lab-company-object.utf16le.xml`, lab answer `answers/aw16-company-object-0.xml`). B01 asks for them in the collection.
- **Price list:** a price list per item is assumed to be the stock item's `FULLPRICELIST.LIST`. This comes from vendor knowledge only; the name is in no fixture, no reference section and no vendor page consulted.

B03:
```xml
<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST, FULLPRICELIST.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>
```

EXPECT:
- **B01:** `USEPRICELEVELS` present with `No` (outcome a); `PRICELEVEL.LIST` outcome (b) or (c). An empty `PRICELEVEL` inside it counts as (b).
- **B03:** `ROWS` equal to B02; `FULLPRICELIST.LIST` outcome (b) or (c) on every item.
- If (b) shows inner tags, record them; they are the first evidence of the list's shape.

### 5. Bill of materials (B01, B04)

**No reference entry.**
- **The company flag:** `ISBOMON` was seen as `No` in the same committed Company Object export.
- **The components:** an item's components are assumed to be its `MULTICOMPONENTLIST.LIST`. This comes from vendor knowledge only; the name is in no fixture, no reference section and no vendor page consulted.
- **The voucher side:** voucher inventory entries do carry `BOMNAME`, `NATUREOFCOMPONENT` and `VOUCHERCOMPONENTLIST.LIST` (committed pilot-lab invoice read-backs). That side is not read here.

B04:
```xml
<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST, MULTICOMPONENTLIST.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>
```

EXPECT:
- **B01:** `ISBOMON` present with `No`.
- **B04:** `ROWS` equal to B02; `MULTICOMPONENTLIST.LIST` outcome (b) or (c).

### 3. Budgets (B90): the last send, attended, on the coordinator's GO

The reference says "budgets — never probed" (ENVIRONMENT_AND_REQUESTS). The collection type name `Budget` comes from two sources:
- the `BUDGET` counter in the `CMPINFO` block of every answer;
- the internal-object list in Tally's TDL developer reference.

It has never been sent as a collection `TYPE`. If 7.2 does not accept it, the measured failure for an unknown object type (IMPLEMENTATION_GUIDE §5.3a) is a modal on Tally's screen with **no HTTP answer**, and the gateway is blocked until a person acts there. Never retry it (§5.4). No request shape is known that would fail in-band instead. Hence:
- B90 is sent only with `go-B90.txt` holding `GO B90`, and only when MARKS in `o-B98.txt` equal those in `o-B00.txt`. The script refuses it otherwise.
- A person must be at the lab PC who can clear a dialog on the coordinator's word.
- If the coordinator holds B90: `hold B90`, then send B99 as usual (a read of the marks only).
- On a dialog: stop rule 1. Clearing it is the person's act, outside this sheet. Send nothing afterwards.
- The `FETCH` holds only the common master fields. No name for a budget's lines or periods has a source, so none is sent.

B90:
```xml
<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Budgets</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Budgets" ISMODIFY="No"><TYPE>Budget</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>
```

EXPECT:
- `EMPTY`, with a `MSTDEPTYPE` to record. That would show only that `Budget` is accepted as a collection type on 7.2.
- `ROWS n` would mean the book holds budgets nobody recorded: report it.
- B99 MARKS equal to B98 (a difference is a STOP, rule 6).

## Record

Commit these to a lab branch `lab/cap1215-answers`. Push only after the coordinator's yes per commit sha.
- `log.txt`, every `r-<ID>.xml`, every `a-<ID>.xml`, every `o-<ID>.txt` and every `go-<ID>.txt`.
- The `cap1215.py` used, with its sha256.
- A note of each book's load and shut, and any screenshot.
- The features answers (A00, A01, A99, B00, B01, B98, B99) fetch `CompanyNumber`. Do not commit them unless the coordinator's yes covers them. Otherwise they stay on the lab PC, listed in the report by bytes and sha256.

For each send, the report gives:
- ID, bytes, sha256;
- seconds to first byte and in total;
- VERDICT, `ROWS` by tag and the `COLLECTION` attributes;
- for each added name, outcome (a), (b) or (c), with any inner tags and values;
- MARKS m0 and mend for each book.

## What this row does not measure

- **The data shape of payroll, budgets, price lists and BOMs.** Neither book holds any of them. Seeing their rows needs a book keyed with employees, pay heads, a budget, price levels with a price list, and an item with a BOM. That is a separate write row, with its own backup and restore.
- **Profit per centre.** Book A has no income entry carrying an allocation, so this row sees only the cost side. A keyed income voucher with an allocation is a write row.
- **Names that come back (c).** Absent does not prove a name unknown, nor a field unset. A later row may list an item's or a centre's names with a single-object export with `FETCH *`, as the committed pilot-lab company Object read did for the company. Not here: a stock-item or cost-centre `SUBTYPE` is unmeasured, and so is the failure mode for an unknown name.
- **Built-in reports** (cost-centre break-up, budget variance, the price-list report). A custom report export is AVOID (§2.2); a built-in report by name works (§12a.1), but no such report name is recorded for these reads, so none is sent (IMPLEMENTATION_GUIDE §5.3a).
- **Voucher-side BOM and price-level use**, Gold, Education mode, other releases and larger books.

## `cap1215.py` (save as UTF-8; the bodies and their sha256 are checked by `make`)

```python
# cap1215.py: one-file kit for the read-only capture sheet cap1215. Python 3.7+ stdlib only.
#   python -I cap1215.py make              writes r-<ID>.xml (UTF-16LE with BOM) and checks bytes and sha256
#   python -I cap1215.py send <ID>         one POST with curl.exe; answer to a-<ID>.xml; count kept in o-<ID>.txt
#   python -I cap1215.py hold <ID>         records a GO-gated send as held (sends nothing), so the order can go on
#   python -I cap1215.py count <file> [ID] count an answer (no send); with an ID it also runs that ID's answer checks
# Every file is read and written in this script's own folder, whatever the current folder is.
import hashlib, json, os, re, subprocess, sys, time, xml.etree.ElementTree as ET
HERE = os.path.dirname(os.path.abspath(__file__))
def P(name): return os.path.join(HERE, name)
URL = 'http://127.0.0.1:9001'
B = {
    'A00': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>BridgeCompanyFeaturesV1</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeCompanyGuidFilter">$GUID = "ddf3a557-704c-4f61-ae8d-46a3380062a1"</SYSTEM><COLLECTION NAME="BridgeCompanyFeaturesV1" ISMODIFY="No"><TYPE>Company</TYPE><FETCH>Name, GUID, CompanyNumber, BooksFrom, LastVoucherDate, ALTVCHID, ALTMSTID, CURRENCYNAME, ISACCOUNTINGON, ISINVENTORYON, ISINTEGRATED, ISBILLWISEON, ISALLBILLWISEON, ISCOSTCENTRESON, ISBATCHWISEON, ISGSTON, ISGSTCLASSIFON, ISTDSON, ISTCSON, ISPAYROLLON, ISEDITLOGON, ISJOBCOSTINGON, ISCOSTTRACKINGON, ISTRACKVOUCHERSON, ISISOCURRENCYAPPLICABLE</FETCH><FILTERS>BridgeCompanyGuidFilter</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A01': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>BridgeCompanyFeaturesV1</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeCompanyGuidFilter">$GUID = "ddf3a557-704c-4f61-ae8d-46a3380062a1"</SYSTEM><COLLECTION NAME="BridgeCompanyFeaturesV1" ISMODIFY="No"><TYPE>Company</TYPE><FETCH>Name, GUID, CompanyNumber, BooksFrom, LastVoucherDate, ALTVCHID, ALTMSTID, CURRENCYNAME, ISACCOUNTINGON, ISINVENTORYON, ISINTEGRATED, ISBILLWISEON, ISALLBILLWISEON, ISCOSTCENTRESON, ISBATCHWISEON, ISGSTON, ISGSTCLASSIFON, ISTDSON, ISTCSON, ISPAYROLLON, ISEDITLOGON, ISJOBCOSTINGON, ISCOSTTRACKINGON, ISTRACKVOUCHERSON, ISISOCURRENCYAPPLICABLE, ISBOMON, USEPRICELEVELS, PREVISBUDGETSON, PRICELEVEL.LIST</FETCH><FILTERS>BridgeCompanyGuidFilter</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A02': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Centres</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Centres" ISMODIFY="No"><TYPE>CostCentre</TYPE><FETCH>NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A03': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Categories</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Categories" ISMODIFY="No"><TYPE>CostCategory</TYPE><FETCH>NAME, GUID, MASTERID, ALTERID, ALLOCATEREVENUE, ALLOCATENONREVENUE, AFFECTSSTOCK</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A04': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Agent Vouchers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250501</SVFROMDATE><SVTODATE TYPE="Date">20250531</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeAgentWindow">$Date &gt;= $$Date:"20250501" AND $Date &lt;= $$Date:"20250531"</SYSTEM><COLLECTION NAME="Bridge Agent Vouchers" ISMODIFY="No"><TYPE>Voucher</TYPE><FETCH>DATE,VOUCHERNUMBER,VOUCHERTYPENAME,PARTYLEDGERNAME,NARRATION,GUID,ALTERID,MASTERID,ISCANCELLED,ISOPTIONAL,ISPOSTDATED,ALLLEDGERENTRIES.*,REFERENCE,ISINVOICE,PARTYGSTIN,REFERENCEDATE</FETCH><FILTERS>BridgeAgentWindow</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A05': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Audit Ledgers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250401</SVFROMDATE><SVTODATE TYPE="Date">20260331</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Audit Ledgers" ISMODIFY="No"><TYPE>Ledger</TYPE><FETCH>NAME, GUID, MASTERID, PARENT, OPENINGBALANCE, ISBILLWISEON, PARTYGSTIN, INCOMETAXNUMBER, LEDGSTREGDETAILS.LIST</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A06': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>List of Groups</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="List of Groups" ISMODIFY="Yes"><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, RESERVEDNAME</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A07': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Cost Centres</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Cost Centres" ISMODIFY="No"><TYPE>CostCentre</TYPE><FETCH>NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID, FORPAYROLL</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'A08': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Audit Ledgers</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE COST KEY LAB</SVCURRENTCOMPANY><SVFROMDATE TYPE="Date">20250401</SVFROMDATE><SVTODATE TYPE="Date">20260331</SVTODATE></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Audit Ledgers" ISMODIFY="No"><TYPE>Ledger</TYPE><FETCH>NAME, GUID, MASTERID, PARENT, OPENINGBALANCE, ISBILLWISEON, PARTYGSTIN, INCOMETAXNUMBER, LEDGSTREGDETAILS.LIST, PAYTYPE, CALCULATIONTYPE, FORPAYROLL</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'B00': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>BridgeCompanyFeaturesV1</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeCompanyGuidFilter">$GUID = "3a6bd6e1-b835-4bff-89dd-8a6af138c346"</SYSTEM><COLLECTION NAME="BridgeCompanyFeaturesV1" ISMODIFY="No"><TYPE>Company</TYPE><FETCH>Name, GUID, CompanyNumber, BooksFrom, LastVoucherDate, ALTVCHID, ALTMSTID, CURRENCYNAME, ISACCOUNTINGON, ISINVENTORYON, ISINTEGRATED, ISBILLWISEON, ISALLBILLWISEON, ISCOSTCENTRESON, ISBATCHWISEON, ISGSTON, ISGSTCLASSIFON, ISTDSON, ISTCSON, ISPAYROLLON, ISEDITLOGON, ISJOBCOSTINGON, ISCOSTTRACKINGON, ISTRACKVOUCHERSON, ISISOCURRENCYAPPLICABLE</FETCH><FILTERS>BridgeCompanyGuidFilter</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'B01': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>BridgeCompanyFeaturesV1</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="BridgeCompanyGuidFilter">$GUID = "3a6bd6e1-b835-4bff-89dd-8a6af138c346"</SYSTEM><COLLECTION NAME="BridgeCompanyFeaturesV1" ISMODIFY="No"><TYPE>Company</TYPE><FETCH>Name, GUID, CompanyNumber, BooksFrom, LastVoucherDate, ALTVCHID, ALTMSTID, CURRENCYNAME, ISACCOUNTINGON, ISINVENTORYON, ISINTEGRATED, ISBILLWISEON, ISALLBILLWISEON, ISCOSTCENTRESON, ISBATCHWISEON, ISGSTON, ISGSTCLASSIFON, ISTDSON, ISTCSON, ISPAYROLLON, ISEDITLOGON, ISJOBCOSTINGON, ISCOSTTRACKINGON, ISTRACKVOUCHERSON, ISISOCURRENCYAPPLICABLE, ISBOMON, USEPRICELEVELS, PREVISBUDGETSON, PRICELEVEL.LIST</FETCH><FILTERS>BridgeCompanyGuidFilter</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'B02': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'B03': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST, FULLPRICELIST.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'B04': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Stock Items</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Stock Items" ISMODIFY="No"><TYPE>StockItem</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST, MULTICOMPONENTLIST.LIST</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
    'B90': r'<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Master Budgets</ID></HEADER><BODY><DESC><STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>BRIDGE SHAPE LAB</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE><COLLECTION NAME="Bridge Master Budgets" ISMODIFY="No"><TYPE>Budget</TYPE><FETCH>NAME, PARENT, GUID, MASTERID, ALTERID</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>',
}
B['A99'] = B['A00']; B['B98'] = B['B00']; B['B99'] = B['B00']
SHA = {
    'A00': (1894, '4ad9a82ab8acddd112beedf79a1b41461d67286620b4ea2b8c73440b9c7e6ca5'),
    'A02': (1156, 'a00d2744eae3e8aae2b843eca6460d326d3336368fd18c5bff9426865c99baa1'),
    'A03': (1238, '18c5be06da1f3873984ff68fe43a47f4e6d1b2288a8b97bcf225fd4d16726254'),
    'A04': (1746, '65295bb38ffeb288bb183e810d368a308b165ddb84ed2ea1a92672efe10a26d2'),
    'A05': (1284, 'cc8ca8765871a7d4faf3f7e434bf7831641351b57e9d72c998d8e5ab1832ac1a'),
    'A06': (1072, '99bb554098d8821ace867025d7cf9e013de52016c886b1368ff91612ccc89ff2'),
    'A01': (2012, '7cf6693c0a91aad28e2acfdf534733d2e93f2b1bb72b1893bcd7d3cfdb5bcb6e'),
    'A07': (1180, 'bbf6830196638430b7ba9a0194a73fa8397f4452e9b25e613e38d280a5dcf533'),
    'A08': (1360, '123df9b49818473c0007ca167dbd2ff93435c613acfb558f8cfdc8a9046e5840'),
    'B00': (1888, '4551fc700d0d7070a39f37b812dad9a4b0a30456bedc205ddd77ed7e7bd31caa'),
    'B02': (1192, 'c90cfcc238cf308b58fc160e6ecd78affa691729a3dbc2ff963f4d777e82d075'),
    'B01': (2006, 'c767d0123873ec67f1e02723d5b9118ef536d5321954309229caa97ddce74d50'),
    'B03': (1232, '43b2fb806dcb137341a3e626f01be171512106b555d749b63d7b56d6fc3bbb2f'),
    'B04': (1242, '8594b98eaeb2e043e7940e8c030656a708a6d3683e4157aad16c3e7a70c488cb'),
    'B90': (1102, '3831ccd3008bdd3fa1be813de2e229de6bb981464758f602e88a24a498e4e017'),
}
ORDER = ['A02', 'A00', 'A03', 'A04', 'A05', 'A06', 'A01', 'A07', 'A08', 'A99', 'B00', 'B02', 'B01', 'B03', 'B04', 'B98', 'B90', 'B99']
# names whose presence on each row is reported (the variable each send adds)
ADDED = {'A01': ['ISBOMON', 'USEPRICELEVELS', 'PREVISBUDGETSON', 'PRICELEVEL.LIST', 'ISPAYROLLON', 'ISCOSTCENTRESON'],
         'B01': ['ISBOMON', 'USEPRICELEVELS', 'PREVISBUDGETSON', 'PRICELEVEL.LIST', 'ISPAYROLLON', 'ISCOSTCENTRESON'],
         'A07': ['FORPAYROLL'], 'A08': ['PAYTYPE', 'CALCULATIONTYPE', 'FORPAYROLL'],
         'B03': ['FULLPRICELIST.LIST'], 'B04': ['MULTICOMPONENTLIST.LIST'],
         'A02': ['CATEGORY', 'PARENT'], 'A05': ['PARENT']}
DEEP = {'A04': ['CATEGORYALLOCATIONS.LIST', 'COSTCENTREALLOCATIONS.LIST']}
MARKS = ['NAME', 'GUID', 'ALTVCHID', 'ALTMSTID', 'LASTVOUCHERDATE']
BOOK = {'A': ('BRIDGE COST KEY LAB', 'ddf3a557-704c-4f61-ae8d-46a3380062a1'),
        'B': ('BRIDGE SHAPE LAB', '3a6bd6e1-b835-4bff-89dd-8a6af138c346')}
GO = ['A01', 'A07', 'A08', 'B01', 'B03', 'B04', 'B90']      # sent only on a coordinator's GO
CONTROL = {'A01': 'A00', 'A07': 'A02', 'A08': 'A05', 'B01': 'B00', 'B03': 'B02', 'B04': 'B02'}
ONE_ROW = ['A00', 'A99', 'B00', 'B98', 'B99']                # Company rows: exactly one, this book's
SAME_MARKS = {'A99': 'A00', 'B98': 'B00', 'B99': 'B98'}      # the book must not change in the sitting
LOCK = '.pending'
GUIDRE = re.compile(r'^([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})(-[0-9a-f]+)?$')

def enc(s): return b'\xff\xfe' + s.encode('utf-16-le')
def h(b): return hashlib.sha256(b).hexdigest()
def now(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(line):
    with open(P('log.txt'), 'a', encoding='utf-8') as f: f.write(line + '\n')
    print(line)

def make():
    bad = 0
    for k in sorted(set(ORDER)):
        b = enc(B[k]); n, s = SHA['A00' if k == 'A99' else 'B00' if k in ('B98', 'B99') else k]
        ok = len(b) == n and h(b) == s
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

CTRL = re.compile(r'&#(x[0-9A-Fa-f]+|[0-9]+);')
RAWCTRL = re.compile('[\x01-\x08\x0b\x0c\x0e-\x1f]')  # raw C0 controls, e.g. U+0003 in PARENTSTRUCTURE (reference §1.1); a raw NUL still fails
def blank(m):
    v = m.group(1); c = int(v[1:], 16) if v[0] in 'xX' else int(v)
    return '' if c < 32 and c not in (9, 10, 13) else m.group(0)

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
    st = root.find('HEADER/STATUS'); cols = root.findall('BODY/DATA/COLLECTION')
    le = len(list(root.iter('LINEERROR')))
    print('ROOT', root.tag, 'STATUS', None if st is None else (st.text or '').strip(), 'LINEERROR', le, 'COLLECTIONS', len(cols))
    if root.tag != 'ENVELOPE' or st is None or (st.text or '').strip() != '1' or le or len(cols) != 1:
        print('VERDICT FAILED (bare envelope, no STATUS 1, a LINEERROR, or not exactly one COLLECTION)')
        res['verdict'] = 'FAILED'; stop('FAILED answer'); return res
    col = cols[0]; rows = list(col)
    print('COLLECTION attrs', dict(col.attrib))
    tags = {}
    for r in rows: tags[r.tag] = tags.get(r.tag, 0) + 1
    print('ROWS', len(rows), 'by tag', tags)
    res['rows'] = len(rows); res['tags'] = tags; res['verdict'] = 'ROWS' if rows else 'EMPTY'
    book = BOOK.get((k or ' ')[0]) if k in B else None
    body = B.get(k, '')
    want_cg = 'BRIDGECOMPANYGUID' in body
    want_g = 'GUID' in [x.strip() for x in ','.join(re.findall(r'<FETCH>(.*?)</FETCH>', body)).split(',')]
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
    if rows and rows[0].tag == 'COMPANY':
        for r in rows:
            mk = {m: (r.findtext(m) or '').strip() for m in MARKS}; res['marks'].append(mk); print('MARKS', mk)
    for name in ADDED.get(k, []):
        pres = full = ph = 0; vals = {}; sub = {}
        for r in rows:
            for e in r.findall(name):
                pres += 1
                kids = list(e); txt = (e.text or '').strip()
                if any((d.text or '').strip() for d in e.iter()): full += 1
                else: ph += 1
                if txt and not kids and len(vals) < 20: vals[txt] = vals.get(txt, 0) + 1
                for d in e.iter():
                    if d is not e and len(sub) < 40: sub[d.tag] = sub.get(d.tag, 0) + 1
        verdict = 'NOT ESTABLISHED (absent on every row)' if pres == 0 else 'RESOLVED WITH DATA' if full else 'RESOLVED, NO DATA (present, empty)'
        print('ADDED', name, 'rows', len(rows), 'present', pres, 'with data', full, 'placeholder', ph, '->', verdict if rows else 'NO ROWS TO CARRY IT')
        if vals: print('   values', vals)
        if sub: print('   inner tags', sub)
    for name in DEEP.get(k, []):
        print('DEEP', name, sum(1 for _ in col.iter(name)), 'per row', [sum(1 for _ in r.iter(name)) for r in rows][:20])
    print('VERDICT', 'EMPTY (complete envelope, empty COLLECTION)' if not rows else 'ROWS %d' % len(rows))
    if book:   # gates for a send of the sheet (rules 4 to 6 of the sheet)
        name, guid = book
        if want_cg and no_cg: stop('BRIDGECOMPANYGUID missing on %d of %d rows' % (no_cg, len(rows)))
        if want_g and no_g: stop('GUID missing or malformed on %d of %d rows' % (no_g, len(rows)))
        if rows and not want_cg and not want_g: print('GUID NOT CHECKED (this read carries no GUID)')
        elif rows: print('GUID CHECKED against', guid)
        for v, n in g.items():
            if v != guid: stop('BRIDGECOMPANYGUID %s on %d rows; this book is %s' % (v, n, guid))
        for v, n in pre.items():
            if v != guid: stop('row GUIDs of company %s on %d rows; this book is %s' % (v, n, guid))
        if k in ONE_ROW:
            if len(rows) != 1 or tags != {'COMPANY': 1}: stop('%s must be exactly one COMPANY row' % k)
            for mk in res['marks']:
                blank_marks = [m for m in ('GUID', 'ALTVCHID', 'ALTMSTID') if not mk[m]]
                if blank_marks: stop('company row has no %s, so the book cannot be compared' % ', '.join(blank_marks))
                if mk['GUID'] != guid: stop('company row GUID is %s, not %s (%s)' % (mk['GUID'], guid, name))
        if k in SAME_MARKS:
            base = result(SAME_MARKS[k])
            if base is None or base['marks'] != res['marks']: stop('MARKS differ from %s: the book may have been written' % SAME_MARKS[k])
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
    if sending and k in GO:
        gp = P('go-%s.txt' % k)
        lines = []
        if os.path.exists(gp):
            with open(gp, 'rb') as f: raw = f.read()
            t = raw.decode('utf-16') if raw[:2] in (b'\xff\xfe', b'\xfe\xff') else raw.decode('utf-8-sig', 'replace')
            lines = [x.strip() for x in t.splitlines()]
        if ('GO %s' % k) not in lines: sys.exit('STOP: %s needs a coordinator GO: go-%s.txt holding the line "GO %s"' % (k, k, k))
        if k == 'B90':
            a, b = result('B00'), result('B98')
            if not a or not b or not a['marks'] or a['marks'] != b['marks']: sys.exit('STOP: B90 needs MARKS in o-B98 equal to o-B00')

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
    if not os.path.exists(req): sys.exit('STOP: r-%s.xml is missing; run make first' % k)
    with open(req, 'rb') as f:
        if f.read() != enc(B[k]): sys.exit('STOP: r-%s.xml differs from the sheet' % k)
    try: fd = os.open(P(LOCK), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
    except FileExistsError: sys.exit('STOP: another send holds %s' % LOCK)
    t0 = now(); os.write(fd, ('%s %s\n' % (k, t0)).encode()); os.close(fd)
    if os.path.exists(ans) or os.path.exists(P('o-%s.txt' % k)):
        os.remove(P(LOCK)); sys.exit('STOP: %s was sent by another process; never resend' % k)
    p = subprocess.run(['curl.exe', '-sS', '-H', 'Content-Type: text/xml; charset=utf-16', '--data-binary', '@' + req, '-o', ans,
                        '-w', '%{http_code} %{time_starttransfer} %{time_total} %{size_download}', URL],
                       capture_output=True, encoding='utf-8', errors='replace')
    log('%s start %s end %s curl %d http/ttfb/total/size %s err %s' % (k, t0, now(), p.returncode, p.stdout.strip(), ' '.join(p.stderr.split())[:200]))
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
