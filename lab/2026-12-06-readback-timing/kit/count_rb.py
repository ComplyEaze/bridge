#!/usr/bin/env python3
# count_rb.py ANSWER...: for each answer timed.py wrote, its bytes, its sha256 and its rows, read with expat (never a
# text search). A row is a VOUCHER element directly under COLLECTION. For each answer it prints at most three rows
# (GUID, VOUCHERNUMBER, DATE, VOUCHERTYPENAME) and the number of ALLLEDGERENTRIES.LIST under them. An answer that does
# not parse is reported as UNPARSED with expat's message, never as 0 rows; a name that has a .pending file beside it
# is reported as NO ANSWER, never as 0 rows. The last line says whether all answers given to one call are
# byte-equal. Output stays bounded: a few lines per answer.
# Tally writes control characters as numeric references XML 1.0 refuses; each is blanked with spaces before expat
# reads the text, as S7's count7.py does.
# Example: python3 -I count_rb.py a-r1a-1a-R1a-readback-year.xml a-r1a-1b-R1a-readback-year.xml
import hashlib, pathlib, re, sys
import xml.parsers.expat


def text_of(raw):
    if raw[:2] == b"\xff\xfe":
        text = raw[2:].decode("utf-16-le")
    elif len(raw) > 1 and raw[1:2] == b"\x00":
        text = raw.decode("utf-16-le")
    else:
        text = raw.decode("utf-8")
    return re.sub(r"&#(\d+);", lambda m: " " * len(m.group(0))
                  if int(m.group(1)) < 32 and m.group(1) not in ("9", "10", "13") else m.group(0), text)


def rows_of(text):
    stack, rows, current, field = [], [], None, None
    def start(name, attrs):
        nonlocal current, field
        if name == "VOUCHER" and stack and stack[-1] == "COLLECTION":
            current = {"_legs": 0}
            rows.append(current)
        elif current is not None:
            if name == "ALLLEDGERENTRIES.LIST" and stack and stack[-1] == "VOUCHER":
                current["_legs"] += 1
            if stack and stack[-1] == "VOUCHER" and name in ("GUID", "VOUCHERNUMBER", "DATE", "VOUCHERTYPENAME"):
                field = name
                current.setdefault(name, "")
        stack.append(name)
    def end(name):
        nonlocal current, field
        stack.pop()
        if name == field:
            field = None
        if name == "VOUCHER" and stack and stack[-1] == "COLLECTION":
            current = None
    def chars(data):
        if current is not None and field is not None:
            current[field] += data
    parser = xml.parsers.expat.ParserCreate()
    parser.StartElementHandler, parser.EndElementHandler, parser.CharacterDataHandler = start, end, chars
    parser.Parse(text, True)
    return rows


hashes = []
for name in sys.argv[1:]:
    path = pathlib.Path(name)
    if pathlib.Path(name + ".pending").exists() or not path.exists():
        print(f"{name}: NO ANSWER (pending or missing), not 0 rows")
        hashes.append(None)
        continue
    raw = path.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    hashes.append(digest)
    print(f"{name}: {len(raw)} bytes, sha256 {digest}")
    try:
        text = text_of(raw)
        if "Unknown Request" in text:
            print("  UNKNOWN REQUEST: Tally did not run this request")
        rows = rows_of(text)
    except (UnicodeDecodeError, xml.parsers.expat.ExpatError) as error:
        print(f"  UNPARSED: {error}")
        continue
    print(f"  rows {len(rows)}")
    for row in rows[:3]:
        print("  row: GUID {GUID} number {VOUCHERNUMBER} date {DATE} type {VOUCHERTYPENAME} ledger entries {_legs}"
              .format(**{"GUID": "-", "VOUCHERNUMBER": "-", "DATE": "-", "VOUCHERTYPENAME": "-", **row}))
    if len(rows) > 3:
        print(f"  ({len(rows) - 3} more rows not printed)")
if len(hashes) > 1:
    same = None not in hashes and len(set(hashes)) == 1
    print(f"answers byte-equal to each other: {'yes' if same else 'no'} ({len(hashes)} given)")
