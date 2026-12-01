#!/usr/bin/env python3
"""Read row 1381-B's raw answers (marks, stock items, stock groups, units) and grade the book's state around each act.

Row 1381-B, new. Its reader (FORBIDDEN, tree, parse, rows, canon, text_of) is row 1381-RB's measure.py's
(lab/1381-rb-sheet at b92768d5, lab/1381-rb/measure.py), copied unchanged; the pins are row 1381-RB's answers
(lab/1381-rb-answers at 02fb082f, answers/), each by sha256 and bytes. Not product code. Python 3.10, standard library
only. Reads only; writes nothing but standard output (the self-test writes only in its SCRATCH).

The answers are the files run.py writes in this folder: a-<LABEL>-marks.utf16le.xml, a-<LABEL>-items.utf16le.xml,
a-<LABEL>-groups.utf16le.xml, a-<LABEL>-units.utf16le.xml.

  stock.py state LABEL
      the start (and restored) state, BK-S's (lab 1381-RB, M1/I1/G1/U1 and M3/I3/G3/U3): the marks answer holds one
      COMPANY row, the book's GUID, ALTMSTID 210 and no ALTVCHID element, and all four answers are byte-equal to row
      1381-RB's (sha256 and bytes). `STATE MET` (exit 0), else `STOP-STATE: <what differs>` (exit 1).
  stock.py unchanged LABEL
      marks and items only, after an act that must change nothing: as `state` for those two. `UNCHANGED MET` (exit 0),
      else `STOP-UNCHANGED: <what differs>` (exit 1).
  stock.py marks LABEL MARK
      the marks answer alone: one COMPANY row, the book's GUID, ALTMSTID MARK, no ALTVCHID. `MARKS MET` (exit 0), else
      `STOP-MARKS: <what differs>` (exit 1). Whether the bytes equal row 1381-RB's answer at that mark is printed, not
      graded.
  stock.py created LABEL NAME BEFORE [POST]
      after the one Create: the marks answer at ALTMSTID 211 (210 plus one) and no ALTVCHID; the items answer holds every
      row of a-BEFORE-items.utf16le.xml unchanged (canonical form, matched by GUID) and exactly one row more, named NAME,
      whose GUID begins with the book's GUID and whose BRIDGECOMPANYGUID is the book's; the groups and units answers
      byte-equal to row 1381-RB's (selftest/a-G1.xml, a-U1.xml) with its one header counter <STOCKITEM>0</STOCKITEM>
      moved to <STOCKITEM>1</STOCKITEM> (lab 1381-B, RESULTS.md, The added comparison; VERIFIED one sitting); a pin
      file not as pinned, or without that counter exactly once, is NOT READ with STOP-PIN, exit 2. `CREATE MET` (exit 0), else `STOP-CREATE: <what differs>` (exit 1). Printed, not
      graded: the new row's ALTERID against the new mark (`ALTERID EQUALS THE NEW MARK: yes|no`), its MASTERID, its
      GUID's last block, and each copied field against the sibling's (`FIELD <name>: equal|differs`). With POST (the
      build's post answer, as client.py saved it, or local/run/<tag>-last.txt, which pb.py writes and which names it;
      a missing or wrong last file is NOT READ, exit 2): `TIE verification.guid equals the new row's GUID: yes|no`, also
      printed and not graded here (tools.py grades the build's own answer).
  stock.py --selftest SCRATCH
      the reader and the four graders on row 1381-RB's answers in selftest/, and on one-edit copies written to SCRATCH
      (under local/, or outside the row folder).

A file that is missing, empty, not UTF-16LE, or does not parse as a success ENVELOPE holding BODY/DATA/COLLECTION is
`NOT READ: <file>: <reason>` and exit 2: never "no rows". Rows are read only at ./BODY/DATA/COLLECTION/<ROW>: the CMPINFO
block above holds bare count lines with the same tag names, which are not rows. GUIDs are printed by their last block.
"""

import hashlib
import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent
BOOK_GUID = "bac2b5e9-ada9-43c0-b8f8-a2812a813fa1"  # BRIDGE STOCK CREATE LAB, as row 1381-RB's measure.py holds it
BOOK_MARK = 210  # ALTMSTID at BK-S's state (lab 1381-RB, M1 and M3)
SIBLING = "SC Sibling Goods"  # the book's one stock item (lab 1381-RB, I1)
KINDS = ("marks", "items", "groups", "units")
ROW_TAG = {"marks": "COMPANY", "items": "STOCKITEM", "groups": "STOCKGROUP", "units": "UNIT"}
# Row 1381-RB's answers (lab/1381-rb-answers at 02fb082f, answers/a-<label>.xml): sha256 and bytes.
PIN = {"marks": ("ed6554bcc9af34d808d6ee4df477803a8f22266c036aa9dd246abc909e4027e1", 3318),   # a-M1, mark 210
       "items": ("92508c8e43b9ad14e75551219291b70d5f9db326ae0299b602dc4c128de683a4", 8270),   # a-I1
       "groups": ("b57cf4dc5311ee18bc767d9a3a8f6fa1220cdae9f72461066a85964b5d84602a", 4170),  # a-G1
       "units": ("cb9d693327fb6b8b27c9449ee9f841cc12f8a4afe2598b38692a0f825f0d4f39", 4040)}   # a-U1
PIN_MARKS_211 = ("4e9f77ceaba1315dbbe2c340da3bdf30d6a8f9fca36145e24570f7fb53760f81", 3318)  # a-M2, after RB's raw Create
COPIED = ("PARENT", "BASEUNITS", "GSTAPPLICABLE", "GSTTYPEOFSUPPLY", "GSTDETAILS.LIST", "HSNDETAILS.LIST")
# check_r1.py's pattern (rows 1381-RA and 1381-RR): the characters XML forbids, raw or as references, but 9, 10, 13.
FORBIDDEN = re.compile(r'[\x00-\x08\x0b\x0c\x0e-\x1f]|&#(?:0*(?:[0-8]|1[124-9]|2\d|3[01])|x0*(?:[0-8bcef]|1[0-9a-f]));', re.I)


class NotRead(Exception):
    pass


def last_answer(arg):
    """POST given as local/run/<tag>-last.txt, which pb.py writes: the answer it names, run-b/answers/<tag>-post-<k>.json
    (k 1 to 4), beside that local/ folder. A missing file, another name or an absent answer is NotRead (exit 2): a STOP,
    never a guess among the four. Any other argument is returned as given."""
    p = pathlib.Path(arg)
    m = re.fullmatch(r"([a-z][a-z0-9]{0,7})-last\.txt", p.name)
    if not m:
        return arg
    try:
        name = p.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise NotRead(f"{arg}: {type(error).__name__}: STOP-LAST, pb.py named no last answer")
    if not re.fullmatch(rf"{m.group(1)}-post-[1-4]\.json", name):
        raise NotRead(f"{arg} names {name[:40]!r}, not {m.group(1)}-post-1 to 4: STOP-LAST")
    answer = p.resolve().parent.parent.parent / "run-b" / "answers" / name
    if not answer.is_file():
        raise NotRead(f"{arg} names {name}, which is not in run-b/answers: STOP-LAST")
    print(f"last answer: {name} (from {p.name})")
    return str(answer)


def tree(raw):
    """The root element of one answer's bytes (UTF-16LE, with or without a BOM), or NotRead with the reason."""
    if not raw:
        raise NotRead("empty answer")
    body = raw[2:] if raw[:2] == b"\xff\xfe" else raw
    try:
        text = body.decode("utf-16-le")
    except UnicodeDecodeError:
        raise NotRead("not UTF-16LE")
    try:
        return ET.fromstring(FORBIDDEN.sub("", text))
    except ET.ParseError as error:
        raise NotRead(f"does not parse ({error})")


def parse(raw):
    """The ENVELOPE of one read answer, or NotRead with the reason."""
    root = tree(raw)
    if root.tag != "ENVELOPE":
        raise NotRead(f"the root is {root.tag}, not ENVELOPE")
    if (root.findtext("./HEADER/STATUS") or "").strip() != "1":
        raise NotRead("HEADER/STATUS is not 1")
    if root.find("./BODY/DATA/COLLECTION") is None:
        raise NotRead("no BODY/DATA/COLLECTION")
    return root


def rows(root, tag):
    return root.findall(f"./BODY/DATA/COLLECTION/{tag}")


def canon(el):
    """check_r1.py's canon: tag, attributes, trimmed text, children in order."""
    attrs = "".join(f" {k}={v!r}" for k, v in sorted(el.attrib.items()))
    return f'<{el.tag}{attrs}>{(el.text or "").strip()}{"".join(canon(c) for c in el)}</{el.tag}>'


def text_of(row, tag):
    """A child's text as received, or None when the child is absent; a repeated child refuses."""
    found = row.findall(tag)
    if len(found) > 1:
        raise NotRead(f"{tag} appears {len(found)} times in one row")
    return None if not found else (found[0].text or "")


def digest(raw):
    return hashlib.sha256(raw).hexdigest(), len(raw)


def read(label, kind, root=ROOT):
    """The bytes of a-LABEL-<kind>.utf16le.xml in ROOT, and its parsed ENVELOPE; NotRead names the file."""
    name = f"a-{label}-{kind}.utf16le.xml"
    try:
        raw = (root / name).read_bytes()
    except OSError as error:
        raise NotRead(f"{name}: {type(error).__name__}")
    try:
        return raw, parse(raw)
    except NotRead as error:
        raise NotRead(f"{name}: {error}")


def marks_problems(envelope, mark):
    """What differs from one COMPANY row, the book's GUID, ALTMSTID MARK and no ALTVCHID ([] when met)."""
    found = rows(envelope, "COMPANY")
    if len(found) != 1:
        return [f"{len(found)} COMPANY rows, not 1 (a company other than the book is loaded, or none)"]
    row = found[0]
    guid = (text_of(row, "GUID") or "").strip()
    alt_m, alt_v = text_of(row, "ALTMSTID"), text_of(row, "ALTVCHID")
    problems = []
    if guid != BOOK_GUID:
        problems.append(f"the row's GUID ends {guid[-12:]!r}, not the book's")
    if alt_m is None or alt_m.strip() != str(mark):
        problems.append(f"ALTMSTID {None if alt_m is None else alt_m.strip()!r}, not '{mark}'")
    if alt_v is not None:
        problems.append(f"an ALTVCHID element ({alt_v.strip()!r}); the book has no voucher")
    return problems


def item_rows(envelope):
    """{GUID: (name, row)} of the STOCKITEM rows; a repeated GUID or a row without one refuses."""
    found = {}
    for row in rows(envelope, "STOCKITEM"):
        guid = (text_of(row, "GUID") or "").strip()
        if not guid or guid in found:
            raise NotRead(f"a STOCKITEM row with no GUID, or a GUID twice (ends {guid[-12:]!r})")
        found[guid] = (row.get("NAME"), row)
    return found


# Lab 1381-B, RESULTS.md, The added comparison; VERIFIED one sitting: after the one Create, the groups and units
# answers differ from the start in one character, outside their rows: the envelope's CMPINFO counter
# <STOCKITEM>0</STOCKITEM> became <STOCKITEM>1</STOCKITEM> (row 1381-RB's items answers, a-I1 and a-I2, show the same
# counter move). So after a Create each must equal its pin with exactly that counter moved, and nothing else.
COUNTER_BEFORE = "<STOCKITEM>0</STOCKITEM>".encode("utf-16-le")
COUNTER_AFTER = "<STOCKITEM>1</STOCKITEM>".encode("utf-16-le")
PIN_FILE = {"groups": "a-G1.xml", "units": "a-U1.xml"}


def pinned_after_create(kind):
    """Row 1381-RB's pinned answer for KIND with its one STOCKITEM header counter moved from 0 to 1."""
    name = f"selftest/{PIN_FILE[kind]}"
    try:
        pin = (ROOT / name).read_bytes()
    except OSError as error:
        raise NotRead(f"{name}: {type(error).__name__}: STOP-PIN")
    if digest(pin) != PIN[kind]:
        raise NotRead(f"{name} is not row 1381-RB's pinned answer: STOP-PIN")
    if pin.count(COUNTER_BEFORE) != 1:
        raise NotRead(f"{name} holds <STOCKITEM>0</STOCKITEM> {pin.count(COUNTER_BEFORE)} times, not once: STOP-PIN")
    return pin.replace(COUNTER_BEFORE, COUNTER_AFTER)


def grade_state(label, kinds, root=ROOT):
    """(lines, problems): marks at BOOK_MARK and each of KINDS byte-equal to its pin."""
    lines, problems = [], []
    for kind in kinds:
        raw, envelope = read(label, kind, root)
        have = digest(raw)
        equal = have == PIN[kind]
        lines.append(f"{kind}: {have[1]} B sha256 {have[0]}; equal to row 1381-RB's: {'yes' if equal else 'no'}; "
                     f"{len(rows(envelope, ROW_TAG[kind]))} {ROW_TAG[kind]} rows")
        if kind == "marks":
            problems += marks_problems(envelope, BOOK_MARK)
        if not equal:
            problems.append(f"{kind} not byte-equal to row 1381-RB's answer")
    return lines, problems


def grade_created(label, name, before, post=None, root=ROOT):
    """(lines, problems) after the one Create: see the module text."""
    lines, problems = [], []
    new_mark = BOOK_MARK + 1
    raw, envelope = read(label, "marks", root)
    have = digest(raw)
    lines.append(f"marks: {have[1]} B sha256 {have[0]}; equal to row 1381-RB's after its raw Create: "
                 f"{'yes' if have == PIN_MARKS_211 else 'no'}")
    problems += marks_problems(envelope, new_mark)
    _, env_before = read(before, "items", root)
    raw_after, env_after = read(label, "items", root)
    rows_before, rows_after = item_rows(env_before), item_rows(env_after)
    lines.append(f"items: {len(raw_after)} B sha256 {digest(raw_after)[0]}; rows before {len(rows_before)}, "
                 f"after {len(rows_after)}")
    for guid, (was, row) in rows_before.items():
        now = rows_after.get(guid)
        if now is None:
            problems.append(f"the earlier row {was!r} (GUID ending {guid[-12:]!r}) is missing")
        elif canon(now[1]) != canon(row):
            problems.append(f"the earlier row {was!r} changed")
    added = [g for g in rows_after if g not in rows_before]
    if len(added) != 1:
        problems.append(f"{len(added)} new STOCKITEM rows, not 1")
    else:
        guid = added[0]
        got, row = rows_after[guid]
        alter = (text_of(row, "ALTERID") or "").strip()
        master = (text_of(row, "MASTERID") or "").strip()
        company = (text_of(row, "BRIDGECOMPANYGUID") or "").strip()
        lines.append(f"new row: NAME {got!r}; GUID last block {guid.rsplit('-', 1)[-1]!r}; MASTERID {master!r}; "
                     f"ALTERID {alter!r}")
        lines.append(f"ALTERID EQUALS THE NEW MARK: {'yes' if alter == str(new_mark) else 'no'} "
                     f"(ALTERID {alter!r}, ALTMSTID now {new_mark} if the marks line above is met)")
        if got != name:
            problems.append(f"the new row is named {got!r}, not {name!r}")
        if not guid.startswith(BOOK_GUID + "-"):
            problems.append("the new row's GUID does not begin with the book's GUID")
        if company != BOOK_GUID:
            problems.append("the new row's BRIDGECOMPANYGUID is not the book's")
        sibling = [r for _, (n, r) in rows_before.items() if n == SIBLING]
        for field in COPIED:
            mine = [canon(c) for c in row.findall(field)]
            theirs = [canon(c) for c in sibling[0].findall(field)] if len(sibling) == 1 else None
            lines.append(f"FIELD {field}: {'equal' if mine == theirs else 'differs'} "
                         f"({len(mine)} in the new row, {'?' if theirs is None else len(theirs)} in the sibling)")
        if post is not None:
            post = last_answer(post)
            try:
                answer = json.loads(pathlib.Path(post).read_text(encoding="utf-8"))
                said = answer["response"]["result"]["structuredContent"]["result"]["verification"]["guid"]
            except (OSError, ValueError, KeyError, TypeError) as error:
                raise NotRead(f"{post}: the post answer's verification.guid ({type(error).__name__})")
            lines.append(f"TIE verification.guid equals the new row's GUID: {'yes' if said == guid else 'no'}")
    for kind in ("groups", "units"):
        raw, _ = read(label, kind, root)
        equal = raw == pinned_after_create(kind)
        lines.append(f"{kind}: equal to the start with the counter moved (STOCKITEM 0 to 1): {'yes' if equal else 'no'}")
        if not equal:
            problems.append(f"{kind} changed")
    return lines, problems


def report(lines, problems, met, stop):
    print("\n".join(lines))
    if problems:
        print(f"{stop}: " + "; ".join(problems))
        return 1
    print(met)
    return 0


def run(argv, root=ROOT):
    try:
        if len(argv) == 2 and argv[0] == "state":
            return report(*grade_state(argv[1], KINDS, root), "STATE MET", "STOP-STATE")
        if len(argv) == 2 and argv[0] == "unchanged":
            return report(*grade_state(argv[1], ("marks", "items"), root), "UNCHANGED MET", "STOP-UNCHANGED")
        if len(argv) == 3 and argv[0] == "marks" and argv[2].isdigit():
            raw, envelope = read(argv[1], "marks", root)
            have = digest(raw)
            pins = {BOOK_MARK: PIN["marks"], BOOK_MARK + 1: PIN_MARKS_211}
            line = (f"marks: {have[1]} B sha256 {have[0]}; equal to row 1381-RB's at mark {argv[2]}: "
                    f"{'yes' if pins.get(int(argv[2])) == have else 'no'}")
            return report([line], marks_problems(envelope, int(argv[2])), "MARKS MET", "STOP-MARKS")
        if len(argv) in (4, 5) and argv[0] == "created":
            return report(*grade_created(argv[1], argv[2], argv[3], argv[4] if len(argv) == 5 else None, root),
                          "CREATE MET", "STOP-CREATE")
    except NotRead as error:
        print(f"NOT READ: {error}")
        return 2
    print("usage: stock.py state LABEL | unchanged LABEL | marks LABEL MARK | created LABEL NAME BEFORE [POST] "
          "| --selftest SCRATCH")
    return 2


def selftest(scratch):
    scratch = pathlib.Path(scratch).resolve()
    if (scratch == ROOT or ROOT in scratch.parents) and (ROOT / "local") not in scratch.parents:
        print(f"FAILED READ: {scratch} is in the row folder but not under local/; the self-test writes nowhere else")
        return 2
    case_dir = next(scratch / f"stock-{n}" for n in range(1, 1000) if not (scratch / f"stock-{n}").exists())
    case_dir.mkdir(parents=True)
    fx = {k: (ROOT / "selftest" / f"a-{k}.xml").read_bytes() for k in ("M1", "M2", "I1", "I2", "G1", "U1")}
    right = total = 0

    def case(what, argv, files, want_exit, want_line):
        nonlocal right, total
        folder = case_dir / f"case-{total + 1}"
        folder.mkdir()
        for name, body in files.items():
            (folder / name).write_bytes(body)
        import contextlib
        import io
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = run(argv, folder)
        text = out.getvalue()
        good = code == want_exit and want_line in text
        total += 1
        right += good
        print(f"{'RIGHT' if good else 'WRONG'} {what}: exit {code}; {text.strip().splitlines()[-1] if text.strip() else ''}")

    def u16(raw, old, new, count=1):
        body = raw.decode("utf-16-le")
        assert body.count(old) >= count, old
        return body.replace(old, new, count).encode("utf-16-le")

    start = {"a-S-marks.utf16le.xml": fx["M1"], "a-S-items.utf16le.xml": fx["I1"],
             "a-S-groups.utf16le.xml": fx["G1"], "a-S-units.utf16le.xml": fx["U1"]}
    moved = {k: u16(fx[k], "<STOCKITEM>0</STOCKITEM>", "<STOCKITEM>1</STOCKITEM>") for k in ("G1", "U1")}
    after = {"a-Y-marks.utf16le.xml": fx["M2"], "a-Y-items.utf16le.xml": fx["I2"],
             "a-Y-groups.utf16le.xml": moved["G1"], "a-Y-units.utf16le.xml": moved["U1"]}
    case("the start state, row 1381-RB's M1 I1 G1 U1", ["state", "S"], start, 0, "STATE MET")
    case("the start state, one answer missing", ["state", "S"],
         {k: v for k, v in start.items() if "units" not in k}, 2, "NOT READ: a-S-units")
    case("the start state, an empty answer", ["state", "S"], {**start, "a-S-items.utf16le.xml": b""}, 2,
         "NOT READ: a-S-items.utf16le.xml: empty answer")
    case("the start state, a cut answer", ["state", "S"], {**start, "a-S-items.utf16le.xml": fx["I1"][:-40]}, 2,
         "does not parse")
    case("the start state, mark 211", ["state", "S"], {**start, "a-S-marks.utf16le.xml": fx["M2"]}, 1,
         "ALTMSTID '211', not '210'")
    case("the start state, an ALTVCHID element", ["state", "S"],
         {**start, "a-S-marks.utf16le.xml": u16(fx["M1"], "</ALTMSTID>", "</ALTMSTID><ALTVCHID> 1</ALTVCHID>")}, 1,
         "an ALTVCHID element")
    case("the start state, a second company loaded", ["state", "S"],
         {**start, "a-S-marks.utf16le.xml": u16(fx["M1"], "</COLLECTION>",
                                                "<COMPANY NAME=\"X\"><GUID>x</GUID></COMPANY></COLLECTION>")}, 1,
         "2 COMPANY rows, not 1")
    case("the start state, the items after a Create", ["state", "S"], {**start, "a-S-items.utf16le.xml": fx["I2"]}, 1,
         "items not byte-equal")
    case("the start state, a status 0 envelope", ["state", "S"],
         {**start, "a-S-groups.utf16le.xml": u16(fx["G1"], "<STATUS>1</STATUS>", "<STATUS>0</STATUS>")}, 2,
         "HEADER/STATUS is not 1")
    case("unchanged, marks and items as at the start", ["unchanged", "S"],
         {k: v for k, v in start.items() if "marks" in k or "items" in k}, 0, "UNCHANGED MET")
    case("unchanged, the items after a Create", ["unchanged", "S"], {**start, "a-S-items.utf16le.xml": fx["I2"]}, 1,
         "STOP-UNCHANGED")
    case("marks 210 at the start", ["marks", "S", "210"], start, 0, "MARKS MET")
    case("marks 211 after RB's Create", ["marks", "Y", "211"], after, 0, "MARKS MET")
    case("marks 211 asked, 210 read", ["marks", "S", "211"], start, 1, "STOP-MARKS")
    case("created, row 1381-RB's raw Create", ["created", "Y", "SC Copied Goods", "S"], {**start, **after}, 0,
         "CREATE MET")
    case("created, the ALTERID line", ["created", "Y", "SC Copied Goods", "S"], {**start, **after}, 0,
         "ALTERID EQUALS THE NEW MARK: yes")
    case("created, another name asked", ["created", "Y", "SC Bridge B Goods", "S"], {**start, **after}, 1,
         "named 'SC Copied Goods', not 'SC Bridge B Goods'")
    case("created, the mark not moved", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-marks.utf16le.xml": fx["M1"]}, 1, "ALTMSTID '210', not '211'")
    case("created, no new row", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-items.utf16le.xml": fx["I1"]}, 1, "0 new STOCKITEM rows, not 1")
    case("created, the sibling changed", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-items.utf16le.xml": u16(fx["I2"], "<ALTERID TYPE=\"Number\"> 210</ALTERID>",
                                                         "<ALTERID TYPE=\"Number\"> 212</ALTERID>")}, 1,
         "the earlier row 'SC Sibling Goods' changed")
    case("created, ALTERID not the new mark (recorded, not graded)", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-items.utf16le.xml": u16(fx["I2"], "<ALTERID TYPE=\"Number\"> 211</ALTERID>",
                                                         "<ALTERID TYPE=\"Number\"> 215</ALTERID>")}, 0,
         "ALTERID EQUALS THE NEW MARK: no")
    case("created, a group changed", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-groups.utf16le.xml": u16(moved["G1"], "SC Goods Group", "SC Goods Groop")}, 1,
         "groups changed")
    case("created, groups and units with the counter moved (lab 1381-B's Y reads)", ["created", "Y", "SC Copied Goods",
         "S"], {**start, **after}, 0, "units: equal to the start with the counter moved (STOCKITEM 0 to 1): yes")
    case("created, the groups counter not moved", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-groups.utf16le.xml": fx["G1"]}, 1, "STOP-CREATE: groups changed")
    case("created, the units counter at 2", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-units.utf16le.xml": u16(fx["U1"], "<STOCKITEM>0</STOCKITEM>",
                                                         "<STOCKITEM>2</STOCKITEM>")}, 1, "STOP-CREATE: units changed")
    case("created, the items answer cut", ["created", "Y", "SC Copied Goods", "S"],
         {**start, **after, "a-Y-items.utf16le.xml": fx["I2"][:100]}, 2, "NOT READ: a-Y-items.utf16le.xml")
    guid = BOOK_GUID + "-000000d1"
    post = {"response": {"result": {"structuredContent": {"result": {"verification": {"guid": guid}}}}}}
    (case_dir / "post.json").write_text(json.dumps(post), encoding="utf-8")
    case("created, the post's GUID tied", ["created", "Y", "SC Copied Goods", "S", str(case_dir / "post.json")],
         {**start, **after}, 0, "TIE verification.guid equals the new row's GUID: yes")
    post["response"]["result"]["structuredContent"]["result"]["verification"]["guid"] = BOOK_GUID + "-000000d2"
    (case_dir / "post-other.json").write_text(json.dumps(post), encoding="utf-8")
    case("created, the post's GUID another", ["created", "Y", "SC Copied Goods", "S",
                                              str(case_dir / "post-other.json")],
         {**start, **after}, 0, "TIE verification.guid equals the new row's GUID: no")
    case("created, the post answer unreadable", ["created", "Y", "SC Copied Goods", "S", str(case_dir / "none.json")],
         {**start, **after}, 2, "NOT READ")
    post["response"]["result"]["structuredContent"]["result"]["verification"]["guid"] = guid
    (case_dir / "lastrow" / "local" / "run").mkdir(parents=True)
    (case_dir / "lastrow" / "run-b" / "answers").mkdir(parents=True)
    (case_dir / "lastrow" / "run-b" / "answers" / "y1-post-2.json").write_text(json.dumps(post), encoding="utf-8")
    last = case_dir / "lastrow" / "local" / "run" / "y1-last.txt"
    case("created, no last file from pb.py", ["created", "Y", "SC Copied Goods", "S", str(last)], {**start, **after}, 2,
         "STOP-LAST")
    last.write_text("y1-post-2.json", encoding="utf-8")
    case("created, the post named by pb.py's last file", ["created", "Y", "SC Copied Goods", "S", str(last)],
         {**start, **after}, 0, "TIE verification.guid equals the new row's GUID: yes")
    last.write_text("y1-post-5.json", encoding="utf-8")
    case("created, a last file naming no post 1 to 4", ["created", "Y", "SC Copied Goods", "S", str(last)],
         {**start, **after}, 2, "STOP-LAST")
    print(f"{total} cases, {right} right")
    return 0 if right == total else 1


def main(argv):
    if len(argv) == 2 and argv[0] == "--selftest":
        return selftest(argv[1])
    return run(argv)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
