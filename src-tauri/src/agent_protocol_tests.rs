use super::*;
use std::path::Path;

#[path = "agent_protocol_cap_tests.rs"]
mod cap_tests;

#[path = "agent_protocol_redaction_tests.rs"]
mod redaction_tests;

fn server(path: &Path) -> Server {
    Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: path.to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::MaskParties,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

fn initialize(version: &str) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":version,"capabilities":{},"clientInfo":{"name":"regression","version":"1"}
    }})
}

async fn session(server: Server, requests: &[Value]) -> Vec<Value> {
    let input = requests
        .iter()
        .map(|value| format!("{value}\n"))
        .collect::<String>();
    let mut output = Vec::new();
    serve_stdio(server, BufReader::new(input.as_bytes()), &mut output)
        .await
        .expect("stdio session");
    String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The server tells the client, once, how to start: which tool first, when to
/// ask which company, and that the figures go to the AI provider. A host may
/// drop it, so each statement is pinned here by its phrase and nothing else
/// depends on it.
#[tokio::test]
async fn initialize_carries_the_server_instructions() {
    for (import_enabled, writes_enabled) in [(false, false), (true, false), (true, true)] {
        let instructions = served_instructions(import_enabled, writes_enabled).await;
        for needle in [
        "Start with list_companies",
        "every tool that reads a company's books needs a company_guid from it",
        "If exactly one company is open and the user named no client, use it and say which company in your first line.",
        "If the user names a client and exactly one open company matches that name, use it and say which.",
        "ask which, offering the list; never guess a company.",
        "State the company, the exact dates and any ledger you used in the first line of your answer",
        "Everything you read through these tools, amounts included, goes to the AI provider.",
        "Otherwise, whether several are open or the name matches none or more than one, ask which",
        "Put anything partial, withheld, not established or not checked in that first line, before the figures.",
        "Take a next step it names only if it is a different read, narrower dates, or repeating the same read once when the refusal says that is safe, and say what you changed; for any other next step, ask the user.",
        "Never get around a refusal by another route.",
        "If tally_status carries build_notice, tell the person once, in your own words, what it says about this build's date and where releases are listed.",
        "Ask before a read that scans vouchers over more than one month (for example vouchers, a register, ledger_movement or voucher_presence), saying the window you would read, unless the user already gave the dates or the financial year;",
    ] {
            assert!(instructions.contains(needle), "missing: {needle}");
        }
        assert!(
            instructions.len() < 2_000,
            "kept short: {}",
            instructions.len()
        );
    }
}

/// An outstandings party detail reads the company's vouchers from the start of
/// the books to `as_of`, whatever period the user named, so the exemption for a
/// period the user gave must not reach it. The first wording of the scan rule
/// listed it beside reads whose window the user's dates do set.
#[tokio::test]
async fn the_scan_rule_always_asks_before_an_outstandings_party_detail() {
    for (import_enabled, writes_enabled) in [(false, false), (true, false), (true, true)] {
        let instructions = served_instructions(import_enabled, writes_enabled).await;
        assert!(
            instructions.contains("unless the user already gave the dates or the financial year; an outstandings party detail reads from the start of the books whatever period was given, so always ask before it."),
            "{instructions}"
        );
        let exemption = instructions
            .find("unless the user already gave the dates")
            .unwrap();
        let detail = instructions.find("an outstandings party detail").unwrap();
        assert!(
            exemption < detail,
            "the detail is named after the exemption, not inside it: {instructions}"
        );
        assert_eq!(
            instructions.matches("outstandings party detail").count(),
            1,
            "{instructions}"
        );
        // After the first-line rules, so "that first line" still points at the answer's first line.
        assert!(
            instructions
                .find("in that first line, before the figures.")
                .unwrap()
                < instructions.find("Ask before a read that scans").unwrap(),
            "{instructions}"
        );
    }
}

async fn served_instructions(import_enabled: bool, writes_enabled: bool) -> String {
    let directory = tempfile::tempdir().unwrap();
    let mut served = server(directory.path());
    served.settings.import_enabled = import_enabled;
    served.settings.posting = Posting::from_enabled(writes_enabled);
    let responses = session(served, &[initialize("2025-06-18")]).await;
    responses[0]["result"]["instructions"]
        .as_str()
        .expect("initialize carries instructions")
        .to_string()
}

/// Asking the user before posting told an assistant with no posting tool that
/// posting was possible: in a plan-only eval, told to post, most plans called a
/// post_import that was not served or promised to post after a yes. Each mode
/// now says what it cannot do, and only the posting mode asks before posting.
#[tokio::test]
async fn the_instructions_say_what_this_connection_can_do_with_vouchers() {
    let never_claimed = "never say that anything was or will be posted from this chat.";
    let asks_before_posting = "Ask the user before you prepare or post anything, and never choose a ledger for a voucher on their behalf.";

    let read_only = served_instructions(false, false).await;
    assert!(
        read_only.ends_with("This connection cannot prepare or post vouchers: if the user asks to enter or post anything in Tally, say so plainly, and never say that anything was or will be posted from this chat. Never choose a ledger for a voucher on their behalf."),
        "{read_only}"
    );
    assert!(!read_only.contains(asks_before_posting), "{read_only}");
    assert!(!read_only.contains("can only prepare"), "{read_only}");

    let prepare = served_instructions(true, false).await;
    for needle in [
        "This connection cannot post to Tally: it can only prepare a local import file that the user imports in Tally themselves, so if they ask to post, say so plainly",
        never_claimed,
        "Ask the user before you prepare anything, and never choose a ledger for a voucher on their behalf.",
    ] {
        assert!(prepare.contains(needle), "missing: {needle}\n{prepare}");
    }
    assert!(
        prepare.ends_with("Ask the user before you prepare anything, and never choose a ledger for a voucher on their behalf."),
        "{prepare}"
    );
    assert!(!prepare.contains(asks_before_posting), "{prepare}");
    assert!(
        !prepare.contains("cannot prepare or post vouchers"),
        "{prepare}"
    );

    let post = served_instructions(true, true).await;
    assert!(post.ends_with(asks_before_posting), "{post}");
    assert!(
        !post.contains("cannot post") && !post.contains(never_claimed),
        "{post}"
    );

    // Writes alone mean posting: the setting turns import on with it.
    assert_eq!(served_instructions(false, true).await, post);
}

/// Every `description` string under `value`, with the JSON path that holds it.
fn descriptions<'a>(value: &'a Value, path: &str, out: &mut Vec<(String, &'a str)>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let child_path = format!("{path}.{key}");
                match (key.as_str(), child) {
                    ("description", Value::String(text)) => out.push((child_path, text)),
                    _ => descriptions(child, &child_path, out),
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                let name = item["name"]
                    .as_str()
                    .map_or(index.to_string(), str::to_string);
                descriptions(item, &format!("{path}[{name}]"), out);
            }
        }
        _ => {}
    }
}

/// While the retired batch setting refuses `post_import` (#1090), posting is
/// still configured on: both posting tools stay listed, so the refusal names
/// what to remove rather than the tool vanishing.
#[tokio::test]
async fn the_retired_batch_setting_keeps_the_posting_tools_listed() {
    let directory = tempfile::tempdir().unwrap();
    let mut served = server(directory.path());
    served.settings.posting = Posting::RetiredSettingPresent;
    let responses = session(
        served,
        &[
            initialize("2025-06-18"),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        ],
    )
    .await;
    let names: Vec<&str> = responses[1]["result"]["tools"]
        .as_array()
        .expect("tools/list result")
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"post_import"), "{names:?}");
    assert!(names.contains(&"acknowledge_post_review"), "{names:?}");
}

/// The server instructions and every tool and parameter description pair their
/// backticks, checked as `initialize` and `tools/list` serve them, with posting
/// off and on. One lost backtick turns every later code span in that text inside
/// out, and a test that looks for a phrase still finds it: a merge into #1049
/// left "whatever the statetop` ranks" in the outstandings description (#1109).
///
/// Parity only: an even number of lost or added backticks in one text passes.
/// Not covered: the texts in tool results (headlines, `limitations`,
/// `next_step` and refusal lines), which an assistant also reads but which
/// `tools/list` does not serve.
#[tokio::test]
async fn every_served_description_and_instruction_pairs_its_backticks() {
    let mut tool_counts = Vec::new();
    for (import_enabled, writes_enabled) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let directory = tempfile::tempdir().unwrap();
        let mut served = server(directory.path());
        served.settings.max_bytes = 4_000_000;
        served.settings.import_enabled = import_enabled;
        served.settings.posting = Posting::from_enabled(writes_enabled);
        // The tax-audit tool rides with posting here, so its texts are checked too.
        served.settings.audit_enabled = writes_enabled;
        let responses = session(
            served,
            &[
                initialize("2025-06-18"),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            ],
        )
        .await;
        let mut texts = Vec::new();
        let instructions = responses[0]["result"]["instructions"]
            .as_str()
            .expect("initialize carries instructions");
        texts.push(("instructions".to_string(), instructions));
        let tools = &responses[1]["result"]["tools"];
        let count = tools.as_array().expect("tools/list result").len();
        for tool in tools.as_array().unwrap() {
            assert!(tool["description"].is_string(), "{}", tool["name"]);
        }
        descriptions(tools, "tools", &mut texts);
        let unpaired: Vec<&str> = texts
            .iter()
            .filter(|(_, text)| text.matches('`').count() % 2 == 1)
            .map(|(path, _)| path.as_str())
            .collect();
        assert!(
            unpaired.is_empty(),
            "import_enabled={import_enabled} writes_enabled={writes_enabled}: unpaired backtick in {unpaired:?}"
        );
        tool_counts.push(count);
    }
    // The flags must change what is served, or the posting-on cases checked nothing new.
    assert!(tool_counts[3] > tool_counts[0], "{tool_counts:?}");
}

/// The tax-audit tool is served only with its setting on: the default `tools/list` does not carry
/// it, the same list with the setting on does, and nothing else changes.
#[tokio::test]
async fn tools_list_carries_the_tax_audit_tool_only_with_its_setting_on() {
    let mut names_by_setting = Vec::new();
    for audit_enabled in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let mut served = server(directory.path());
        served.settings.audit_enabled = audit_enabled;
        let responses = session(
            served,
            &[
                initialize("2025-06-18"),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            ],
        )
        .await;
        let names: std::collections::BTreeSet<String> = responses[1]["result"]["tools"]
            .as_array()
            .expect("tools/list result")
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect();
        names_by_setting.push(names);
    }
    assert!(!names_by_setting[0].contains("audit_test_run"));
    let added: Vec<&String> = names_by_setting[1]
        .difference(&names_by_setting[0])
        .collect();
    assert_eq!(added, ["audit_test_run"]);
    assert!(names_by_setting[0].is_subset(&names_by_setting[1]));
}

/// A client that asked for tiny responses still gets its handshake: below the
/// floor that carries guidance, `initialize` omits the instructions and keeps
/// everything else.
#[tokio::test]
async fn initialize_omits_the_instructions_below_the_guidance_floor() {
    for (max_bytes, carries) in [(256, false), (4_095, false), (4_096, true)] {
        let directory = tempfile::tempdir().unwrap();
        let mut small = server(directory.path());
        small.settings.max_bytes = max_bytes;
        let responses = session(small, &[initialize("2025-06-18")]).await;
        let result = &responses[0]["result"];
        assert_eq!(result["protocolVersion"], "2025-06-18", "{max_bytes}");
        assert_eq!(result["instructions"].is_string(), carries, "{max_bytes}");
    }
    // A request id near the cap leaves no room for them either: the handshake
    // still succeeds, without, and a retry is not met with `already_initialized`.
    let directory = tempfile::tempdir().unwrap();
    let mut long_id = initialize("2025-06-18");
    long_id["id"] = json!("i".repeat(3_000));
    let mut small = server(directory.path());
    small.settings.max_bytes = 4_096;
    let responses = session(small, &[long_id]).await;
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(responses[0]["result"].get("instructions").is_none());
    // The id bound is on its serialized length: 256 bytes, quotes included,
    // still carries the instructions and 257 does not.
    for (characters, carries) in [(254, true), (255, false)] {
        let directory = tempfile::tempdir().unwrap();
        let mut request = initialize("2025-06-18");
        request["id"] = json!("i".repeat(characters));
        let mut small = server(directory.path());
        small.settings.max_bytes = 4_096;
        let responses = session(small, &[request]).await;
        assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            responses[0]["result"]["instructions"].is_string(),
            carries,
            "{characters}"
        );
    }
}

/// A session is initialized once: a second `initialize` is refused by name, and
/// the session goes on.
#[tokio::test]
async fn a_second_initialize_is_refused_and_the_session_goes_on() {
    let directory = tempfile::tempdir().unwrap();
    let responses = session(
        server(directory.path()),
        &[
            initialize("2025-06-18"),
            initialize("2025-06-18"),
            // A ping is answered in any session; the tool list only in one still initialized.
            json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
        ],
    )
    .await;
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(responses[1].get("result").is_none());
    assert_eq!(responses[1]["error"]["message"], "already_initialized");
    assert!(responses[2]["result"]["tools"].is_array());
}

#[tokio::test]
async fn an_initialize_without_its_protocol_version_is_refused_by_name() {
    let directory = tempfile::tempdir().unwrap();
    let responses = session(
        server(directory.path()),
        &[json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}})],
    )
    .await;
    assert_eq!(responses.len(), 1);
    assert!(responses[0].get("result").is_none());
    assert_eq!(
        responses[0]["error"]["message"],
        "initialize_protocol_version_required"
    );
}

#[tokio::test]
async fn negotiates_fallback_and_returns_complete_text_to_legacy_clients() {
    for (requested, expected) in [
        ("2024-11-05", "2024-11-05"),
        ("2025-06-18", "2025-06-18"),
        ("2025-11-25", "2025-06-18"),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let responses = session(server(directory.path()), &[
            initialize(requested),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"voucher_schema","arguments":{}}}),
        ]).await;
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0]["result"]["protocolVersion"], expected);
        let result = &responses[1]["result"];
        assert_eq!(result["isError"], false);
        let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap())
            .expect("legacy clients receive JSON");
        assert_eq!(text, result["structuredContent"]);
        assert!(text["result"].is_object());
        // Receipt hashes and counts must cover the duplicated content and newline.
        let receipt: Value = serde_json::from_str(
            fs::read_to_string(directory.path().join("agent-egress.jsonl"))
                .unwrap()
                .lines()
                .next()
                .unwrap(),
        )
        .unwrap();
        let wire = format!("{}\n", responses[1]);
        assert_eq!(receipt["bytes_prepared"], wire.len());
        assert_eq!(receipt["response_sha256"], sha256_hex(wire.as_bytes()));
    }
}

#[tokio::test]
async fn rejects_invalid_envelopes_and_preinit_tools_without_dispatch() {
    let directory = tempfile::tempdir().unwrap();
    let responses = session(server(directory.path()), &[
        json!({"jsonrpc":"2.0","id":0,"method":"tools/call","params":{"name":"voucher_schema"}}),
        json!({"id":1,"method":"tools/call","params":{"name":"voucher_schema"}}),
        json!({"jsonrpc":"2.0","id":null,"method":"tools/call","params":{"name":"voucher_schema"}}),
        json!({"jsonrpc":"2.0","id":true,"method":"tools/call","params":{"name":"voucher_schema"}}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":[]}),
        initialize("2025-06-18"),
        json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
    ]).await;
    assert_eq!(responses[0]["error"]["message"], "initialize_required");
    for response in &responses[1..5] {
        assert_eq!(response["error"]["code"], -32600);
        assert!(response["id"].is_null());
    }
    assert!(responses[5]["result"]["protocolVersion"].is_string());
    assert_eq!(responses[6]["result"], json!({}));
    assert!(!directory.path().join("agent-egress.jsonl").exists());
}

#[tokio::test]
async fn oversized_and_malformed_frames_recover_to_next_request() {
    let directory = tempfile::tempdir().unwrap();
    let input = format!(
        "{}\n{{\n{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}}\n",
        "x".repeat(MAX_REQUEST_BYTES)
    );
    let mut output = Vec::new();
    serve_stdio(
        server(directory.path()),
        BufReader::with_capacity(1024, input.as_bytes()),
        &mut output,
    )
    .await
    .unwrap();
    let responses: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 3);
    assert_eq!(
        responses[0]["error"],
        json!({"code": -32600, "message": "request_too_large"})
    );
    assert_eq!(responses[1]["error"]["code"], -32700);
    assert!(responses[1]["id"].is_null());
    assert_eq!(responses[2]["result"], json!({}));
}

/// A line that is not text, and a last line cut off before its newline, are each
/// a parse error by JSON-RPC's number.
#[tokio::test]
async fn a_line_that_is_not_text_or_is_cut_off_is_a_parse_error() {
    let directory = tempfile::tempdir().unwrap();
    let mut output = Vec::new();
    serve_stdio(
        server(directory.path()),
        BufReader::new(&b"\xff\n{\"jsonrpc\""[..]),
        &mut output,
    )
    .await
    .unwrap();
    let errors: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["error"].clone())
        .collect();
    assert_eq!(
        errors,
        [
            json!({"code": -32700, "message": "Parse error"}),
            json!({"code": -32700, "message": "Incomplete message"}),
        ]
    );
}

#[tokio::test]
async fn oversized_request_id_is_refused_before_a_tool_or_receipt() {
    let directory = tempfile::tempdir().unwrap();
    let mut server = server(directory.path());
    server.settings.max_bytes = 256;
    let responses = session(server, &[
        initialize("2025-06-18"),
        json!({"jsonrpc":"2.0","id":"x".repeat(256),"method":"tools/call","params":{"name":"voucher_schema"}}),
    ]).await;
    assert_eq!(
        responses[1]["error"],
        json!({"code": -32600, "message": "request_id_too_large"})
    );
    assert!(format!("{}\n", responses[1]).len() <= 256);
    assert!(!directory.path().join("agent-egress.jsonl").exists());
}

#[tokio::test]
async fn structured_reconciliation_error_keeps_the_saved_batch_and_readback_payload() {
    let directory = tempfile::tempdir().unwrap();
    let server = server(directory.path());
    let batch_id = "bridge-00000000-0000-0000-0000-000000000001";
    let result = json!({
        "content": [{"type":"text","text":"reconciliation required"}],
        "structuredContent": {
            "result": {
                "batch_id": batch_id,
                "dispatch": {"state":"reconciliation_required", "resent":false},
                "counters": {"created":1,"altered":0,"deleted":0},
                "error": {"code":"import_reconciliation_required","message":"reconcile"}
            },
            "evidence": {"state":"partial"}
        },
        "isError": true
    });
    let mut output = Vec::new();
    finish_response(
        &server,
        &mut output,
        json!(17),
        Ok(result),
        None,
        Some(batch_id.to_string()),
        true,
    )
    .await
    .unwrap();
    let response: Value = serde_json::from_slice(&output).unwrap();
    assert!(response.get("error").is_none());
    let structured = &response["result"]["structuredContent"]["result"];
    assert_eq!(structured["batch_id"], batch_id);
    assert_eq!(structured["dispatch"]["state"], "reconciliation_required");
    assert_eq!(structured["counters"]["created"], 1);
    assert_eq!(
        structured["error"]["code"],
        "import_reconciliation_required"
    );
}

#[test]
fn compact_dispatch_response_keeps_wire_commitments_when_outcome_is_unavailable() {
    let response = compact_dispatch_response(&json!({
        "request_sha256":"a".repeat(64),
        "response_sha256":"b".repeat(64),
        "bytes": 42,
        "outcome": null
    }))
    .expect("valid wire commitments");
    assert_eq!(response["request_sha256"], "a".repeat(64));
    assert_eq!(response["response_sha256"], "b".repeat(64));
    assert_eq!(response["bytes"], 42);
    assert!(response["outcome"].is_null());
}

#[test]
fn recovery_egress_error_falls_back_to_the_batch_when_the_compact_response_exceeds_the_cap() {
    let batch_id = "bridge-00000000-0000-0000-0000-000000000001";
    let original = json!({"result":{"structuredContent":{"result":{
        "attempt_recorded":true,
        "dispatch_response":{
            "request_sha256":"a".repeat(64),
            "response_sha256":"b".repeat(64),
            "bytes":42,
            "outcome":{
                "application_status":"success",
                "counters":{"created":1,"altered":0,"deleted":0,"ignored":0,"errors":0,"cancelled":0,"exceptions":0,"line_error_count":0},
                "exceptions_were_reported":true
            }
        }
    }}}});
    let response = recovery_error_with_dispatch(
        json!(1),
        Some(batch_id),
        "egress_record_write_failed",
        &original,
        200,
    );
    assert_eq!(response["error"]["data"], json!({"batch_id":batch_id}));
}

#[test]
fn recovery_egress_error_keeps_the_counters_of_a_ledger_create() {
    let batch_id = crate::synthetic_batch_id(1);
    let counters = json!({"created":1,"altered":0,"deleted":0,"ignored":0,"errors":0,"cancelled":0,"exceptions":0});
    let original = |counters: Value| {
        json!({"result":{"structuredContent":{"result":{
            "attempt_recorded":true,
            "counters":counters,
        }}}})
    };
    let kept = recovery_error_with_dispatch(
        json!(1),
        Some(batch_id),
        "egress_record_write_failed",
        &original(counters.clone()),
        100_000,
    );
    assert_eq!(kept["error"]["data"]["counters"], counters);
    assert_eq!(kept["error"]["data"]["attempt_recorded"], true);
    // A counter Tally did not report, or none at all, is not made up.
    let mut partial = counters.clone();
    partial["errors"] = Value::Null;
    for dropped in [partial, Value::Null, json!("1")] {
        let response = recovery_error_with_dispatch(
            json!(1),
            Some(batch_id),
            "egress_record_write_failed",
            &original(dropped),
            100_000,
        );
        assert!(response["error"]["data"].get("counters").is_none());
    }
    // Over the cap, the batch alone remains.
    let capped = recovery_error_with_dispatch(
        json!(1),
        Some(batch_id),
        "egress_record_write_failed",
        &original(counters),
        200,
    );
    assert_eq!(capped["error"]["data"], json!({"batch_id":batch_id}));
}

#[tokio::test]
async fn unknown_tools_and_methods_return_protocol_errors_with_exact_refusal_receipts() {
    let directory = tempfile::tempdir().unwrap();
    let responses = session(server(directory.path()), &[
        initialize("2025-06-18"),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"absent_tool","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":3,"method":"absent/method"}),
        json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"changed_since","arguments":{}}}),
    ]).await;
    assert_eq!(responses[1]["error"]["code"], -32602);
    assert_eq!(responses[1]["error"]["message"], "tool_not_found");
    assert_eq!(responses[2]["error"]["code"], -32601);
    assert_eq!(responses[3]["result"], json!({}));
    // The removed change-feed tool is an unknown name like any other.
    assert_eq!(responses[4]["error"]["code"], -32602);
    assert_eq!(responses[4]["error"]["message"], "tool_not_found");
    let receipt: Value = serde_json::from_str(
        fs::read_to_string(directory.path().join("agent-egress.jsonl"))
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(receipt["rows_prepared"], 0);
    assert_eq!(receipt["tool"], "unknown");
    assert_eq!(receipt["tool_name_sha256"], sha256_hex(b"absent_tool"));
    assert_eq!(receipt["fields_prepared"], json!([]));
    assert_eq!(
        receipt["response_sha256"],
        sha256_hex(format!("{}\n", responses[1]).as_bytes())
    );
    let removed_tool_receipt: Value =
        fs::read_to_string(directory.path().join("agent-egress.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .find(|receipt| receipt["tool_name_sha256"] == sha256_hex(b"changed_since"))
            .expect("a receipt for the removed tool's name");
    assert_eq!(removed_tool_receipt["tool"], "unknown");
    assert_eq!(removed_tool_receipt["rows_prepared"], 0);
    assert_eq!(removed_tool_receipt["fields_prepared"], json!([]));
    assert_eq!(
        removed_tool_receipt["response_sha256"],
        sha256_hex(format!("{}\n", responses[4]).as_bytes())
    );
}

#[tokio::test]
async fn oversized_untrusted_names_and_selectors_never_expand_receipts() {
    let directory = tempfile::tempdir().unwrap();
    let name = "unrecognized".repeat(100_000);
    let selector = "unverified".repeat(100_000);
    let args = json!({"company_guid":selector});
    let responses = session(server(directory.path()), &[
        initialize("2025-06-18"),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":name,"arguments":args}}),
        json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":name,"arguments":args}}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"voucher_schema","arguments":args}}),
        json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"voucher_schema","arguments":args}}),
        json!({"jsonrpc":"2.0","id":4,"method":"ping"}),
    ]).await;
    assert_eq!(responses[1]["error"]["message"], "tool_not_found");
    assert_eq!(responses.last().unwrap()["result"], json!({}));
    assert_eq!(responses[2]["result"]["isError"], true);
    assert_eq!(
        responses[2]["result"]["structuredContent"]["result"]["error"]["code"],
        "argument_unknown"
    );
    let path = directory.path().join("agent-egress.jsonl");
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.len() < 16_384);
    let receipts: Vec<Value> = std::str::from_utf8(&bytes)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(receipts.len(), 6);
    let preparations = receipts
        .iter()
        .filter(|record| record["record_type"] != "stdio_write_completed")
        .collect::<Vec<_>>();
    assert_eq!(preparations.len(), 4);
    for (index, receipt) in preparations.iter().enumerate() {
        assert_eq!(receipt["args_sha256"], sha256_json(&args));
        assert!(receipt["company_guid"].is_null());
        if index < 2 {
            assert_eq!(receipt["tool"], "unknown");
            assert_eq!(receipt["tool_name_sha256"], sha256_hex(name.as_bytes()));
        } else {
            assert_eq!(receipt["tool"], "voucher_schema");
            assert!(receipt.get("tool_name_sha256").is_none());
        }
    }
    assert_eq!(egress::read_egress_tail(&path, 4).unwrap().records.len(), 4);
}

#[tokio::test]
async fn incomplete_receipt_log_stops_session_but_preserves_durable_batch_recovery() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("agent-egress.jsonl");
    // A whole line Bridge did not write, before a cut tail: no repair vouches for it (#2172), so
    // the log stays unusable and the session must stop.
    fs::write(&path, b"\0\0\0\n{\"partial").unwrap();
    let server = server(directory.path());
    let batch_id = "12345678-abcd-4abc-8abc-123456789012";
    let mut output = Vec::new();
    let result = finish_response(
        &server,
        &mut output,
        json!(2),
        Ok(json!({})),
        Some(EgressContext {
            evidence: None,
            tool: "build_import_xml".into(),
            args_sha256: sha256_json(&json!({})),
            company_guid: None,
            request_trail: None,
        }),
        Some(batch_id.into()),
        true,
    )
    .await;
    assert_eq!(result, Err(EgressCode::LogIncomplete.into()));
    let response: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(response["error"]["message"], "egress_log_incomplete");
    assert_eq!(response["error"]["data"]["batch_id"], batch_id);
    assert_eq!(fs::read(&path).unwrap(), b"\0\0\0\n{\"partial");

    // The stdio loop propagates the terminal receipt error before another call.
    let requests = [
        initialize("2025-06-18"),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"voucher_schema"}}),
        json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
    ];
    let input = requests
        .iter()
        .map(|value| format!("{value}\n"))
        .collect::<String>();
    let mut output = Vec::new();
    assert_eq!(
        serve_stdio(server, BufReader::new(input.as_bytes()), &mut output).await,
        Err(EgressCode::LogIncomplete.into())
    );
    let responses: Vec<Value> = std::str::from_utf8(&output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(fs::read(path).unwrap(), b"\0\0\0\n{\"partial");
}

#[path = "agent_protocol_evidence_tests.rs"]
mod evidence_tests;

#[tokio::test]
async fn a_call_already_done_is_answered_before_a_later_frame() {
    // `voucher_schema` needs no Tally read, so it is done on its first poll.
    // The ping behind it must not overtake its answer: the call in flight is
    // polled before input is read. Repeated because an unbiased select would
    // pass by chance about half the time.
    for _ in 0..20 {
        let directory = tempfile::tempdir().unwrap();
        let responses = session(
            server(directory.path()),
            &[
                initialize("2025-06-18"),
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"voucher_schema"}}),
                json!({"jsonrpc":"2.0","id":3,"method":"ping"}),
            ],
        )
        .await;
        let ids: Vec<Value> = responses.iter().map(|value| value["id"].clone()).collect();
        assert_eq!(ids, vec![json!(1), json!(2), json!(3)]);
    }
}
