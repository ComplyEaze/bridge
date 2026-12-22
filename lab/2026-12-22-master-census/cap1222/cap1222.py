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
