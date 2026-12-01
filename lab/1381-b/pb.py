# Lab helper (row 1381-B, in the shape of row 2162-PA's pa.py at lab/2162-pa-sheet f682a6aa and row 1381-BX's arm.py at
# lab/1381-bx-sheet 92f48553; not product code). Python 3.10, standard library only. One post_stock_item of one prepared
# batch through the running launch LB, its approval box read and answered with nothing typed, so that no line is typed
# while a box is up.
#   0. Hashes its helpers (box.ps1, boxstate.ps1, boxcheck.py, tools.py) against SHA256.txt before loading tools.py: any
#      other bytes, STOP-HELPER-HASH, nothing started. sys.dont_write_bytecode is set first (row 1381-BX: -I alone still
#      writes __pycache__ into the row folder).
#   1. Reads the prepare answer (tools.py's reader): its batch_id and preview. Refuses if any name it writes exists.
#      For Yes or No it writes local/run/<tag>-in.txt in row 1381-BX's input shape (a uuid4 line that nothing reads here,
#      the count 1, then the text), the text being exactly what the build shows: the Windows answer text, a blank line,
#      the preview (tally/approved_import.rs:3150-3157 displayed_text, :3001-3016 answer_text wrapped at ANSWER_WIDTH 100
#      :3038; the two answer lines as agent_master_review_tests.rs:927-928 and lab 1381-BX's SY box hold them; the post's
#      preview is the prepare's, agent_master_stock_tools.rs:339 and the test agent_master_stock_tools_tests.rs:529).
#   2. Starts box.ps1 (row 1381-BX's, byte-equal) with -RowDir <row>\local, so its log, captures and private file land
#      under local/ (they hold the box's text, which holds the company number). -AnswerBy 90 is under the build's 120 s
#      dialog limit (POST_DIALOG_LIMIT, tally/approved_import.rs:804): a box given no answer stays up with nothing
#      pressed (box.ps1 exit 6) until the build's own timeout closes it. For `none` (a call that must show no box) it
#      watches 20 s and expects box.ps1 exit 3.
#   3. A guard, in its own thread (Yes or No): at box.ps1's WAITING line it reads the box's window with boxstate.ps1
#      (row 2569-S's, byte-equal) on the pid box.ps1 logged, into local/box/<tag>-R1.txt, given 30 s (past that it is
#      left running, never ended), and passes only when that read exits 0 and holds exactly one box line (name starting
#      "[ComplyEaze Bridge", class #32770) with iconic=False, visible=True and topmost=True, its rect equal to box.ps1's,
#      that rect inside the screen box.ps1 logged, the answer's button inside the box, and the box at z-order place 0.
#      Only then does it start boxcheck.py (row 1381-BX's, byte-equal), which writes the answer when the box's title,
#      class, three buttons and whole text are as above; otherwise no answer file is written and nothing is pressed.
#   4. Writes post_stock_item {batch_id} into run-b/inbox (whole, then renamed in) and waits for its answer, at most
#      ANSWER_WITHIN s for one call and never past SITTING_WITHIN s from its start (STOP-NO-ANSWER past either: no
#      further call; nothing is ended). The approval answers are
#      post_import's (agent_import_post.rs:458-494, approval_outcome): approval.state pending with attempt_recorded false
#      calls again after retry_after_s while dialog_remaining_s lasts (RETRY_AFTER 15 s, agent_import_approval.rs:112);
#      approved calls again at once; at most four calls. `none` places one call only.
#   5. Writes the last answer's name (<tag>-post-<k>.json, k 1 to 4) to local/run/<tag>-last.txt, which stock.py
#      created and tools.py stockjournal read so that no line picks among four names. Waits for box.ps1 (bounded) and the guard, prints box.ps1's stamped lines (never a child's text or the company
#      number line), the guard's and the check's lines, and tools.py's grade of the last answer: Yes `verified`, No
#      `declined`, none `again`.
# Usage: python -I -X utf8 pb.py <tag> <Yes|No|none> <prepare answer name in run-b/answers>
#        python -I -X utf8 pb.py --selftest <SCRATCH>    (any OS; runs boxcheck.py on a copy, in SCRATCH)
# Exit 0: everything as the code says for that answer; 1: anything else that was read (a STOP to record); 2: a failed
# read of this helper's own inputs (nothing started).
import sys
sys.dont_write_bytecode = True  # before tools.py is loaded
import contextlib, hashlib, importlib.util, io, json, os, pathlib, re, shutil, subprocess, threading, time, uuid

ROOT = pathlib.Path(__file__).resolve().parent
RUN, LOCAL = ROOT / 'run-b', ROOT / 'local'
BOX, LRUN = LOCAL / 'box', LOCAL / 'run'
HELPERS = ('box.ps1', 'boxstate.ps1', 'boxcheck.py', 'tools.py')
ANSWER = ('Press Y (or click Yes) to create this stock item in Tally. Press N (or click No) to cancel. Nothing\n'
          'is created until you answer.')
# The bounds. A call answers within its 40 s budget (CALL_BUDGET, agent_import_approval.rs:50-51), or, for the call
# that sends, after the Create and its read-back; the box closes at the build's 120 s (tally/approved_import.rs:804).
# At most four calls with retry_after_s 15 between (agent_import_approval.rs:112): 4 x 40 + 3 x 15 = 205 s of call
# budget, plus up to 120 s for the sending call's Tally send and read-back, plus the 2 s start: about 330 s. One
# call's answer is waited for at most ANSWER_WITHIN; the whole helper ends by SITTING_WITHIN plus box.ps1's bounded
# wait (at most 180 s from its own start, inside the same span) and the guard's join, below the sheet's 120 reads
# about 5 s apart (about 600 s).
ANSWER_WITHIN = 160
SITTING_WITHIN = 420
GUARD_JOIN = 60
BOXSTATE_WITHIN = 30
GRADE = {'Yes': 'verified', 'No': 'declined', 'none': 'again'}


def utc(): return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())


def fail(why):
    print('FAILED READ:', why, flush=True); sys.exit(2)


def manifest(root):
    rows = {}
    for line in (root / 'SHA256.txt').read_text(encoding='utf-8').splitlines():
        m = re.fullmatch(r'([0-9a-f]{64})  [0-9]+  (.+)', line)
        if m:
            rows[m.group(2)] = m.group(1)
    return rows


def input_text(preview):
    """local/run/<tag>-in.txt in row 1381-BX's shape: a uuid4 line, the count 1, then the box's whole text."""
    return f'{uuid.uuid4()}\n1\n{ANSWER}\n\n{preview}'


def inside(a, w): return a is not None and w is not None and w[0] <= a[0] < a[2] <= w[2] and w[1] <= a[1] < a[3] <= w[3]


def guard_checks(blog, r1, rc, ans):
    """The guard's lines from box.ps1's log text, boxstate.ps1's R1 text and its exit (None: not ended in time)."""
    seen = re.search(r'^\S+Z BOX SEEN 0x[0-9a-f]+ pid (\d+) ', blog, re.M)
    scr = re.search(r'^\S+Z rect (-?\d+),(-?\d+),(-?\d+),(-?\d+) \(screen (\d+)x(\d+)\).*z-order place box (-?\d+) ', blog, re.M)
    rect = tuple(int(scr.group(i)) for i in range(1, 5)) if scr else None
    screen = (0, 0, int(scr.group(5)), int(scr.group(6))) if scr else None
    btn = [l for l in blog.splitlines() if re.match(rf'^\S+Z child Button rect -?\d+,-?\d+,-?\d+,-?\d+ text: &?{ans}\s*$', l)]
    br = tuple(int(x) for x in re.search(r'rect (-?\d+),(-?\d+),(-?\d+),(-?\d+)', btn[0]).groups()) if len(btn) == 1 else None
    lines = [l for l in r1.splitlines() if l.startswith('WINDOW ') and ' name=[ComplyEaze Bridge' in l and ' class=#32770 ' in l]
    state = lines[0] if len(lines) == 1 else ''
    m = re.search(r' rect=\((-?\d+),(-?\d+),(-?\d+),(-?\d+)\) ', state)
    r1rect = tuple(int(x) for x in m.groups()) if m else None
    return [('box.ps1 logged the box\'s pid, its rect line and exactly one ' + ans + ' button',
             seen is not None and scr is not None and br is not None),
            (f'boxstate.ps1 ended within {BOXSTATE_WITHIN} s' + ('' if rc is not None else ': it is left running, not ended'),
             rc is not None),
            ('boxstate exit 0', rc == 0), (f'exactly one box line (read {len(lines)})', len(lines) == 1),
            ('iconic=False', ' iconic=False ' in state), ('visible=True', ' visible=True ' in state),
            ('topmost=True', ' topmost=True ' in state),
            (f'boxstate.ps1\'s rect {r1rect} equals box.ps1\'s {rect}', r1rect is not None and r1rect == rect),
            (f'the box rect {rect} inside the screen {screen}', inside(rect, screen)),
            (f'the {ans} button rect {br} inside the box', inside(br, rect)),
            ('the box nearest the top of the z-order (place 0), so the click lands on it',
             scr is not None and scr.group(7) == '0'),
            ('the keyboard focus on No, the default button (boxstate.ps1\'s FOCUS line; lab 1381-BX SY-R1)',
             re.search(r'^FOCUS name=\[No\] ', r1, re.M) is not None)], (seen.group(1) if seen else None)


def next_call(r):
    """What the loop does after one answer's result r: ('again', seconds) or ('done', why)."""
    a = r.get('approval') if isinstance(r.get('approval'), dict) else {}
    if r.get('attempt_recorded') is not False or a.get('state') not in ('pending', 'approved'):
        return 'done', 'a final answer'
    if a.get('state') == 'approved':
        return 'again', 0
    return 'again', a.get('retry_after_s') or 15


def result(path):
    """The tool's result of a saved answer, or {} when it has none (a failed request: never read as a refusal)."""
    sc = ((json.loads(pathlib.Path(path).read_text(encoding='utf-8')).get('response') or {}).get('result') or {}).get('structuredContent')
    return sc['result'] if isinstance(sc, dict) and isinstance(sc.get('result'), dict) else {}


def run_sitting(tag, ans, prepare):
    if not re.fullmatch(r'[a-z][a-z0-9]{0,7}', tag) or ans not in GRADE:
        fail('usage: pb.py <tag> <Yes|No|none> <prepare answer name>')
    try:
        rows = manifest(ROOT)
        miss = [n for n in HELPERS if rows.get(n) != hashlib.sha256((ROOT / n).read_bytes()).hexdigest()]
    except OSError as e:
        fail(f'a helper or SHA256.txt: {type(e).__name__}')
    if miss:
        print(f'STOP-HELPER-HASH: {miss} do not hash as SHA256.txt says; nothing started'); sys.exit(1)
    spec = importlib.util.spec_from_file_location('tools', ROOT / 'tools.py')
    tools = importlib.util.module_from_spec(spec); spec.loader.exec_module(tools)
    pfile = RUN / 'answers' / prepare
    try:
        batch, preview, _ = tools.prepared_of(pfile)
    except tools.NotRead as e:
        fail(f'the prepare answer: {e}')
    used = [BOX / f'{tag}{x}' for x in ('-box.txt', '.answer', '.answer.tmp', '-check.out', '-R1.txt', '-guard.txt', '-ps.out')]
    used += [LRUN / f'{tag}-in.txt', LRUN / f'{tag}-last.txt'] + [RUN / d / f'{tag}-post-{k}.json' for d in ('inbox', 'answers') for k in range(1, 5)]
    for p in used:
        if p.exists():
            fail(f'{p.relative_to(ROOT)} exists; a name is used once')
    BOX.mkdir(parents=True, exist_ok=True); LRUN.mkdir(parents=True, exist_ok=True)
    if ans != 'none':
        with open(LRUN / f'{tag}-in.txt', 'x', encoding='utf-8', newline='\n') as f:
            f.write(input_text(preview))
        print(f'{utc()} expected box text written: {len(ANSWER.split(chr(10))) + 1 + len(preview.split(chr(10)))} lines, '
              f'{len((ANSWER + chr(10) * 2 + preview).encode("utf-8"))} bytes', flush=True)
    see, by = ('20', '30') if ans == 'none' else ('60', '90')
    box = subprocess.Popen(['powershell', '-NoProfile', '-File', str(ROOT / 'box.ps1'), '-RowDir', str(LOCAL), '-Tag', tag,
                            '-SeeWithin', see, '-AnswerBy', by], stdout=open(BOX / f'{tag}-ps.out', 'w'), stderr=subprocess.STDOUT)
    time.sleep(2)  # as pa.py: box.ps1 starts its watch before the call
    guard = {'ok': False, 'check': None, 'lines': []}

    def run_guard():
        g, log, t = guard['lines'], BOX / f'{tag}-box.txt', ''
        end = time.monotonic() + int(see) + 15
        while time.monotonic() < end:
            try: t = log.read_bytes().decode('utf-8-sig')
            except (OSError, UnicodeDecodeError): t = ''
            if re.search(r'^\S+Z (WAITING for \S.*|NO BOX seen.*)\r?\n', t, re.M) or box.poll() is not None: break
            time.sleep(0.25)
        if not re.search(r'^\S+Z WAITING for \S', t, re.M):
            g.append(f'{utc()} no WAITING line in the box log (box.ps1 exit {box.poll()}): no read, no check, no answer'); return
        seen = re.search(r'^\S+Z BOX SEEN 0x[0-9a-f]+ pid (\d+) ', t, re.M)
        out = BOX / f'{tag}-R1.txt'
        p = subprocess.Popen(['powershell', '-NoProfile', '-File', str(ROOT / 'boxstate.ps1'), '-ProcId', seen.group(1) if seen else '0',
                              '-Out', str(out)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try: rc = p.wait(timeout=BOXSTATE_WITHIN)
        except subprocess.TimeoutExpired: rc = None
        try: r1 = out.read_text(encoding='utf-8-sig')
        except OSError: r1 = ''
        checks, pid = guard_checks(t, r1, rc, ans)
        g.append(f'{utc()} R1 boxstate.ps1 on pid {pid}: exit {rc}')
        g += [('PASS ' if ok else 'FAIL ') + name for name, ok in checks]
        if not all(ok for _, ok in checks):
            g.append(f'{utc()} GUARD NOT PASSED: no check, no answer file (nothing is pressed; the build\'s timeout closes the box)'); return
        g.append(f'{utc()} GUARD PASSED: boxcheck.py started')
        guard['ok'] = True
        c = subprocess.run([sys.executable, '-I', '-X', 'utf8', 'boxcheck.py', tag, 'stock', ans], cwd=ROOT,
                           stdout=subprocess.DEVNULL, stderr=open(BOX / f'{tag}-check.err', 'w'))
        guard['check'] = c.returncode
        g.append(f'{utc()} boxcheck.py exit {c.returncode}')

    th = threading.Thread(target=run_guard)
    if ans != 'none':
        th.start()

    started = time.monotonic()

    def send(k):
        name = f'{tag}-post-{k}.json'
        tmp = RUN / f'{name}.tmp'
        with open(tmp, 'x', encoding='utf-8', newline='\n') as f:
            json.dump({'tool': 'post_stock_item', 'arguments': {'batch_id': batch}}, f)
        os.replace(tmp, RUN / 'inbox' / name)
        print(f'{utc()} sent {name}', flush=True)
        out, end = RUN / 'answers' / name, min(time.monotonic() + ANSWER_WITHIN, started + SITTING_WITHIN)
        while time.monotonic() < end:
            if out.exists():
                try: return out, result(out)
                except ValueError: pass  # not yet written whole
            time.sleep(0.25)
        print(f'{utc()} STOP-NO-ANSWER: no answer to {name} within its bound ({ANSWER_WITHIN} s, the helper\'s '
              f'{SITTING_WITHIN} s); no further call is placed, nothing is ended; do not place the stop file', flush=True)
        return None, {}

    k, deadline = 1, None
    last, r = send(1)
    while last and k < 4 and ans != 'none':
        what, wait = next_call(r)
        if what == 'done': break
        a = r.get('approval') or {}
        if a.get('state') == 'approved':
            print(f'{utc()} approved, not yet sent (expires_in_s {a.get("expires_in_s")}); calling again now', flush=True)
        else:
            if deadline is None: deadline = time.monotonic() + (a.get('dialog_remaining_s') or 0)
            if time.monotonic() + wait > deadline or time.monotonic() + wait > started + SITTING_WITHIN:
                print(f'{utc()} pending, but dialog_remaining_s would run out before retry_after_s: no further call', flush=True); break
            print(f'{utc()} pending: retry_after_s {wait}, dialog_remaining_s {a.get("dialog_remaining_s")}; calling again', flush=True)
            time.sleep(wait)
        k += 1; last, r = send(k)
    try: brc = box.wait(timeout=int(see) + int(by) + 30)
    except subprocess.TimeoutExpired: brc = None
    th.join(timeout=GUARD_JOIN) if ans != 'none' else None
    if last:
        with open(LRUN / f'{tag}-last.txt', 'x', encoding='utf-8', newline='\n') as f:
            f.write(last.name)
    with open(BOX / f'{tag}-guard.txt', 'x', encoding='utf-8', newline='\n') as f:
        f.write('\n'.join(guard['lines']) + '\n')
    try: blog = (BOX / f'{tag}-box.txt').read_bytes().decode('utf-8-sig', 'replace')
    except OSError: blog = ''
    stamped = [l.rstrip('\r')[:220] for l in blog.split('\n') if re.match(r'^\d{4}-\d\d-\d\dT\S+Z ', l)
               and ' child ' not in l and 'ompany number' not in l]
    print(f'--- box log {tag} (stamped lines only; box.ps1 exit {brc if brc is not None else "none yet: left running"})')
    print('\n'.join(stamped))
    if ans != 'none':
        print('--- guard'); print('\n'.join(guard['lines']))
        try: print(f'--- check (exit {guard["check"]})\n' + (BOX / f'{tag}-check.out').read_text(encoding='utf-8').strip())
        except OSError: print(f'--- check (exit {guard["check"]}): no check output')
    print(f'--- last answer ({k} call(s)): {last.name if last else "(none)"}; '
          + (f'named in local/run/{tag}-last.txt' if last else f'local/run/{tag}-last.txt not written'))
    graded = io.StringIO()
    if last:
        with contextlib.redirect_stdout(graded):
            gr = tools.run([GRADE[ans], str(last)] + ([str(pfile)] if ans != 'No' else []))
        print(graded.getvalue().strip())
    else:
        gr = None
    clicked = re.findall(r'^\S+Z CLICKED (\S+) at ', blog, re.M)
    seen = 'BOX SEEN' in blog
    if ans == 'none':
        box_ok = [(f'box.ps1 exit 3, no box seen (read {brc})', brc == 3 and not seen), ('nothing clicked', clicked == [])]
    else:
        box_ok = [('box.ps1 exit 0', brc == 0), (f'box.ps1 clicked {ans} once (clicked {clicked})', clicked == [ans]),
                  ('the guard passed', guard['ok']), ('boxcheck.py exit 0', guard['check'] == 0)]
        if ans == 'Yes' and r.get('error', {}).get('code') == 'master_approval_declined' and not seen:
            box_ok.append(('STOP-DECLINE-UNSEEN: a decline with no box seen by box.ps1', False))
    box_ok.append((f'tools.py {GRADE[ans]} exit 0 (read {gr})', gr == 0))
    for name, ok in box_ok:
        print(('PASS ' if ok else 'FAIL ') + name)
    ok = all(x for _, x in box_ok)
    print(f'PB {tag} ' + ('MET' if ok else 'NOT MET') + f': answer {ans}, {k} call(s), last {last.name if last else None}')
    return 0 if ok else 1


def selftest(scratch):
    scratch = pathlib.Path(scratch).resolve()
    if (scratch == ROOT or ROOT in scratch.parents) and LOCAL not in scratch.parents:
        fail(f'{scratch} is in the row folder but not under local/')
    d = next(scratch / f'pb-{n}' for n in range(1, 1000) if not (scratch / f'pb-{n}').exists())
    (d / 'local' / 'box').mkdir(parents=True); (d / 'local' / 'run').mkdir(parents=True)
    shutil.copyfile(ROOT / 'boxcheck.py', d / 'boxcheck.py')
    blog = (ROOT / 'selftest' / 'bx-SY-box.txt').read_bytes().decode('utf-8-sig')
    r1 = (ROOT / 'selftest' / 'bx-SY-R1.txt').read_bytes().decode('utf-8-sig')
    cases = right = 0

    def case(name, got, want):
        nonlocal cases, right
        cases += 1; right += got == want
        print(f'{"RIGHT" if got == want else "WRONG"} {name}: {got!r}')

    allpass = lambda c: all(ok for _, ok in c[0])
    case('guard, lab 1381-BX\'s SY box and its read, Yes', allpass(guard_checks(blog, r1, 0, 'Yes')), True)
    case('guard, the same, No', allpass(guard_checks(blog, r1, 0, 'No')), True)
    case('guard, boxstate.ps1 not ended', allpass(guard_checks(blog, r1, None, 'Yes')), False)
    case('guard, boxstate.ps1 exit 1', allpass(guard_checks(blog, r1, 1, 'Yes')), False)
    case('guard, iconic', allpass(guard_checks(blog, r1.replace('iconic=False', 'iconic=True'), 0, 'Yes')), False)
    case('guard, not topmost', allpass(guard_checks(blog, r1.replace('topmost=True', 'topmost=False'), 0, 'Yes')), False)
    case('guard, R1 rect another', allpass(guard_checks(blog, r1.replace('rect=(686,', 'rect=(687,'), 0, 'Yes')), False)
    case('guard, two box lines', allpass(guard_checks(blog, r1 + [l for l in r1.splitlines() if l.startswith('WINDOW')][0] + '\n', 0, 'Yes')), False)
    case('guard, z-order place 1', allpass(guard_checks(blog.replace('place box 0 ', 'place box 1 '), r1, 0, 'Yes')), False)
    case('guard, the box off the screen', allpass(guard_checks(blog.replace('rect 686,152,1252,954', 'rect 686,152,1252,1954')
                                                               .replace('rect=(686,152,1252,954)', 'rect=(686,152,1252,1954)'),
                                                               r1.replace('rect=(686,152,1252,954)', 'rect=(686,152,1252,1954)'), 0, 'Yes')), False)
    case('guard, the focus on Yes', allpass(guard_checks(blog, r1.replace('FOCUS name=[No]', 'FOCUS name=[Yes]'), 0, 'Yes')), False)
    case('guard, no Yes button', allpass(guard_checks(blog.replace('text: &Yes', 'text: &Ja'), r1, 0, 'Yes')), False)
    case('next call, pending', next_call({'attempt_recorded': False, 'approval': {'state': 'pending', 'retry_after_s': 15}}), ('again', 15))
    case('next call, approved', next_call({'attempt_recorded': False, 'approval': {'state': 'approved'}}), ('again', 0))
    case('next call, verified', next_call({'attempt_recorded': True, 'state': 'posted_verified'}), ('done', 'a final answer'))
    case('next call, a refusal', next_call({'error': {'code': 'master_approval_declined'}}), ('done', 'a final answer'))
    case('next call, no result', next_call({}), ('done', 'a final answer'))
    # The box's whole text from lab 1381-BX's SY log, then the expected text this helper writes, checked by the byte-equal
    # boxcheck.py on a copy: equal passes and writes the answer; one character more in the preview writes none.
    lines = blog.split('\n')
    at = next(i for i, l in enumerate(lines) if ' child Static ' in l and ' text: Press Y ' in l)
    shown = [lines[at].rstrip('\r').split(' text: ', 1)[1]]
    for l in lines[at + 1:]:
        if re.match(r'^\d{4}-\d\d-\d\dT\S+Z ', l): break
        shown.append(l.rstrip('\r'))
    case('the SY box\'s first two lines are this helper\'s answer text', '\n'.join(shown[:2]) == ANSWER and shown[2] == '', True)
    preview = '\n'.join(shown[3:])
    for tag, text, want, answer in (('T', preview, 0, 'Yes'), ('U', preview + 'x', 1, None), ('V', preview, 0, 'No'),
                                   ('W', preview.replace('SC Copied Marked', 'SC Copied Market'), 1, None)):
        (d / 'local' / 'box' / f'{tag}-box.txt').write_bytes((ROOT / 'selftest' / 'bx-SY-box.txt').read_bytes())
        (d / 'local' / 'run' / f'{tag}-in.txt').write_text(input_text(text), encoding='utf-8', newline='\n')
        c = subprocess.run([sys.executable, '-I', '-X', 'utf8', 'boxcheck.py', tag, 'stock', 'No' if tag == 'V' else 'Yes'],
                           cwd=d, capture_output=True, text=True, encoding='utf-8', errors='replace')
        got = (d / 'local' / 'box' / f'{tag}.answer').read_text(encoding='utf-8') if (d / 'local' / 'box' / f'{tag}.answer').exists() else None
        case(f'boxcheck.py on the SY box, case {tag}', (c.returncode, got), (want, answer))
    print(f'{cases} cases, {right} right')
    return 0 if cases == right else 1


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--selftest':
        sys.exit(selftest(sys.argv[2]))
    if len(sys.argv) != 4:
        fail('usage: pb.py <tag> <Yes|No|none> <prepare answer name>')
    sys.exit(run_sitting(*sys.argv[1:]))
