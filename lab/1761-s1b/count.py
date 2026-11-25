# -*- coding: ascii -*-
# count.py ANSWER...: row 1761-S1b's reader of raw Tally answers (LAB-COMMON C4), by an XML parser, never a text search.
# Its decoding, its forbidden-character rule and its --before-write and --same-row checks are row 2569-S's count8.py
# (lab/2569-s-sheet at cd80f722); the kinds are this row's, and every failed read exits 2 (count8.py exited 1).
# The kind is the first letter of the request's name inside the answer's name (a-<label>-<request>; a label holds no '-'):
#   M- marks: each COMPANY row: whether its GUID is the book's, ALTVCHID, ALTMSTID, BOOKSFROM, LASTVOUCHERDATE.
#   L- a voucher window: each VOUCHER row, sorted by MASTERID: DATE, VOUCHERTYPENAME, VOUCHERNUMBER, MASTERID, whether
#      its GUID begins with the book's, NARRATION (as read, with its length), then each ledger entry (LEDGERNAME,
#      ISDEEMEDPOSITIVE, AMOUNT). At most 20 rows are printed; the count is always printed.
#   K- one ledger by name: each LEDGER row's NAME (as read) and PARENT.
#   I- an import: every counter Tally returned and every LINEERROR.
# Every read answer (all but I) prints its HEADER/STATUS and every LINEERROR first.
# count.py --before-write S1 M: M holds exactly one COMPANY row, with the GUID of S1's one row.
# count.py --same-row S1 M: as --before-write, and ALTVCHID and ALTMSTID also equal S1's.
# count.py --marks M V A [D]: M holds exactly one COMPANY row, the book's, with ALTVCHID V and ALTMSTID A (and, when D is
#   given, LASTVOUCHERDATE D).
# Exit: 0 read (and, for a check, it passed); 1 a check's values differ (a STOP, but not a failed read); 2 a failed read:
# an answer that does not decode or parse, has no BODY/DATA/COLLECTION (or, for I, no counters), or a name with no kind.
# A failed read is never "0 rows". Example: python -I count.py a-s1-M-marks.xml
import pathlib
import re
import sys
import xml.etree.ElementTree as ET

FORBIDDEN = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f]|&#(?:x0*(?:[0-8bcef]|1[0-9a-f])|0*(?:[0-8]|1[124-9]|2[0-9]|3[01]));", re.I)
BOOK = "b52de336-8552-4d40-9221-60aa64d3c1f1"
COUNTERS = ["CREATED", "ALTERED", "DELETED", "LASTVCHID", "LASTMID", "COMBINED", "IGNORED", "ERRORS", "CANCELLED",
            "EXCEPTIONS"]


def failed(why):
    print("STOP: " + why)
    sys.exit(2)


def parse(path):
    try:
        raw = path.read_bytes()
    except OSError as error:
        failed("%s unreadable (%s); the read failed, it did not find nothing" % (path.name, type(error).__name__))
    body = raw[2:] if raw[:2] == b"\xff\xfe" else raw
    try:
        text = FORBIDDEN.sub("", body.decode("utf-16-le"))
        text = re.sub(r"^\s*<\?xml[^>]*\?>", "", text)
        return ET.fromstring(text), len(raw)
    except (UnicodeDecodeError, ET.ParseError) as error:
        failed("%s does not decode or parse (%s); the read failed" % (path.name, type(error).__name__))


def named(text):
    # A name is never trimmed; a trailing line break shows as \r\n, and its length is printed.
    text = text or ""
    return "%s (%d chars)" % (text.encode("ascii", "backslashreplace").decode("ascii").replace("\r", "\\r").replace("\n", "\\n"),
                              len(text))


def value(node, tag):
    found = [child for child in node if child.tag == tag]
    if not found:
        return "<absent>"
    if len(found) > 1:
        return "<%d times>" % len(found)
    text = "".join(found[0].itertext()).strip()
    return text if len(text) <= 40 else "<%d chars>" % len(text)


def status(root):
    found = root.find("HEADER/STATUS")
    print("  STATUS", "<absent>" if found is None else repr((found.text or "").strip()))
    for error in root.iter("LINEERROR"):
        print("  LINEERROR", named("".join(error.itertext())))


def rows(root, tag):
    collection = root.find("BODY/DATA/COLLECTION")
    if collection is None:
        failed("no BODY/DATA/COLLECTION in the answer; the request failed, it did not find nothing")
    return [child for child in collection if child.tag == tag]


def master_id(row):
    text = value(row, "MASTERID")
    return int(text) if text.isdigit() else -1


def report(path):
    root, size = parse(path)
    kind = path.name.split("-", 2)[-1][:1]
    print("== %s: %d bytes" % (path.name, size))
    if kind == "I":
        result = root if root.tag == "RESPONSE" else root.find(".//IMPORTRESULT")
        print("  root", root.tag)
        for error in root.iter("LINEERROR"):
            print("  LINEERROR", named("".join(error.itertext())))
        if result is None or any(value(result, tag) == "<absent>" for tag in ("CREATED", "ERRORS")):
            failed("no import counters in the answer; the request failed")
        for tag in COUNTERS:
            print("  %s %s" % (tag, value(result, tag)))
        return
    status(root)
    if kind == "M":
        found = rows(root, "COMPANY")
        for company in found:
            guid = (company.findtext("GUID") or "").strip()
            print("  COMPANY: GUID is the book's:", "yes" if guid == BOOK else "no", "ALTVCHID", value(company, "ALTVCHID"),
                  "ALTMSTID", value(company, "ALTMSTID"), "BOOKSFROM", value(company, "BOOKSFROM"),
                  "LASTVOUCHERDATE", value(company, "LASTVOUCHERDATE"))
        print("  COMPANY rows:", len(found))
    elif kind == "L":
        found = sorted(rows(root, "VOUCHER"), key=master_id)
        print("  VOUCHER rows:", len(found))
        for row in found[:20]:
            guid = (row.findtext("GUID") or "").strip()
            print("   ", value(row, "DATE"), value(row, "VOUCHERTYPENAME"), "number", value(row, "VOUCHERNUMBER"), "MASTERID",
                  value(row, "MASTERID"), "GUID is the book's:", "yes" if guid.startswith(BOOK) else "no",
                  "NARRATION", named(row.findtext("NARRATION")))
            for entry in (e for e in row if e.tag in ("ALLLEDGERENTRIES.LIST", "LEDGERENTRIES.LIST")):
                print("      ", named(entry.findtext("LEDGERNAME")), "ISDEEMEDPOSITIVE", value(entry, "ISDEEMEDPOSITIVE"),
                      "AMOUNT", value(entry, "AMOUNT"))
    elif kind == "K":
        found = rows(root, "LEDGER")
        print("  LEDGER rows:", len(found))
        for row in found[:20]:
            name = [child for child in row if child.tag == "NAME"]
            print("   NAME", named(row.get("NAME") if not name else "".join(name[0].itertext())), "PARENT", value(row, "PARENT"))
    else:
        failed("%s: no kind for this name" % path.name)


def company_row(path):
    root, _ = parse(path)
    found = rows(root, "COMPANY")
    if len(found) != 1:
        print("STOP: %s holds %d COMPANY rows, not one" % (path.name, len(found)))
        sys.exit(1)
    return tuple((found[0].findtext(tag) or "").strip() for tag in ("GUID", "ALTVCHID", "ALTMSTID", "LASTVOUCHERDATE"))


def compare(first, later, marks):
    a, b = company_row(first), company_row(later)
    width = 3 if marks else 1
    print("== %s against %s: GUID is the book's %s, ALTVCHID %s against %s, ALTMSTID %s against %s" % (
        later.name, first.name, b[0] == BOOK, b[1], a[1], b[2], a[2]))
    if a[0] != BOOK or a[:width] != b[:width]:
        print("STOP: the COMPANY row differs")
        sys.exit(1)
    print("  equal" if marks else "  one COMPANY row, the book's: the write may be sent")


def expect_marks(path, vch, mst, last):
    row = company_row(path)
    got = (row[0] == BOOK, row[1], row[2]) + ((row[3],) if last else ())
    want = (True, vch, mst) + ((last,) if last else ())
    print("== %s: book's GUID %s, ALTVCHID %s, ALTMSTID %s%s; expected ALTVCHID %s, ALTMSTID %s%s" % (
        path.name, got[0], got[1], got[2], ", LASTVOUCHERDATE %s" % row[3], vch, mst,
        ", LASTVOUCHERDATE %s" % last if last else ""))
    if got != want:
        print("STOP: the marks differ from the step's EXPECT")
        sys.exit(1)
    print("  as expected")


def main(args):
    if args[:1] in (["--before-write"], ["--same-row"]) and len(args) == 3:
        compare(pathlib.Path(args[1]), pathlib.Path(args[2]), args[0] == "--same-row")
    elif args[:1] == ["--marks"] and len(args) in (4, 5):
        expect_marks(pathlib.Path(args[1]), args[2], args[3], args[4] if len(args) == 5 else None)
    elif args and not args[0].startswith("--"):
        for name in args:
            report(pathlib.Path(name))
    else:
        failed("usage: see the header of count.py")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
