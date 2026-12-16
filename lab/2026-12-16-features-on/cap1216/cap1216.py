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
