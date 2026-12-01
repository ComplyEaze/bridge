# Lab helper (row 1381-B, in the shape of row 1381-BX's build.py at lab/1381-bx-sheet 92f48553; not product code).
# Python 3.10, standard library only. The row's one build, read from BUILD.txt and nowhere else.
#   check                 BUILD.txt holds each field once, in its shape; prints every field still <TO FILL>; exit 1 while
#                         any is (STOP-BUILD-UNFILLED).
#   field NAME            prints the one field's value alone (for a line that reads it within the same line); exit 1
#                         while it is <TO FILL>.
#   verify ZIP            row 1381-BX's checks, its code kept: the zip's bytes and sha256 against ARTIFACT BYTES and ZIP
#                         DIGEST; bridge-tally.mcpb and mcpb-smoke.json, each exactly once at the zip's root (lab 1381-BX
#                         s1-verify); the .mcpb's sha256 against MCPB SHA256 and the json's archive_sha256 (which names
#                         the .mcpb, not the zip); the one member bin/x86_64-pc-windows-msvc/bridge_mcp.exe of the .mcpb,
#                         its sha256 against EXE SHA256 and the json's binary_sha256; then written to EXE PATH (never
#                         over a file there) and hashed there.
#   exe                   the file on EXE PATH hashes to EXE SHA256: EXE OK (exit 0); another hash: STOP-EXE-HASH (exit 1).
#   --selftest            the logic above on synthetic files in a temporary folder (any OS; touches no lab path).
# Unlike row 1381-BX's, nothing is staged on a granted path and nothing is moved aside: this row's exe is not on the
# screen tool's grant list, stays where EXE PATH names, and is never placed at, copied to or run from exe-new or exe-old. Exit 0 done; 1 a check failed or a field is <TO FILL>;
# 2 a file could not be read (never "nothing found").
import hashlib, io, json, os, re, sys, tempfile, zipfile

R = os.path.dirname(os.path.abspath(__file__)).replace('\\', '/')  # the row folder: C:/bridge-lab/1381-b at the sitting
# Row 1381-BX's seven build fields (lab/1381-bx-sheet 92f48553, BUILD.txt), BUILD COMMIT pinned to the code head this
# row measures, and this row's EXE PATH. Row 1381-BX's GRANTED PATH and ASIDE SHA256 are not here: nothing is staged.
FIELDS = {'BUILD COMMIT': r'1b08e9577bd6da391d9cda10bef1d4bc668cb645', 'CI RUN': r'[0-9]{6,}',
          'ARTIFACT ID': r'[0-9]{4,}', 'ARTIFACT BYTES': r'[0-9]+', 'ZIP DIGEST': r'[0-9a-f]{64}',
          'MCPB SHA256': r'[0-9a-f]{64}', 'EXE SHA256': r'[0-9a-f]{64}',
          'EXE PATH': r'C:/bridge-lab/1381-b/exe/bridge_mcp\.exe'}
EXE_MEMBER = 'bin/x86_64-pc-windows-msvc/bridge_mcp.exe'


class Fail(Exception):
    def __init__(self, code, why):
        super().__init__(why); self.code = code


def sha(data): return hashlib.sha256(data).hexdigest()


def sha_file(path):
    try:
        with open(path, 'rb') as f:
            return sha(f.read())
    except OSError as e:
        raise Fail(2, f'{path}: {type(e).__name__}')


def parse(text):
    """The fields of BUILD.txt and the names still <TO FILL>. A field missing, twice, unknown or out of shape is exit 2."""
    found, todo = {}, []
    for line in text.splitlines():
        if not line or line.startswith('#'):
            continue
        m = re.fullmatch(r'([A-Z0-9 ]+): (.+)', line)
        if not m or m.group(1) not in FIELDS or m.group(1) in found:
            raise Fail(2, f'BUILD.txt line not one known field, once: {line[:60]!r}')
        name, value = m.groups(); found[name] = value
        if value.startswith('<TO FILL'):
            todo.append(name)
        elif not re.fullmatch(FIELDS[name], value):
            raise Fail(2, f'BUILD.txt {name} is not in its shape')
    missing = sorted(set(FIELDS) - set(found))
    if missing:
        raise Fail(2, f'BUILD.txt lacks {", ".join(missing)}')
    return found, todo


def load(root, need_filled=True):
    try:
        text = open(f'{root}/BUILD.txt', encoding='utf-8').read()
    except OSError as e:
        raise Fail(2, f'BUILD.txt: {type(e).__name__}')
    b, todo = parse(text)
    if need_filled and todo:
        raise Fail(1, f'BUILD.txt still holds <TO FILL> in {", ".join(todo)}: STOP-BUILD-UNFILLED')
    return b, todo


def verify(root, zpath, out):
    b, _ = load(root)
    try:
        data = open(zpath, 'rb').read()
    except OSError as e:
        raise Fail(2, f'{zpath}: {type(e).__name__}')
    out.append(f'zip {len(data)} bytes sha256 {sha(data)}')
    if len(data) != int(b['ARTIFACT BYTES']) or sha(data) != b['ZIP DIGEST']:
        raise Fail(1, 'the zip differs from ARTIFACT BYTES or ZIP DIGEST: STOP-BUILD-HASH')
    try:
        z = zipfile.ZipFile(io.BytesIO(data))
        names = z.namelist()
        if names.count('bridge-tally.mcpb') != 1 or names.count('mcpb-smoke.json') != 1:
            raise Fail(1, 'the zip does not hold bridge-tally.mcpb and mcpb-smoke.json once each at its root: STOP-BUILD-LAYOUT')
        mcpb, smoke = z.read('bridge-tally.mcpb'), json.loads(z.read('mcpb-smoke.json').decode('utf-8'))
        out.append(f'mcpb {len(mcpb)} bytes sha256 {sha(mcpb)}; json archive_sha256 {smoke.get("archive_sha256")} '
                   f'binary_sha256 {smoke.get("binary_sha256")}')
        if not (sha(mcpb) == b['MCPB SHA256'] == smoke.get('archive_sha256')):
            raise Fail(1, 'the .mcpb differs from MCPB SHA256 or archive_sha256: STOP-BUILD-HASH')
        inner = zipfile.ZipFile(io.BytesIO(mcpb))
        hits = [n for n in inner.namelist() if n == EXE_MEMBER]
        if len(hits) != 1:
            raise Fail(1, f'the .mcpb holds {len(hits)} members named {EXE_MEMBER}: STOP-BUILD-LAYOUT')
        exe = inner.read(EXE_MEMBER)
    except (zipfile.BadZipFile, ValueError, KeyError) as e:
        raise Fail(2, f'the artifact could not be read: {type(e).__name__}')
    out.append(f'exe {len(exe)} bytes sha256 {sha(exe)}')
    if not (sha(exe) == b['EXE SHA256'] == smoke.get('binary_sha256')):
        raise Fail(1, 'the exe differs from EXE SHA256 or binary_sha256: STOP-BUILD-HASH')
    target = b['EXE PATH'] if root == R else root + '/' + b['EXE PATH'].split('/1381-b/', 1)[1]
    if os.path.exists(target):
        raise Fail(1, f'{b["EXE PATH"]} exists; never overwritten: STOP-BUILD')
    os.makedirs(os.path.dirname(target), exist_ok=True)
    with open(target + '.tmp', 'xb') as f:
        f.write(exe)
    os.replace(target + '.tmp', target)
    if sha_file(target) != b['EXE SHA256']:
        raise Fail(1, 'EXE PATH does not hash to EXE SHA256 after the write: STOP-BUILD-HASH')
    out.append('VERIFIED: the zip, the .mcpb\'s exe and the json equal BUILD.txt; the exe written to EXE PATH and hashed there')


def exe(root, out):
    b, _ = load(root)
    target = b['EXE PATH'] if root == R else root + '/' + b['EXE PATH'].split('/1381-b/', 1)[1]
    have = sha_file(target)
    out.append(f'EXE PATH sha256 {have}')
    if have != b['EXE SHA256']:
        raise Fail(1, 'the exe on EXE PATH does not hash to EXE SHA256: STOP-EXE-HASH')
    out.append('EXE OK')


def selftest():
    cases, right = 0, 0
    def case(name, fn, want):
        nonlocal cases, right
        cases += 1
        try:
            fn(); got = 0
        except Fail as e:
            got = e.code
        ok = got == want; right += ok
        print(f'{name}: expected exit {want}, got {got} {"OK" if ok else "WRONG"}')
    with tempfile.TemporaryDirectory() as t:
        exe_bytes = b'MZ synthetic exe'
        inner = io.BytesIO(); zi = zipfile.ZipFile(inner, 'w'); zi.writestr(EXE_MEMBER, exe_bytes); zi.close()
        mcpb = inner.getvalue()
        outer = io.BytesIO(); zo = zipfile.ZipFile(outer, 'w'); zo.writestr('bridge-tally.mcpb', mcpb)
        zo.writestr('mcpb-smoke.json', json.dumps({'archive_sha256': sha(mcpb), 'binary_sha256': sha(exe_bytes)})); zo.close()
        zbytes = outer.getvalue(); open(f'{t}/a.zip', 'wb').write(zbytes)
        lines = {'BUILD COMMIT': '1b08e9577bd6da391d9cda10bef1d4bc668cb645', 'CI RUN': '1234567', 'ARTIFACT ID': '15469411673',
                 'ARTIFACT BYTES': str(len(zbytes)), 'ZIP DIGEST': sha(zbytes), 'MCPB SHA256': sha(mcpb),
                 'EXE SHA256': sha(exe_bytes), 'EXE PATH': 'C:/bridge-lab/1381-b/exe/bridge_mcp.exe'}
        def put(**change):
            d = dict(lines, **{k.replace('_', ' '): v for k, v in change.items()})
            open(f'{t}/BUILD.txt', 'w', encoding='utf-8').write('# synthetic\n' + ''.join(f'{k}: {v}\n' for k, v in d.items()))
        put(); case('a filled BUILD.txt checks', lambda: load(t), 0)
        put(EXE_SHA256='<TO FILL: x>'); case('a field still <TO FILL> stops the row', lambda: load(t), 1)
        put(CI_RUN='12ab'); case('a field out of its shape is a failed read', lambda: load(t), 2)
        put(BUILD_COMMIT='b' * 40); case('another build commit is a failed read', lambda: load(t), 2)
        put(ARTIFACT_ID='12a'); case('an artifact id out of its shape is a failed read', lambda: load(t), 2)
        put(EXE_PATH='C:/bridge-lab/2569-r/exe-new/bridge_mcp.exe'); case('an exe path outside the row is a failed read', lambda: load(t), 2)
        put(); open(f'{t}/BUILD.txt', 'a').write('CI RUN: 1234567\n'); case('a field twice is a failed read', lambda: load(t), 2)
        put(); case('exe before the exe is there is a failed read', lambda: exe(t, []), 2)
        put(ZIP_DIGEST='0' * 64); case('a zip whose digest differs stops', lambda: verify(t, f'{t}/a.zip', []), 1)
        put(ARTIFACT_BYTES=str(len(zbytes) + 1)); case('a zip of another size stops', lambda: verify(t, f'{t}/a.zip', []), 1)
        put(MCPB_SHA256='0' * 64); case('an .mcpb whose hash differs stops', lambda: verify(t, f'{t}/a.zip', []), 1)
        put(EXE_SHA256='0' * 64); case('an exe whose hash differs stops', lambda: verify(t, f'{t}/a.zip', []), 1)
        put(); case('no zip is a failed read', lambda: verify(t, f'{t}/none.zip', []), 2)
        case('the right artifact verifies and writes the exe', lambda: verify(t, f'{t}/a.zip', []), 0)
        case('a second verify never overwrites the exe', lambda: verify(t, f'{t}/a.zip', []), 1)
        case('the exe then checks', lambda: exe(t, []), 0)
        open(f'{t}/exe/bridge_mcp.exe', 'ab').write(b'x'); case('one byte more on the exe stops', lambda: exe(t, []), 1)
    print(f'{cases} cases, {right} right'); return 0 if cases == right else 1


def main(argv):
    if argv == ['--selftest']:
        return selftest()
    out = []
    try:
        if argv == ['check']:
            b, todo = load(R, need_filled=False)
            for name in FIELDS:
                print(f'{name}: {"<TO FILL>" if name in todo else b[name]}')
            print(f'BUILD.txt: {len(todo)} field(s) to fill' + (': STOP-BUILD-UNFILLED' if todo else ': filled'))
            return 1 if todo else 0
        if len(argv) == 2 and argv[0] == 'field':
            b, todo = load(R, need_filled=False)
            if argv[1] not in FIELDS:
                raise Fail(2, f'no field {argv[1]!r}')
            if argv[1] in todo:
                raise Fail(1, f'{argv[1]} is still <TO FILL>: STOP-BUILD-UNFILLED')
            sys.stdout.write(b[argv[1]]); return 0  # no line end: on Windows print's CR would stay in Git Bash's $( )
        if len(argv) == 2 and argv[0] == 'verify':
            verify(R, argv[1], out)
        elif argv == ['exe']:
            exe(R, out)
        else:
            raise Fail(2, 'usage: build.py check | field NAME | verify ZIP | exe | --selftest')
    except Fail as e:
        print('\n'.join(out + [('FAILED READ: ' if e.code == 2 else 'STOP: ') + str(e)])); return e.code
    except OSError as e:
        print('\n'.join(out + [f'FAILED READ: {type(e).__name__}: {e}'])); return 2
    print('\n'.join(out)); return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
