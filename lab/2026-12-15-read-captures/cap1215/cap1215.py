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
