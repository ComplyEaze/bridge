# -*- coding: ascii -*-
# Lab helper (row 1761-S1b; not product code). Python 3.10, standard library only. ASCII source.
# One file for the row's own Python acts, each a subcommand with a fixed interface:
#   stmt ARM OUT            write arm ARM's synthetic CSV statement to OUT (new file), only if its bytes hash to the
#                           SHA-256 pinned below; prints the hash
#   ans ANSWER              print the graded lines of one answer client.py saved (bounded)
#   answers ARM OPEN OUT    from the open parse answer OPEN, write the parse call with this arm's cash answers
#   build ARM PARSE OUT     from the answered parse answer PARSE, write the build_import_xml call
#   post BUILD OUT          from arm B's build answer, write one post_import call
#   verify BUILD OUT        from arm B's build answer, write the verify_import call
#   box BUILD TEXT LIST     compare the box text TEXT (boxtext.ps1's -TextOut file) with the text the code
#                           builds for arm B's batch (agent_import_post.rs and tally/approved_import.rs, ported below),
#                           and boxtext.ps1's listing LIST with the box the code shows: one box, the code's title, not
#                           minimised, and the buttons Yes, No and Cancel by their control ids
#   age WATCH               the whole seconds from the helper's creation (boxwatch.ps1's HELPER line in WATCH) to
#                           this computer's UTC clock now
#   selftest                every check of this file against fixed inputs, the Rust test literal included
# Call files are written to OUT, which must end in .json.part and must not exist; the line printed gives the
# file's SHA-256 for ops.ps1 -Op commit.
# Exit: 0 done (or, for box, the texts are equal; for selftest, no case wrong); 1 box: the texts differ, or a
# selftest case is wrong; 2 a failed read or refused input (a typed STOP line names why). Exit 2 is never
# "nothing found".
import hashlib
import json
import os
import re
import sys

BOOK = "b52de336-8552-4d40-9221-60aa64d3c1f1"
BOOK_NAME = "BRIDGE CASHPAY LAB"
ROW_DIR = "C:/bridge-lab/1761-s1b"
LABEL = "CSV 5678"
BANK = "BRIDGE Bank A"
SUSPENSE = "BRIDGE Suspense"
ORIGIN = "http://127.0.0.1:9001"
BATCH = re.compile(r"bridge-[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
PROPOSALS = re.compile(r"statement-[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
TXN = re.compile(r"st-[0-9]{8}-[0-9a-f]{16}")
HEX64 = re.compile(r"[0-9a-f]{64}")
EM_DASH = "\u2014"
ELLIPSIS = "\u2026"

# The two arms differ in one figure only: the Cash deposit's amount.
ARMS = {
    "R": {"cash": "7,200.00", "bal1": "57,200.00", "bal2": "60,200.00", "closing": "60,200.00"},
    "B": {"cash": "6,000.00", "bal1": "56,000.00", "bal2": "59,000.00", "closing": "59,000.00"},
}
PETTY = "3,000.00"
# Each deposit's date and the cash ledger its answer names.
ANSWERED = (("2026-03-25", "Cash"), ("2026-03-27", "Petty Cash"))
STMT_SHA256 = {
    "R": "c0e0c8df025886737b236cc837aa429152cc685390a301e728b07d580527be64",
    "B": "6e776f865a188302dcc38228b0361ceb03cb9e3f9b2504f7b7e0ae7892603fb8",
}


def stop(why):
    print("STOP: " + why)
    sys.exit(2)


def plain(amount):
    """'6,000.00' as the plain decimal a parse answer prints ('6000.00')."""
    return amount.replace(",", "")


def statement(arm):
    a = ARMS[arm]
    lines = [
        '"","","Account Statement"',
        '"SYNTHETIC CASHPAY LAB","","","","Currency","INR"',
        '"1 SYNTHETIC ROAD","","","","Account No.","0000005678"',
        "",
        '"Sl. No.","Transaction Date","Value Date","Description","Chq /Ref No.","Amount","Dr / Cr","Balance","Dr / Cr"',
        '"1","25-03-2026 11:00:00","25-03-2026","CASH DEPOSIT","","%s","CR","%s","CR"' % (a["cash"], a["bal1"]),
        '"2","27-03-2026 11:00:00","27-03-2026","CASH DEPOSIT","","%s","CR","%s","CR"' % (PETTY, a["bal2"]),
        '"Closing Balance","as on 31/03/2026 INR %s"' % a["closing"],
    ]
    return ("\n".join(lines) + "\n").encode("ascii")


def parse_arguments(arm):
    return {"statement_path": "%s/stmt-%s.csv" % (ROW_DIR, arm), "controls_source": "prior_statement",
            "opening_balance": "50,000.00", "closing_balance": ARMS[arm]["closing"], "account_label": LABEL,
            "bank_ledger": BANK, "suspense_ledger": SUSPENSE}


def load(path):
    try:
        with open(path, encoding="utf-8") as f:
            body = json.load(f)
    except (OSError, ValueError) as e:
        stop("unreadable answer %s (%s)" % (path, type(e).__name__))
    if not isinstance(body, dict) or "response" not in body or "tool" not in body:
        stop("not a client answer: no tool or response")
    return body


def result_of(body, tool):
    if body.get("tool") != tool:
        stop("not a %s answer" % tool)
    res = (body.get("response") or {}).get("result")
    if not isinstance(res, dict) or not isinstance(res.get("structuredContent"), dict):
        stop("the answer holds no structuredContent")
    if res.get("isError") is not False:
        stop("the answer is an error or has no isError False")
    inner = res["structuredContent"].get("result")
    if not isinstance(inner, dict):
        stop("the answer holds no result object")
    return res["structuredContent"], inner


def write_call(out, tool, arguments):
    if not out.endswith(".json.part"):
        stop("OUT must end in .json.part")
    if os.path.exists(out) or os.path.exists(out[:-5]):
        stop("exists: " + out)
    text = json.dumps({"tool": tool, "arguments": arguments})
    with open(out, "x", encoding="ascii", newline="") as f:
        f.write(text)
    with open(out, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    print("wrote %s %d bytes sha256 %s" % (out, len(text), digest))
    return text


def answered_questions(arm, opened):
    """The two open cash questions of an arm's open parse, each with the cash ledger the row answers."""
    if opened.get("tool") != "parse_bank_statement_csv" or opened.get("arguments") != parse_arguments(arm):
        stop("not this arm's open parse (tool or arguments differ)")
    _, inner = result_of(opened, "parse_bank_statement_csv")
    questions = inner.get("cash_questions")
    if inner.get("cash_questions_open") != 2 or not isinstance(questions, list) or len(questions) != 2:
        stop("the open parse does not hold exactly two open cash questions")
    amounts = {"2026-03-25": plain(ARMS[arm]["cash"]), "2026-03-27": plain(PETTY)}
    rows = []
    for (date, ledger), q in zip(ANSWERED, sorted(questions, key=lambda q: str(q.get("date")))):
        if q.get("date") != date or q.get("movement") != "deposit" or q.get("amount") != amounts[date]:
            stop("question for %s: date, movement or amount differs" % date)
        if not isinstance(q.get("bridge_txn_id"), str) or not TXN.fullmatch(q["bridge_txn_id"]):
            stop("question for %s: bridge_txn_id is not st-<date>-<16 hex>" % date)
        offered = [a.get("answer") for a in q.get("answers") or []]
        if "own_cash_box" not in offered:
            stop("question for %s does not offer own_cash_box" % date)
        rows.append({"bridge_txn_id": q["bridge_txn_id"], "answer": "own_cash_box", "ledger": ledger})
    return rows


def answers_cmd(arm, open_path, out):
    arguments = dict(parse_arguments(arm))
    arguments["cash_answers"] = answered_questions(arm, load(open_path))
    write_call(out, "parse_bank_statement_csv", arguments)


def build_cmd(arm, parse_path, out):
    body = load(parse_path)
    args = body.get("arguments") or {}
    if args.get("cash_answers") is None or {k: v for k, v in args.items() if k != "cash_answers"} != parse_arguments(arm):
        stop("not this arm's answered parse")
    _, inner = result_of(body, "parse_bank_statement_csv")
    if inner.get("cash_questions_open") != 0 or inner.get("vouchers") != 2:
        stop("the answered parse does not show 0 open questions and 2 vouchers")
    pid, sha = inner.get("proposals_id"), inner.get("sha256")
    if not isinstance(pid, str) or not PROPOSALS.fullmatch(pid) or not isinstance(sha, str) or not HEX64.fullmatch(sha):
        stop("proposals_id or sha256 missing or malformed")
    write_call(out, "build_import_xml", {"company_guid": BOOK, "proposals_id": pid, "proposals_sha256": sha})


# Arm B's admitted build exactly as RUN-SHEET.md part 6 EXPECTs it: no state (a refusal carries one), two vouchers,
# the totals, the window and each ledger's lowest day-end in the build's order. Checked before any post or verify
# call is written, so the post never rests on a person reading the graded lines.
ARM_B_BUILT = {"voucher_count": 2, "total_debit": "9000", "total_credit": "9000"}
ARM_B_PROJECTION = {"from": "20260325", "to": "20270331", "lowest_day_end_after_deposits": [
    {"ledger": "Cash", "date": "20260406", "balance": "1000"},
    {"ledger": "Petty Cash", "date": "20260327", "balance": "2000"}]}


def built_differs(inner):
    if "state" in inner:
        return "the build carries a state (%s): not an admitted build" % inner.get("state")
    batch = inner.get("batch_id")
    if not isinstance(batch, str) or not BATCH.fullmatch(batch):
        return "batch_id missing or not bridge-<uuid>"
    for key, want in ARM_B_BUILT.items():
        if inner.get(key) != want:
            return "%s is %r, not %r" % (key, inner.get(key), want)
    cp = inner.get("cash_projection")
    if not isinstance(cp, dict):
        return "no cash_projection object"
    for key, want in ARM_B_PROJECTION.items():
        got = cp.get(key)
        if isinstance(want, list) and isinstance(got, list):
            got = [{k: low.get(k) for k in ("ledger", "date", "balance")} if isinstance(low, dict) else low
                   for low in got]
        if got != want:
            return "cash_projection %s is %r, not %r" % (key, got, want)
    return None


def built_batch(build_path):
    body = load(build_path)
    if (body.get("arguments") or {}).get("company_guid") != BOOK:
        stop("not a build answer for the pinned book")
    sc, inner = result_of(body, "build_import_xml")
    differs = built_differs(inner)
    if differs:
        stop("arm B's build is not the one the sheet expects: " + differs)
    return sc, inner, inner["batch_id"]


def post_cmd(build_path, out):
    _, _, batch = built_batch(build_path)
    write_call(out, "post_import", {"company_guid": BOOK, "batch_id": batch})


def verify_cmd(build_path, out):
    _, _, batch = built_batch(build_path)
    write_call(out, "verify_import", {"company_guid": BOOK, "batch_id": batch})


# ---- The approval text, ported from the code at 8c3fb9f2, the build's commit (the same text at master 2ad8f78c) ----
MONTHS = ("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")


def shown_date(yyyymmdd):
    # agent_import_post.rs shown_date: TallyDate::shown, the day without a leading zero.
    return "%d-%s-%s" % (int(yyyymmdd[6:]), MONTHS[int(yyyymmdd[4:6]) - 1], yyyymmdd[:4])


def dec(text):
    """An ExactDecimal sum's string: trailing zeros of the fraction dropped, '0' for zero."""
    sign = text.startswith("-")
    whole, _, frac = text.lstrip("-").partition(".")
    return whole, frac, sign


def dsum(values):
    scale = max([len(dec(v)[1]) for v in values] + [0])
    total = 0
    for v in values:
        whole, frac, sign = dec(v)
        n = int(whole + frac.ljust(scale, "0"))
        total += -n if sign else n
    neg = total < 0
    digits = str(abs(total)).rjust(scale + 1, "0")
    whole, frac = (digits[:-scale], digits[-scale:]) if scale else (digits, "")
    frac = frac.rstrip("0")
    out = whole + ("." + frac if frac else "")
    return ("-" if neg and out != "0" else "") + out


def q(text):
    # serde_json::to_string of a str: ASCII here, so json.dumps with no escaping of non-ASCII differs nowhere.
    return json.dumps(text, ensure_ascii=False)


def wrapped(text, limit):
    # tally/approved_import.rs wrapped: split on ' ', greedy lines of at most `limit` characters.
    lines, width = "", 0
    for word in text.split(" "):
        n = len(word)
        if width == 0:
            lines += word
            width = n
        elif width + 1 + n <= limit:
            lines += " " + word
            width += 1 + n
        else:
            lines += "\n" + word
            width = n
    return lines


def answer_text(count):
    these = "this voucher" if count == 1 else "these %d vouchers" % count
    return wrapped("Press Y (or click Yes) to post %s into Tally. Press N (or click No) to cancel. "
                   "Nothing is posted until you answer." % these, 100)


def title(count):
    return "ComplyEaze Bridge %s post %s?" % (EM_DASH, "this voucher" if count == 1 else "%d vouchers" % count)


STANDING = [
    "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
    "Do not post a file already imported manually.",
    "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes.",
    "After a timeout, reconcile this batch; do not rebuild or resend it.",
]
FOOTER = ["ComplyEaze Bridge posts now or if asked again within 15 min, unless cancelled, refused or restarted."]
HEADING = "Each voucher: type, date, amount, ledger, narration (references not shown):"
NARRATION_HEADING = "Each line ends with its narration, quoted; a cut one is marked %s (+N characters)." % ELLIPSIS


def voucher_line(v):
    value = dsum([e[1] for e in v["entries"] if e[2] == "Dr"])

    def side(s):
        named = [e[0] for e in v["entries"] if e[2] == s]
        if not named:
            return "(none)"
        return q(named[0]) if len(named) == 1 else "%s +%d more" % (q(named[0]), len(named) - 1)

    journal = v["type"] == "Journal"
    ledger = ("Dr %s  Cr %s" % (side("Dr"), side("Cr")) if journal else side("Cr") if v["type"] == "Receipt"
              else side("Dr"))

    def narration(cut):
        text = v["narration"].strip()
        if len(text) > cut:
            return "%s%s (+%d characters)" % (q(text[:cut]), ELLIPSIS, len(text) - cut)
        return q(text)

    def line_with(n):
        return "%s %s  %s  %s  %s" % (v["type"], shown_date(v["date"]), value, ledger, n)

    if journal:
        for cut in range(20, 9, -1):
            line = line_with(narration(cut))
            if len(line) <= 100:
                return line
        return line_with(narration(20))
    return line_with(narration(40))


def batch_preview(company, vouchers, batch_id, footer):
    """agent_import_post.rs batch_review_text, listed form, for a batch with no On Account mark and no ledger
    name ending in a line break (this row's batch has neither)."""
    by_type, ledgers = {}, {}
    money_in, money_out = [], []
    debit, credit = [], []
    for v in vouchers:
        by_type[v["type"]] = by_type.get(v["type"], 0) + 1
        for name, amount, s in v["entries"]:
            row = ledgers.setdefault(name, [[], [], 0])
            row[2] += 1
            (row[0] if s == "Dr" else row[1]).append(amount)
            (debit if s == "Dr" else credit).append(amount)
            if v["type"] == "Receipt" and s == "Dr":
                money_in.append(amount)
            if v["type"] == "Payment" and s == "Cr":
                money_out.append(amount)
    dates = sorted(v["date"] for v in vouchers)
    head = [
        "Create %d vouchers in %s" % (len(vouchers), q(company["name"])),
        "Company number: %s  Books from: %s" % (company["company_number"], shown_date(company["books_from"])),
        "Types: " + ", ".join("%d %s" % (by_type[t], t) for t in sorted(by_type)),
        "Dates: %s to %s  Voucher numbers: Tally assigns them" % (shown_date(dates[0]), shown_date(dates[-1])),
        "Total debit: %s  Total credit: %s" % (dsum(debit), dsum(credit)),
    ]
    if "Receipt" in by_type:
        head.append("Money in by Receipt vouchers: %s" % dsum(money_in))
    if "Payment" in by_type:
        head.append("Money out by Payment vouchers: %s" % dsum(money_out))
    if "Contra" in by_type:
        head.append("Contra: moves between cash/bank ledgers, net zero")
    if "Journal" in by_type:
        head.append("Journals may also move cash/bank ledgers; see the per-ledger totals")
    head += ["Company GUID: %s" % company["guid"], "Tally: %s" % ORIGIN]
    tail = [""]
    for name in sorted(ledgers, key=lambda n: n.encode("utf-8")):
        dr, cr, count = ledgers[name]
        tail.append("Dr %s  Cr %s  %d %s  %s" % (dsum(dr), dsum(cr), count, "entry" if count == 1 else "entries", q(name)))
    tail += ["", "Batch: %s" % batch_id, ""] + STANDING + list(footer)
    lines = head + [HEADING, NARRATION_HEADING] + [voucher_line(v) for v in vouchers] + tail
    preview = "\n".join(lines)
    fits = (len(lines) <= 40 and len(preview) <= 3200 and len(preview.encode("utf-8")) <= 7000
            and all(len(line) <= 100 for line in lines))
    return preview, fits


def arm_b_vouchers():
    return [
        {"type": "Contra", "date": "20260325", "narration": "from Cash | %s | 25-Mar-2026" % LABEL,
         "entries": [(BANK, "6000.00", "Dr"), ("Cash", "6000.00", "Cr")]},
        {"type": "Contra", "date": "20260327", "narration": "from Petty Cash | %s | 27-Mar-2026" % LABEL,
         "entries": [(BANK, "3000.00", "Dr"), ("Petty Cash", "3000.00", "Cr")]},
    ]


def expected_box(company, batch_id):
    preview, fits = batch_preview(company, arm_b_vouchers(), batch_id, FOOTER)
    return answer_text(2) + "\n\n" + preview, fits


def read_box_text(path):
    try:
        with open(path, "rb") as f:
            raw = f.read()
    except OSError as e:
        stop("unreadable box text %s (%s)" % (path, type(e).__name__))
    if raw.startswith(b"\xef\xbb\xbf"):
        raw = raw[3:]
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        stop("box text is not UTF-8")


def esc(text):
    # boxtext.ps1's BoxText.Esc: a backslash doubled, any character outside printable ASCII as \\uXXXX.
    out = []
    for ch in text:
        if ch == "\\":
            out.append("\\\\")
        elif " " <= ch <= "~":
            out.append(ch)
        else:
            out.append("\\u%04x" % ord(ch))
    return "".join(out)


BUTTON_TEXT = {"id=6 ": "&Yes", "id=7 ": "&No", "id=2 ": "Cancel"}


def listing_cases(lines, count):
    """(name, right) for each check of boxtext.ps1's listing against the box the code shows."""
    boxes = [line for line in lines if line.startswith("BOX ")]
    buttons = [line for line in lines if line.startswith("CHILD class=Button ")]
    shown = {}
    for line in buttons:
        m = re.match(r"CHILD class=Button (id=-?[0-9]+ ).* text=\[(.*)\]$", line)
        if m:
            shown[m.group(1)] = m.group(2)
    return [
        ("one box", "BOXES 1" in lines and len(boxes) == 1),
        ("title", len(boxes) == 1 and (" title=[%s] " % esc(title(count))) in boxes[0]),
        ("not minimised", len(boxes) == 1 and " iconic=False " in boxes[0]),
        ("buttons", len(buttons) == 3 and shown == BUTTON_TEXT),
    ]


def read_listing(path):
    try:
        with open(path, "rb") as f:
            raw = f.read()
    except OSError as e:
        stop("unreadable listing %s (%s)" % (path, type(e).__name__))
    try:
        return raw.decode("ascii").splitlines()
    except UnicodeDecodeError:
        stop("the listing is not ASCII")


def box_cmd(build_path, text_path, list_path):
    sc, inner, batch = built_batch(build_path)
    company = sc.get("company") or {}
    number = company.get("company_number")
    if company.get("guid") != BOOK or company.get("name") != BOOK_NAME or company.get("books_from") != "20250401":
        stop("the build answer's company is not the pinned book from 20250401")
    if not isinstance(number, str) or not re.fullmatch(r"[0-9]{1,16}", number):
        stop("the build answer's company_number is not digits")
    want, fits = expected_box({"name": BOOK_NAME, "company_number": number, "books_from": "20250401", "guid": BOOK},
                              batch)
    if not fits:
        stop("the expected text does not fit the listed form (the port says the summary form would show)")
    lines = read_listing(list_path)
    if not lines or not lines[-1].startswith("TEXT ") or "TEXT none" in lines[-1]:
        stop("the listing does not end with a TEXT line naming the text file")
    listed = True
    for name, right in listing_cases(lines, 2):
        print("listing %s: %s" % (name, "right" if right else "WRONG"))
        listed = listed and right
    got = read_box_text(text_path)
    crlf = got.count("\r\n")
    got_n = got.replace("\r\n", "\n")
    print("box text chars %d lines %d crlf %d; expected chars %d lines %d" % (
        len(got_n), got_n.count("\n") + 1, crlf, len(want), want.count("\n") + 1))
    if got_n == want:
        print("BOX TEXT EQUAL")
        if listed:
            print("BOX PASS")
            return 0
        print("BOX DIFFERS: the listing")
        return 1
    a, b = got_n.split("\n"), want.split("\n")
    for i in range(max(len(a), len(b))):
        x = a[i] if i < len(a) else "<absent>"
        y = b[i] if i < len(b) else "<absent>"
        if x != y:
            print("BOX TEXT DIFFERS at line %d" % (i + 1))
            print("  read     %s" % x[:120].encode("ascii", "backslashreplace").decode("ascii"))
            print("  expected %s" % y[:120].encode("ascii", "backslashreplace").decode("ascii"))
            break
    print("BOX DIFFERS: the text")
    return 1


HELPER_LINE = re.compile(r"HELPER pid ([0-9]+) created ([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\.[0-9]{3})Z")


def helper_created(text):
    import datetime
    found = HELPER_LINE.findall(text)
    if len(found) != 1:
        stop("the watch log holds %d HELPER lines, not one" % len(found))
    pid, at = found[0]
    return int(pid), datetime.datetime.strptime(at, "%Y-%m-%dT%H:%M:%S.%f").replace(tzinfo=datetime.timezone.utc)


def age_cmd(path):
    import datetime
    try:
        with open(path, encoding="ascii") as f:
            text = f.read()
    except (OSError, UnicodeDecodeError) as e:
        stop("unreadable watch log %s (%s)" % (path, type(e).__name__))
    pid, created = helper_created(text)
    now = datetime.datetime.now(datetime.timezone.utc)
    print("helper pid %d created %sZ now %sZ age_s %d" % (pid, created.strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3],
                                                          now.strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3],
                                                          int((now - created).total_seconds())))


# ---- ans: the graded lines of one answer ----
def ans_cmd(path):
    body = load(path)
    tool = body["tool"]
    res = body["response"]
    print("tool %s round_trip_s %s call_sent %s" % (tool, body.get("round_trip_seconds"), body.get("call_sent_utc")))
    if res.get("error") is not None:
        print("jsonrpc_error %s" % json.dumps(res["error"])[:300])
        return
    result = res.get("result")
    if not isinstance(result, dict):
        stop("response has neither result nor error")
    if tool == "list":
        names = [t.get("name") for t in result.get("tools", [])]
        print("tools %d" % len(names))
        for name in ("list_companies", "ledger_masters", "trial_balance", "parse_bank_statement_csv",
                     "build_import_xml", "post_import", "verify_import", "vouchers", "ledger_movement"):
            print("tool %s present %s" % (name, name in names))
        return
    sc = result.get("structuredContent")
    if not isinstance(sc, dict):
        stop("result holds no structuredContent")
    print("isError %s" % result.get("isError"))
    ev = sc.get("evidence") or {}
    if ev.get("reason_code") is not None:
        print("reason_code %s" % ev.get("reason_code"))
    inner = sc.get("result") or {}
    err = inner.get("error") or {}
    if err:
        print("error_code %s" % err.get("code"))
    company = sc.get("company") or {}
    if company.get("guid") is not None:
        print("company guid_is_book %s books_from %s" % (company.get("guid") == BOOK, company.get("books_from")))
    if tool == "list_companies":
        companies = inner.get("companies") or []
        print("companies %d" % len(companies))
        for c in companies[:10]:
            print("company name [%s] guid_is_book %s identity %s" % (c.get("name"), c.get("guid") == BOOK,
                                                                     c.get("identity_state")))
    elif tool == "ledger_masters":
        snap = inner.get("snapshot") or {}
        print("marks master_alter_id %s voucher_alter_id %s reused %s" % (
            snap.get("master_alter_id"), snap.get("voucher_alter_id"), snap.get("reused")))
        for item in (inner.get("items") or [])[:20]:
            print("ledger [%s] parent [%s] opening %s" % (item.get("name"), item.get("parent"),
                                                         item.get("opening_balance")))
    elif tool == "parse_bank_statement_csv":
        print("bank %s rows %s vouchers %s open %s over_limit %s suspense %s" % (
            inner.get("bank"), inner.get("statement_rows"), inner.get("vouchers"), inner.get("cash_questions_open"),
            inner.get("cash_payments_over_limit"), inner.get("suspense_rows")))
        for qn in (inner.get("cash_questions") or [])[:4]:
            print("question %s %s %s %s" % (qn.get("date"), qn.get("movement"), qn.get("amount"),
                                            qn.get("printed_as")))
        print("proposals_id_shape %s sha256_shape %s" % (
            bool(PROPOSALS.fullmatch(str(inner.get("proposals_id")))), bool(HEX64.fullmatch(str(inner.get("sha256"))))))
    elif tool == "build_import_xml":
        if inner.get("state") == "refused":
            print("refused reason %s ledger %s date %s balance %s from_vouchers %s tally_closing %s" % (
                inner.get("reason"), inner.get("ledger"), inner.get("date"), inner.get("balance"),
                inner.get("from_vouchers"), inner.get("tally_closing")))
        else:
            print("batch_id_shape %s voucher_count %s total_debit %s total_credit %s" % (
                bool(BATCH.fullmatch(str(inner.get("batch_id")))), inner.get("voucher_count"),
                inner.get("total_debit"), inner.get("total_credit")))
            cp = inner.get("cash_projection")
            if not isinstance(cp, dict):
                print("cash_projection %s" % cp)
            else:
                print("cash_projection from %s to %s" % (cp.get("from"), cp.get("to")))
                for low in (cp.get("lowest_day_end_after_deposits") or [])[:4]:
                    print("lowest %s %s %s" % (low.get("ledger"), low.get("date"), low.get("balance")))
    elif tool in ("post_import", "verify_import"):
        approval = inner.get("approval") or {}
        dispatch = inner.get("dispatch") or {}
        counters = dispatch.get("counters") or {}
        print("approval state %s dialog_remaining_s %s retry_after_s %s" % (
            approval.get("state"), approval.get("dialog_remaining_s"), approval.get("retry_after_s")))
        print("attempt_recorded %s dispatch state %s created %s errors %s" % (
            inner.get("attempt_recorded"), dispatch.get("state"), counters.get("created"), counters.get("errors")))
        delta = inner.get("alter_id_delta") or {}
        if delta:
            print("alter_id_delta before %s after_seen %s delta %s" % (delta.get("before"), delta.get("after_seen"),
                                                                      delta.get("delta")))
        if inner.get("counts") is not None:
            print("counts posted_verified %s" % (inner.get("counts") or {}).get("posted_verified"))
    elif tool == "vouchers":
        items = inner.get("items") or []
        print("state %s total %s reason %s" % (inner.get("state"), inner.get("total"), inner.get("reason")))
        for v in items[:10]:
            print("voucher %s %s narration [%s] %s" % (v.get("date"), v.get("voucher_type"), v.get("narration"),
                  "; ".join("%s %s %s" % (a.get("ledger"), a.get("amount"), a.get("is_deemed_positive"))
                            for a in v.get("amounts") or [])))
    elif tool == "ledger_movement":
        print("state %s partial_reason %s" % (inner.get("state"), inner.get("partial_reason")))
        for led in (inner.get("ledgers") or [])[:4]:
            print("movement [%s] opening %s debit %s credit %s closing %s state %s touching %s" % (
                led.get("ledger"), led.get("opening"), led.get("debit"), led.get("credit"), led.get("closing"),
                led.get("state"), led.get("vouchers_touching")))
    else:
        print("keys %s" % sorted(inner)[:20])


# ---- selftest ----
RUST_LITERAL = [
    "Create 4 vouchers in \"Synthetic Accounts\"",
    "Company number: 100001  Books from: 1-Apr-2026",
    "Types: 1 Contra, 1 Journal, 1 Payment, 1 Receipt",
    "Dates: 1-Sep-2026 to 2-Sep-2026  Voucher numbers: Tally assigns them",
    "Total debit: 72.5  Total credit: 72.5",
    "Money in by Receipt vouchers: 40",
    "Money out by Payment vouchers: 15",
    "Contra: moves between cash/bank ledgers, net zero",
    "Journals may also move cash/bank ledgers; see the per-ledger totals",
    "Company GUID: 00000000-0000-4000-8000-000000000002",
    "Tally: http://127.0.0.1:9001",
    HEADING,
    NARRATION_HEADING,
    "Journal 1-Sep-2026  12.5  Dr \"Expense\"  Cr \"Cash\"  \"Synthetic test only\"",
    "Receipt 2-Sep-2026  40  \"Party A\"  \"Synthetic test only\"",
    "Payment 2-Sep-2026  15  \"Party B\"  \"Synthetic test only\"",
    "Contra 2-Sep-2026  5  \"Bank\"  \"Synthetic test only\"",
    "",
    "Dr 5  Cr 15  2 entries  \"Bank\"",
    "Dr 40  Cr 17.5  3 entries  \"Cash\"",
    "Dr 12.5  Cr 0  1 entry  \"Expense\"",
    "Dr 0  Cr 40  1 entry  \"Party A\"",
    "Dr 15  Cr 0  1 entry  \"Party B\"",
    "",
    "Batch: bridge-00000000-0000-4000-8000-000000000001",
    "",
] + STANDING
# The one-voucher box of lab row 1761-L1 (answers lab/1761-l1-cash-box-answers at c394d740, box/s6-box.txt):
# its first two lines, the answer text as the Windows box showed it.
L1_ANSWER = ("Press Y (or click Yes) to post this voucher into Tally. Press N (or click No) to cancel. Nothing is\n"
             "posted until you answer.")


def selftest():
    wrong = 0

    def case(name, ok):
        nonlocal wrong
        print("case %s: %s" % (name, "right" if ok else "WRONG"))
        if not ok:
            wrong += 1

    every = [
        {"type": "Journal", "date": "20260901", "narration": "Synthetic test only",
         "entries": [("Expense", "12.50", "Dr"), ("Cash", "12.50", "Cr")]},
        {"type": "Receipt", "date": "20260902", "narration": "Synthetic test only",
         "entries": [("Cash", "40.00", "Dr"), ("Party A", "40.00", "Cr")]},
        {"type": "Payment", "date": "20260902", "narration": "Synthetic test only",
         "entries": [("Party B", "15.00", "Dr"), ("Bank", "15.00", "Cr")]},
        {"type": "Contra", "date": "20260902", "narration": "Synthetic test only",
         "entries": [("Bank", "5.00", "Dr"), ("Cash", "5.00", "Cr")]},
    ]
    preview, fits = batch_preview({"name": "Synthetic Accounts", "company_number": "100001", "books_from": "20260401",
                                   "guid": "00000000-0000-4000-8000-000000000002"}, every,
                                  "bridge-00000000-0000-4000-8000-000000000001", [])
    case("rust a_batch_that_marks_nothing_is_shown_whole", preview == "\n".join(RUST_LITERAL) and fits)
    case("lab 1761-L1 answer text, one voucher", answer_text(1) == L1_ANSWER)
    case("rust answer text, 200 vouchers, words", answer_text(200).replace("\n", " ") ==
         "Press Y (or click Yes) to post these 200 vouchers into Tally. Press N (or click No) to cancel. "
         "Nothing is posted until you answer.")
    case("title, 2 vouchers", title(2) == "ComplyEaze Bridge \u2014 post 2 vouchers?")
    long_one = dict(every[3], narration="x" * 45)
    case("narration cut at 40", voucher_line(long_one) == 'Contra 2-Sep-2026  5  "Bank"  "%s"%s (+5 characters)'
         % ("x" * 40, ELLIPSIS))
    case("sums", dsum(["6000.00", "3000.00"]) == "9000" and dsum([]) == "0" and dsum(["12.50", "5.00"]) == "17.5")
    for arm in ARMS:
        case("statement %s hash" % arm, hashlib.sha256(statement(arm)).hexdigest() == STMT_SHA256[arm])
    company = {"name": BOOK_NAME, "company_number": "100001", "books_from": "20250401", "guid": BOOK}
    want, fits = expected_box(company, "bridge-00000000-0000-4000-8000-000000000001")
    lines = want.split("\n")
    case("arm B text fits the listed form", fits)
    case("arm B voucher lines", lines[13:15] == [
        'Contra 25-Mar-2026  6000  "BRIDGE Bank A"  "from Cash | CSV 5678 | 25-Mar-2026"',
        'Contra 27-Mar-2026  3000  "BRIDGE Bank A"  "from Petty Cash | CSV 5678 | 27-Mar-2026"'])
    case("arm B ledger lines", lines[16:19] == ['Dr 9000  Cr 0  2 entries  "BRIDGE Bank A"',
                                                'Dr 0  Cr 6000  1 entry  "Cash"', 'Dr 0  Cr 3000  1 entry  "Petty Cash"'])
    case("arm B answer lines", lines[0:3] == [
        "Press Y (or click Yes) to post these 2 vouchers into Tally. Press N (or click No) to cancel. Nothing",
        "is posted until you answer.", ""])
    # The answers writer against a synthetic open parse of each arm, and its refusals.
    for arm in ARMS:
        opened = {"tool": "parse_bank_statement_csv", "arguments": parse_arguments(arm), "response": {"result": {
            "isError": False, "structuredContent": {"result": {"cash_questions_open": 2, "cash_questions": [
                {"bridge_txn_id": "st-20260327-%s" % ("b" * 16), "date": "2026-03-27", "movement": "deposit",
                 "amount": "3000.00", "answers": [{"answer": "own_cash_box"}]},
                {"bridge_txn_id": "st-20260325-%s" % ("a" * 16), "date": "2026-03-25", "movement": "deposit",
                 "amount": plain(ARMS[arm]["cash"]), "answers": [{"answer": "own_cash_box"}]}]}}}}}
        rows = answered_questions(arm, opened)
        case("answers %s" % arm, rows == [
            {"bridge_txn_id": "st-20260325-" + "a" * 16, "answer": "own_cash_box", "ledger": "Cash"},
            {"bridge_txn_id": "st-20260327-" + "b" * 16, "answer": "own_cash_box", "ledger": "Petty Cash"}])
    good = ["read at 2026-11-25T10:00:00.000Z pid 1", "BOXES 1",
            "BOX handle=1 title=[%s] iconic=False visible=True rect=(0,0,9,9) children 5" % esc(title(2)),
            "CHILD class=Button id=6 rect=(0,0,1,1) chars=4 text=[&Yes]",
            "CHILD class=Button id=7 rect=(0,0,1,1) chars=3 text=[&No]",
            "CHILD class=Button id=2 rect=(0,0,1,1) chars=6 text=[Cancel]",
            "CHILD class=Static id=20 rect=(0,0,1,1) chars=0 text=[]",
            "CHILD class=Static id=65535 rect=(0,0,1,1) chars=9 text=[x]", "TEXT t.txt chars 9 sha256 0"]
    case("listing right", all(r for _, r in listing_cases(good, 2)))
    case("listing title escaped", esc(title(2)) == "ComplyEaze Bridge \\u2014 post 2 vouchers?" and esc("a\\b") == "a\\\\b")
    for bad, why in ((2, "iconic=True "), (3, "text=[&Ja]"), (1, "one box")):
        lines = list(good)
        if why == "one box":
            lines[1] = "BOXES 2"
        else:
            lines[bad] = lines[bad].replace("iconic=False " if bad == 2 else "text=[&Yes]", why)
        case("listing wrong caught (%s)" % why.strip(), not all(r for _, r in listing_cases(lines, 2)))
    case("listing wrong caught (title of one voucher)", not all(r for _, r in listing_cases(good, 1)))
    log = ("2026-11-25T10:00:00.100Z watch start server pid 7 wait 90 s\n"
           "2026-11-25T10:00:03.200Z HELPER pid 4242 created 2026-11-25T10:00:02.950Z parent 7\n")
    built = {"batch_id": "bridge-00000000-0000-4000-8000-000000000001", "voucher_count": 2, "total_debit": "9000",
             "total_credit": "9000", "cash_projection": {"from": "20260325", "to": "20270331", "claim": "x",
             "lowest_day_end_after_deposits": [{"ledger": "Cash", "date": "20260406", "balance": "1000"},
                                               {"ledger": "Petty Cash", "date": "20260327", "balance": "2000"}]}}
    case("arm B build as expected", built_differs(built) is None)
    lows = built["cash_projection"]["lowest_day_end_after_deposits"]
    for why, changed in (
            ("total_debit", dict(built, total_debit="9000.01")),
            ("voucher_count", dict(built, voucher_count=3)),
            ("refused", dict(built, state="refused")),
            ("to", dict(built, cash_projection=dict(built["cash_projection"], to="20260331"))),
            ("lowest balance", dict(built, cash_projection=dict(built["cash_projection"], lowest_day_end_after_deposits=[
                lows[0], dict(lows[1], balance="1999")]))),
            ("third lowest", dict(built, cash_projection=dict(built["cash_projection"],
                                                              lowest_day_end_after_deposits=lows + [lows[0]]))),
            ("order", dict(built, cash_projection=dict(built["cash_projection"],
                                                       lowest_day_end_after_deposits=lows[::-1])))):
        case("arm B build wrong caught (%s)" % why, built_differs(changed) is not None)
    pid, created = helper_created(log)
    case("watch log HELPER line", pid == 4242 and created.isoformat() == "2026-11-25T10:00:02.950000+00:00")
    print("selftest wrong %d" % wrong)
    return 0 if wrong == 0 else 1


def main(argv):
    if not argv:
        stop("usage: see the header of row.py")
    cmd, rest = argv[0], argv[1:]
    shapes = {"stmt": 2, "ans": 1, "answers": 3, "build": 3, "post": 2, "verify": 2, "box": 3, "age": 1,
              "selftest": 0}
    if cmd not in shapes or len(rest) != shapes[cmd]:
        stop("usage: see the header of row.py")
    if cmd in ("stmt", "answers", "build") and rest[0] not in ARMS:
        stop("ARM must be R or B")
    if cmd == "stmt":
        data = statement(rest[0])
        digest = hashlib.sha256(data).hexdigest()
        if digest != STMT_SHA256[rest[0]]:
            stop("statement %s hashes %s, not the pinned value" % (rest[0], digest))
        if os.path.exists(rest[1]):
            stop("exists: " + rest[1])
        with open(rest[1], "xb") as f:
            f.write(data)
        print("wrote %s %d bytes sha256 %s" % (rest[1], len(data), digest))
        return 0
    if cmd == "ans":
        ans_cmd(rest[0])
        return 0
    if cmd == "answers":
        answers_cmd(*rest)
        return 0
    if cmd == "build":
        build_cmd(*rest)
        return 0
    if cmd == "post":
        post_cmd(*rest)
        return 0
    if cmd == "verify":
        verify_cmd(*rest)
        return 0
    if cmd == "box":
        return box_cmd(*rest)
    if cmd == "age":
        age_cmd(rest[0])
        return 0
    return selftest()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
