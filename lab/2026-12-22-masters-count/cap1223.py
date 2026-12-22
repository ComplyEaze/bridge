"""cap1223: masters counted before the read. Python 3.7+, stdlib only, run with: python -I cap1223.py <command>
make | send <ID> | count <file> <ID> | tree <folder> <book|backup|backup2|restored> | bridge <A|B> <G|U|T|S|C|K> | table | phase2"""
import hashlib, json, os, re, subprocess, sys, time
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
def P(n): return os.path.join(HERE, n)
URL = 'http://127.0.0.1:9001'
COMPANY = 'BRIDGE FEATURES LAB'
PH = 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'
MARK0, TYPED, PROBE, BULK, SLICE = 218, 8, 10, 1064, 4000   # book mark on 22 Dec 2026; creates; the product's census slice
ITEMS, SPAN, WIDE, SLOW, MOST = 650, 489, 400, 60, 16000000   # phase 2: stock items created; span width; items above M3 in the wide span; seconds; bytes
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

def req(name, typ, fetch, through=None, low=0):
    """The product's masters read (native_masters.rs); with `through`, its span filter (low, through] (ledger_census.rs; cap1222 S1)."""
    return ('<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>' + name + '</ID></HEADER><BODY><DESC>'
            '<STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>' + COMPANY + '</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE>'
            + ('<SYSTEM TYPE="Formulae" NAME="BridgeSpan">$AlterID &gt; %d AND $AlterID &lt;= %d</SYSTEM>' % (low, through) if through else '')
            + '<COLLECTION NAME="' + name + '" ISMODIFY="No"><TYPE>' + typ + '</TYPE><FETCH>' + fetch + '</FETCH>'
            '<COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE>' + ('<FILTERS>BridgeSpan</FILTERS>' if through else '')
            + '</COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>')

# letter: (MCP kind, whole-read collection, TYPE, the product's FETCH, census collection)
KIND = {
    'G': ('godowns', 'Bridge Master Godowns', 'Godown', 'NAME, PARENT, GUID, MASTERID, ALTERID', 'BridgeGodownCensus'),
    'U': ('units', 'Bridge Master Units', 'Unit', 'NAME, GUID, MASTERID, ALTERID, ORIGINALNAME, DECIMALPLACES, ISSIMPLEUNIT', 'BridgeUnitCensus'),
    'T': ('stock_groups', 'Bridge Master Stock Groups', 'StockGroup', 'NAME, PARENT, GUID, MASTERID, ALTERID', 'BridgeStockGroupCensus'),
    'S': ('stock_items', 'Bridge Master Stock Items', 'StockItem', 'NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST', 'BridgeStockItemCensus'),
    'C': ('cost_centres', 'Bridge Master Cost Centres', 'CostCentre', 'NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID', 'BridgeCostCentreCensus'),
    'K': ('cost_categories', 'Bridge Master Cost Categories', 'CostCategory', 'NAME, GUID, MASTERID, ALTERID, ALLOCATEREVENUE, ALLOCATENONREVENUE, AFFECTSSTOCK', 'BridgeCostCategoryCensus'),
}
NEW = {'U': ['Kgs', 'Pcs'], 'T': ['CAP1223 SG 1', 'CAP1223 SG 2', 'CAP1223 SG 3'], 'S': ['CAP1223 ITEM 1'], 'G': ['CAP1223 GODOWN 1', 'CAP1223 GODOWN 2'], 'C': [], 'K': []}
SEEN = {'C': {'BFL STAFF': 214, 'BFL EMPLOYEE ONE': 215}, 'S': {'BFL COMPONENT': 211, 'BFL FINISHED': 213}}   # cap1222, 16 Dec 2026
FIELDS = {   # tag and the fields after NAME; each shape's evidence is in the sheet
    'U': ('UNIT', '<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>3</DECIMALPLACES>'),
    'T': ('STOCKGROUP', ''),
    'S': ('STOCKITEM', '<BASEUNITS>Nos</BASEUNITS>'),
    'G': ('GODOWN', '<PARENT>&#4; Primary</PARENT>'),
    'L': ('LEDGER', '<PARENT>Sundry Creditors</PARENT><ISBILLWISEON>No</ISBILLWISEON>'),
}
def imp(letter, names):
    tag, rest = FIELDS[letter]
    return ('<?xml version="1.0" encoding="UTF-8"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME>'
            '<STATICVARIABLES><SVCURRENTCOMPANY>' + COMPANY + '</SVCURRENTCOMPANY></STATICVARIABLES></REQUESTDESC><REQUESTDATA>'
            + ''.join('<TALLYMESSAGE><%s NAME="%s" ACTION="Create"><NAME>%s</NAME>%s</%s></TALLYMESSAGE>' % (tag, n, n, rest, tag) for n in names)
            + '</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>')

LEDGERS = ['CAP1223 L%04d' % i for i in range(1, PROBE + BULK + 1)]
IMPORT = {'I1': ('U', NEW['U']), 'I2': ('T', NEW['T']), 'I3': ('S', NEW['S']), 'I4': ('G', NEW['G']), 'I5': ('L', LEDGERS[:PROBE]), 'I6': ('L', LEDGERS[PROBE:]),
          'J1': ('S', ['CAP1223 S%04d' % i for i in range(1, ITEMS + 1)])}
for x, (letter, names) in IMPORT.items(): B[x] = imp(letter, names)
for x, (_, whole, typ, fetch, census) in KIND.items():
    B[x + '0'] = B[x + '2'] = req(whole, typ, fetch)
    B[x + '1'] = req(census, typ, 'GUID', SLICE)      # sent with the mark of M3 in place of 4000: same length for a four-digit mark
def spans(m2, m3, mc):
    """Phase 2 bounds (low, high] from the marks: Q1 census; Q3 wide; Q4 and Q5 the new items; Q6 ledgers only; Q7 above the mark."""
    return {'Q1': (0, mc), 'Q3': (0, m3 + WIDE), 'Q4': (m3, m3 + SPAN), 'Q5': (m3 + SPAN, m3 + 2 * SPAN), 'Q6': (m2, m3), 'Q7': (mc, mc + 10)}
def item(k, bounds):
    _, whole, typ, fetch, census = KIND['S']
    return req(census, typ, 'GUID', bounds[k][1]) if k == 'Q1' else req(whole, typ, fetch, bounds[k][1], bounds[k][0]) if k in bounds else req(whole, typ, fetch)
QIDS = ['Q1', 'Q2', 'Q3', 'Q4', 'Q5', 'Q6', 'Q7']; PHASE2 = ['J1', 'MC'] + QIDS + ['MD']
for x in QIDS: B[x] = item(x, spans(MARK0 + TYPED + PROBE, MARK0 + TYPED + PROBE + BULK, MARK0 + TYPED + PROBE + BULK + ITEMS))
MARKIDS = ['M0', 'MA', 'M1', 'M2', 'M3', 'MB', 'MC', 'MD', 'MR']
for x in MARKIDS: B[x] = B['M0']
ORDER = ['00', 'M0'] + [x + '0' for x in KIND] + ['MA', 'I1', 'I2', 'I3', 'I4', 'M1', 'I5', 'M2', 'I6', 'M3'] + [x + '1' for x in KIND] + [x + '2' for x in KIND] + ['MB'] + PHASE2 + ['MR']
SHA = {
    '00': (2524, '9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8'),
    'M0': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'G0': (1108, '0e29253570882b59cadbb4a0c1611ed50ba49fafbcd828d0ca5472af02fb7ded'),
    'U0': (1166, '600d64e0268882f2db44c1c37b3b678c5a7c5ff70472cfe39b766a3ac26917d3'),
    'T0': (1136, 'cf96accd2d47ae7c9ff1315479e9a6eaf8d3b23aa85b617f57b7ed959c5403e1'),
    'S0': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'C0': (1156, 'fa4792ee52d5303609957d10359093e1aab3ea711d5bee85661068c6de0b39cc'),
    'K0': (1238, '512f130151acef0891877fea9c3b5a4af3edb6a0c2ba53b2f5c5a8fbbd574cb0'),
    'MA': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'I1': (1268, '50db92e0f7892b7d31c792071a38238e0e2556c55c98b528ab9efc98cd4694e2'),
    'I2': (1362, 'b7df579f1b4528e4f247474212e6bcf88eac4cc4d4a620498fdd9406ee6b2940'),
    'I3': (958, '2ddefdba9092a35f1ec26a8681cb28b322c06243060d28568c83094cac0517ce'),
    'I4': (1248, '8aab57acb5966472eaceb81fb8eff816f18970347c6d75e3bc16efc0475df730'),
    'M1': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'I5': (4132, '4fcc8be85e70c91c893d2d3205ca9cb82ab904d7d31c0ce76643a7550fb018ad'),
    'M2': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'I6': (368816, '3ba977641a196352b4f59b68a1271fe5e5d751127c2da6715968f29e035a9081'),
    'M3': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'G1': (1268, '566aebc752d0b01f9003923622ede219c3edbe23b3155026e81be777d3f69a3c'),
    'U1': (1256, '1ed90c2b6f97921c68c3e8de9ae300943bb04d634525170ae294228f7ac97683'),
    'T1': (1292, '70e38bb8758d1a4b7559cf95f3aae953facc4039ca3a8f1fbe2538a7c0428cc0'),
    'S1': (1286, '543f1d60fdf4b9720683975af98557966e1f6ed692538ae6d08c76046d720941'),
    'C1': (1292, '39d476f458f044555a1490418a37101997fad728767069310fd323a1b1d04e6e'),
    'K1': (1304, 'b42785b0391c0114e14c994256785d3fe2376be5e96645095ad4e2e8aef193d4'),
    'G2': (1108, '0e29253570882b59cadbb4a0c1611ed50ba49fafbcd828d0ca5472af02fb7ded'),
    'U2': (1166, '600d64e0268882f2db44c1c37b3b678c5a7c5ff70472cfe39b766a3ac26917d3'),
    'T2': (1136, 'cf96accd2d47ae7c9ff1315479e9a6eaf8d3b23aa85b617f57b7ed959c5403e1'),
    'S2': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'C2': (1156, 'fa4792ee52d5303609957d10359093e1aab3ea711d5bee85661068c6de0b39cc'),
    'K2': (1238, '512f130151acef0891877fea9c3b5a4af3edb6a0c2ba53b2f5c5a8fbbd574cb0'),
    'MB': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'J1': (183972, '57e2bd58236e1e51dd1703703708eb90b4dce94ff6f56464aa817852d7c1d6c0'),
    'MC': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'Q1': (1286, '548f5b45e37aade402e1882686b956c771a63bb6f588041b4dd82ae90805a7a9'),
    'Q2': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'Q3': (1436, 'e494897551717d8e5835f40c6c7ae23b8496752b908fd4678c1e45a3c1fced4a'),
    'Q4': (1442, 'eeb728afd600c716246933fcfe5df6b5d93658962c29476bbfbdab60968fae9c'),
    'Q5': (1442, '269727d46d99e851544d42011f3120dbe680be09176d97111c753f1f6eed1e12'),
    'Q6': (1440, 'c0f5daa92c33f4ccaeaaa9e2fbf690c8dba813d6857e5f34c911ad3200f9b1fd'),
    'Q7': (1442, '4371f9629fe78d8977a56b56021d8900e85d49ef9e7af6373e646185459b57e9'),
    'MD': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'MR': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
}
MARKS = ['NAME', 'GUID', 'ALTVCHID', 'ALTMSTID', 'LASTVOUCHERDATE']
COUNTERS = ['CREATED', 'ALTERED', 'DELETED', 'COMBINED', 'IGNORED', 'ERRORS', 'CANCELLED', 'EXCEPTIONS']
LOCK = '.pending'
UUID = r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}'

def enc(s): return b'\xff\xfe' + s.encode('utf-16-le')
def h(b): return hashlib.sha256(b).hexdigest()
def now(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())
def log(line):
    print(line)
    with open(P('log.txt'), 'a', encoding='utf-8') as f: f.write(line + '\n')

CTRL = re.compile(r'&#(x[0-9A-Fa-f]+|[0-9]+);')
def blank(m):
    v = m.group(1); c = int(v[1:], 16) if v[0] in 'xX' else int(v)
    return '' if c < 32 and c not in (9, 10, 13) else m.group(0)
def parse(text): return ET.fromstring(re.sub('[\x01-\x08\x0b\x0c\x0e-\x1f]', '', CTRL.sub(blank, text)))

def make():
    bad = 0
    for k in ORDER:
        b = enc(B[k]); ok = (len(b), h(b)) == SHA[k]; root = parse(B[k])
        if k in IMPORT: ok = ok and len(root.findall('BODY/IMPORTDATA/REQUESTDATA/TALLYMESSAGE')) == len(IMPORT[k][1])
        else: ok = ok and [c.findtext('TYPE') for c in root.iter('COLLECTION')] == ['Company' if k == '00' or k in MARKIDS else KIND['S' if k in QIDS else k[0]][2]]
        bad += not ok
        print(k, len(b), h(b), 'OK' if ok else 'MISMATCH')
    print('MAKE', 'OK' if not bad else 'FAILED: STOP', len(ORDER), 'bodies')
    if bad: sys.exit(1)

def result(k):
    """The saved result of k, or None if there is no complete one."""
    if not os.path.exists(P('o-%s.json' % k)): return None
    with open(P('o-%s.json' % k), encoding='utf-8') as f: return json.load(f)

def company_guid(): return (result('00') or {}).get('guid')
def mark(k):
    """The mark read at k; 0 if there is none, which no later mark can match."""
    v = ((result(k) or {}).get('marks') or {}).get('ALTMSTID') or ''; return int(v) if re.match('^[0-9]+$', v) else 0
def body(k):
    s = B[k]
    if k in MARKIDS:
        if not company_guid(): sys.exit('STOP: no company GUID from send 00')
        s = s.replace(PH, company_guid())
    elif k in QIDS: s = item(k, spans(mark('M2'), mark('M3'), mark('MC')))
    elif k[1] == '1' and k not in IMPORT: s = req(KIND[k[0]][4], KIND[k[0]][2], 'GUID', mark('M3'))
    return enc(s)

def count(path, k):
    """Reads one answer by structure. A failed or unreadable answer is never 0 rows. GUIDs go to o-<ID>.json only, never to the screen."""
    res = {'id': k, 'verdict': 'FAILED', 'rows': None, 'items': [], 'stops': [], 'notes': []}
    def stop(why): res['stops'].append(why); print('STOP:', why)
    def note(why): res['notes'].append(why); print('NOTE:', why)
    with open(path, 'rb') as f: raw = f.read()
    res['bytes'], res['sha256'] = len(raw), h(raw)
    print('FILE', os.path.basename(path), 'bytes', len(raw), 'sha256', h(raw))
    try: root = parse((raw[2:] if raw[:2] == b'\xff\xfe' else raw).decode('utf-16-le'))
    except Exception as e:
        res['verdict'] = 'UNPARSED'; stop('UNPARSED answer, never 0 rows: ' + type(e).__name__); return res
    errors = [(e.text or '').strip()[:120] for e in root.iter('LINEERROR')]
    if k in IMPORT:
        got = {c: [(e.text or '').strip() for e in root.iter(c)] for c in COUNTERS}
        want = {c: [str(len(IMPORT[k][1])) if c == 'CREATED' else '0'] for c in COUNTERS}
        print('COUNTERS', got, 'LINEERROR', errors)
        res['created'] = got['CREATED']
        if root.tag != 'RESPONSE' or got != want or errors: stop('import counters are not CREATED %s and every other 0, each once' % want['CREATED'][0])
        else: res['verdict'] = 'CREATED'
        return res
    st = (root.findtext('HEADER/STATUS') or '').strip(); cols = root.findall('BODY/DATA/COLLECTION')
    if root.tag != 'ENVELOPE' or st != '1' or errors or len(cols) != 1:
        stop('FAILED answer, never 0 rows: root %s, STATUS %r, LINEERROR %s, COLLECTIONS %d' % (root.tag, st, errors, len(cols))); return res
    rows = list(cols[0]); res['rows'] = len(rows); res['verdict'] = 'ROWS' if rows else 'EMPTY'
    print('VERDICT', res['verdict'], len(rows))
    text = lambda r, t: (r.findtext(t) or '').strip()
    if k == '00' or k in MARKIDS:
        if [r.tag for r in rows] != ['COMPANY']: stop('%s must be exactly one COMPANY row: load %s alone' % (k, COMPANY)); return res
        r = rows[0]; guid = text(r, 'GUID')
        if text(r, 'NAME') != COMPANY: stop('the loaded company is not ' + COMPANY); return res
        if k == '00':
            print('EDUMODE', text(r, 'EDUMODE'), 'SILVER', text(r, 'SILVER'), 'RELEASE', text(r, 'BRIDGERELEASE'))
            if not re.match('^' + UUID + '$', guid): stop('the company GUID is not a plain GUID')
            elif text(r, 'EDUMODE') != 'No' or text(r, 'SILVER') != 'Yes': stop('not a licensed Silver')
            else: res['guid'] = guid
            return res
        res['marks'] = now_ = {m: text(r, m) for m in MARKS}
        print('MARKS', {m: v for m, v in now_.items() if m != 'GUID'})
        if guid != company_guid(): stop('the marks are of another company')
        if not re.match('^[1-9][0-9]{0,3}$', now_['ALTMSTID']): stop('ALTMSTID %r is not a number below 10000' % now_['ALTMSTID']); return res
        top = int(now_['ALTMSTID'])
        base = now_ if k == 'M0' else (result({'MB': 'M3', 'MC': 'MB', 'MD': 'MC'}.get(k, 'M0')) or {}).get('marks')
        if base is None: stop('no earlier marks to compare with'); return res
        if any(base[m] != now_[m] for m in MARKS if m != 'ALTMSTID'): stop('a mark other than ALTMSTID moved')
        want = {'M0': MARK0, 'MA': MARK0, 'M1': MARK0 + TYPED, 'M2': mark('M1') + PROBE, 'M3': mark('M2') + BULK, 'MB': mark('M3'), 'MC': mark('MB') + ITEMS, 'MD': mark('MC'), 'MR': MARK0}[k]
        if k == 'M1' and want < top <= want + 100: note('EXPECT NOT MET: the mark is %d after %d typed creates, not %d; go on' % (top, TYPED, want))
        elif k == 'MC' and want < top <= mark('MB') + 2 * SPAN: note('EXPECT NOT MET: the mark is %d after %d item creates, not %d; the spans follow the mark; go on' % (top, ITEMS, want))
        elif top != want: stop('ALTMSTID is %d, not %d' % (top, want))
        return res
    letter, n = ('S', 'Q') if k in QIDS else (k[0], k[1]); guid = company_guid() or '?'; tag = KIND[letter][2].upper()
    for r in rows:
        a = text(r, 'ALTERID')
        res['items'].append([text(r, 'GUID').lower(), int(a) if re.match('^[0-9]+$', a) else None, r.get('NAME') or ''])
        if n in '02': print('ROW', repr(r.get('NAME')), 'ALTERID', a or 'absent')
    ids = [i[0] for i in res['items']]
    if {r.tag for r in rows} - {tag}: stop('rows that are not ' + tag)
    if any(text(r, 'BRIDGECOMPANYGUID').lower() != guid.lower() for r in rows) or any(not re.match('^' + re.escape(guid.lower()) + '-[0-9a-f]+$', i) for i in ids): stop('a row without this company\'s GUID')
    if len(set(ids)) != len(ids): (note if n == 'Q' else stop)('a GUID appears twice')
    names = {i[2]: i[1] for i in res['items']}; expect = None
    if n == 'Q':
        had = (result('S1') or {}).get('rows') or 0
        expect = len(rows) == {'Q1': had + ITEMS, 'Q2': had + ITEMS, 'Q3': had + WIDE, 'Q4': SPAN, 'Q5': ITEMS - SPAN, 'Q6': 0, 'Q7': 0}[k]
    elif n == '0':
        if set(names) & set(NEW[letter]): stop('a name this sheet creates is already in the book')
        if letter in SEEN: expect = names == SEEN[letter]
        else: expect = len(rows) == {'G': 1, 'U': 1, 'T': 0, 'K': 1}[letter]
    else:
        before = result(letter + '0') or {'items': [], 'rows': None}
        if n == '1': expect = before['rows'] is not None and len(rows) == before['rows'] + len(NEW[letter])
        else:
            made = sorted(i[2] for i in res['items'] if i[0] not in [j[0] for j in before['items']])
            census = {i[0] for i in (result(letter + '1') or {'items': []})['items']}
            kept = {i[0] for i in before['items']} <= set(ids)
            print('CENSUS ROWS', len(census), 'SAME GUIDS AS THIS READ', census == set(ids), '| CREATED ROWS', made, '| EARLIER ROWS KEPT', kept)
            expect = census == set(ids) and made == sorted(NEW[letter]) and kept
    res['expect'] = expect; print('EXPECT', 'MET' if expect else 'NOT MET')
    return res

def save(k, res):
    with open(P('o-%s.json' % k), 'w', encoding='utf-8') as f: json.dump(res, f, sort_keys=True, indent=1)

def tree(folder, name):
    """sha256 of every file under folder, sorted by relative path."""
    out = []
    for d, _, files in os.walk(folder):
        for n in files:
            p = os.path.join(d, n); s = hashlib.sha256()
            with open(p, 'rb') as f:
                for part in iter(lambda: f.read(1 << 20), b''): s.update(part)
            out.append('%s %d %s' % (s.hexdigest(), os.path.getsize(p), os.path.relpath(p, folder).replace(os.sep, '/')))
    if not out: sys.exit('STOP: no file under that folder')
    data = '\n'.join(sorted(out, key=lambda x: x.split(' ', 2)[2])) + '\n'
    with open(P('tree-%s.txt' % name), 'x', encoding='utf-8', newline='\n') as f: f.write(data)
    log('TREE %s files %d sha256 %s' % (name, len(out), h(data.encode('utf-8'))))
    if name != 'book':
        same = data == read(P('tree-book.txt')); print('SAME AS book', same)
        if not same: sys.exit('STOP: %s is not the book as it was before the creates' % name)

def read(p, code='utf-8'):
    with open(p, encoding=code, newline='' if code != 'utf-8' else None) as f: return f.read()

def gate(k):
    if k not in ORDER: sys.exit('STOP: unknown ID')
    if os.path.exists(P(LOCK)): sys.exit('STOP: %s exists; a send did not finish. Send nothing more.' % LOCK)
    if os.path.exists(P('a-%s.xml' % k)) or result(k): sys.exit('STOP: %s was sent already; never resend' % k)
    if k == 'MR':                      # after a STOP the restore is still checked
        if not os.path.exists(P('tree-restored.txt')): sys.exit('STOP: restore first (tree restored)')
        return
    for e in ORDER[:ORDER.index(k)]:
        r = result(e)
        if r is None or r['stops']: sys.exit('STOP: %s is missing or ended in a STOP; send nothing more' % e)
    if k == 'I1' and not (os.path.exists(P('tree-backup.txt')) and read(P('tree-backup.txt')) == read(P('tree-book.txt'))): sys.exit('STOP: no backup equal to the book')
    if k == 'J1' and not all(result('B-' + x) for x in KIND): sys.exit('STOP: the Bridge session past the mark is not recorded')
    if k == 'I1' and not all(result('A-' + x) for x in KIND): sys.exit('STOP: the Bridge session below the mark is not recorded')

def estimate():
    """Upper estimate of the Q2 answer: bytes per row of S2, envelope included, times the rows counted in Q1."""
    s2, q1 = result('S2'), result('Q1'); return -(-s2['bytes'] // max(1, s2['rows'])) * max(q1['rows'], s2['rows'] + ITEMS)

def send(k):
    gate(k)
    if k == 'Q2':
        size = estimate(); log('Q2 estimate %d bytes, limit %d' % (size, MOST))
        if size >= MOST: save(k, {'id': k, 'verdict': 'SKIPPED', 'rows': None, 'items': [], 'stops': [], 'notes': ['estimate %d bytes' % size]}); print('SKIPPED: not sent; go on with Q3'); return
    want = body(k); rq, ans = P('r-%s.xml' % k), P('a-%s.xml' % k)
    try: fd = os.open(P(LOCK), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
    except FileExistsError: sys.exit('STOP: another send holds ' + LOCK)
    t0 = now(); os.write(fd, ('%s %s\n' % (k, t0)).encode()); os.close(fd)
    with open(rq, 'wb') as f: f.write(want)
    p = subprocess.run(['curl.exe', '-sS', '-H', 'Content-Type: text/xml; charset=utf-16', '--data-binary', '@' + rq, '-o', ans, '-w', '%{http_code} %{time_total} %{size_download}', URL],
                       stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    out = p.stdout.decode('ascii', 'replace').split()
    log('%s start %s end %s curl %d http/seconds/bytes %s request bytes %d sha256 %s %s' % (k, t0, now(), p.returncode, ' '.join(out), len(want), h(want), ' '.join(p.stderr.decode('utf-8', 'replace').split())[:200]))
    if p.returncode or out[:1] != ['200'] or not os.path.exists(ans): sys.exit('STOP: no good answer; never 0 rows; %s is kept, so nothing more can be sent' % LOCK)
    res = count(ans, k); res['seconds'] = float(out[1]); res['request_bytes'] = len(want)
    if k in PHASE2 and res['seconds'] > SLOW: res['stops'].append('over %d seconds' % SLOW); print('STOP: over %d seconds; phase 2 ends here; go to the restore' % SLOW)
    save(k, res); os.remove(P(LOCK))
    print('GATE', 'STOP' if res['stops'] else 'PASS')
    if res['stops']: sys.exit(1)

def walk(v):
    """Every object in a saved MCP answer, also inside text content that is itself JSON."""
    if isinstance(v, str) and v[:1] in '{[':
        try: v = json.loads(v)
        except ValueError: return
    if isinstance(v, dict):
        yield v
        for x in v.values(): yield from walk(x)
    elif isinstance(v, list):
        for x in v: yield from walk(x)

def bridge(phase, letter):
    """Compares b-<phase>-<letter>.json (masters) and e-<phase>-<letter>.json (egress_log) with the kit's own reads."""
    kind = KIND[letter][0]; res = {'kind': kind, 'bad': []}; bad = res['bad'].append
    load = lambda c: json.loads(read(P('%s-%s-%s.json' % (c, phase, letter))).lstrip('\ufeff'))
    raw = result(letter + ('0' if phase == 'A' else '2')); census = result(letter + '1') if phase == 'B' else None
    if raw is None or raw['stops'] or (phase == 'B' and (census is None or census['stops'])): sys.exit('STOP: the raw reads of this kind are not complete')
    objs = list(walk(load('b')))
    ans = [o for o in objs if o.get('kind') == kind and isinstance(o.get('masters'), list) and 'total' in o]
    codes = sorted({json.dumps({x: o['error'].get(x) for x in ('code', 'cause') if o['error'].get(x)}) for o in objs if isinstance(o.get('error'), dict)})
    if codes or not ans:
        res['answer'] = 'REFUSED %s' % codes if codes else 'NO MASTERS ANSWER'; bad('no list came back (never 0 rows)')
    else:
        a = ans[0]; ids = [(m.get('guid') or '').lower() for m in a['masters']]
        res.update(answer=a.get('state'), total=a['total'], rows=len(ids), raw=raw['rows'], counted=census and census['rows'])
        res['same_guids'] = sorted(ids) == sorted(i[0] for i in raw['items'])
        if a.get('state') != 'observed' or a.get('next_offset') is not None or a.get('offset'): bad('not one whole observed page')
        if a.get('first_pair_differed'): bad('the first pair of reads differed; the read was repeated')
        if not (a['total'] == len(ids) == raw['rows']) or not res['same_guids']: bad('rows differ from the raw read')
        if census and census['rows'] != a['total']: bad('rows differ from the raw census')
    rec = [o for o in walk(load('e')) if o.get('tool') == 'masters' and o.get('record_type') == 'response_prepared']
    if not rec or not isinstance(rec[0].get('request_trail'), dict): bad('no trail of this call')
    else:
        t = rec[0]['request_trail']; sizes = [s.get('request_bytes') for s in t['last']]
        whole = len(enc(B[letter + '0'])); cen = len(enc(B[letter + '1']))
        off = next((d for d in (0, -2) if sizes.count(whole + d)), None)      # -2: the trail leaves out the byte-order mark
        res.update(sent=t['sent'], failed=t['failed'], omitted=t['omitted'], held_ms=sum(s.get('held_ms') or 0 for s in t['last']), sizes=sizes, bom=off)
        seq = [] if off is None else ['count' if s == cen + off else 'read' for s in sizes if s in (cen + off, whole + off)]
        res['order'] = seq
        if seq != (['count'] if phase == 'B' else []) + ['read', 'read']: bad('the sends of this kind are %s' % seq)
        if t['failed'] or t['omitted']: bad('failed or omitted sends')
        if phase == 'B':
            was = result('A-' + letter) or {}
            if was.get('bom') != off or was.get('sent') is None or t['sent'] != was['sent'] + 1: bad('sent %s; below the mark it was %s' % (t['sent'], was.get('sent')))
    for x in sorted(res): print(x, res[x])
    print('EXPECT', 'NOT MET' if res['bad'] else 'MET')
    save('%s-%s' % (phase, letter), res)

def table():
    """One line per kind for the report. No GUID in it."""
    print('kind | below: total raw sent held_ms | past: census raw_whole total same_guids sent held_ms order | EXPECT')
    for x in KIND:
        a, b, c, w = [result(k) or {} for k in ('A-' + x, 'B-' + x, x + '1', x + '2')]
        ok = a and b and not a['bad'] and not b['bad'] and c.get('expect') and w.get('expect')
        print(KIND[x][0], '|', a.get('total'), a.get('raw'), a.get('sent'), a.get('held_ms'), '|', c.get('rows'), w.get('rows'), b.get('total'), b.get('same_guids'), b.get('sent'), b.get('held_ms'), b.get('order'),
              '|', 'MET' if ok else 'NOT MET %s' % ((a.get('bad') or []) + (b.get('bad') or [] if b else ['not run'])))
    for k in ORDER:
        r = result(k) or {}; print(k, r.get('verdict'), 'rows', r.get('rows'), 'seconds', r.get('seconds'), 'request', r.get('request_bytes'), 'answer', r.get('bytes'), r.get('sha256'), 'mark', (r.get('marks') or {}).get('ALTMSTID'), r.get('stops'), r.get('notes'), 'EXPECT ' + {True: 'MET', False: 'NOT MET'}[r['expect']] if r.get('expect') is not None else '')

ROW = re.compile('<STOCKITEM NAME=.*?</STOCKITEM>', re.S)
def rows_of(k):
    """[(guid, alterid or None, the row's exact text)] of a saved stock-item answer, or None if it is not there to check."""
    res = result(k)
    if not res or res['verdict'] not in ('ROWS', 'EMPTY'): return None
    with open(P('a-%s.xml' % k), 'rb') as f: raw = f.read()
    if h(raw) != res['sha256']: sys.exit('STOP: a-%s.xml is not the file that was counted' % k)
    found = ROW.findall(raw.decode('utf-16-le'))
    if len(found) != len(res['items']): sys.exit('STOP: %s: %d rows cut from the text, %d counted' % (k, len(found), len(res['items'])))
    return [(i[0], i[1], t) for i, t in zip(res['items'], found)]

def phase2():
    """The checks of phase 2, from the saved answers only. NOT RUN is never MET. No GUID in the output."""
    A = {k: rows_of(k) for k in ['S1'] + QIDS}; bounds = spans(mark('M2'), mark('M3'), mark('MC')); out = []
    ids = lambda *ks: [r[0] for k in ks for r in A[k]]
    def check(name, needs, test):
        lost = [k for k in needs if A[k] is None]
        ok, more = (None, 'no answer for %s' % ' '.join(lost)) if lost else test()
        verdict = 'NOT RUN' if ok is None else 'MET' if ok else 'NOT MET'; out.append([name, verdict, more]); print(verdict, '|', name, '|', more)
    def same(got, want): return bool(want) and sorted(got) == sorted(want), 'rows %d and %d, only in the first %d, only in the second %d' % (len(got), len(want), len(set(got) - set(want)), len(set(want) - set(got)))
    def once():
        n = len(ids('Q4', 'Q5')); d = n - len(set(ids('Q4', 'Q5'))); return n > 0 and d == 0, 'rows %d, repeated %d' % (n, d)
    def inside(k):
        off = [r for r in A[k] if r[1] is None or not bounds[k][0] < r[1] <= bounds[k][1]]; return bool(A[k]) and not off, 'span (%d, %d], rows %d, outside or without ALTERID %d' % (bounds[k] + (len(A[k]), len(off)))
    def bytes_same(k):
        full = {r[0]: r[2] for r in A['Q2']}; off = [r for r in A[k] if full.get(r[0]) != r[2]]; return bool(A[k]) and not off, 'rows %d, different or not in the list %d' % (len(A[k]), len(off))
    def empty(k):
        text = re.sub(UUID, '<GUID>', read(P('a-%s.xml' % k), 'utf-16-le')); r = result(k)
        return not A[k], 'rows %d, bytes %d, sha256 %s, DATA %r' % (len(A[k]), r['bytes'], r['sha256'], text[text.find('<DATA>'):][:300])
    def alike():
        a, b = result('Q6'), result('Q7'); return a['sha256'] == b['sha256'], 'DIFFER' if a['sha256'] != b['sha256'] else 'byte-identical'
    check('census Q1 = full list Q2, by GUID', ['Q1', 'Q2'], lambda: same(ids('Q1'), ids('Q2')))
    check('spans Q4 and Q5 = census of the same range (Q1 less S1), by GUID', ['S1', 'Q1', 'Q4', 'Q5'], lambda: same(sorted(set(ids('Q4', 'Q5'))), [i for i in ids('Q1') if i not in set(ids('S1'))]))
    check('no GUID twice in Q4 and Q5', ['Q4', 'Q5'], once)
    for k in ('Q3', 'Q4', 'Q5'): check('every ALTERID of %s is inside its span' % k, [k], lambda: inside(k))
    for k in ('Q3', 'Q4', 'Q5'): check('every row of %s is byte-identical to its row in Q2' % k, ['Q2', k], lambda: bytes_same(k))
    check('wide span Q3 holds 1 to %d rows' % SPAN, ['Q3'], lambda: (1 <= len(A['Q3']) <= SPAN, 'rows %d' % len(A['Q3'])))
    check('wide span Q3 = the rows of Q2 in its range, by GUID', ['Q2', 'Q3'], lambda: same(ids('Q3'), [r[0] for r in A['Q2'] if r[1] is not None and bounds['Q3'][0] < r[1] <= bounds['Q3'][1]]))
    check('Q6, inside the mark, holds no row', ['Q6'], lambda: empty('Q6'))
    check('Q7, above the mark, holds no row', ['Q7'], lambda: empty('Q7'))
    check('Q6 and Q7 answers are the same bytes', ['Q6', 'Q7'], alike)
    print('PHASE 2', ' '.join('%s %d' % (v, sum(o[1] == v for o in out)) for v in ('MET', 'NOT MET', 'NOT RUN')), 'of', len(out)); save('phase2', {'checks': out, 'stops': []})

if __name__ == '__main__':
    sys.stdout.reconfigure(errors='backslashreplace')
    a = sys.argv[1:]
    if a == ['make']: make()
    elif a[:1] == ['send'] and len(a) == 2: send(a[1])
    elif a[:1] == ['count'] and len(a) == 3 and a[2] in ORDER: sys.exit(1 if count(a[1], a[2])['stops'] else 0)
    elif a[:1] == ['tree'] and len(a) == 3 and a[2] in ('book', 'backup', 'backup2', 'restored'): tree(a[1], a[2])
    elif a[:1] == ['bridge'] and len(a) == 3 and a[1] in ('A', 'B') and a[2] in KIND: bridge(a[1], a[2])
    elif a == ['table']: table()
    elif a == ['phase2']: phase2()
    else: sys.exit(__doc__)
