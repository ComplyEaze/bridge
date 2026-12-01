#!/usr/bin/env python3
"""Check row 1381-B's sheet: file references, arms, the one launch, the literal start lines, the held lines, the words,
and the complete three-column manifest.

Row 2162-PA's check_sheet.py (lab/2162-pa-sheet at f682a6aa) with these changes for row 1381-B: this row's arms (N, Y)
and second calls; its one launch LB with its six settings (master writes on, the only way the stock tools are served:
src-tauri/src/agent.rs:527-533, 632-636 at 1b08e957); the client start line reading the exe path and hash from
BUILD.txt within the line; the three pb.py start lines; the held lines of pb.py, boxcheck.py, box.ps1 and client.py; a
scan of RUN-SHEET.md for GUID-shaped text, the two words the row's rules bar, and a closing keyword before an issue
number; the folders and top-level files this row's sitting writes skipped by name; `--filled`, which exits 1 while
BUILD.txt holds a <TO FILL>; and `--manifest`, which prints the manifest SHA256.txt must hold (nothing is written).
Exit 0 all checks pass; 1 a check failed; 2 a file could not be read.
"""

import hashlib
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent
SUFFIXES = (".py", ".xml", ".json", ".md", ".txt", ".ps1")
ROW = re.compile(r"([0-9a-f]{64})  ([0-9]+)  (.+)")
ARMS = ("N", "Y")
# What the lab adds (local/), the build's exe (exe/) and what the sitting writes, by name.
SKIP_DIRS = {"local", "evidence", "exe", "backup-1", "run-b", "data-b"}
SKIP_FILES = re.compile(r"kept-local\.txt|restore-plan\.txt"
                        r"|a-[A-Za-z0-9]+-(?:marks|items|groups|units)\.utf16le\.xml|log-[A-Za-z0-9]+\.txt")
SETTINGS = {"BRIDGE_AGENT_ENABLE_WRITES": "true", "BRIDGE_AGENT_ENABLE_MASTER_WRITES": "true",
            "BRIDGE_TERMS_ACCEPTED": "true", "BRIDGE_TALLY_HOST": "127.0.0.1", "BRIDGE_TALLY_PORT": "9001",
            "BRIDGE_AGENT_DATA_DIR": "C:\\bridge-lab\\1381-b\\data-b\\"}
LINES = (
    'cd /c/bridge-lab/1381-b && python -I -X utf8 build.py exe > evidence/run-b-exe.txt 2>&1; echo "exit $?" >> evidence/run-b-exe.txt; cat evidence/run-b-exe.txt',
    "cd /c/bridge-lab/1381-b && cp launch/LB-launch-env.json run-b/launch-env.json && grep '  launch/LB-launch-env.json$' SHA256.txt | awk '{print $1\"  run-b/launch-env.json\"}' | sha256sum -c - > evidence/run-b-launch-file.txt 2>&1; echo \"exit $?\" >> evidence/run-b-launch-file.txt; cat evidence/run-b-launch-file.txt",
    '( cd /c/bridge-lab/1381-b && E=$(python -I -X utf8 build.py field "EXE PATH") && X=$(python -I -X utf8 build.py field "EXE SHA256") && python -I -X utf8 client.py "C:/bridge-lab/1381-b/run-b" "$E" "$X" < /dev/null > evidence/run-b-client-out.txt 2> evidence/run-b-client-err.txt; echo "client exit $?" >> evidence/run-b-launch.txt )',
    '( cd /c/bridge-lab/1381-b && python -I -X utf8 pb.py n1 No 03-prepare-no.json < /dev/null > evidence/pb-n1.txt 2>&1; echo "pb exit $?" >> evidence/pb-n1.txt )',
    '( cd /c/bridge-lab/1381-b && python -I -X utf8 pb.py y1 Yes 05-prepare-yes.json < /dev/null > evidence/pb-y1.txt 2>&1; echo "pb exit $?" >> evidence/pb-y1.txt )',
    '( cd /c/bridge-lab/1381-b && python -I -X utf8 pb.py a1 none 05-prepare-yes.json < /dev/null > evidence/pb-a1.txt 2>&1; echo "pb exit $?" >> evidence/pb-a1.txt )',
)
# The lines that keep the box from being pressed but by a passed check, and the launch's one allowance.
HELD = (("pb.py", "see, by = ('20', '30') if ans == 'none' else ('60', '90')"),
        ("pb.py", "GUARD PASSED: boxcheck.py started"),
        ("boxcheck.py", "    answer(tag, ans if ok else None, out)\n"),
        ("box.ps1", "if ($choice -ne 'Yes' -and $choice -ne 'No' -and $choice -ne 'Cancel') { Log \"NO VALID ANSWER by $AnswerBy s"),
        ("client.py", "FORBIDDEN = ('BRIDGE_AGENT_ENABLE_BATCH_POST', 'BRIDGE_AGENT_REDACTION', 'BRIDGE_AGENT_MAX_BYTES')"))
GUID_SHAPE = re.compile(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
BARRED = re.compile(r"\b(?:" + "|".join(("off" "line", "fr" "ee")) + r")\b", re.IGNORECASE)  # split so no scan reads the words
CLOSING = re.compile(r"\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\s*:?\s*#\d+", re.IGNORECASE)
SEND = re.compile(r"`([A-Za-z0-9]+)`: `([^`]+)`")
ANSWER = re.compile(r"\b(a-[A-Za-z0-9]+-(?:marks|items|groups|units)\.utf16le\.xml)\b")


def skipped(rel):
    return rel.parts[0] in SKIP_DIRS or (len(rel.parts) == 1 and bool(SKIP_FILES.fullmatch(rel.name)))


def references(text):
    missing = []
    for token in re.findall(r"`([^`]+)`", text):
        if any(mark in token for mark in ("*", "<", ">", ":", "$")) or any(c.isspace() for c in token):
            continue
        name = token.replace("\\", "/")
        if name.startswith(("/", "../", "src-tauri/", "lab/", "docs/", "tests/")) or not name.endswith(SUFFIXES):
            continue
        cands = [name, "calls/" + name, "selftest/" + name, "launch/" + name]
        rel = pathlib.PurePosixPath(name)
        if skipped(rel) or name.startswith(("run-b/", "data-b/")):
            continue
        if not any((ROOT / c).is_file() for c in cands):
            missing.append(name)
    return sorted(set(missing))


def section(text, title):
    start = text.find(f"\n## {title}\n")
    if start < 0:
        return ""
    end = text.find("\n## ", start + 1)
    return text[start:] if end < 0 else text[start:end]


def sheet_checks(text):
    errors = []
    table, steps, decides = section(text, "Questions and arms"), section(text, "Steps"), section(text, "Decides")
    for arm in ARMS:
        if f"\n| {arm} |" not in table:
            errors.append(f"arm {arm} missing from the arm table")
        if not re.search(rf"\*\*{arm}: ", steps):
            errors.append(f"arm {arm} has no step heading")
        if not re.search(rf"\b{arm}\b", decides):
            errors.append(f"arm {arm} missing from Decides")
    for line in LINES:
        if text.count(line) != 1:
            errors.append(f"the sheet does not hold exactly once the line {line[:90]!r}")
    for name, line in HELD:
        try:
            held = (ROOT / name).read_text(encoding="utf-8").count(line)
        except OSError as e:
            held = f"unreadable ({e})"
        if held != 1:
            errors.append(f"{name} does not hold exactly once {line.strip()[:60]!r} (found {held})")
    try:
        launch = json.loads((ROOT / "launch" / "LB-launch-env.json").read_text(encoding="utf-8"))
        if launch != SETTINGS:
            errors.append("launch LB: settings differ from the six this row allows")
    except (OSError, ValueError) as e:
        errors.append(f"launch LB: launch file unreadable ({e})")
    for match in GUID_SHAPE.finditer(text):
        errors.append(f"GUID-shaped text in RUN-SHEET.md: {match.group(0)[:8]}...")
    for match in BARRED.finditer(text):
        errors.append(f"a barred word in RUN-SHEET.md: {match.group(0)!r}")
    for match in CLOSING.finditer(text):
        errors.append(f"a closing keyword before an issue number in RUN-SHEET.md: {match.group(0)!r}")
    if "<TO FILL" in text:
        errors.append("RUN-SHEET.md holds a <TO FILL>; only BUILD.txt may")
    sends = {f"a-{label}-{name}" for label, files in SEND.findall(text) for name in files.split()}
    for token in set(ANSWER.findall(text)):
        if "<" not in token and token not in sends:
            errors.append(f"answer read but never sent: {token}")
    errors += [f"RUN-SHEET.md names missing input: {name}" for name in references(text)]
    return errors


def actual_files():
    out = {}
    for path in ROOT.rglob("*"):
        rel = path.relative_to(ROOT)
        if not path.is_file() or rel.as_posix() == "SHA256.txt" or skipped(rel):
            continue
        out[rel.as_posix()] = path
    return out


def manifest():
    errors, entries = [], {}
    for line in (ROOT / "SHA256.txt").read_text(encoding="utf-8").splitlines():
        match = ROW.fullmatch(line)
        if not match:
            errors.append(f"bad manifest row: {line!r}")
            continue
        digest, size, name = match.groups()
        pure = pathlib.PurePosixPath(name)
        if name in entries or pure.is_absolute() or ".." in pure.parts:
            errors.append(f"duplicate or unsafe path: {name}")
            continue
        entries[name] = (digest, int(size))
    actual = actual_files()
    errors += [f"manifest names missing file: {n}" for n in sorted(set(entries) - set(actual))]
    errors += [f"file absent from manifest: {n}" for n in sorted(set(actual) - set(entries))]
    for name, path in actual.items():
        raw = path.read_bytes()
        if name in entries and entries[name] != (hashlib.sha256(raw).hexdigest(), len(raw)):
            errors.append(f"hash or size differs: {name}")
    return entries, errors


def main(argv):
    if argv == ["--manifest"]:
        for name, path in sorted(actual_files().items()):
            raw = path.read_bytes()
            print(f"{hashlib.sha256(raw).hexdigest()}  {len(raw)}  {name}")
        return 0
    try:
        text = (ROOT / "RUN-SHEET.md").read_text(encoding="utf-8")
        entries, errors = manifest()
        build = (ROOT / "BUILD.txt").read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as e:
        print(f"FAILED READ: {type(e).__name__}: {e}")
        return 2
    errors += sheet_checks(text)
    if argv == ["--filled"] and "<TO FILL" in build:
        errors.append("BUILD.txt still holds <TO FILL>: STOP-BUILD-UNFILLED")
    elif argv not in ([], ["--filled"]):
        print("usage: check_sheet.py [--filled | --manifest]")
        return 2
    if errors:
        for error in errors[:100]:
            print("ERROR", error)
        return 1
    print(f"OK: SHA256.txt matches every one of {len(entries)} sheet files; every file RUN-SHEET.md names exists")
    print(f"OK: arms {', '.join(ARMS)} each in the table, Steps and Decides; the {len(LINES)} start lines once each; "
          f"the {len(HELD)} held lines once each; launch LB with its six settings")
    print("OK: no GUID-shaped text, no barred word and no closing keyword before an issue number in RUN-SHEET.md"
          + ("; BUILD.txt filled" if argv == ["--filled"] else ""))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
