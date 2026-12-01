#!/usr/bin/env python3
"""Grade row 1381-B's Bridge answers (as client.py saves them) and the build's stock journal, against the code.

Row 1381-B, new. Not product code. Python 3.10, standard library only. Reads only, and writes only the one call file
`postcall` names (whole, then renamed in); the self-test writes only in its SCRATCH. Prints no preview text, company
number or company name: a preview holds the company number (src-tauri/src/agent_master_review.rs:294-301), so the
answers and the data folder stay on the lab PC and only these lines go to evidence.

Every EXPECT here is code at 1b08e957 (the stack's top head), file:line under src-tauri/src/:
  envelope      structuredContent = {company, read_at, evidence, truncated, result} (agent.rs:3553-3559); a failure's
                result is {"error": {...}} (agent.rs:3530, 3558) and isError is true exactly then (agent.rs:3589).
  list          the four master tools are listed only with posting and master writes both on (agent.rs:527-533,
                632-636, 659-664); stock pair names agent_catalog.rs.
  prepared      {batch_id "bridge-<uuid>", preview, next_step PREPARED_STOCK_NEXT_STEP} (agent_master_stock_tools.rs:
                64, 129, 137-146); the preview's item line `Create stock item "<name>"` (agent_master_review.rs:304-307).
  declined      a No, or a closed box, is `master_approval_declined` (tally/approved_import.rs:1397, 1413).
  verified      state posted_verified, answer_recorded, attempt_recorded, dispatch {dispatched, resent false},
                verification {moment after_post, settled, guid, reasons [], read_back {state read}, verdict_recorded,
                verdict_written}, counters, next_step VERIFIED_STEP, note VERIFIED_NOTE, preview
                (agent_master_stock_tools.rs:73-75, 339, 571-618; counters agent_master_tools.rs:384-396; the test
                agent_master_stock_tools_tests.rs:501-512, 529).
  journal       a later call on a settled batch: {state, attempt_recorded, dispatch, journal {response_recorded,
                counters, verdict}, note, next_step}, read from the journal alone (agent_master_stock_tools.rs:474-476,
                621-650; the test agent_master_stock_tools_tests.rs:540-547).
  taken         a prepare of a name a stock item holds: `master_name_taken` (agent_master_stock_tools.rs:800;
                agent_failure_code.rs:311, 355).
  education     a stock read in Educational mode: `master_writes_need_licensed_mode` (agent_master_stock_tools.rs:
                810-826; agent_master_tools.rs:1631-1637). Always a STOP of this row.
  stockjournal  the file agent-master-stock-item.jsonl in the data folder (agent_master_stock_item_journal.rs:164),
                one JSON line per record, record_type master_batch, master_dispatch_intent, master_dispatch_response,
                master_verdict (agent_master_ledger.rs:463-474); a sent, answered and judged batch has the four in
                that order (agent_master_stock_tools_tests.rs:448-454, 531); the intent's pre_post_master_marks
                [{company_guid, altmstid}] (agent_master_ledger.rs:280-283, 309); the verdict's state and items
                [{name, guid, reason}] (agent_master_ledger.rs:440-456; the test :537-539).

  tools.py show ANSWER                     the answer's tool, isError, error code and round trip; exit 0
  tools.py list ANSWER                     LIST MET when the four master tools are listed
  tools.py companies ANSWER                COMPANY MET when one company is listed, with the book's GUID
  tools.py prepared ANSWER NAME            PREPARED MET
  tools.py declined ANSWER                 DECLINED MET
  tools.py verified ANSWER PREPARED        VERIFIED MET (PREPARED: that batch's prepare answer, for the batch id and
                                           the preview)
  tools.py again ANSWER PREPARED           JOURNAL ANSWER MET
  tools.py taken ANSWER                    TAKEN MET
  tools.py stockjournal DATA PREPARED N [POST MARK]
                                           the batch's records in DATA's stock journal: N=1 the batch line alone;
                                           N=4 the four, the intent's marks [{book, MARK}], the verdict
                                           posted_verified with one item, reason null, its GUID equal to POST's
                                           verification.guid. JOURNAL MET
  tools.py postcall PREPARED INBOX NAME    writes {"tool": "post_stock_item", "arguments": {"batch_id": ...}} as
                                           INBOX/NAME (whole, then renamed in); refuses a name already there
  tools.py --selftest SCRATCH

Each grader prints one PASS or FAIL line per check and then its MET line (exit 0), or NOT MET with the failed checks
(exit 1). A refusal by the Educational-mode code prints `STOP-EDUCATION` (exit 1) whatever was asked. A file that
cannot be read, or an answer with no tool result (a JSON-RPC error, a transport failure), is `NOT READ` (exit 2):
never a refusal and never "nothing found".
"""

import hashlib
import json
import os
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent
BOOK_GUID = "bac2b5e9-ada9-43c0-b8f8-a2812a813fa1"  # BRIDGE STOCK CREATE LAB, as stock.py holds it
MASTER_TOOLS = ("prepare_ledger_creates", "post_ledger_creates", "prepare_stock_item", "post_stock_item")
BATCH_ID = re.compile(r"bridge-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}")
EDUCATION = "master_writes_need_licensed_mode"
JOURNAL = "agent-master-stock-item.jsonl"
RECORDED = ["master_batch", "master_dispatch_intent", "master_dispatch_response", "master_verdict"]
COUNTERS = ("created", "altered", "deleted", "ignored", "errors", "cancelled", "exceptions")
# agent_master_stock_tools.rs:64, 73, 74-75, verbatim.
PREPARED_STEP = ("Nothing was written to Tally. To create this stock item, call post_stock_item with this batch_id: the "
                 "local user must approve it in a native dialog first.")
VERIFIED_NOTE = ("ComplyEaze Bridge read the book back after the one create: exactly one new stock item of this name, "
                 "with the parent, unit, GST details and HSN details as sent; no stock item that existed before "
                 "changed; the company's master mark moved by exactly one; and no other loaded company's master mark "
                 "moved.")
VERIFIED_STEP = "Nothing more is needed for this stock item. Do not post this batch again."


class NotRead(Exception):
    pass


def load(path):
    try:
        return json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise NotRead(f"{path}: {type(error).__name__}")


def envelope(answer, path="answer"):
    """(structuredContent, isError) of one saved answer; NotRead when the call has no tool result."""
    response = answer.get("response") if isinstance(answer, dict) else None
    result = response.get("result") if isinstance(response, dict) else None
    if not isinstance(result, dict) or not isinstance(result.get("structuredContent"), dict):
        error = response.get("error") if isinstance(response, dict) else None
        raise NotRead(f"{path}: no tool result (JSON-RPC error {json.dumps(error)[:200] if error else 'none'})")
    return result["structuredContent"], result.get("isError")


def result_of(answer, path="answer"):
    content, is_error = envelope(answer, path)
    inner = content.get("result")
    if not isinstance(inner, dict):
        raise NotRead(f"{path}: structuredContent.result is not an object")
    return inner, is_error


def error_code(inner):
    error = inner.get("error")
    return error.get("code") if isinstance(error, dict) else None


def checks_out(checks, met):
    for name, ok in checks:
        print(("PASS " if ok else "FAIL ") + name)
    if all(ok for _, ok in checks):
        print(met)
        return 0
    print("NOT MET: " + "; ".join(name for name, ok in checks if not ok))
    return 1


def education_stop(inner):
    if error_code(inner) == EDUCATION:
        print(f"STOP-EDUCATION: the build answered {EDUCATION} (agent_master_stock_tools.rs:813-826): Tally is in "
              "Educational mode")
        return True
    return False


def prepared_of(path):
    """(batch_id, preview, company_guid) of a prepare answer, or NotRead."""
    answer = load(path)
    inner, is_error = result_of(answer, path)
    batch, preview = inner.get("batch_id"), inner.get("preview")
    if is_error or not isinstance(batch, str) or not BATCH_ID.fullmatch(batch) or not isinstance(preview, str):
        raise NotRead(f"{path}: not a prepared stock item (isError {is_error}, error {error_code(inner)!r})")
    return batch, preview, (answer.get("arguments") or {}).get("company_guid")


def cmd_show(path):
    answer = load(path)
    content, is_error = envelope(answer, path)
    inner = content.get("result") if isinstance(content.get("result"), dict) else {}
    print(f"tool {answer.get('tool')}; isError {is_error}; error code {error_code(inner)!r}; round trip "
          f"{answer.get('round_trip_seconds')} s; sent {answer.get('call_sent_utc')}")
    keys = sorted(inner) if isinstance(inner, dict) else []
    print(f"result keys {keys}")
    approval = inner.get("approval") if isinstance(inner.get("approval"), dict) else None
    if approval:
        print(f"approval {json.dumps({k: approval.get(k) for k in ('state', 'dialog_remaining_s', 'retry_after_s', 'expires_in_s')})}")
    if "state" in inner:
        print(f"state {inner.get('state')!r}; dispatch {json.dumps(inner.get('dispatch'))}")
    return 0


def cmd_list(path):
    answer = load(path)
    response = answer.get("response") or {}
    tools = (response.get("result") or {}).get("tools") if isinstance(response, dict) else None
    if not isinstance(tools, list):
        raise NotRead(f"{path}: no tools list")
    names = [t.get("name") for t in tools if isinstance(t, dict)]
    print(f"tools: {len(names)}")
    return checks_out([(f"{name} listed once", names.count(name) == 1) for name in MASTER_TOOLS], "LIST MET")


def cmd_companies(path):
    answer = load(path)
    content, is_error = envelope(answer, path)
    inner = content.get("result") or {}
    rows = inner.get("companies") if isinstance(inner, dict) else None
    rows = rows if isinstance(rows, list) else []
    guids = [r.get("guid") or r.get("company_guid") for r in rows if isinstance(r, dict)]
    print(f"companies: {len(rows)}")
    return checks_out([("not an error", not is_error), ("exactly one company", len(rows) == 1),
                       ("its GUID the book's", guids == [BOOK_GUID])], "COMPANY MET")


def cmd_prepared(path, name):
    answer = load(path)
    inner, is_error = result_of(answer, path)
    if education_stop(inner):
        return 1
    preview = inner.get("preview") if isinstance(inner.get("preview"), str) else ""
    lines = preview.split("\n")
    print(f"preview: {len(lines)} lines, {len(preview.encode('utf-8'))} bytes, sha256 "
          f"{hashlib.sha256(preview.encode('utf-8')).hexdigest()}; error code {error_code(inner)!r}")
    item = "Create stock item " + json.dumps(name)
    return checks_out([
        ("not an error", not is_error and error_code(inner) is None),
        ("batch_id bridge-<uuid v4>", isinstance(inner.get("batch_id"), str) and bool(BATCH_ID.fullmatch(inner["batch_id"]))),
        ("next_step PREPARED_STOCK_NEXT_STEP (agent_master_stock_tools.rs:64)", inner.get("next_step") == PREPARED_STEP),
        (f"the preview's item line {item!r} once (agent_master_review.rs:304-307)", lines.count(item) == 1),
        ("the preview's company line names the book's GUID (agent_master_review.rs:293)",
         lines.count("Company GUID: " + BOOK_GUID) == 1),
        ("the preview's last line (agent_master_review.rs:355)",
         lines[-1:] == ["Do not create or rename stock items in Tally until this is done."]),
    ], "PREPARED MET")


def cmd_declined(path):
    inner, is_error = result_of(load(path), path)
    if education_stop(inner):
        return 1
    print(f"error code {error_code(inner)!r}")
    return checks_out([("isError true", is_error is True),
                       ("code master_approval_declined (tally/approved_import.rs:1413)",
                        error_code(inner) == "master_approval_declined")], "DECLINED MET")


def cmd_verified(path, prepared):
    batch, preview, _ = prepared_of(prepared)
    inner, is_error = result_of(load(path), path)
    if education_stop(inner):
        return 1
    v = inner.get("verification") if isinstance(inner.get("verification"), dict) else {}
    c = inner.get("counters") if isinstance(inner.get("counters"), dict) else {}
    d = inner.get("dispatch") if isinstance(inner.get("dispatch"), dict) else {}
    guid = v.get("guid")
    print(f"state {inner.get('state')!r}; error code {error_code(inner)!r}; reasons {json.dumps(v.get('reasons'))}; "
          f"read_back {json.dumps(v.get('read_back'))}; counters {json.dumps(c)}; verification.guid last block "
          f"{guid.rsplit('-', 1)[-1] if isinstance(guid, str) else None!r}")
    return checks_out([
        ("not an error", not is_error and error_code(inner) is None),
        ("batch_id the prepared batch's", inner.get("batch_id") == batch),
        ("state posted_verified (agent_master_stock_tools.rs:583)", inner.get("state") == "posted_verified"),
        ("answer_recorded true", inner.get("answer_recorded") is True),
        ("attempt_recorded true", inner.get("attempt_recorded") is True),
        ("dispatch dispatched, resent false", d == {"state": "dispatched", "resent": False}),
        ("verification.moment after_post (:563, :602)", v.get("moment") == "after_post"),
        ("verification.settled true", v.get("settled") is True),
        ("verification.reasons []", v.get("reasons") == []),
        ("verification.read_back.state read (:543, 564)", v.get("read_back") == {"state": "read"}),
        ("verification.verdict_recorded true", v.get("verdict_recorded") is True),
        ("verification.verdict_written true", v.get("verdict_written") is True),
        ("verification.guid begins with the book's GUID", isinstance(guid, str) and guid.startswith(BOOK_GUID + "-")),
        ("counters created 1, every other 0 (agent_master_tools.rs:384-396)",
         c == dict({k: 0 for k in COUNTERS}, created=1)),
        ("next_step VERIFIED_STEP (:74-75)", inner.get("next_step") == VERIFIED_STEP),
        ("note VERIFIED_NOTE (:73)", inner.get("note") == VERIFIED_NOTE),
        ("preview equal to the prepare's (:339; the test :529)", inner.get("preview") == preview),
    ], "VERIFIED MET")


def cmd_again(path, prepared):
    batch, _, _ = prepared_of(prepared)
    inner, is_error = result_of(load(path), path)
    if education_stop(inner):
        return 1
    j = inner.get("journal") if isinstance(inner.get("journal"), dict) else {}
    print(f"state {inner.get('state')!r}; journal {json.dumps(j)}; error code {error_code(inner)!r}")
    return checks_out([
        ("not an error", not is_error and error_code(inner) is None),
        ("batch_id the prepared batch's", inner.get("batch_id") == batch),
        ("state posted_verified (agent_master_stock_tools.rs:635)", inner.get("state") == "posted_verified"),
        ("attempt_recorded true", inner.get("attempt_recorded") is True),
        ("dispatch dispatched, resent false", inner.get("dispatch") == {"state": "dispatched", "resent": False}),
        ("journal.verdict posted_verified (:641)", j.get("verdict") == "posted_verified"),
        ("journal.response_recorded true (:639)", j.get("response_recorded") is True),
        ("journal.counters created 1, every other 0 (:640)",
         j.get("counters") == dict({k: 0 for k in COUNTERS}, created=1)),
        ("no verification key: answered from the journal, no read (:633-645)", "verification" not in inner),
        ("note VERIFIED_NOTE, next_step VERIFIED_STEP (:628)",
         (inner.get("note"), inner.get("next_step")) == (VERIFIED_NOTE, VERIFIED_STEP)),
    ], "JOURNAL ANSWER MET")


def cmd_taken(path):
    inner, is_error = result_of(load(path), path)
    if education_stop(inner):
        return 1
    print(f"error code {error_code(inner)!r}")
    return checks_out([("isError true", is_error is True),
                       ("code master_name_taken (agent_master_stock_tools.rs:800; agent_failure_code.rs:311, 355)",
                        error_code(inner) == "master_name_taken")], "TAKEN MET")


def journal_lines(data):
    path = pathlib.Path(data) / JOURNAL
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as error:
        raise NotRead(f"{path.name} in {data}: {type(error).__name__}")
    records = []
    for number, line in enumerate(text.splitlines(), 1):
        try:
            record = json.loads(line)
        except ValueError:
            raise NotRead(f"{path.name} line {number} is not JSON")
        if not isinstance(record, dict) or record.get("record_type") not in RECORDED:
            raise NotRead(f"{path.name} line {number} has no known record_type")
        records.append(record)
    return records


def cmd_stockjournal(data, prepared, count, post=None, mark=None):
    batch, _, _ = prepared_of(prepared)
    records = journal_lines(data)
    mine = [r for r in records if r.get("batch_id") == batch]
    kinds = [r["record_type"] for r in mine]
    print(f"journal: {len(records)} lines in all; this batch's: {kinds}")
    checks = [(f"this batch's records are {RECORDED[:count]}", kinds == RECORDED[:count])]
    if count == 4:
        intent, verdict = mine[1] if len(mine) > 1 else {}, mine[3] if len(mine) > 3 else {}
        marks = intent.get("pre_post_master_marks")
        items = verdict.get("items") if isinstance(verdict.get("items"), list) else []
        said = (result_of(load(post), post)[0].get("verification") or {}).get("guid") if post else None
        print(f"intent marks: {[(m.get('company_guid') == BOOK_GUID, m.get('altmstid')) for m in marks or []]} "
              f"(the book's?, mark); verdict {verdict.get('state')!r}, {len(items)} item(s)")
        checks += [
            (f"the intent's pre_post_master_marks: the book alone, at {mark} (agent_master_ledger.rs:309)",
             marks == [{"company_guid": BOOK_GUID, "altmstid": int(mark)}]),
            ("the verdict posted_verified", verdict.get("state") == "posted_verified"),
            ("the verdict's one item, reason null", len(items) == 1 and items[0].get("reason") is None),
            ("the verdict item's GUID equal to the post's verification.guid",
             len(items) == 1 and said is not None and items[0].get("guid") == said),
        ]
    return checks_out(checks, "JOURNAL MET")


def cmd_postcall(prepared, inbox, name):
    batch, _, _ = prepared_of(prepared)
    target = pathlib.Path(inbox) / name
    if target.exists() or (target.parent.parent / "answers" / name).exists():
        print(f"REFUSED: {name} exists in the inbox or the answers; a call is placed once")
        return 1
    tmp = target.parent.parent / f"{name}.tmp"
    with open(tmp, "x", encoding="utf-8", newline="\n") as f:
        json.dump({"tool": "post_stock_item", "arguments": {"batch_id": batch}}, f)
    os.replace(tmp, target)
    print(f"placed {name}: post_stock_item, the prepared batch's id, sha256 {hashlib.sha256(target.read_bytes()).hexdigest()}")
    return 0


def run(argv):
    try:
        if len(argv) == 2 and argv[0] in ("show", "list", "companies", "declined", "taken"):
            return {"show": cmd_show, "list": cmd_list, "companies": cmd_companies, "declined": cmd_declined,
                    "taken": cmd_taken}[argv[0]](argv[1])
        if len(argv) == 3 and argv[0] == "prepared":
            return cmd_prepared(argv[1], argv[2])
        if len(argv) == 3 and argv[0] in ("verified", "again"):
            return (cmd_verified if argv[0] == "verified" else cmd_again)(argv[1], argv[2])
        if len(argv) == 4 and argv[0] == "stockjournal" and argv[3] == "1":
            return cmd_stockjournal(argv[1], argv[2], 1)
        if len(argv) == 6 and argv[0] == "stockjournal" and argv[3] == "4" and argv[5].isdigit():
            return cmd_stockjournal(argv[1], argv[2], 4, argv[4], argv[5])
        if len(argv) == 4 and argv[0] == "postcall":
            return cmd_postcall(argv[1], argv[2], argv[3])
    except NotRead as error:
        print(f"NOT READ: {error}")
        return 2
    print("usage: see the module text")
    return 2


def selftest(scratch):
    import contextlib
    import io
    scratch = pathlib.Path(scratch).resolve()
    if (scratch == ROOT or ROOT in scratch.parents) and (ROOT / "local") not in scratch.parents:
        print(f"FAILED READ: {scratch} is in the row folder but not under local/; the self-test writes nowhere else")
        return 2
    d = next(scratch / f"tools-{n}" for n in range(1, 1000) if not (scratch / f"tools-{n}").exists())
    (d / "data").mkdir(parents=True)
    (d / "run" / "inbox").mkdir(parents=True)
    (d / "run" / "answers").mkdir(parents=True)
    batch = "bridge-0b6c1d1e-2f3a-4b5c-8d6e-7f8091a2b3c4"
    guid = BOOK_GUID + "-000000d1"
    preview = "\n".join(["Create ONE stock item in \"BRIDGE STOCK CREATE LAB\"", "Company GUID: " + BOOK_GUID,
                         "Company number: 1  Books from: 1-Apr-2025", "Tally: http://127.0.0.1:9001", "",
                         "Create stock item \"SC Bridge B Goods\"", "", "Do not create or rename stock items in Tally "
                         "until this is done."])

    def saved(name, tool, inner=None, is_error=None, raw=None):
        response = raw if raw is not None else {"jsonrpc": "2.0", "id": 3, "result": {
            "content": [{"type": "text", "text": ""}], "isError": bool(is_error) if is_error is not None else "error" in inner,
            "structuredContent": {"company": {}, "read_at": "x", "evidence": {}, "truncated": False, "result": inner}}}
        body = {"server_info": {}, "server_pid": 1, "tool": tool, "arguments": {"company_guid": BOOK_GUID},
                "call_sent_utc": "x", "round_trip_seconds": 1.0, "response": response}
        (d / name).write_text(json.dumps(body), encoding="utf-8")
        return str(d / name)

    zero = {k: 0 for k in COUNTERS}
    prep = saved("prep.json", "prepare_stock_item", {"batch_id": batch, "preview": preview, "next_step": PREPARED_STEP})
    good = {"batch_id": batch, "state": "posted_verified", "attempt_recorded": True, "answer_recorded": True,
            "dispatch": {"state": "dispatched", "resent": False},
            "verification": {"moment": "after_post", "settled": True, "guid": guid, "reasons": [],
                             "read_back": {"state": "read"}, "verdict_recorded": True, "verdict_written": True},
            "counters": dict(zero, created=1), "next_step": VERIFIED_STEP, "note": VERIFIED_NOTE, "preview": preview}
    again = {"batch_id": batch, "state": "posted_verified", "attempt_recorded": True,
             "dispatch": {"state": "dispatched", "resent": False},
             "journal": {"response_recorded": True, "counters": dict(zero, created=1), "verdict": "posted_verified"},
             "note": VERIFIED_NOTE, "next_step": VERIFIED_STEP}
    lines = [{"record_type": "master_batch", "batch_id": batch},
             {"record_type": "master_dispatch_intent", "batch_id": batch,
              "pre_post_master_marks": [{"company_guid": BOOK_GUID, "altmstid": 210}]},
             {"record_type": "master_dispatch_response", "batch_id": batch},
             {"record_type": "master_verdict", "batch_id": batch, "state": "posted_verified",
              "items": [{"name": "SC Bridge B Goods", "guid": guid, "reason": None}]}]
    other = {"record_type": "master_batch", "batch_id": "bridge-00000000-0000-4000-8000-000000000000"}

    def journal(records):
        (d / "data" / JOURNAL).write_text("".join(json.dumps(r) + "\n" for r in records), encoding="utf-8")

    right = total = 0

    def case(what, argv, want_exit, want_line):
        nonlocal right, total
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = run(argv)
        text = out.getvalue()
        ok = code == want_exit and want_line in text
        total += 1
        right += ok
        print(f"{'RIGHT' if ok else 'WRONG'} {what}: exit {code}; {text.strip().splitlines()[-1] if text.strip() else ''}")

    tools = [{"name": n} for n in ("list_companies",) + MASTER_TOOLS]
    case("list, the four master tools", ["list", saved("l.json", "list", raw={"result": {"tools": tools}})], 0, "LIST MET")
    case("list, master writes off", ["list", saved("l2.json", "list", raw={"result": {"tools": tools[:1]}})], 1,
         "NOT MET")
    case("list, a JSON-RPC error", ["list", saved("l3.json", "list", raw={"error": {"code": -32000}})], 2, "NOT READ")
    case("companies, the book alone", ["companies", saved("c.json", "list_companies",
                                                          {"companies": [{"guid": BOOK_GUID, "name": "x"}]})],
         0, "COMPANY MET")
    case("companies, two", ["companies", saved("c2.json", "list_companies",
                                               {"companies": [{"guid": BOOK_GUID}, {"guid": "x"}]})], 1, "NOT MET")
    case("prepared, as the code answers", ["prepared", prep, "SC Bridge B Goods"], 0, "PREPARED MET")
    case("prepared, another name", ["prepared", prep, "SC Bridge B Declined"], 1, "NOT MET")
    case("prepared, Educational mode", ["prepared", saved("e.json", "prepare_stock_item", {"error": {"code": EDUCATION}}), "SC Bridge B Goods"],
         1, "STOP-EDUCATION")
    case("prepared, the name taken", ["prepared", saved("t.json", "prepare_stock_item",
                                                        {"error": {"code": "master_name_taken"}}), "SC Bridge B Goods"], 1, "NOT MET")
    case("prepared, a transport failure", ["prepared", saved("x.json", "prepare_stock_item", raw={}), "SC Bridge B Goods"], 2, "NOT READ")
    case("prepared, no file", ["prepared", str(d / "none.json"), "SC Bridge B Goods"], 2, "NOT READ")
    case("declined", ["declined", saved("n.json", "post_stock_item", {"error": {"code": "master_approval_declined"}})],
         0, "DECLINED MET")
    case("declined, timed out instead", ["declined", saved("n2.json", "post_stock_item",
                                                           {"error": {"code": "master_approval_timed_out"}})], 1, "NOT MET")
    case("declined, pending instead", ["declined", saved("n3.json", "post_stock_item",
                                                         {"approval": {"state": "pending"}})], 1, "NOT MET")
    case("verified, as the code answers", ["verified", saved("v.json", "post_stock_item", good), prep], 0,
         "VERIFIED MET")
    for what, change in (("reconciliation_required", {"state": "reconciliation_required"}),
                         ("verdict not recorded", {"verification": dict(good["verification"], verdict_recorded=False)}),
                         ("a reason", {"verification": dict(good["verification"], reasons=["target_mark_unmoved"])}),
                         ("created 0", {"counters": dict(zero)}),
                         ("another preview", {"preview": preview + "x"}),
                         ("another batch", {"batch_id": "bridge-00000000-0000-4000-8000-000000000000"})):
        case(f"verified, {what}", ["verified", saved("v2.json", "post_stock_item", dict(good, **change)), prep], 1,
             "NOT MET")
    case("verified, Educational mode", ["verified", saved("v3.json", "post_stock_item", {"error": {"code": EDUCATION}}),
                                        prep], 1, "STOP-EDUCATION")
    case("again, from the journal", ["again", saved("a.json", "post_stock_item", again), prep], 0, "JOURNAL ANSWER MET")
    case("again, a fresh read instead", ["again", saved("a2.json", "post_stock_item", dict(again, verification={})),
                                         prep], 1, "NOT MET")
    case("taken", ["taken", saved("k.json", "prepare_stock_item", {"error": {"code": "master_name_taken"}})], 0,
         "TAKEN MET")
    case("taken, prepared instead", ["taken", prep], 1, "NOT MET")
    post = saved("p.json", "post_stock_item", good)
    journal([lines[0]])
    case("journal, the batch line alone", ["stockjournal", str(d / "data"), prep, "1"], 0, "JOURNAL MET")
    journal([other, lines[0]])
    case("journal, the No batch's line beside it", ["stockjournal", str(d / "data"), prep, "1"], 0, "JOURNAL MET")
    journal([lines[0], lines[1]])
    case("journal, an intent where none may be", ["stockjournal", str(d / "data"), prep, "1"], 1, "NOT MET")
    journal([other] + lines)
    case("journal, the four", ["stockjournal", str(d / "data"), prep, "4", post, "210"], 0, "JOURNAL MET")
    case("journal, the four, another mark", ["stockjournal", str(d / "data"), prep, "4", post, "209"], 1, "NOT MET")
    journal(lines[:3] + [dict(lines[3], items=[{"name": "x", "guid": BOOK_GUID + "-000000d9", "reason": None}])])
    case("journal, the verdict's GUID another", ["stockjournal", str(d / "data"), prep, "4", post, "210"], 1, "NOT MET")
    journal(lines + lines[3:])
    case("journal, a fifth record", ["stockjournal", str(d / "data"), prep, "4", post, "210"], 1, "NOT MET")
    (d / "data" / JOURNAL).write_text("not json\n", encoding="utf-8")
    case("journal, a line not JSON", ["stockjournal", str(d / "data"), prep, "1"], 2, "NOT READ")
    case("journal, no file", ["stockjournal", str(d / "nodata"), prep, "1"], 2, "NOT READ")
    case("postcall, placed", ["postcall", prep, str(d / "run" / "inbox"), "y1-post-1.json"], 0, "placed y1-post-1.json")
    placed = json.loads((d / "run" / "inbox" / "y1-post-1.json").read_text(encoding="utf-8"))
    total += 1
    right += placed == {"tool": "post_stock_item", "arguments": {"batch_id": batch}}
    print(f"{'RIGHT' if placed == {'tool': 'post_stock_item', 'arguments': {'batch_id': batch}} else 'WRONG'} "
          "postcall, the call file holds the tool and the batch id alone")
    case("postcall, the name again", ["postcall", prep, str(d / "run" / "inbox"), "y1-post-1.json"], 1, "REFUSED")
    print(f"{total} cases, {right} right")
    return 0 if right == total else 1


def main(argv):
    if len(argv) == 2 and argv[0] == "--selftest":
        return selftest(argv[1])
    return run(argv)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
