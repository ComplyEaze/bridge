# Row cap1222: does an AlterID slice count godowns, units, cost centres and cost categories?

Not for merge. Written 22 Dec 2026 against master `d09f3f237`, for issue #2753. This row sends `Export` reads of collections to one synthetic book that row cap1216 keyed. Nothing here keys, imports, alters, deletes, backs up, restores or restarts anything. P1: no code is written from these answers until they are back and counted.

## Question

The `masters` read refuses a book past a size mark. The planned fix counts a kind first, by AlterID span: a "census slice". Ledgers, stock items and stock groups have captured slices. These do not:
1. Does a census slice of Godown, Unit, CostCentre and CostCategory return exactly the rows whose AlterID is above the lower bound and at or below the upper bound?
2. Does the full stock-item read keep whole rows when the same span filter is added?
3. Does a named read of cost centres return `ISEMPLOYEEGROUP`? So far only an every-field read has shown it.

## Release and the book

- **Release:** TallyPrime 7.2 Silver, licensed, port 9001.
- **The book:** `BRIDGE FEATURES LAB`, synthetic, keyed by cap1216 on 16 Dec 2026. On that day its `ALTMSTID` was 218 at the start and the end.
- **Never load, key or alter any other company. Never delete or alter `BRIDGE FEATURES LAB`.**
- Its GUID is not typed in this sheet. Send 00 reads it, and the script checks every later answer against it.

## Kit

One file, `cap1222.py`, Python 3 standard library only, printed at the end of this sheet. It holds every request body and its expected bytes and sha256, encoded as UTF-16LE with a BOM.

Twelve bodies are templates, filled at send time. The script writes the filled `r-<ID>.xml` and logs its bytes and sha256:
- **M0, MZ** hold a placeholder for the company GUID. It comes from send 00.
- **C2, C3, S1, S2, G2, G3, U2, U3, K2, K3** hold a placeholder for the span. It comes from the AlterIDs in that kind's own whole read, because no answer on disk gives the AlterIDs of this book's godown, unit and cost category.

Steps:
1. `python --version` must print 3.7 or later, and `curl.exe --version` must print a version. If either is missing: STOP (no installs).
2. In a new empty folder `cap1222\`, save the script from the end of this sheet as UTF-8. With LF line ends it is 24296 bytes, sha256 `78e18f867e4b3c9be896191db5021e7435d7b87bf56946f37382169e4dd2d49c`. A copy that differs only in CRLF line ends is acceptable.
3. Run `python -I cap1222.py make`. Every line must say `OK`, the last line `MAKE OK`, and bytes and sha256 must equal the table below. Anything else: STOP.
4. Run `python -I cap1222.py send <ID>` for each ID, one at a time, in the order of the table. `python -I cap1222.py count <file> <ID>` recounts a saved answer and sends nothing.
5. `send` uses `curl.exe` with no client time limit (a client timeout does not cancel Tally's work). It creates `.pending` first and removes it only on curl exit 0, HTTP 200, an answer file and a written count. It adds a line to `log.txt` (start, end, curl exit, HTTP code, seconds, bytes, request sha256) and keeps the count in `o-<ID>.txt`, ending in a `RESULT` line.
6. The script refuses to send, printing `STOP:`, when `.pending` exists, when the ID already has an answer or a record (never resend), when any earlier ID has no clean `RESULT`, or when the request file is missing or differs from the sheet.
7. If a whole read is `EMPTY` or gives no usable AlterID, the two span sends of that kind print `SKIPPED`. Still run them: they send nothing, and the record lets the order go on.

Watch Tally's screen during every send. Look at it again before the next one.

## How an answer is counted (P5)

The script never searches for substrings. It records bytes and sha256, decodes UTF-16LE, blanks control-character references, parses the XML and counts the direct children of the one `COLLECTION`. It prints the container attributes, each row's name, GUID, AlterID and child tags, and a verdict.

| VERDICT | Meaning |
|---|---|
| `ROWS n` | complete envelope, `STATUS` 1, no `LINEERROR`, exactly one `COLLECTION`, n rows |
| `EMPTY` | the same with an empty container |
| `FAILED` | a bare envelope, no `STATUS` 1, a `LINEERROR`, or not exactly one `COLLECTION`. Never "none" |
| `UNPARSED` | the bytes do not decode or parse. Never 0 rows |

**A failed send is never 0 rows.** That covers a curl failure, a non-200 answer, a missing answer file and a `.pending` left behind.

**`EXPECT`.** After each slice the script works out, from the kind's whole read, the set of GUIDs the span should hold, and compares it with the GUIDs in the answer. `MET` means the two sets are equal and no GUID repeats. `NOT MET` prints a `NOTE` naming the rows missing or outside the span. It is a finding, not a STOP, so the other kinds are still read. For S1 and S2 each row must also be the same, element for element, as in S0.

## Stop rules (any one ends the sheet; report, resend nothing)

The script also enforces rules 4 to 6: it prints `STOP:`, exits non-zero and refuses every later send.

1. **Any dialog or message box on Tally's screen.** A wrong object type raises a modal and gets no HTTP answer (IMPLEMENTATION_GUIDE §5.3a). Press no key and click nothing. Take one screenshot of Tally's window and report. The gateway stays blocked until a person clears it on the coordinator's word.
2. **A send still running after 30 s:** do not kill it. Let it finish, record it, then send nothing more.
3. **No answer after 15 minutes:** press nothing, kill nothing. Take one screenshot and ask the coordinator.
4. **A failed send:** curl exit not 0, HTTP not 200, no answer file, `FAILED`, `UNPARSED`, or a `.pending` left behind.
5. **A wrong book:** 00 is not exactly one `COMPANY` row named `BRIDGE FEATURES LAB` with a plain GUID, EDUMODE `No` and SILVER `Yes`; or any later row carries another company's GUID.
6. **The book changed, or a control cannot be used:** MARKS at MZ differ from M0 (then none of this row's answers count); C0 or S0 is `EMPTY`; or a whole read has a row of another type, a row with no GUID or `BRIDGECOMPANYGUID`, or a repeated GUID.
7. Education mode, a licence prompt, a second company loaded, a second client sending to 9001, a restart of Tally or Windows, or anything this sheet does not describe.

Never retry, never change a request in the lab, never edit or delete an `o-`, `a-` or `.pending` file, and never restart Tally.

## The reads, in order

**Before 00:**
- Look in Task Manager for the Bridge app, `bridge_mcp`, or any other program that could send to port 9001. If one is running: STOP and ask the coordinator. Do not close it yourself.
- Load `BRIDGE FEATURES LAB` alone (Alt+F3 is Select Company). If any other company is loaded: STOP and ask. Then leave Tally at its Gateway and press nothing until MZ is done.

Bytes and sha256 are of the encoded request. "t" marks a template; its filled bytes and sha256 go to `log.txt`. `(a, b]` means above a, up to and including b. "Lowest" and "highest" are AlterIDs in that kind's whole read.

| ID | Read | Span | Expected rows | Bytes | sha256 |
|---|---|---|---|---|---|
| 00 | company identity: the loaded company list | none | 1, `BRIDGE FEATURES LAB` | 2524 | `9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8` |
| M0 | marks at the start | none | 1, `ALTMSTID` 218 | 1894 t | `6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736` |
| C0 | cost centres, whole (control) | none | 2: `BFL STAFF`, `BFL EMPLOYEE ONE` | 1156 | `fa4792ee52d5303609957d10359093e1aab3ea711d5bee85661068c6de0b39cc` |
| C1 | cost centre census | (0, 4000] | 2: both | 1292 | `39d476f458f044555a1490418a37101997fad728767069310fd323a1b1d04e6e` |
| C2 | cost centre census | (lowest − 1, lowest] = (213, 214] | 1: `BFL STAFF` | 1314 t | `e1e67cb968fd4a5482432532a7afd4ac680cd0860d9358fae9ffb4efbe71b34c` |
| C3 | cost centre census | (lowest, 4000] = (214, 4000] | 1: `BFL EMPLOYEE ONE` | 1314 t | `e1e67cb968fd4a5482432532a7afd4ac680cd0860d9358fae9ffb4efbe71b34c` |
| C4 | cost centre census | (400000, 400010] | 0, `EMPTY` | 1306 | `1fc20b325b981894f2be6d36288095d17b0112ed5d9fe42e610191e984afd681` |
| C5 | C0 plus `FORPAYROLL, ISEMPLOYEEGROUP` | none | 2: both, with the two names | 1214 | `020aec3efb4ffaa081c111d4286bfb729ea5417247d1089ce10a0937a4ca864d` |
| S0 | stock items, whole (control) | none | 2: `BFL COMPONENT`, `BFL FINISHED` | 1198 | `304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1` |
| S1 | S0 plus the span filter, full `FETCH` | (second highest, highest] = (211, 213] | 1: `BFL FINISHED` | 1458 t | `93df4df4a7b9e6c7e466e05ea477783803f7759f00d784ba4574b3eee5106850` |
| S2 | S0 plus the span filter, full `FETCH` | (lowest − 1, highest] = (210, 213] | 2: both | 1458 t | `93df4df4a7b9e6c7e466e05ea477783803f7759f00d784ba4574b3eee5106850` |
| G0 | godowns, whole (control) | none | 1: `Main Location` | 1108 | `0e29253570882b59cadbb4a0c1611ed50ba49fafbcd828d0ca5472af02fb7ded` |
| G1 | godown census | (0, 4000] | 1: `Main Location` | 1268 | `566aebc752d0b01f9003923622ede219c3edbe23b3155026e81be777d3f69a3c` |
| G2 | godown census | (lowest − 1, lowest] | 1: `Main Location` | 1290 t | `d0463fdd096825bc973e37cb5e2e5be8fb50a3ce4e793f530a72fe8157c2f5be` |
| G3 | godown census | (lowest, 4000] | 0, `EMPTY`, if G0 has 1 row | 1290 t | `d0463fdd096825bc973e37cb5e2e5be8fb50a3ce4e793f530a72fe8157c2f5be` |
| G4 | godown census | (400000, 400010] | 0, `EMPTY` | 1282 | `2a8370feee2a039737b9f6cd60b528ab56dabcf15ab6321c1fd50ddf66c324b5` |
| U0 | units, whole (control) | none | 1: `Nos` | 1166 | `600d64e0268882f2db44c1c37b3b678c5a7c5ff70472cfe39b766a3ac26917d3` |
| U1 | unit census | (0, 4000] | 1: `Nos` | 1256 | `1ed90c2b6f97921c68c3e8de9ae300943bb04d634525170ae294228f7ac97683` |
| U2 | unit census | (lowest − 1, lowest] | 1: `Nos` | 1278 t | `ca00c4c00bcf3e2b2a6f6ad569807a7f6f573bf878a5f6bb30c92cd8353b12d5` |
| U3 | unit census | (lowest, 4000] | 0, `EMPTY`, if U0 has 1 row | 1278 t | `ca00c4c00bcf3e2b2a6f6ad569807a7f6f573bf878a5f6bb30c92cd8353b12d5` |
| U4 | unit census | (400000, 400010] | 0, `EMPTY` | 1270 | `6c17acf74ffa034dd01c8bced204cb496eed939ca57742263fe395166647e5ae` |
| K0 | cost categories, whole (control) | none | 1: `Primary Cost Category` | 1238 | `512f130151acef0891877fea9c3b5a4af3edb6a0c2ba53b2f5c5a8fbbd574cb0` |
| K1 | cost category census | (0, 4000] | 1: `Primary Cost Category` | 1304 | `b42785b0391c0114e14c994256785d3fe2376be5e96645095ad4e2e8aef193d4` |
| K2 | cost category census | (lowest − 1, lowest] | 1: `Primary Cost Category` | 1326 t | `dead2090250a297f9459949939d2806ba3f8dda98eec1f719db4db9d34672a82` |
| K3 | cost category census | (lowest, 4000] | 0, `EMPTY`, if K0 has 1 row | 1326 t | `dead2090250a297f9459949939d2806ba3f8dda98eec1f719db4db9d34672a82` |
| K4 | cost category census | (400000, 400010] | 0, `EMPTY` | 1318 | `af82a3a7c07d537a0a2963dfac192527ecbf8761bd0f16aebf16bc09e3b0c225` |
| MZ | marks at the end (same bytes as M0) | none | 1, MARKS equal to M0 | 1894 t | `6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736` |

If C0 and S0 still give the AlterIDs of 16 Dec, the filled requests are:

| ID | Span | Bytes | sha256 |
|---|---|---|---|
| C2 | (213, 214] | 1294 | `8b7d1681171d8d05a623845eed5656213a8406a18150900f92f6fdb72ccd8740` |
| C3 | (214, 4000] | 1296 | `f82f802d3f73819d0b057c986646738e826843af76c026c9965ec2e0696af7bd` |
| S1 | (211, 213] | 1438 | `3ec3cbe6fb12f5a685fbdceecc2455cc5c43fc6cd92ac51ea0bf9f6c0a9b637a` |
| S2 | (210, 213] | 1438 | `9425de654f5906bc8d62f57c722fee8ac70f7507c9a97b4956816bf5e93dd92b` |

**Where the requests come from.**
- 00 and M0 are cap1216's bodies, unchanged. C0 and S0 are byte-equal to cap1216's C1 and S1, which this book answered.
- The five whole reads are the product's `masters` requests. Built for the test company, they match the sha256 pinned in `request_bytes_tests.rs`; built for `BRIDGE SHAPE LAB`, they equal the committed `masters_*_request` files.
- The slice text is the product's `render_master_census_slice`: `FETCH` GUID only, plus the formula `BridgeSpan`. The same template reproduces the pinned stock-item and stock-group slices, and the committed stock-item slice request `(200, 300]` byte for byte. Only the collection name and `TYPE` are new here.
- Proposed collection names: `BridgeGodownCensus`, `BridgeUnitCensus`, `BridgeCostCentreCensus`, `BridgeCostCategoryCensus`.
- Every `TYPE` is one the product already sends. `FORPAYROLL` and `ISEMPLOYEEGROUP` are names this book returned in cap1216.

**One variable at a time (P6).** The slices of a kind differ from each other only in the span. S1 and S2 differ from S0 only by the formula and the `FILTERS` line. C5 differs from C0 by two names; cap1216 already read `FORPAYROLL` by name on this book, so `ISEMPLOYEEGROUP` is the one new name.

## EXPECT (written before the run; expectations, not results)

From captured answers of this book (16 Dec 2026):
- **Cost centres:** `BFL STAFF` AlterID 214 and `BFL EMPLOYEE ONE` AlterID 215.
- **Stock items:** `BFL COMPONENT` AlterID 211 and `BFL FINISHED` AlterID 213.
- **C5:** in the every-field read `ISEMPLOYEEGROUP` was `Yes` on `BFL STAFF` and `No` on `BFL EMPLOYEE ONE`; `FORPAYROLL` was `Yes` on both. The question is whether C5 shows the same.

**Not from a read of the kind,** so weaker:
- **Godown:** 1 row, `Main Location` (Tally's default location on the other lab books).
- **Unit:** 1 row, `Nos` (keyed by cap1216; the base unit on both items).
- **Cost category:** 1 row, `Primary Cost Category` (named by both cost centres).
- Their AlterIDs are unknown. A different count or name is a finding, not a STOP.

Container attributes: `MSTDEPTYPE` 32 for cost centres and 512 for stock items on this book. On another lab book (7.1): 16 for cost categories, 64 for godowns, 4096 for units. The script prints a `NOTE` when a slice's attributes differ from its whole read's, an `EMPTY` slice included.

M0 and MZ: `ALTMSTID` 218. Another value at M0 is a `NOTE`; the spans still follow the answers.

## What would rule out the census for a kind

Decided now. For Godown (G), Unit (U), CostCentre (C) or CostCategory (K), any one of these means the product must not count that kind by slice:
- **x1 is `NOT MET`:** the whole span misses a row, repeats one, or adds one. An `EMPTY` x1 when x0 has rows counts here.
- **x2 or x3 is `NOT MET`:** the lower bound lets its own row in, or the upper bound leaves its own row out. Neighbouring slices would then count a row twice or lose it.
- **x4 has any row:** the filter is not applied.
- **A slice row has no GUID or no `BRIDGECOMPANYGUID`:** the product cannot tie the row to the company.
- **The whole read's AlterIDs** are missing, repeated or outside `(0, 4000]`.
- **`FAILED`, `UNPARSED`, no answer, or a modal** on a slice: not established for that kind and every kind after it.

If a whole read is `EMPTY`, the kind is **not measured**. That neither supports nor rules out the census.

For stock items: S1 or S2 `NOT MET` means the full read cannot be split by span this way.

For C5: `ISEMPLOYEEGROUP` `ABSENT` on both rows means a named read does not give it, and the product cannot rely on it. Absent does not prove the name unknown.

## After MZ: shut the company

After MZ (or after a STOP, once the coordinator says so), shut `BRIDGE FEATURES LAB`: on the Company menu, Shut is **Ctrl+F3**. Alt+F3 is Select Company, not Shut. If the Shut box lists any other company: press nothing and ask. Never delete the book.

## Record

Commit to a lab branch `lab/cap1222-answers`. Push only after the coordinator's yes for that commit sha.
- Commit `cap1222.py`, `log.txt`, every `r-<ID>.xml`, every `o-<ID>.txt`, and every `a-<ID>.xml` allowed below.
- **`a-00.xml`, `a-M0.xml` and `a-MZ.xml` stay on the lab PC:** they hold the company number. So does any answer whose count shows `PRIVATE` above 0. Report each kept file by bytes and sha256.
- `PRIVATE` differs from cap1216 in one way. It no longer counts `CMPINFO/SERIALNUMBER` when its text is `0`. Every collection answer carries that element as one of the header's master counts; it is not a licence serial. Counting it kept every cap1216 answer off the branch.
- Crop or leave out any part of a screenshot showing a data path, company number, licence, serial number or e-mail address.

For each send, report: ID, bytes, sha256, seconds to first byte and in total, VERDICT, rows, container attributes, `EXPECT`, and every `NOTE`. Give MARKS at M0 and MZ, and the two watched values at C5.

## What this row does not measure

- **Time and size on a large book.** This book has one or two rows of each kind. Whether slice cost follows the span's width, as it does for vouchers (IMPLEMENTATION_GUIDE §2.4b), is not tested for masters.
- **A slice near its 4,000-row limit,** or several slices joined to cover a book whose mark is above 4,000.
- **The product's own first span.** On this book the product would send `(0, 218]`, up to the mark. This row sends `(0, 4000]`.
- **An empty slice against a company that is not loaded.** Both may look the same; the product refuses an all-empty census for that reason.
- **Some-but-not-all on a kind with one row.** There, x2 and x3 test only the two bounds around that row.
- **Rows created, altered or deleted between slices.**
- TallyPrime 7.1, Gold, Education mode, a client book, and stock groups or voucher types.

The script was tested in a scratch folder against a stand-in for curl, with no network: the whole order, wrong bounds, an unfiltered answer, cut and empty answers, and a changed mark. The stand-in's rows for 00, M0, godown, unit and cost category are not from this book.

## `cap1222.py` (save as UTF-8; the bodies and their sha256 are checked by `make`)

```python
# cap1222.py: one-file kit for the read sheet cap1222 (Export reads of Collections only). Python 3.7+ stdlib only.
#   python -I cap1222.py make              writes r-<ID>.xml (UTF-16LE with BOM) and checks bytes and sha256
#   python -I cap1222.py send <ID>         one POST with curl.exe; answer to a-<ID>.xml; count kept in o-<ID>.txt
#   python -I cap1222.py count <file> [ID] count an answer (no send); with an ID it also runs that ID's answer checks
# Every file is read and written in this script's own folder, whatever the current folder is.
# M0 and MZ get the company GUID that send 00 read. Some slices get their AlterID span from their control's own rows.
import hashlib, json, os, re, subprocess, sys, time
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
def P(n): return os.path.join(HERE, n)
URL = 'http://127.0.0.1:9001'
COMPANY = 'BRIDGE FEATURES LAB'
BOOKSFROM = '20250401'
PH = 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'
TOP = 4000                               # the product's census slice width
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
}

def req(name, typ, fetch, span=None):
    """The product's masters read (render_masters_collection); with a span, plus its census formula and FILTERS."""
    a, z = span or ('', '')
    return ('<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>' + name + '</ID></HEADER><BODY><DESC>'
            '<STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>' + COMPANY + '</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE>'
            + ('<SYSTEM TYPE="Formulae" NAME="BridgeSpan">$AlterID &gt; %s AND $AlterID &lt;= %s</SYSTEM>' % (a, z) if span else '')
            + '<COLLECTION NAME="' + name + '" ISMODIFY="No"><TYPE>' + typ + '</TYPE><FETCH>' + fetch + '</FETCH>'
            '<COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE>' + ('<FILTERS>BridgeSpan</FILTERS>' if span else '')
            + '</COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>')

# letter: (whole-read collection, TYPE, the product's FETCH, census collection)
KIND = {
    'C': ('Bridge Master Cost Centres', 'CostCentre', 'NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID', 'BridgeCostCentreCensus'),
    'S': ('Bridge Master Stock Items', 'StockItem', 'NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST', None),
    'G': ('Bridge Master Godowns', 'Godown', 'NAME, PARENT, GUID, MASTERID, ALTERID', 'BridgeGodownCensus'),
    'U': ('Bridge Master Units', 'Unit', 'NAME, GUID, MASTERID, ALTERID, ORIGINALNAME, DECIMALPLACES, ISSIMPLEUNIT', 'BridgeUnitCensus'),
    'K': ('Bridge Master Cost Categories', 'CostCategory', 'NAME, GUID, MASTERID, ALTERID, ALLOCATEREVENUE, ALLOCATENONREVENUE, AFFECTSSTOCK', 'BridgeCostCategoryCensus'),
}
FILLSPAN = ('{after}', '{through}')      # filled at send time from the control's rows
FIXED = {}                               # ID: (after, through) written in the body
DERIVED = {}                             # ID: which span to take from the control's own AlterIDs
for x, (whole, typ, fetch, census) in KIND.items():
    B[x + '0'] = req(whole, typ, fetch)
    if census:
        for n, s in (('1', (0, TOP)), ('4', (400000, 400010))): B[x + n] = req(census, typ, 'GUID', s); FIXED[x + n] = s
        for n, s in (('2', 'first'), ('3', 'rest')): B[x + n] = req(census, typ, 'GUID', FILLSPAN); DERIVED[x + n] = s
    else:
        for n, s in (('1', 'last'), ('2', 'all')): B[x + n] = req(whole, typ, fetch, FILLSPAN); DERIVED[x + n] = s
B['C5'] = req(KIND['C'][0], KIND['C'][1], KIND['C'][2] + ', FORPAYROLL, ISEMPLOYEEGROUP')
B['MZ'] = B['M0']
SHA = {
    '00': (2524, '9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8'),
    'M0': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'C0': (1156, 'fa4792ee52d5303609957d10359093e1aab3ea711d5bee85661068c6de0b39cc'),
    'C1': (1292, '39d476f458f044555a1490418a37101997fad728767069310fd323a1b1d04e6e'),
    'C2': (1314, 'e1e67cb968fd4a5482432532a7afd4ac680cd0860d9358fae9ffb4efbe71b34c'),
    'C3': (1314, 'e1e67cb968fd4a5482432532a7afd4ac680cd0860d9358fae9ffb4efbe71b34c'),
    'C4': (1306, '1fc20b325b981894f2be6d36288095d17b0112ed5d9fe42e610191e984afd681'),
    'C5': (1214, '020aec3efb4ffaa081c111d4286bfb729ea5417247d1089ce10a0937a4ca864d'),
    'S0': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'S1': (1458, '93df4df4a7b9e6c7e466e05ea477783803f7759f00d784ba4574b3eee5106850'),
    'S2': (1458, '93df4df4a7b9e6c7e466e05ea477783803f7759f00d784ba4574b3eee5106850'),
    'G0': (1108, '0e29253570882b59cadbb4a0c1611ed50ba49fafbcd828d0ca5472af02fb7ded'),
    'G1': (1268, '566aebc752d0b01f9003923622ede219c3edbe23b3155026e81be777d3f69a3c'),
    'G2': (1290, 'd0463fdd096825bc973e37cb5e2e5be8fb50a3ce4e793f530a72fe8157c2f5be'),
    'G3': (1290, 'd0463fdd096825bc973e37cb5e2e5be8fb50a3ce4e793f530a72fe8157c2f5be'),
    'G4': (1282, '2a8370feee2a039737b9f6cd60b528ab56dabcf15ab6321c1fd50ddf66c324b5'),
    'U0': (1166, '600d64e0268882f2db44c1c37b3b678c5a7c5ff70472cfe39b766a3ac26917d3'),
    'U1': (1256, '1ed90c2b6f97921c68c3e8de9ae300943bb04d634525170ae294228f7ac97683'),
    'U2': (1278, 'ca00c4c00bcf3e2b2a6f6ad569807a7f6f573bf878a5f6bb30c92cd8353b12d5'),
    'U3': (1278, 'ca00c4c00bcf3e2b2a6f6ad569807a7f6f573bf878a5f6bb30c92cd8353b12d5'),
    'U4': (1270, '6c17acf74ffa034dd01c8bced204cb496eed939ca57742263fe395166647e5ae'),
    'K0': (1238, '512f130151acef0891877fea9c3b5a4af3edb6a0c2ba53b2f5c5a8fbbd574cb0'),
    'K1': (1304, 'b42785b0391c0114e14c994256785d3fe2376be5e96645095ad4e2e8aef193d4'),
    'K2': (1326, 'dead2090250a297f9459949939d2806ba3f8dda98eec1f719db4db9d34672a82'),
    'K3': (1326, 'dead2090250a297f9459949939d2806ba3f8dda98eec1f719db4db9d34672a82'),
    'K4': (1318, 'af82a3a7c07d537a0a2963dfac192527ecbf8761bd0f16aebf16bc09e3b0c225'),
}
SHA['MZ'] = SHA['M0']
ORDER = ['00', 'M0', 'C0', 'C1', 'C2', 'C3', 'C4', 'C5', 'S0', 'S1', 'S2'] + [x + n for x in 'GUK' for n in '01234'] + ['MZ']
WATCH = {'C5': ['FORPAYROLL', 'ISEMPLOYEEGROUP']}
# what the row cap1216 answers of 16 Dec 2026 hold; a difference is a NOTE (the book changed since), not a STOP
SEEN = {'M0': '218', 'C0': {'BFL STAFF': 214, 'BFL EMPLOYEE ONE': 215}, 'S0': {'BFL COMPONENT': 211, 'BFL FINISHED': 213}}
MARKS = ['NAME', 'GUID', 'ALTVCHID', 'ALTMSTID', 'LASTVOUCHERDATE']
# names that may identify the licensee or a person: any answer holding one stays on the lab PC
PRIVATE = ('COMPANYNUMBER', 'CMPNUMSTR', 'ADMINEMAILID', 'ACCOUNTID', 'SERIALNUMBER', 'USERACCOUNTIDS.LIST', 'EMAIL', 'PHONENUMBER')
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
        b = enc(B[k]); ok = (len(b), h(b)) == SHA[k]
        e = ET.fromstring(B[k]); cols = list(e.iter('COLLECTION'))
        ok = ok and [e.findtext('HEADER/TALLYREQUEST'), e.findtext('HEADER/TYPE'), len(cols)] == ['Export', 'Collection', 1]
        ok = ok and cols[0].findtext('TYPE') in ['Company'] + [v[1] for v in KIND.values()]
        if k in ('M0', 'MZ') or k in DERIVED:
            ok = ok and all(B[k].count(t) == 1 for t in (FILLSPAN if k in DERIVED else (PH,)))
            print(k, len(b), h(b), 'OK (template; the %s filled at send time)' % ('span is' if k in DERIVED else 'GUID is') if ok else 'MISMATCH'); bad += not ok
            continue
        p = P('r-%s.xml' % k)
        if not os.path.exists(p):
            with open(p, 'wb') as f: f.write(b)
        with open(p, 'rb') as f: ok = f.read() == b and ok
        bad += not ok
        print(k, len(b), h(b), 'OK' if ok else 'MISMATCH')
    print('MAKE', 'OK' if not bad else 'FAILED: STOP')
    if bad: sys.exit(1)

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

def control(k):
    """The control's rows, [guid, alterid, name, row sha256]: every whole read answered cleanly, or None."""
    r = result(k[0] + '0')
    return r['items'] if r and r['verdict'] in ('ROWS', 'EMPTY') and not r['stops'] else None

def usable(items):
    """The rows' AlterIDs in order if they are distinct whole numbers in (0, TOP]; otherwise an empty list."""
    ids = [i[1] for i in items]
    return sorted(ids) if None not in ids and len(set(ids)) == len(ids) and all(0 < i <= TOP for i in ids) else []

def span(k):
    """(after, through) for a slice; None when the control gives no usable AlterID."""
    if k in FIXED: return FIXED[k]
    ids = usable(control(k) or [])
    if not ids: return None
    lo, hi = ids[0], ids[-1]
    return {'first': (lo - 1, lo), 'rest': (lo, TOP), 'last': (ids[-2] if len(ids) > 1 else hi - 1, hi), 'all': (lo - 1, hi)}[DERIVED[k]]

def body(k):
    """The exact bytes to send for k, with the GUID or the span filled in where the body asks for it."""
    s = B[k]
    if k in ('M0', 'MZ'):
        g = company_guid()
        if not g: sys.exit('STOP: no company GUID from send 00; send nothing more')
        s = s.replace(PH, g)
    elif k in DERIVED:
        for t, v in zip(FILLSPAN, span(k)): s = s.replace(t, '%d' % v)
    return enc(s)

CTRL = re.compile(r'&#(x[0-9A-Fa-f]+|[0-9]+);')
RAWCTRL = re.compile('[\x01-\x08\x0b\x0c\x0e-\x1f]')  # raw C0 controls (reference 1.1); a raw NUL still fails
def blank(m):
    v = m.group(1); c = int(v[1:], 16) if v[0] in 'xX' else int(v)
    return '' if c < 32 and c not in (9, 10, 13) else m.group(0)

def count(path, k=None):
    res = {'id': k, 'verdict': None, 'rows': 0, 'tags': {}, 'items': [], 'marks': [], 'expect': None, 'stops': [], 'notes': []}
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
        print('VERDICT FAILED (never 0 rows): a bare envelope, no STATUS 1, a LINEERROR, or not exactly one COLLECTION')
        res['verdict'] = 'FAILED'; stop('FAILED answer'); return res
    rows = list(cols[0]); res['attrs'] = dict(cols[0].attrib)
    print('CONTAINER attrs', res['attrs'])
    tags = {}
    for r in rows: tags[r.tag] = tags.get(r.tag, 0) + 1
    res['rows'] = len(rows); res['tags'] = tags; res['verdict'] = 'ROWS' if rows else 'EMPTY'
    own = {}; pre = {}; no_own = no_g = 0      # BRIDGECOMPANYGUID values, row GUID prefixes
    for r in rows:
        x = (r.findtext('BRIDGECOMPANYGUID') or '').strip(); g = (r.findtext('GUID') or '').strip().lower(); m = GUIDRE.match(g)
        if x: own[x] = own.get(x, 0) + 1
        else: no_own += 1
        if m: pre[m.group(1)] = pre.get(m.group(1), 0) + 1
        else: no_g += 1
        if r.tag != 'COMPANY':
            r.tail = None
            a = (r.findtext('ALTERID') or '').strip()
            res['items'].append([g, int(a) if re.match(r'^[0-9]+$', a) else None, r.get('NAME') or '', h(ET.tostring(r))])
            if len(res['items']) <= 50:
                print('ROW', r.tag, repr(r.get('NAME')), 'GUID', g, 'ALTERID', a or 'absent', 'children', sorted({c.tag for c in r}),
                      ' '.join('%s=%r' % (w, (r.findtext(w) or '').strip() if r.find(w) is not None else 'ABSENT') for w in WATCH.get(k, [])))
    print('BRIDGECOMPANYGUID', own, 'missing', no_own, '| ROW GUID PREFIX', pre, 'missing', no_g)
    # CMPINFO/SERIALNUMBER with text 0 is a count of a master type in every collection answer, not a licence serial
    zero = [e for e in root.findall('BODY/DESC/CMPINFO/SERIALNUMBER') if (e.text or '').strip() == '0']
    priv = sum(1 for e in root.iter() if (e.tag in PRIVATE or e.tag.startswith('PERSONRESPONSIBLE')) and e not in zero)
    res['private'] = priv
    print('PRIVATE', priv, '(keep this answer on the lab PC; never commit it)' if priv or k == '00' else '(no private element)')
    print('VERDICT', 'ROWS %d by tag %s' % (len(rows), tags) if rows else 'EMPTY (complete envelope, empty COLLECTION)')
    if k not in B: return res
    # checks for a send of the sheet (stop rules 4 to 6)
    if k == '00':
        v = {m: (rows[0].findtext(m) or '').strip() for m in ('NAME', 'GUID', 'BOOKSFROM', 'EDUMODE', 'SILVER', 'BRIDGERELEASE')} if rows else {}
        print('COMPANY', v)
        if tags != {'COMPANY': 1}: stop('00 must be exactly one COMPANY row: load %s alone' % COMPANY)
        elif v['NAME'] != COMPANY: stop('the loaded company is %r, not %s' % (v['NAME'], COMPANY))
        elif not UUIDRE.match(v['GUID']): stop('company GUID %r is not a plain GUID' % v['GUID'])
        elif v['EDUMODE'] != 'No' or v['SILVER'] != 'Yes': stop('EDUMODE %r, SILVER %r: not the licensed Silver this sheet is for' % (v['EDUMODE'], v['SILVER']))
        else: res['guid'] = v['GUID']
        if v and v['BOOKSFROM'] != BOOKSFROM: note('BOOKSFROM is %r, not %s: report it' % (v['BOOKSFROM'], BOOKSFROM))
        print('GATE', 'STOP' if res['stops'] else 'PASS'); return res
    guid = company_guid()
    if not guid: stop('no company GUID from send 00')
    for v in sorted(set(own) | set(pre)):
        if guid and v != guid: stop('rows of company %s; this company is %s' % (v, guid))
    if k in ('M0', 'MZ'):
        res['marks'] = [{m: (r.findtext(m) or '').strip() for m in MARKS} for r in rows]; print('MARKS', res['marks'])
        if tags != {'COMPANY': 1} or no_g: stop('%s must be exactly one COMPANY row with its GUID' % k)
        else:
            mk = res['marks'][0]; top = mk['ALTMSTID']
            if mk['NAME'] != COMPANY: stop('company row NAME is %r, not %s' % (mk['NAME'], COMPANY))
            if not re.match(r'^[0-9]+$', top) or not 0 < int(top) <= TOP: stop('ALTMSTID is %r: no slice (0, %d] can cover the book' % (top, TOP))
            elif k == 'M0' and top != SEEN['M0']: note('ALTMSTID is %s; it was %s on 16 Dec 2026: the masters changed since' % (top, SEEN['M0']))
        base = result('M0') if k == 'MZ' else res
        if base is None or base['marks'] != res['marks']: stop('MARKS differ from M0: the company may have been written, or shut')
        print('GATE', 'STOP' if res['stops'] else 'PASS'); return res
    want_tag = KIND[k[0]][1].upper(); gs = [i[0] for i in res['items']]; bad = []
    if set(tags) - {want_tag}: bad.append('rows that are not %s: %s' % (want_tag, tags))
    if no_own or no_g: bad.append('BRIDGECOMPANYGUID missing on %d rows, GUID on %d' % (no_own, no_g))
    if len(set(gs)) != len(gs): bad.append('a GUID appears twice')
    if k[1] == '0':
        for b in bad: stop('control: ' + b)
        if rows and not usable(res['items']): note('ALTERIDs %s are not distinct numbers in (0, %d]: rules out the census for this kind' % ([i[1] for i in res['items']], TOP))
        if not rows:
            if k in SEEN: stop('EMPTY control; this book had %s' % SEEN[k])
            else: note('EMPTY control: this kind is NOT MEASURED in this row; its span sends will be recorded as SKIPPED')
        elif k in SEEN and {i[2]: i[1] for i in res['items']} != SEEN[k]: note('names and AlterIDs differ from the 16 Dec 2026 capture %s' % SEEN[k])
    else:
        c = control(k)
        if c is None: stop('control %s0 has no clean count' % k[0])
        else:
            s = span(k) if k != 'C5' else (0, TOP)
            if s is None: stop('control %s0 gives no span to check' % k[0])
            else:
                want = {i[0]: i for i in c if s == (0, TOP) or (i[1] is not None and s[0] < i[1] <= s[1])}   # (0, TOP] must hold every row
                print('SPAN (%d, %d] should hold' % s if k != 'C5' else 'NO SPAN; should hold', len(want), 'rows:', sorted((i[2], i[1]) for i in want.values()))
                name = {i[0]: '%s %r' % (i[1], i[2]) for i in c}
                miss = [name[g] for g in want if g not in gs]; extra = [name.get(g, g) for g in gs if g not in want]
                if miss: bad.append('missing %s' % miss)
                if extra: bad.append('outside the span %s' % extra)
                if k[0] == 'S' and any(i[0] in want and want[i[0]][3] != i[3] for i in res['items']): bad.append('a row differs from the same row of the whole read')
                res['expect'] = 'NOT MET' if bad else 'MET'
                print('EXPECT', res['expect'])
                for b in bad: note('EXPECT NOT MET: ' + b)
                was = (result(k[0] + '0') or {}).get('attrs')
                if was != res['attrs']: note('CONTAINER attrs %s differ from the control %s' % (res['attrs'], was))
    print('GATE', 'STOP' if res['stops'] else 'PASS')
    return res

def gate(k):
    """Refuse unless every earlier send in ORDER is done and clean."""
    if k not in ORDER: sys.exit('STOP: unknown ID %s' % k)
    if os.path.exists(P(LOCK)): sys.exit('STOP: %s exists; a send did not finish. Send nothing more.' % LOCK)
    for e in ORDER[:ORDER.index(k)]:
        r = result(e)
        if r is None: sys.exit('STOP: %s has no complete count yet (o-%s.txt with a RESULT line)' % (e, e))
        if r['verdict'] == 'SKIPPED' and e in DERIVED: continue
        if r['verdict'] not in ('ROWS', 'EMPTY') or r['stops']: sys.exit('STOP: %s ended %s %s; send nothing more' % (e, r['verdict'], r['stops']))
    if os.path.exists(P('a-%s.xml' % k)) or os.path.exists(P('o-%s.txt' % k)): sys.exit('STOP: %s already has an answer or a record; never resend' % k)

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

def send(k):
    gate(k)
    if k in DERIVED and span(k) is None:
        record(k, lambda: {'id': k, 'verdict': 'SKIPPED', 'rows': None, 'stops': [], 'notes': ['control %s0 gives no usable AlterID to take a span from' % k[0]]})
        log('%s SKIPPED at %s (nothing sent; never 0 rows)' % (k, now())); return
    rq, ans = P('r-%s.xml' % k), P('a-%s.xml' % k)
    want = body(k)
    if (k in ('M0', 'MZ') or k in DERIVED) and not os.path.exists(rq):
        with open(rq, 'xb') as f: f.write(want)
        log('%s filled with %s: bytes %d sha256 %s' % (k, 'the span (%d, %d]' % span(k) if k in DERIVED else 'the company GUID from 00', len(want), h(want)))
    if not os.path.exists(rq): sys.exit('STOP: r-%s.xml is missing; run make first' % k)
    with open(rq, 'rb') as f:
        if f.read() != want: sys.exit('STOP: r-%s.xml differs from the sheet' % k)
    try: fd = os.open(P(LOCK), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
    except FileExistsError: sys.exit('STOP: another send holds %s' % LOCK)
    t0 = now(); os.write(fd, ('%s %s\n' % (k, t0)).encode()); os.close(fd)
    if os.path.exists(ans) or os.path.exists(P('o-%s.txt' % k)):
        os.remove(P(LOCK)); sys.exit('STOP: %s was sent by another process; never resend' % k)
    p = subprocess.run(['curl.exe', '-sS', '-H', 'Content-Type: text/xml; charset=utf-16', '--data-binary', '@' + rq, '-o', ans,
                        '-w', '%{http_code} %{time_starttransfer} %{time_total} %{size_download}', URL],
                       capture_output=True, encoding='utf-8', errors='replace')
    log('%s start %s end %s curl %d http/ttfb/total/size %s err %s request sha256 %s' % (k, t0, now(), p.returncode, p.stdout.strip(), ' '.join(p.stderr.split())[:200], h(want)))
    if p.returncode != 0 or not p.stdout.startswith('200 ') or not os.path.exists(ans):
        sys.exit('STOP: curl failure, non-200 or no answer file; never 0 rows; %s kept; send nothing more' % LOCK)
    res = record(k, lambda: count(ans, k))
    os.remove(P(LOCK))
    if res['stops']: sys.exit('STOP: this answer fails a check; send nothing more and report o-%s.txt' % k)

if __name__ == '__main__':
    sys.stdout.reconfigure(errors='backslashreplace')
    a = sys.argv[1:]
    if a[:1] == ['make'] and len(a) == 1: make()
    elif a[:1] == ['send'] and len(a) == 2: send(a[1])
    elif a[:1] == ['count'] and len(a) in (2, 3):
        f = a[1] if os.path.isabs(a[1]) else P(a[1])
        if not os.path.isfile(f): sys.exit('STOP: no file %s' % f)
        res = count(f, a[2] if len(a) == 3 else None); print('RESULT ' + json.dumps(res, sort_keys=True))
        if res['stops']: sys.exit(1)
    else: sys.exit('usage: make | send ID | count FILE [ID]')
```
