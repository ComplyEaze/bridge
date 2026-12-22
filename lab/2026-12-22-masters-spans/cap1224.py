"""cap1224: masters read in AlterID spans, the two refusals, and the payroll mark. Python 3.7+, stdlib only, run with: python -I cap1224.py <command>
make | selftest | check | send <ID> | count <file> <ID> | tree <folder> <book|backup|backup2|restored> | bridge <Q1|Q2|Q3|Q4|Q5|N5> <seconds of the first masters call> | table"""
import contextlib, csv, hashlib, io, json, os, re, shutil, subprocess, sys, tempfile, time
import xml.etree.ElementTree as ET

BUILD = '16668342ac977d93c6f408eca723a64f59522eef'   # the commit bridge_mcp.exe is built from
HERE = os.path.dirname(os.path.abspath(__file__))
def P(n): return os.path.join(HERE, n)
URL, PORT = 'http://127.0.0.1:9001', '9001'
COMPANY, COSTKEY = 'BRIDGE FEATURES LAB', 'BRIDGE COST KEY LAB'   # COSTKEY is read only, and only in the held step
PH = 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'
MARK0, SLOW = 218, 60        # the book's mark on 22 Dec 2026 (cap1223); seconds
SLICE, SPAN, BUDGET = 4000, 489, 16000000   # the product's count slice, rows in one span, bytes in one answer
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

def req(name, typ, fetch, through=None, low=0, company=COMPANY):
    """The product's masters read (native_masters.rs); with `through`, its span filter (low, through] (ledger_census.rs). Both ran live in cap1223."""
    return ('<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>' + name + '</ID></HEADER><BODY><DESC>'
            '<STATICVARIABLES><SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT><SVCURRENTCOMPANY>' + company + '</SVCURRENTCOMPANY></STATICVARIABLES><TDL><TDLMESSAGE>'
            + ('<SYSTEM TYPE="Formulae" NAME="BridgeSpan">$AlterID &gt; %d AND $AlterID &lt;= %d</SYSTEM>' % (low, through) if through else '')
            + '<COLLECTION NAME="' + name + '" ISMODIFY="No"><TYPE>' + typ + '</TYPE><FETCH>' + fetch + '</FETCH>'
            '<COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE>' + ('<FILTERS>BridgeSpan</FILTERS>' if through else '')
            + '</COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>')

# letter: (MCP kind, whole-read collection, TYPE, the product's FETCH, count collection, bytes assumed for the worst row)
KIND = {
    'T': ('stock_groups', 'Bridge Master Stock Groups', 'StockGroup', 'NAME, PARENT, GUID, MASTERID, ALTERID', 'BridgeStockGroupCensus', 13788),
    'S': ('stock_items', 'Bridge Master Stock Items', 'StockItem', 'NAME, PARENT, GUID, MASTERID, ALTERID, HSNDETAILS.LIST, GSTDETAILS.LIST', 'BridgeStockItemCensus', 32688),
    'C': ('cost_centres', 'Bridge Master Cost Centres', 'CostCentre', 'NAME, PARENT, CATEGORY, GUID, MASTERID, ALTERID, FORPAYROLL', 'BridgeCostCentreCensus', 15524),
}
def limit(letter): return BUDGET // KIND[letter][5]
SEEN = {'C': {'BFL STAFF': 214, 'BFL EMPLOYEE ONE': 215}, 'S': {'BFL COMPONENT': 211, 'BFL FINISHED': 213}, 'T': {}}   # cap1223, 22 Dec 2026
FIELDS = {   # tag and the fields after NAME; all three were accepted in cap1223
    'T': ('STOCKGROUP', ''),
    'S': ('STOCKITEM', '<BASEUNITS>Nos</BASEUNITS>'),
    'L': ('LEDGER', '<PARENT>Sundry Creditors</PARENT><ISBILLWISEON>No</ISBILLWISEON>'),
}
def imp(letter, names):
    tag, rest = FIELDS[letter]
    return ('<?xml version="1.0" encoding="UTF-8"?><ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA><REQUESTDESC><REPORTNAME>All Masters</REPORTNAME>'
            '<STATICVARIABLES><SVCURRENTCOMPANY>' + COMPANY + '</SVCURRENTCOMPANY></STATICVARIABLES></REQUESTDESC><REQUESTDATA>'
            + ''.join('<TALLYMESSAGE><%s NAME="%s" ACTION="Create"><NAME>%s</NAME>%s</%s></TALLYMESSAGE>' % (tag, n, n, rest, tag) for n in names)
            + '</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>')
def names(letter, a, b): return ['CAP1224 %s%04d' % (letter, i) for i in range(a, b + 1)]
IMPORT = {'J1': ('S', names('S', 1, 650)), 'J2': ('L', names('L', 1, 1064)), 'J3': ('L', names('L', 1065, 2128)),
          'J4': ('T', names('G', 1, 600)), 'J5': ('T', names('G', 601, 1161)), 'J6': ('S', names('S', 651, 660))}
for x, (letter, made) in IMPORT.items(): B[x] = imp(letter, made)
# the mark each marks read must show: one step per master created (measured in cap1223)
WANT = {'M0': MARK0, 'MA': MARK0}
for i in range(1, 7): WANT['M%d' % i] = (WANT['M%d' % (i - 1)] if i > 1 else MARK0) + len(IMPORT['J%d' % i][1])
WANT.update(MB=WANT['M6'], MR=MARK0)
LISTS = {'S1': 'S', 'T2': 'T', 'S6': 'S', 'C6': 'C', 'NC': 'C'}   # raw whole-list reads
for x, letter in LISTS.items(): B[x] = req(*KIND[letter][1:4], company=COSTKEY if x == 'NC' else COMPANY)
for x in WANT: B[x] = B['M0']
B['N0'] = B['00']; B['NM'] = B['M0'].replace(COMPANY, COSTKEY)
ORDER = ['00', 'M0', 'MA', 'J1', 'M1', 'S1', 'J2', 'M2', 'T2', 'J3', 'M3', 'J4', 'M4', 'J5', 'M5', 'J6', 'M6', 'S6', 'C6', 'MB', 'MR']
HELD = ['N0', 'NM', 'NC']   # only on the coordinator's written yes, after MR
MARKIDS = list(WANT) + ['NM']
def made_rows(k):
    """{name: ALTERID} that the raw list k should hold, from the creates before it."""
    want = dict(SEEN[LISTS[k]]); at = MARK0
    for x in ORDER[:ORDER.index(k)]:
        if x in IMPORT:
            if IMPORT[x][0] == LISTS[k]: want.update((n, at + i + 1) for i, n in enumerate(IMPORT[x][1]))
            at += len(IMPORT[x][1])
    return want

# question: letter of the kind, marks read before it, raw list it is compared with, what Bridge should do, its sends, sends left out of the trail
ASK = {
    'Q1': ('S', 'M1', 'S1', 'spans', 31, 0),
    'Q4': ('T', 'M2', 'T2', 'empty', 16, 0),
    'Q2': ('S', 'M6', 'S6', 'spans', 64, 32),
    'Q3': ('T', 'M6', None, 'large', 17, 0),
    'Q5': ('C', 'M6', 'C6', 'whole', 24, 0),
    'N5': ('C', 'NM', 'NC', 'whole', None, 0),   # its sends follow from a mark that is not known before the run
}
BEFORE = {'J2': ['Q1'], 'J3': ['Q4'], 'MB': ['Q2', 'Q3', 'Q5']}   # Bridge results a send needs
SHA = {
    '00': (2524, '9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8'),
    'M0': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'MA': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'J1': (183972, 'a4e6e109ce52d0d0ce3214110f19019978b6aed5da638010fdcc5085fdd47857'),
    'M1': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'S1': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'J2': (368816, '61af513a43b49bebbb1af06e9c905699b15945ec424f8246db46cecca37d76ed'),
    'M2': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'T2': (1136, 'cf96accd2d47ae7c9ff1315479e9a6eaf8d3b23aa85b617f57b7ed959c5403e1'),
    'J3': (368816, '49f79425245ba38dfd8db78614fff6e1159ca502ee7e2f008e0ecc3b16f8c01b'),
    'M3': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'J4': (141072, '3a593bbca3d8f6e87e61c6055243336804b8908dfa8de2ac19c066aa004796e0'),
    'M4': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'J5': (131946, 'df168415a18ef3a2d00eeaa9112c06c1ed01a4dff37e4fac02747f7c0dfd9c83'),
    'M5': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'J6': (3492, 'c3848e65e4f22525ca516083a9ee37234e62816e310d3d597357d4d077d905be'),
    'M6': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'S6': (1198, '304b26c9819d64da8cf8ec8707dbae9da2ec23f16f36d068a823410bdb6085e1'),
    'C6': (1180, '67627fe82fee3bb44707ecf10495134f0d29b6b969510a7440313ae4dcbdd0ce'),
    'MB': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'MR': (1894, '6cd1913caf4597519b95e91260d20e2540a43bd032c3e51bd69401e6997e6736'),
    'N0': (2524, '9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8'),
    'NM': (1894, '12f26dfb43840d4f92f87a253ca51e9d22d88430ebd0a7eea9148e142fe2abf5'),
    'NC': (1180, 'bbf6830196638430b7ba9a0194a73fa8397f4452e9b25e613e38d280a5dcf533'),
}
FIXTURE = {'C6': '67627fe82fee3bb44707ecf10495134f0d29b6b969510a7440313ae4dcbdd0ce', 'NC': 'bbf6830196638430b7ba9a0194a73fa8397f4452e9b25e613e38d280a5dcf533'}   # the repository's captured FORPAYROLL requests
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
    for k in ORDER + HELD:
        b = enc(B[k]); ok = (len(b), h(b)) == SHA.get(k); root = parse(B[k])
        if k in IMPORT: ok = ok and len(root.findall('BODY/IMPORTDATA/REQUESTDATA/TALLYMESSAGE')) == len(IMPORT[k][1])
        else: ok = ok and [c.findtext('TYPE') for c in root.iter('COLLECTION')] == [KIND[LISTS[k]][2] if k in LISTS else 'Company']
        ok = ok and FIXTURE.get(k, h(b)) == h(b)
        bad += not ok
        print(k, len(b), h(b), 'OK' if ok else 'MISMATCH')
    print('BUILD', BUILD, 'OK' if built() else 'NOT FILLED IN: no send will start')
    print('MAKE', 'OK' if not bad else 'FAILED: STOP', len(ORDER), 'bodies and', len(HELD), 'held')
    if bad: sys.exit(1)
def built(): return bool(re.match('^[0-9a-f]{40}$', BUILD))

def result(k):
    """The saved result of k, or None if there is no complete one."""
    if not os.path.exists(P('o-%s.json' % k)): return None
    with open(P('o-%s.json' % k), encoding='utf-8') as f: return json.load(f)
def save(k, res):
    with open(P('o-%s.json' % k), 'w', encoding='utf-8') as f: json.dump(res, f, sort_keys=True, indent=1)

def book(k): return (COSTKEY, 'N0') if k[0] == 'N' else (COMPANY, '00')
def company_guid(k): return (result(book(k)[1]) or {}).get('guid')
def mark(k):
    """The mark read at k; 0 if there is none."""
    v = ((result(k) or {}).get('marks') or {}).get('ALTMSTID') or ''; return int(v) if re.match('^[0-9]+$', v) else 0
def body(k):
    s = B[k]
    if k in MARKIDS:
        if not company_guid(k): sys.exit('STOP: no company GUID from send ' + book(k)[1])
        s = s.replace(PH, company_guid(k))
    return enc(s)

def count(path, k):
    """Reads one answer by structure. A failed or unreadable answer is never 0 rows. GUIDs go to o-<ID>.json only, never to the screen."""
    res = {'id': k, 'verdict': 'FAILED', 'rows': None, 'items': [], 'stops': []}
    def stop(why): res['stops'].append(why); print('STOP:', why)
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
        print('COUNTERS', got, 'LINEERROR', errors); res['created'] = got['CREATED']
        if root.tag != 'RESPONSE' or got != want or errors: stop('import counters are not CREATED %s and every other 0, each once' % want['CREATED'][0])
        else: res['verdict'] = 'CREATED'
        return res
    st = (root.findtext('HEADER/STATUS') or '').strip(); cols = root.findall('BODY/DATA/COLLECTION')
    if root.tag != 'ENVELOPE' or st != '1' or errors or len(cols) != 1:
        stop('FAILED answer, never 0 rows: root %s, STATUS %r, LINEERROR %s, COLLECTIONS %d' % (root.tag, st, errors, len(cols))); return res
    rows = list(cols[0]); res['rows'] = len(rows); res['verdict'] = 'ROWS' if rows else 'EMPTY'
    print('VERDICT', res['verdict'], len(rows))
    text = lambda r, t: (r.findtext(t) or '').strip()
    if k not in LISTS:
        name = book(k)[0]
        if [r.tag for r in rows] != ['COMPANY']: stop('%s must be exactly one COMPANY row: load %s alone' % (k, name)); return res
        r = rows[0]; guid = text(r, 'GUID')
        if text(r, 'NAME') != name: stop('the loaded company is not ' + name); return res
        if k in ('00', 'N0'):
            print('EDUMODE', text(r, 'EDUMODE'), 'SILVER', text(r, 'SILVER'), 'RELEASE', text(r, 'BRIDGERELEASE'))
            if not re.match('^' + UUID + '$', guid): stop('the company GUID is not a plain GUID')
            elif text(r, 'EDUMODE') != 'No' or text(r, 'SILVER') != 'Yes': stop('not a licensed Silver')
            else: res['guid'] = guid
            return res
        res['marks'] = seen = {m: text(r, m) for m in MARKS}
        print('MARKS', {m: v for m, v in seen.items() if m != 'GUID'})
        if guid != company_guid(k): stop('the marks are of another company')
        if not re.match('^[1-9][0-9]{0,5}$', seen['ALTMSTID']): stop('ALTMSTID %r is not a number below 1000000' % seen['ALTMSTID']); return res
        if k == 'NM': return res
        base = seen if k == 'M0' else (result('M0') or {}).get('marks')
        if base is None: stop('no earlier marks to compare with'); return res
        if any(base[m] != seen[m] for m in MARKS if m != 'ALTMSTID'): stop('a mark other than ALTMSTID moved')
        if int(seen['ALTMSTID']) != WANT[k]: stop('ALTMSTID is %s, not %d' % (seen['ALTMSTID'], WANT[k]))
        return res
    letter = LISTS[k]; guid = (company_guid(k) or '?').lower()
    for r in rows:
        a = text(r, 'ALTERID')
        res['items'].append([text(r, 'GUID').lower(), int(a) if re.match('^[0-9]+$', a) else None, r.get('NAME') or '', None if r.find('FORPAYROLL') is None else text(r, 'FORPAYROLL')])
    ids = [i[0] for i in res['items']]
    if {r.tag for r in rows} - {KIND[letter][2].upper()}: stop('rows that are not ' + KIND[letter][2].upper())
    if any(text(r, 'BRIDGECOMPANYGUID').lower() != guid for r in rows) or any(not re.match('^' + re.escape(guid) + '-[0-9a-f]+$', i) for i in ids): stop('a row without this company\'s GUID')
    if len(set(ids)) != len(ids): stop('a GUID appears twice')
    if letter == 'C': print('FORPAYROLL', sorted(str(i[3]) for i in res['items']))
    if k == 'NC': res['expect'] = len(rows) == 4 and all(i[3] == 'No' for i in res['items'])
    else: res['expect'] = {i[2]: i[1] for i in res['items']} == made_rows(k) and len(rows) == len(made_rows(k)) and (letter != 'C' or all(i[3] == 'Yes' for i in res['items']))
    print('EXPECT', 'MET' if res['expect'] else 'NOT MET')
    return res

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

def quiet(net, tasks, pid=None):
    """Reads `netstat -ano` and `tasklist /FO CSV /NH`. Returns (reasons not to send, the PID that listens on the port). Fails closed."""
    bad, listen = [], set()
    for f in (line.split() for line in net.splitlines()):
        if len(f) == 5 and f[0].upper() == 'TCP':
            if f[1].endswith(':' + PORT) and f[3] == 'LISTENING': listen.add(f[4])
            elif (f[1].endswith(':' + PORT) or f[2].endswith(':' + PORT)) and f[3] in ('ESTABLISHED', 'SYN_SENT', 'SYN_RECEIVED'): bad.append('a connection on port %s is %s' % (PORT, f[3]))
    procs = [(r[0].lower(), r[1]) for r in csv.reader(tasks.splitlines()) if len(r) >= 2]
    if len(listen) != 1: bad.append('%d programs listen on port %s, not 1' % (len(listen), PORT))
    elif (('tally.exe', next(iter(listen))) not in procs): bad.append('the program that listens on port %s is not tally.exe' % PORT)
    elif pid and listen != {pid}: bad.append('tally.exe is not the process of send 00: Tally was restarted')
    if any(n == 'bridge_mcp.exe' for n, _ in procs): bad.append('bridge_mcp.exe is running')
    return bad, next(iter(listen)) if len(listen) == 1 else None

def precheck(when, k):
    out = []
    for cmd in (['netstat', '-ano'], ['tasklist', '/FO', 'CSV', '/NH']):
        p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE); out.append(p.stdout.decode('ascii', 'replace') if p.returncode == 0 else '')
    bad, pid = quiet(out[0], out[1], None if k in ('00', 'MR') + tuple(HELD) else (result('00') or {}).get('pid'))
    log('%s %s %s %s' % (when, k, now(), 'PASS' if not bad else 'STOP: ' + '; '.join(bad))); return bad, pid

def gate(k):
    if k not in ORDER + HELD: sys.exit('STOP: unknown ID')
    if not built(): sys.exit('STOP: the build commit is not filled in')
    if os.path.exists(P(LOCK)): sys.exit('STOP: %s exists; a send did not finish. Send nothing more.' % LOCK)
    if os.path.exists(P('a-%s.xml' % k)) or result(k): sys.exit('STOP: %s was sent already; never resend' % k)
    if k == 'MR':                      # after a STOP the restore is still checked
        if not os.path.exists(P('tree-restored.txt')) or read(P('tree-restored.txt')) != read(P('tree-book.txt')): sys.exit('STOP: restore first (tree restored)')
        return
    for e in ['MR'] + HELD[:HELD.index(k)] if k in HELD else ORDER[:ORDER.index(k)]:
        r = result(e)
        if r is None or r['stops']: sys.exit('STOP: %s is missing or ended in a STOP; send nothing more' % e)
    if k == 'J1' and not (os.path.exists(P('tree-backup.txt')) and read(P('tree-backup.txt')) == read(P('tree-book.txt'))): sys.exit('STOP: no backup equal to the book')
    for q in BEFORE.get(k, []):
        if not result(q): sys.exit('STOP: the Bridge result %s is not recorded' % q)

def send(k):
    gate(k)
    bad, pid = precheck('precheck', k)
    if bad: sys.exit('STOP: not sent')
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
    res = count(ans, k); res['seconds'] = float(out[1]); res['request_bytes'] = len(want); res['pid'] = pid
    if res['seconds'] > SLOW: res['stops'].append('over %d seconds' % SLOW); print('STOP: over %d seconds' % SLOW)
    after = precheck('after-send', k)[0]
    if after: res['stops'] += after; print('STOP:', '; '.join(after))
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

def plan(q):
    """The sends Bridge's code should make for q, in order: (label, bytes), bytes None where this sheet does not check the size.
    Before the first count: 11 sends. After the last list: 7. After a refusal: 4. A list is sent twice, a status after each. A count is sent once."""
    letter, at, raw, what, _, _ = ASK[q]; kind = KIND[letter]; m = mark(at); co = book(at)[0]
    size = lambda *a: len(enc(req(*a, company=co)))
    twice = lambda label, n: [(label, n), ('status', None)] * 2
    out = [('opening', None)] * 11; slices = [(low, min(low + SLICE, m)) for low in range(0, m, SLICE)]
    if m > limit(letter): out += [('count (%d,%d]' % s, size(kind[4], kind[2], 'GUID', s[1], s[0])) for s in slices]
    if what in ('empty', 'large'): return out + [('closing', None)] * 4
    if what == 'whole': return out + twice('list', size(*kind[1:4])) + [('closing', None)] * 7
    out += twice('company item count', None)
    for low, high in slices:          # a slice over 489 rows is cut into 489-wide spans, any other with rows is one span; two small neighbours would be joined, which these books do not have
        n = sum(low < (i[1] or 0) <= high for i in result(raw)['items'])
        cuts = [(a, min(a + SPAN, high)) for a in range(low, high, SPAN)] if n > SPAN else [(low, high)] if n else []
        for a, b in cuts: out += twice('span (%d,%d]' % (a, b), size(*kind[1:4], b, a))
    return out + [('closing', None)] * 7

def trail_check(t, want):
    """Compares a request trail with plan(). Returns (what differs, the sends as text)."""
    bad, last, seen = [], t.get('last') or [], []
    if t.get('sent') != len(want): bad.append('sent %s, not %d' % (t.get('sent'), len(want)))
    if t.get('failed') != 0: bad.append('failed %s' % t.get('failed'))
    if t.get('omitted') != len(want) - len(last) or len(last) != min(32, len(want)): bad.append('the trail holds %d and leaves out %s' % (len(last), t.get('omitted')))
    known = {n for _, n in want if n} | {len(enc(req(*k[1:4]))) for k in KIND.values()}; pair = set()
    for (label, n), s in zip(want[len(want) - len(last):], last):
        got = s.get('request_bytes'); seen.append('%s:%s' % (label, got if got is not None else s.get('kind')))
        if s.get('outcome') != 'answered': bad.append('%s was not answered' % label)
        if label == 'status':
            if s.get('kind') != 'status': bad.append('a status check is missing')
        elif n is not None:
            if s.get('kind') != 'post' or got != n: bad.append('%s is %s, not %d bytes' % (label, got if got is not None else s.get('kind'), n))
        elif got in known: bad.append('a count or list of %d bytes at %s' % (got, label))
        elif label.startswith('company'):
            if s.get('kind') != 'post': bad.append('the company item count is missing')
            pair.add(got)
    if len(pair) > 1: bad.append('the two company item counts differ')
    return bad, seen

def bridge(q, seconds):
    """Compares b-<q>-1.json, b-<q>-2.json ... (masters, one file per page) e-<q>.json (egress_log right after page 1) and f-<q>.json (egress_log after the last page) with plan() and the raw reads."""
    letter, at, rawid, what, sends, left = ASK[q]; kind = KIND[letter][0]; checks = []; res = {'id': q, 'kind': kind, 'seconds': seconds, 'checks': checks}
    def check(name, ok, more=''):
        v = 'NOT RUN' if ok is None else 'MET' if ok else 'NOT MET'; checks.append([name, v, str(more)]); print(v, '|', q, name, '|', more)
    raw = result(rawid) if rawid else None
    if result(q): sys.exit('STOP: %s is recorded already' % q)
    if not mark(at) or (rawid and (raw is None or raw['stops'])): sys.exit('STOP: the raw reads before %s are not complete' % q)
    def load(name):
        try: return json.loads(read(P(name)).lstrip('\ufeff'))
        except ValueError: return None
    pages = []
    while os.path.exists(P('b-%s-%d.json' % (q, len(pages) + 1))): pages.append(list(walk(load('b-%s-%d.json' % (q, len(pages) + 1)))))
    if not pages or not os.path.exists(P('e-%s.json' % q)): sys.exit('STOP: b-%s-1.json or e-%s.json is not here' % (q, q))
    errors = [o['error'] for p in pages for o in p if isinstance(o.get('error'), dict)]
    ans = [next((o for o in p if o.get('kind') == kind and isinstance(o.get('masters'), list) and 'total' in o), None) for p in pages]
    if what in ('empty', 'large'):
        code = {'empty': 'masters_census_refused', 'large': 'masters_too_large'}[what]; e = errors[0] if errors else {}; size = e.get('size') or {}
        if what == 'empty': check('the raw list holds no row', True if raw['rows'] == 0 else None, 'rows %s' % raw['rows'])
        check('refused with ' + code, e.get('code') == code and not any(ans), 'code %s' % e.get('code'))
        if what == 'empty':
            check('cause stock_group_span_census_empty', e.get('cause') == 'stock_group_span_census_empty', 'cause %s' % e.get('cause'))
            check('no size field', bool(e) and not size, 'size %s' % size)
        else:
            n = sum(len(v[1]) for v in IMPORT.values() if v[0] == letter)
            for f, v in (('master_alter_id', mark(at)), ('counted_items', n), ('limit_items', limit(letter)), ('limit_master_alter_id', limit(letter)), ('limit_bytes', BUDGET), ('estimated_bytes', n * KIND[letter][5])):
                check('size.%s is %d' % (f, v), size.get(f) == v and not isinstance(size.get(f), bool), size.get(f))
    else:
        good = not errors and all(ans); why = 'refused %s' % [(e.get('code'), e.get('cause')) for e in errors] if errors else 'a page is not a masters answer' if not good else '%d pages' % len(ans)
        check('every page is an observed answer', good and all(a.get('state') == 'observed' for a in ans), why)
        rows = [m for a in ans if a for m in a['masters']]; ids = [(m.get('guid') or '').lower() for m in rows]; rawids = [i[0] for i in raw['items']]
        res.update(pages=len(ans), page_rows=[len(a['masters']) if a else None for a in ans], rows=len(ids), raw=raw['rows'])
        check('the pages follow each other to the end', good and [a.get('offset') for a in ans] == [0] + [a.get('next_offset') for a in ans[:-1]] and ans[-1].get('next_offset') is None, [a and a.get('next_offset') for a in ans])
        snaps = [(a or {}).get('snapshot') or {} for a in ans]
        check('one snapshot, read at the mark of %s' % at, good and len({s.get('id') for s in snaps}) == 1 and all(s.get('id') and s.get('master_alter_id') == mark(at) for s in snaps), [s.get('master_alter_id') for s in snaps])
        check('total = rows returned = raw rows', good and {a['total'] for a in ans} == {len(ids)} == {raw['rows']}, 'total %s, rows %d, raw %d' % (sorted({a['total'] for a in ans if a}), len(ids), raw['rows']))
        check('no GUID twice', good and bool(ids) and len(set(ids)) == len(ids), 'repeated %d' % (len(ids) - len(set(ids))))
        check('the GUIDs of the raw list', good and bool(ids) and set(ids) == set(rawids), 'only in Bridge %d, only in the raw list %d' % (len(set(ids) - set(rawids)), len(set(rawids) - set(ids))))
        check('the first pair of reads agreed', good and not any(a.get('first_pair_differed') for a in ans))
        if letter == 'C':
            want = {i[0]: {'Yes': 'yes', 'No': 'no', None: 'not_stated'}.get(i[3], '?') for i in raw['items']}; got = {(m.get('guid') or '').lower(): m.get('for_payroll') for m in rows}
            check('for_payroll of every row = raw FORPAYROLL of its GUID', bool(got) and got == want, 'Bridge %s, raw %s' % (sorted(map(str, got.values())), sorted(want.values())))
            for v in ('yes', 'no'):        # a value the raw list does not hold is not tested here
                there = [g for g in want if want[g] == v]; check('a %s row was compared' % v, all(got.get(g) == v for g in there) if there else None, 'raw rows %d' % len(there))
    rec = [o for o in walk(load('e-%s.json' % q)) if o.get('tool') == 'masters' and o.get('record_type') == 'response_prepared' and isinstance(o.get('request_trail'), dict)]
    want = plan(q); t = rec[0]['request_trail'] if rec else {}
    if sends: check('the plan is the one in the sheet', len(want) == sends, 'sends %d, sheet %d' % (len(want), sends))
    if rec and pages and what == 'spans' and t.get('sent') == 10: check('Bridge\'s own record of the first call', None, 'the newest record is a later page: egress_log was not called right after page 1')
    else:
        bad, seen = trail_check(t, want) if rec else (['no trail of this call'], [])
        check('Bridge\'s own record: %d sends, in the planned order' % len(want), not bad, '; '.join(bad))
        res.update(sent=t.get('sent'), omitted=t.get('omitted'), trail=seen, held_ms=sum(s.get('held_ms') or 0 for s in t.get('last') or [])); print('TRAIL', ' '.join(seen))
    if what == 'spans':
        late = [o['request_trail'] for o in walk(load('f-%s.json' % q) if os.path.exists(P('f-%s.json' % q)) else None) if o.get('tool') == 'masters' and o.get('record_type') == 'response_prepared' and isinstance(o.get('request_trail'), dict)]
        big = {n for label, n in want if n} | {len(enc(req(*k[1:4]))) for k in KIND.values()}; got = [s.get('request_bytes') for s in late[0].get('last') or []] if late else []
        check('the last page: 10 sends, no count and no list among them', late[0].get('sent') == len(got) == 10 and late[0].get('failed') == 0 and not big & set(got) if late and len(pages) > 1 else None, 'sent %s' % (late[0].get('sent') if late else 'not recorded'))
    v = [c[1] for c in checks]; res['answer'] = 'NOT MET' if 'NOT MET' in v else 'NOT RUN' if 'NOT RUN' in v else 'MET'
    print(q, res['answer']); save(q, res); return res

def table():
    """The report. No GUID and no company mark other than ALTMSTID in it."""
    for k in ORDER + HELD:
        r = result(k) or {}; print(k, r.get('verdict'), 'rows', r.get('rows'), 'seconds', r.get('seconds'), 'request', r.get('request_bytes'), 'answer', r.get('bytes'), r.get('sha256'), 'mark', (r.get('marks') or {}).get('ALTMSTID'), r.get('stops'), '' if r.get('expect') is None else 'EXPECT MET' if r['expect'] else 'EXPECT NOT MET')
    for q in ASK:
        r = result(q) or {'checks': [], 'answer': 'NOT RUN'}
        print('\n%s %s | kind %s seconds %s pages %s sent %s omitted %s held_ms of the sends shown %s' % (q, r['answer'], r.get('kind'), r.get('seconds'), r.get('page_rows'), r.get('sent'), r.get('omitted'), r.get('held_ms')))
        for name, v, more in r['checks']: print('  %s | %s | %s' % (v, name, more))
        print('  TRAIL', ' '.join(r.get('trail') or []))

def selftest():
    """Synthetic answers only, in a temporary folder. Every case names the check that must fail, so a check that cannot fail shows up here."""
    global HERE
    real, HERE = HERE, tempfile.mkdtemp(prefix='cap1224-'); lost = []; n = 0
    guid = '00000000-0000-4000-8000-000000000001'
    def put(name, s, raw=False):
        with open(P(name), 'wb') as f: f.write(s if raw else s.encode('utf-8'))
    def ok(name, good):
        nonlocal n
        n += 1; print('ok  ' if good else 'FAIL', name)
        if not good: lost.append(name)
    def quietly(f, *a):
        with contextlib.redirect_stdout(io.StringIO()):
            try: return f(*a)
            except SystemExit as e: return str(e.code)
    def answer(tag, rows): return '<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DESC></DESC><DATA><COLLECTION>' + ''.join('<%s NAME="%s">%s</%s>' % (tag, r[0], r[1], tag) for r in rows) + '</COLLECTION></DATA></BODY></ENVELOPE>'
    def raw(k, s, keep=True):
        put('a.xml', s.encode('utf-16-le'), True); r = quietly(count, P('a.xml'), k)
        if keep: save(k, r)
        return r
    def listed(k, rows, extra=lambda a: ''):
        co = result(book(k)[1])['guid']; return answer(KIND[LISTS[k]][2].upper(), [(name, '<GUID>%s-%08x</GUID><ALTERID> %d</ALTERID>%s<BRIDGECOMPANYGUID>%s</BRIDGECOMPANYGUID>' % (co, a, a, extra(a), co)) for name, a in rows])
    def marks(k, v, voucher='0'): return answer('COMPANY', [(book(k)[0], '<NAME>%s</NAME><GUID>%s</GUID><ALTVCHID>%s</ALTVCHID><ALTMSTID> %d</ALTMSTID><LASTVOUCHERDATE></LASTVOUCHERDATE>' % (book(k)[0], guid, voucher, v))])
    def extent(name, silver='Yes'): return answer('COMPANY', [(name, '<NAME>%s</NAME><GUID>%s</GUID><EDUMODE>No</EDUMODE><SILVER>%s</SILVER>' % (name, guid, silver))])
    def counters(c, **more): return '<RESPONSE>' + ''.join('<%s>%s</%s>' % (x, more.get(x, c if x == 'CREATED' else 0), x) for x in COUNTERS) + '</RESPONSE>'
    try:
        # raw answers
        ok('00 passes', raw('00', extent(COMPANY))['stops'] == []); ok('N0 passes', raw('N0', extent(COSTKEY))['stops'] == [])
        ok('00 of another company stops', raw('00', extent('SOME BOOK'), False)['stops'] != []); ok('00 without Silver stops', raw('00', extent(COMPANY, 'No'), False)['stops'] != [])
        ok('the marks are 218 218 868 1932 2996 3596 4157 4167 4167 218', [WANT[k] for k in ('M0', 'MA', 'M1', 'M2', 'M3', 'M4', 'M5', 'M6', 'MB', 'MR')] == [218, 218, 868, 1932, 2996, 3596, 4157, 4167, 4167, 218])
        for k in WANT: ok(k + ' passes', raw(k, marks(k, WANT[k]))['stops'] == [])
        ok('NM passes at any mark', raw('NM', marks('NM', 640))['stops'] == [])
        ok('a mark one too high stops', raw('M4', marks('M4', WANT['M4'] + 1), False)['stops'] != []); ok('a moved voucher mark stops', raw('M4', marks('M4', WANT['M4'], '1'), False)['stops'] != [])
        ok('import counters pass', raw('J4', counters(600), False)['stops'] == [])
        for name, s in (('CREATED one short', counters(599)), ('ERRORS 1', counters(600, ERRORS=1)), ('IGNORED 1', counters(600, IGNORED=1)), ('a LINEERROR', counters(600).replace('</RESPONSE>', '<LINEERROR>x</LINEERROR></RESPONSE>')), ('a counter missing', counters(600).replace('<ERRORS>0</ERRORS>', ''))): ok('import stops on ' + name, raw('J4', s, False)['stops'] != [])
        items = {k: sorted(made_rows(k).items(), key=lambda x: x[1]) for k in ('S1', 'S6', 'T2', 'C6')}
        ok('652, 662, 0 and 2 rows expected', [len(items[k]) for k in ('S1', 'S6', 'T2', 'C6')] == [652, 662, 0, 2]); ok('the last ten items are 4158 to 4167', [a for _, a in items['S6'][-10:]] == list(range(4158, 4168)))
        pay = lambda a: '<FORPAYROLL TYPE="Logical">Yes</FORPAYROLL>'
        for k in items: r = raw(k, listed(k, items[k], pay if k == 'C6' else lambda a: '')); ok(k + ' passes and is as expected', r['stops'] == [] and r['expect'])
        four = [('CC %d' % i, i) for i in (50, 51, 52, 53)]; r = raw('NC', listed('NC', four, lambda a: '<FORPAYROLL>No</FORPAYROLL>')); ok('NC passes and is as expected', r['stops'] == [] and r['expect'])
        ok('a raw row missing is not as expected', not raw('S1', listed('S1', items['S1'][1:]), False)['expect']); ok('a raw GUID twice stops', raw('S1', listed('S1', items['S1'] + items['S1'][:1]), False)['stops'] != [])
        ok('a cut-off answer is UNPARSED, not 0 rows', raw('T2', listed('T2', [])[:-20], False)['verdict'] == 'UNPARSED'); ok('STATUS 0 is FAILED, not 0 rows', raw('T2', listed('T2', []).replace('<STATUS>1', '<STATUS>0'), False)['rows'] is None)

        ok('the limits are 489, 1160 and 1030 rows', [limit(x) for x in 'STC'] == [SPAN, 1160, 1030])

        # Bridge answers. The trails are written out here by hand, not taken from plan()
        post = lambda b: {'kind': 'post', 'outcome': 'answered', 'held_ms': 1, 'request_bytes': b}; st = {'kind': 'status', 'outcome': 'answered', 'held_ms': 1}
        two = lambda b: [post(b), st, post(b), st]; opening = two(700) + [st, post(700), post(700)] + two(1100); closing = two(1100) + [post(700), st, post(700)]
        digits = lambda a, b: 1434 + 2 * (len(str(a) + str(b)) - 4)                        # a stock item span: 1434 bytes with four digits, 2 more for each further one
        nine = [(0, 489), (489, 978), (978, 1467), (1467, 1956), (1956, 2445), (2445, 2934), (2934, 3423), (3423, 3912), (3912, 4000), (4000, 4167)]
        sends = {'Q1': opening + [post(1284)] + two(1646) + two(1434) + two(1438) + closing,
                 'Q2': opening + [post(1286), post(1292)] + two(1646) + [s for a, b in nine for s in two(digits(a, b))] + closing,
                 'Q3': opening + [post(1292), post(1298)] + two(1100), 'Q4': opening + [post(1292)] + two(1100),
                 'Q5': opening + [post(1292), post(1298)] + two(1180) + closing, 'N5': opening + two(1180) + closing}
        ok('31, 64, 17, 16, 24 and 22 sends', [len(sends[q]) for q in ('Q1', 'Q2', 'Q3', 'Q4', 'Q5', 'N5')] == [31, 64, 17, 16, 24, 22])
        later = two(700) + [post(700)] + two(1100) + [post(700)]
        def trail(s): return {'sent': len(s), 'failed': 0, 'omitted': max(0, len(s) - 32), 'last': [dict(x, seq=i + 1) for i, x in enumerate(s)][-32:]}
        def pages(q, k, per=300):
            rows = [dict(guid=i[0], alter_id=i[1], name=i[2], **({'for_payroll': {'Yes': 'yes', 'No': 'no'}[i[3]]} if i[3] else {})) for i in result(k)['items']]; total = len(rows)
            return [{'state': 'observed', 'kind': KIND[ASK[q][0]][0], 'masters': rows[a:a + per], 'total': total, 'offset': a, 'next_offset': a + per if a + per < total else None,
                     'snapshot': {'id': 's', 'master_alter_id': mark(ASK[q][1]), 'reused': a > 0}} for a in range(0, total, per)]
        big = {'error': {'code': 'masters_too_large', 'size': {'master_alter_id': 4167, 'estimated_bytes': 16007868, 'limit_bytes': 16000000, 'counted_items': 1161, 'limit_items': 1160, 'limit_master_alter_id': 1160}}}
        none = {'error': {'code': 'masters_census_refused', 'cause': 'stock_group_span_census_empty'}}
        fresh = lambda q: ({'Q3': lambda: [json.loads(json.dumps(big))], 'Q4': lambda: [json.loads(json.dumps(none))]}.get(q) or (lambda: pages(q, ASK[q][2])))()
        def run(q, change=None, t=None, garbage=False, last=None):
            last = last if last is not None else later
            for f in os.listdir(HERE):
                if re.match('^[bef]-|^o-(Q.|N5).json', f): os.remove(P(f))
            p = fresh(q)
            if change: change(p)
            for i, x in enumerate(p): put('b-%s-%d.json' % (q, i + 1), 'not json' if garbage else json.dumps({'content': [{'type': 'text', 'text': json.dumps({'result': x})}]}))
            record = {'tool': 'masters', 'record_type': 'response_prepared', 'request_trail': t or trail(sends[q])}
            put('e-%s.json' % q, json.dumps({'result': {'records': [{'tool': 'egress_log', 'record_type': 'response_prepared'}, record, {'tool': 'masters', 'record_type': 'request'}]}}))
            if last: put('f-%s.json' % q, json.dumps({'result': {'records': [dict(record, request_trail=trail(last))]}}))
            r = quietly(bridge, q, 1.0); return r if isinstance(r, dict) else {'checks': [], 'answer': r}
        def fails(name, part, r, verdict='NOT MET'): ok(name, r['answer'] != 'MET' and any(part in c[0] and c[1] == verdict for c in r['checks']))
        for q in ('Q1', 'Q2', 'Q3', 'Q4'): ok(q + ' MET on a right answer', run(q)['answer'] == 'MET')
        for q, there, absent in (('Q5', 'yes', 'no'), ('N5', 'no', 'yes')):
            r = run(q); v = {c[0]: c[1] for c in r['checks']}
            ok('%s: every line MET except the %s row, which is NOT RUN' % (q, absent), r['answer'] == 'NOT RUN' and v.pop('a %s row was compared' % absent) == 'NOT RUN' and set(v.values()) == {'MET'} and 'a %s row was compared' % there in v)
        def drop(p): p[0]['masters'].pop(5)
        def again(p): p[1]['masters'][0] = p[0]['masters'][0]
        def other(p): p[0]['masters'][3]['guid'] = guid + '-deadbeef'
        fails('a GUID missing', 'the GUIDs of the raw list', run('Q1', drop)); fails('a GUID missing: total', 'total = rows', run('Q1', drop)); fails('a GUID twice', 'no GUID twice', run('Q2', again)); fails('a GUID the raw list lacks', 'the GUIDs of the raw list', run('Q2', other))
        fails('the last page missing', 'follow each other', run('Q1', lambda p: p.pop())); fails('a second snapshot', 'one snapshot', run('Q1', lambda p: p[1]['snapshot'].update(id='z'))); fails('a snapshot at another mark', 'one snapshot', run('Q1', lambda p: [x['snapshot'].update(master_alter_id=869) for x in p]))
        fails('a refusal in place of the list', 'observed answer', run('Q1', lambda p: p.__setitem__(slice(None), [none]))); fails('an answer that is not JSON', 'observed answer', run('Q1', garbage=True)); fails('a repeated read', 'first pair', run('Q1', lambda p: p[0].update(first_pair_differed=True)))
        rec = 'own record'; s = sends['Q1']; swap = s[:16] + s[20:24] + s[16:20] + s[24:]
        fails('spans in the wrong order', rec, run('Q1', t=trail(swap))); fails('the count after the spans', rec, run('Q1', t=trail(s[:11] + s[12:24] + [s[11]] + s[24:]))); fails('no count', rec, run('Q1', t=trail(s[:11] + s[12:])))
        fails('a span missing', rec, run('Q2', t=trail(sends['Q2'][:-11] + closing))); fails('a whole list among the opening sends', rec, run('Q1', t=trail(s[:5] + [post(1198)] + s[6:])))
        fails('a send too few in the total', rec, run('Q1', t=dict(trail(s), sent=30))); fails('one failed send', rec, run('Q1', t=dict(trail(s), failed=1))); fails('two company item counts of different size', rec, run('Q1', t=trail(s[:14] + [post(1650)] + s[15:]))); fails('no trail', rec, run('Q1', t={'sent': 0}))
        fails('egress_log called after page 2', 'own record', run('Q1', t=trail(later)), 'NOT RUN')
        fails('a later page that reads a span again', 'the last page', run('Q1', last=later[:5] + [post(1434)] + later[6:])); fails('a later page with more sends', 'the last page', run('Q1', last=later + two(700))); fails('no record of the last page', 'the last page', run('Q1', last=[]), 'NOT RUN')
        r3 = sends['Q3']; fails('a list request before the refusal', rec, run('Q3', t=trail(r3[:13] + two(1136) + r3[13:]))); fails('a list request in place of a closing send', rec, run('Q3', t=trail(r3[:13] + [post(1136)] + r3[14:])))
        for f in big['error']['size']: fails('size.%s wrong' % f, 'size.' + f, run('Q3', lambda p: p[0]['error']['size'].update({f: 1}))); fails('size.%s missing' % f, 'size.' + f, run('Q3', lambda p: p[0]['error']['size'].pop(f)))
        fails('another refusal code', 'refused with', run('Q3', lambda p: p[0]['error'].update(code='masters_census_refused'))); fails('another cause', 'cause', run('Q4', lambda p: p[0]['error'].update(cause='x'))); fails('a size on the empty refusal', 'no size', run('Q4', lambda p: p[0]['error'].update(size={'a': 1})))
        fails('a list in place of the refusal', 'refused with', run('Q4', lambda p: p.__setitem__(0, {'state': 'observed', 'kind': 'stock_groups', 'masters': [], 'total': 0})))
        was = result('T2'); save('T2', dict(was, rows=1)); fails('Q4 on a book with a stock group', 'the raw list holds no row', run('Q4'), 'NOT RUN'); save('T2', was)
        for v in ('no', 'not_stated', None): fails('payroll mark %s for a raw Yes' % v, 'raw FORPAYROLL', run('Q5', lambda p: p[0]['masters'][0].update(for_payroll=v)))
        fails('a cost centre without the mark', 'raw FORPAYROLL', run('Q5', lambda p: p[0]['masters'][1].pop('for_payroll')))

        # the check before a send
        net = '  Proto  Local Address  Foreign Address  State  PID\r\n  TCP    0.0.0.0:9001   0.0.0.0:0   LISTENING   77\r\n  TCP    [::]:9001   [::]:0   LISTENING   77\r\n  TCP    127.0.0.1:50000   127.0.0.1:9001   TIME_WAIT   0\r\n  UDP    0.0.0.0:123   *:*   5\r\n'
        tasks = '"tally.exe","77","Console","1","2,13,972 K"\r\n"bridge.exe","9","Console","1","30,624 K"\r\n'
        ok('a quiet machine passes', quiet(net, tasks, '77') == ([], '77'))
        for name, a in (('an open connection', (net + '  TCP    127.0.0.1:50001   127.0.0.1:9001   ESTABLISHED   9\r\n', tasks, '77')), ('bridge_mcp.exe running', (net, tasks + '"bridge_mcp.exe","10","Console","1","1 K"\r\n', '77')), ('Tally restarted', (net, tasks, '78')),
                        ('no netstat output', ('', tasks, '77')), ('no tasklist output', (net, '', '77')), ('two listeners', (net + '  TCP    127.0.0.1:9001   0.0.0.0:0   LISTENING   9\r\n', tasks, '77')), ('a listener that is not tally.exe', (net.replace('77', '9'), tasks, None))): ok('stops on ' + name, quiet(*a)[0] != [])

        # the gate
        global BUILD
        for f in os.listdir(HERE): os.remove(P(f))
        kept, BUILD = BUILD, 'x'; ok('no send without the build commit', 'commit' in str(quietly(gate, '00'))); BUILD = '0' * 40
        for k in ('00', 'M0', 'MA'): save(k, {'stops': []})
        ok('no import without a backup', 'backup' in str(quietly(gate, 'J1'))); put('tree-book.txt', 'a'); put('tree-backup.txt', 'b'); ok('no import with a backup that differs', 'backup' in str(quietly(gate, 'J1'))); put('tree-backup.txt', 'a'); ok('import with an equal backup', quietly(gate, 'J1') is None)
        for k in ORDER[3:ORDER.index('MB')]: save(k, {'stops': []}); ok('never sent twice: ' + k, 'already' in str(quietly(gate, k)))
        os.remove(P('o-J2.json')); ok('J2 waits for Q1', 'Q1' in str(quietly(gate, 'J2'))); save('Q1', {}); save('Q1', {'answer': 'NOT MET'}); ok('J2 goes on after Q1, met or not', quietly(gate, 'J2') is None); save('J2', {'stops': []})
        ok('MB waits for Q2', 'Q2' in str(quietly(gate, 'MB'))); save('S6', {'stops': ['x']}); ok('nothing is sent after a STOP', 'S6' in str(quietly(gate, 'MB')))
        ok('MR waits for the restore', 'restore' in str(quietly(gate, 'MR'))); put('tree-restored.txt', 'b'); ok('MR refuses a restore that differs', 'restore' in str(quietly(gate, 'MR'))); put('tree-restored.txt', 'a'); ok('MR passes after a STOP once restored', quietly(gate, 'MR') is None)
        ok('the held reads wait for MR', 'MR' in str(quietly(gate, 'N0'))); put(LOCK, ''); ok('nothing is sent while .pending is there', LOCK in str(quietly(gate, 'MR'))); BUILD = kept
    finally: shutil.rmtree(HERE, ignore_errors=True); HERE = real
    print('SELFTEST', 'OK' if not lost else 'FAILED: STOP %s' % lost, n, 'cases')
    if lost: sys.exit(1)

if __name__ == '__main__':
    sys.stdout.reconfigure(errors='backslashreplace')
    a = sys.argv[1:]
    if a == ['make']: make()
    elif a == ['selftest']: selftest()
    elif a == ['check']: sys.exit(1 if precheck('check', '-')[0] else 0)
    elif a[:1] == ['send'] and len(a) == 2: send(a[1])
    elif a[:1] == ['count'] and len(a) == 3 and a[2] in ORDER + HELD: sys.exit(1 if count(a[1], a[2])['stops'] else 0)
    elif a[:1] == ['tree'] and len(a) == 3 and a[2] in ('book', 'backup', 'backup2', 'restored'): tree(a[1], a[2])
    elif a[:1] == ['bridge'] and len(a) == 3 and a[1] in ASK and re.match(r'^[0-9]+(\.[0-9]+)?$', a[2]): bridge(a[1], float(a[2]))
    elif a == ['table']: table()
    else: sys.exit(__doc__)
