//! Every company, ledger, party and voucher number below is fabricated or is
//! the repository's existing synthetic capture. Nothing here is evidence about
//! a real book.
use super::*;
use crate::agent::voucher_parse::window_with_composite_vouchers;
use bridge_tally_transport::TallyEndpointConfig;
use tally_protocol_simulator::{
    Fixture, ResponseFraming, ScenarioPlan, SequenceSimulator, WireEncoding,
};

const CAPTURED_GUID: &str = "61c6de69-1748-461c-ad3f-162cb949df9f";
const GUID: &str = "00000000-0000-4000-8000-000000000001";

fn offline_server(directory: &std::path::Path) -> Server {
    Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

fn proposal(number: &str, party: &str, total: &str) -> Value {
    json!({
        "date": "20260901",
        "voucher_type": "Journal",
        "voucher_number": number,
        "party": party,
        "entries": [
            {"ledger": party, "amount": format!("-{total}")},
            {"ledger": "WR2 Sales", "amount": total},
        ],
    })
}

#[test]
fn proposal_marker_bytes_are_admitted_before_entry_conversion() {
    let batch = "bridge-2b1c9f4e-9d3a-4f71-8c2e-5a6b7c8d9e01";
    let marker = agent_import::import_identity(batch, "txn-001").to_string();
    assert_eq!(marker.len(), 36);
    let party = "P".repeat(
        book_presence::MAX_TEXT_CHARS
            - "20260901".len()
            - "Journal".len()
            - "1".len()
            - marker.len(),
    );
    let mut vouchers = (0..256)
        .map(|_| {
            json!({
                "date": "20260901",
                "voucher_type": "Journal",
                "voucher_number": "1",
                "party": party,
                "batch_id": batch,
                "bridge_txn_id": "txn-001",
                "entries": [{"ledger": "L", "amount": "1"}],
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        parse_proposals(&json!({"vouchers": vouchers}))
            .expect("exact marker metadata limit")
            .as_slice()
            .len(),
        256
    );
    // The public adapter owns this marker. One valid extra party byte must be
    // rejected by raw admission before an invalid amount can be parsed.
    vouchers[255]["party"] = json!(format!("{party}P"));
    vouchers[255]["entries"][0]["amount"] = json!("not-an-amount");
    assert_eq!(
        parse_proposals(&json!({"vouchers": vouchers})).map_err(|failure| failure.code),
        Err("presence_proposal_raw_bytes_too_large".to_string())
    );
}

#[test]
fn book_window_admits_marker_metadata_before_entry_descriptors() {
    let marker =
        agent_import::import_identity("bridge-2b1c9f4e-9d3a-4f71-8c2e-5a6b7c8d9e01", "txn-001")
            .to_string();
    let guid_prefix = "00000000-0000-4000-8000-000000000000";
    let number = "N".repeat(
        book_presence::MAX_TEXT_CHARS
            - format!("{guid_prefix}-00000000").len()
            - "20260901".len()
            - "Journal".len()
            - marker.len(),
    );
    let mut rows = (0..256)
        .map(|position| {
            json!({
                "guid": format!("{guid_prefix}-{position:08}"),
                "date": "20260901",
                "voucher_type": "Journal",
                "voucher_number": number,
                "narration": narration_with(&marker),
                "amounts": [{"ledger": "L", "amount": "1"}],
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        book_window("20260901", "20260930", WindowRead::Complete, &rows)
            .expect("exact marker metadata limit")
            .vouchers()
            .len(),
        256
    );
    rows[255]["voucher_number"] = json!(format!("{number}N"));
    rows[255]["amounts"][0]["amount"] = json!("not-an-amount");
    assert_eq!(
        book_window("20260901", "20260930", WindowRead::Complete, &rows),
        Err(PresenceError::WindowRawEntryBytesTooLarge)
    );
}

fn args(vouchers: Value, numbering: &str) -> Value {
    json!({
        "company_guid": CAPTURED_GUID,
        "from": "20260901",
        "to": "20260930",
        "numbering": [{"voucher_type": "Journal", "numbering_method": numbering}],
        "vouchers": vouchers,
    })
}

// --- admission, before any Tally read ----------------------------------

#[tokio::test]
async fn presence_arguments_are_bounded_before_any_tally_probe() {
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    let base = proposal("JV-1", "Cash", "12.50");
    for (arguments, code) in [
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}]}),
            "vouchers_required",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "vouchers":[base.clone()]}),
            "numbering_required",
        ),
        (
            json!({"company_guid":GUID,"from":"20260930","to":"20260901",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[base.clone()]}),
            "invalid_date_range",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"sometimes"}],
                "vouchers":[base.clone()]}),
            "argument_invalid:numbering",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[]}),
            "argument_invalid:vouchers",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[{"date":"20260901","voucher_type":"Journal","entries":[]}]}),
            "argument_invalid:vouchers",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[{"date":"2-0-2-6-0-9-0-1","voucher_type":"Journal",
                    "entries":[{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]}]}),
            "argument_invalid:vouchers",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[{"date":"20260901","voucher_type":"Journal",
                    "entries":[{"ledger":"Cash","amount":"maybe"}]}]}),
            "presence_amount_invalid",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[base.clone()],"ledger":"Cash"}),
            "argument_unknown",
        ),
    ] {
        let response = server
            .call_tool_response("voucher_presence", arguments)
            .await;
        assert_eq!(response.value["isError"], true, "{code}");
        assert_eq!(
            response.value["structuredContent"]["result"]["error"]["code"], code,
            "{code}"
        );
        // Nothing may cost a Tally read.
        assert_eq!(response.value["structuredContent"]["evidence"]["bytes"], 0);
    }
}

#[tokio::test]
async fn an_over_large_proposal_set_is_refused_rather_than_trimmed() {
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    let vouchers = vec![proposal("JV-1", "Cash", "12.50"); MAX_PRESENCE_VOUCHERS + 1];
    let response = server
        .call_tool_response("voucher_presence", args(json!(vouchers), "manual"))
        .await;
    assert_eq!(
        response.value["structuredContent"]["result"]["error"]["code"],
        "argument_invalid:vouchers"
    );
}

#[test]
fn the_published_schema_names_the_three_numbering_methods_and_its_bounds() {
    let definitions = tool_definitions(true, false);
    let tool = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "voucher_presence"))
        .expect("voucher_presence tool definition");
    let schema = &tool["inputSchema"];
    assert_eq!(
        schema["properties"]["numbering"]["items"]["properties"]["numbering_method"]["enum"],
        json!(["manual", "automatic", "unknown"])
    );
    assert_eq!(
        schema["properties"]["vouchers"]["maxItems"],
        json!(MAX_PRESENCE_VOUCHERS)
    );
    assert_eq!(
        schema["required"],
        json!(["company_guid", "from", "to", "numbering", "vouchers"])
    );
    // The tool reads; it is annotated read-only and never as a write. An absent
    // annotation would read to a host as "destructive".
    assert_eq!(tool["annotations"]["readOnlyHint"], json!(true));
    assert_eq!(tool["annotations"]["destructiveHint"], json!(false));
    let description = tool["description"].as_str().expect("tool description");
    assert!(description.contains("manual"));
    // The spelling matters: `safe_reason_code` returns the `presence_`-prefixed
    // form, but a caller reads the serde one off an item's `reason` field, and a
    // description advertising the wrong one is a string no caller can ever match.
    assert!(description.contains("reason `window_not_proven_complete`"));
    assert!(!description.contains("presence_window_not_proven_complete"));
    assert!(!description.contains("REMOTEID"));
}

/// `remote_id` is no longer an accepted input: the shipped read cannot fetch
/// `REMOTEID`, so supplying one could only ever withhold a verdict that a
/// unique manual number would otherwise settle. Refusing the input is more
/// honest than accepting it and degrading.
#[tokio::test]
async fn a_remote_id_is_not_an_accepted_input_at_this_surface() {
    let definitions = tool_definitions(true, false);
    let schema = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "voucher_presence"))
        .expect("voucher_presence schema")["inputSchema"]
        .clone();
    assert!(schema["properties"]["vouchers"]["items"]["properties"]
        .get("remote_id")
        .is_none());
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    let response = server
        .call_tool_response(
            "voucher_presence",
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[{"date":"20260901","voucher_type":"Journal","remote_id":"tally-1",
                    "entries":[{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]}]}),
        )
        .await;
    assert_eq!(
        response.value["structuredContent"]["result"]["error"]["code"],
        "argument_invalid:vouchers"
    );
    assert_eq!(response.value["structuredContent"]["evidence"]["bytes"], 0);
}

#[test]
fn the_result_is_pageable_so_an_over_large_report_is_not_discarded() {
    // `page_shape` recognises `items` with an `offset`; without that this
    // shape is untrimmable and a complete report is replaced wholesale by
    // `agent_response_too_large` after every Tally read has been paid for.
    let mut structured = json!({"result":{"offset":0,"total":3,"items":
        (0..3).map(|id| json!({"position":id,"padding":"x".repeat(256)})).collect::<Vec<_>>()}});
    let (bounded, trimmed, _) =
        enforce_response_byte_cap(structured.clone(), 400).expect("trims rather than refusing");
    assert!(trimmed);
    let kept = bounded["result"]["items"].as_array().expect("items");
    assert!(!kept.is_empty() && kept.len() < 3);
    assert_eq!(bounded["result"]["next_offset"], kept.len());
    // And an untrimmed report keeps every row and offers no cursor.
    structured["result"]["items"] = json!([{"position":0}]);
    let (complete, trimmed, _) = enforce_response_byte_cap(structured, 10_000).expect("fits");
    assert!(!trimmed);
    assert!(complete["result"].get("next_offset").is_none());
}

#[test]
fn a_caller_limited_presence_page_includes_its_resume_cursor() {
    let entries = [
        ObservedEntry {
            ledger: "Cash",
            amount: "-1.00",
        },
        ObservedEntry {
            ledger: "Sales",
            amount: "1.00",
        },
    ];
    let proposal_inputs = [0, 1].map(|position| ProposedVoucherInput {
        position,
        date: "20260901",
        voucher_type: "Journal",
        voucher_number: Some(if position == 0 { "JV-0" } else { "JV-1" }),
        remote_id: None,
        narration_marker: None,
        party: None,
        entries: &entries,
    });
    let proposals = ProposedVoucher::from_inputs(proposal_inputs).expect("proposals");
    let window = BookWindow::from_observations(ObservedWindow {
        from: "20260901",
        to: "20260930",
        read: WindowRead::Complete,
        remote_id_evidence: ColumnEvidence::NotRead,
        narration_evidence: ColumnEvidence::NotRead,
        vouchers: std::iter::empty(),
    })
    .expect("complete empty window");
    let catalogue = vec!["Cash".to_string(), "Sales".to_string()];
    let catalog = MasterCatalog::new(MasterClass::Ledger, &catalogue).expect("catalog");
    let numbering =
        NumberingDeclaration::new([("Journal", NumberingMethod::Manual)]).expect("numbering");
    let request =
        PresenceRequest::new(&window, &catalog, &numbering, &proposals).expect("presence request");
    let report = book_presence::assess(&request);

    let (result, truncated) = presence_result(
        &report,
        &catalogue,
        WindowRead::Complete,
        None,
        0,
        1,
        200_000,
    );
    assert!(truncated);
    assert_eq!(result["offset"], 0);
    assert_eq!(result["total"], 2);
    assert_eq!(result["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(result["next_offset"], 1);
}

#[test]
fn an_unknown_numbering_method_is_refused_at_the_published_schema() {
    assert_eq!(
        validate_tool_arguments(
            "voucher_presence",
            &json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[],"vouchers":[proposal("JV-1","Cash","12.50")]}),
        ),
        Err("argument_invalid:numbering".to_string())
    );
}

#[tokio::test]
async fn cross_input_refusals_also_cost_no_tally_read() {
    // A date outside the window and an undeclared voucher type depend only on
    // the arguments. Deferring them to the crate boundary would spend a
    // company probe, a catalogue read and a full voucher window first.
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    for (arguments, code) in [
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[{"date":"20261015","voucher_type":"Journal",
                    "entries":[{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]}]}),
            "presence_window_does_not_cover",
        ),
        (
            json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers":[{"date":"20260901","voucher_type":"Part and Labour Sale",
                    "entries":[{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]}]}),
            "presence_numbering_method_undeclared",
        ),
    ] {
        let response = server
            .call_tool_response("voucher_presence", arguments)
            .await;
        assert_eq!(
            response.value["structuredContent"]["result"]["error"]["code"], code,
            "{code}"
        );
        assert_eq!(response.value["structuredContent"]["evidence"]["bytes"], 0);
    }
}

/// The bound is not restated anywhere, so the test must not restate it either:
/// it reads `maxLength` out of the published schema and proves the boundary
/// tracks it. If the schema moves, this moves with it; if the enforcement stops
/// following the schema, this fails.
#[tokio::test]
async fn nested_bounds_are_read_from_the_schema_rather_than_duplicated() {
    let definitions = tool_definitions(true, false);
    let schema = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "voucher_presence"))
        .map(|tool| tool["inputSchema"].clone())
        .expect("voucher_presence schema");
    let limit = schema["properties"]["vouchers"]["items"]["properties"]["voucher_number"]
        ["maxLength"]
        .as_u64()
        .expect("a published maxLength") as usize;
    let entries =
        json!([{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]);
    let numbering = json!([{"voucher_type":"Journal","numbering_method":"manual"}]);
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    for (length, refused) in [(limit, false), (limit + 1, true)] {
        let response = server
            .call_tool_response(
                "voucher_presence",
                json!({"company_guid":GUID,"from":"20260901","to":"20260930","numbering":numbering,
                    "vouchers":[{"date":"20260901","voucher_type":"Journal",
                        "voucher_number":"x".repeat(length),"entries":entries}]}),
            )
            .await;
        let code = &response.value["structuredContent"]["result"]["error"]["code"];
        assert_eq!(
            code == "argument_invalid:vouchers",
            refused,
            "length {length} against a published limit of {limit}"
        );
        assert_eq!(response.value["structuredContent"]["evidence"]["bytes"], 0);
    }
}

#[tokio::test]
async fn nested_arguments_are_bounded_to_the_published_schema() {
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    let long = "x".repeat(agent_import::MAX_MASTER_NAME_CHARS + 1);
    let entries =
        json!([{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]);
    for (vouchers, numbering, code) in [
        // A voucher number past the advertised 1024 characters.
        (
            json!([{"date":"20260901","voucher_type":"Journal","voucher_number":long,"entries":entries}]),
            json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
            "argument_invalid:vouchers",
        ),
        // A ledger name past the advertised limit.
        (
            json!([{"date":"20260901","voucher_type":"Journal",
                "entries":[{"ledger":long,"amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]}]),
            json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
            "argument_invalid:vouchers",
        ),
        // An amount past the advertised 64 characters.
        (
            json!([{"date":"20260901","voucher_type":"Journal",
                "entries":[{"ledger":"Cash","amount":"1".repeat(65)},{"ledger":"WR2 Sales","amount":"1.00"}]}]),
            json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
            "argument_invalid:vouchers",
        ),
        // A nested property the schema does not declare.
        (
            json!([{"date":"20260901","voucher_type":"Journal","narration":"hello","entries":entries}]),
            json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
            "argument_invalid:vouchers",
        ),
        // A blank nested string.
        (
            json!([{"date":"20260901","voucher_type":"Journal","party":"   ","entries":entries}]),
            json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
            "argument_invalid:vouchers",
        ),
        // The same discipline on the numbering declaration.
        (
            json!([{"date":"20260901","voucher_type":"Journal","entries":entries}]),
            json!([{"voucher_type":"Journal","numbering_method":"manual","note":"x"}]),
            "argument_invalid:numbering",
        ),
    ] {
        let response = server
            .call_tool_response(
                "voucher_presence",
                json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                    "numbering":numbering,"vouchers":vouchers}),
            )
            .await;
        assert_eq!(
            response.value["structuredContent"]["result"]["error"]["code"], code,
            "{code}"
        );
        assert_eq!(response.value["structuredContent"]["evidence"]["bytes"], 0);
    }
}

// --- typed parses -------------------------------------------------------

#[test]
fn case_distinct_voucher_types_keep_independent_numbering_declarations() {
    // Voucher types are identity, not master names: folding their case could
    // let two distinct Tally types claim the same manual-number namespace.
    // Exact duplicates with differing methods still fail in the core type.
    parse_numbering(&json!({"numbering":[
        {"voucher_type":"Journal","numbering_method":"manual"},
        {"voucher_type":"journal","numbering_method":"automatic"},
    ]}))
    .expect("case-distinct voucher types are independent");
}

#[test]
fn a_window_row_becomes_a_book_voucher_without_inventing_a_remote_id() {
    let row = json!({
        "guid": format!("{CAPTURED_GUID}-00000001"),
        "date": "20260901",
        "voucher_number": "JV-1",
        "voucher_type": "Journal",
        "party": "Bridge Nested Debtor WR4",
        "cancelled": false,
        "optional": false,
        "amounts": [
            {"ledger": "Bridge Nested Debtor WR4", "amount": "-12.50"},
            {"ledger": "WR2 Sales", "amount": "12.50"},
        ],
    });
    let window =
        book_window("20260901", "20260901", WindowRead::Complete, &[row]).expect("book window");
    let voucher = &window.vouchers()[0];
    assert_eq!(voucher.key(), format!("{CAPTURED_GUID}-00000001"));
    assert_eq!(voucher.magnitude().as_str(), "12.5");
    assert!(voucher.balanced());
    assert_eq!(voucher.party(), Some("Bridge Nested Debtor WR4"));
}

/// A voucher that names nobody reaches this adapter as `"party": ""`, because
/// the window JSON spells an absent string that way rather than omitting the
/// key. Read literally that says the voucher *has* a party whose name is blank,
/// and two guards then fired on a book that merely had such a voucher: the
/// catalogue check reported all 864 masters incomplete, and the presence engine
/// refused the window with `presence_text_blank`.
///
/// Tally does send an empty party element -- it is a real shape, not our
/// invention -- which is exactly why this has to mean "no party" rather than
/// being refused.
#[test]
fn a_voucher_naming_nobody_has_no_party_rather_than_a_blank_one() {
    let row = json!({
        "guid": format!("{CAPTURED_GUID}-00000002"),
        "date": "20260901",
        "voucher_number": "JV-2",
        "voucher_type": "Journal",
        "party": "",
        "cancelled": false,
        "optional": false,
        "amounts": [
            {"ledger": "WR2 Purchases", "amount": "-12.50"},
            {"ledger": "WR2 Sales", "amount": "12.50"},
        ],
    });
    let window = book_window("20260901", "20260901", WindowRead::Complete, &[row])
        .expect("a voucher with no party must not fail the window");
    let voucher = &window.vouchers()[0];
    assert_eq!(
        voucher.party(),
        None,
        "an empty party is an absent party, not a party named the empty string"
    );
    assert_eq!(voucher.magnitude().as_str(), "12.5");
}

#[test]
fn party_names_are_marked_for_egress_and_accounting_selectors_are_not() {
    let entry = json!({
        "position": 0,
        "voucher_number": "JV-1",
        "party": {"party_state": "bound", "catalog_name": "Bridge Nested Debtor WR4"},
        "presence": "present",
        "book_key": "book-1",
        "differences": [
            {"field": "party", "proposed": "Debtor As Written", "observed": "Bridge Nested Debtor WR4"},
            {"field": "amount", "proposed": "12.5", "observed": "11.5"},
            {"field": "voucher_type", "proposed": "Sales", "observed": "Receipt"},
        ],
    });
    let marked = mark_presence_party_names(entry);
    assert_eq!(
        marked["party"]["catalog_name"][super::super::PARTY_NAME_MARKER],
        "Bridge Nested Debtor WR4"
    );
    assert_eq!(
        marked["differences"][0]["proposed"][super::super::PARTY_NAME_MARKER],
        "Debtor As Written"
    );
    // An amount is not a party name and must not be wrapped.
    assert_eq!(marked["differences"][1]["proposed"], "12.5");
    assert_eq!(marked["differences"][2]["field"], "voucher_type");
    assert_eq!(marked["differences"][2]["observed"], "Receipt");
    assert_eq!(marked["voucher_number"], "JV-1");
    let masked = redact_value(marked, Redaction::MaskParties);
    let text = masked.to_string();
    assert!(!text.contains("Bridge Nested Debtor WR4"), "{text}");
    assert!(text.contains("12.5"));
}

// --- one live-shaped cycle ---------------------------------------------

fn company_xml() -> String {
    format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY NAME=\"WR2 Unicode Lab\"><GUID>{CAPTURED_GUID}</GUID><COMPANYNUMBER>1</COMPANYNUMBER><BOOKSFROM>20260401</BOOKSFROM></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>")
}

fn catalogue_xml() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    String::from_utf16(&words).expect("captured native catalogue")
}

/// Two vouchers already in the book, one of them posted short of its source.
fn window_xml() -> String {
    format!(
        concat!(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>",
            "<VOUCHER><DATE>20260901</DATE><VOUCHERNUMBER>JV-1</VOUCHERNUMBER>",
            "<VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><GUID>{guid}-00000001</GUID>",
            "<MASTERID>1</MASTERID><ALTERID>12</ALTERID>",
            "<PARTYLEDGERNAME>Bridge Nested Debtor WR4</PARTYLEDGERNAME>",
            "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>",
            "<ALLLEDGERENTRIES.LIST><LEDGERNAME>Bridge Nested Debtor WR4</LEDGERNAME>",
            "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-12.50</AMOUNT></ALLLEDGERENTRIES.LIST>",
            "<ALLLEDGERENTRIES.LIST><LEDGERNAME>WR2 Sales</LEDGERNAME>",
            "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>12.50</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER>",
            "<VOUCHER><DATE>20260902</DATE><VOUCHERNUMBER>JV-2</VOUCHERNUMBER>",
            "<VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><GUID>{guid}-00000002</GUID>",
            "<MASTERID>2</MASTERID><ALTERID>13</ALTERID>",
            "<PARTYLEDGERNAME>Café Naïve Traders</PARTYLEDGERNAME>",
            "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>",
            "<ALLLEDGERENTRIES.LIST><LEDGERNAME>Café Naïve Traders</LEDGERNAME>",
            "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-7.00</AMOUNT></ALLLEDGERENTRIES.LIST>",
            "<ALLLEDGERENTRIES.LIST><LEDGERNAME>WR2 Sales</LEDGERNAME>",
            "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>7.00</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER>",
            "</COLLECTION></DATA></BODY></ENVELOPE>"
        ),
        guid = CAPTURED_GUID
    )
}

/// The shapes the runtime actually issues: an identity pair, then one block
/// per paired native read. Built rather than hand-indexed, because this tool
/// performs three reads and an off-by-one in a literal list is a debugging
/// session, not a test failure.
enum Step {
    Company,
    Status,
    Payload(String),
}

fn paired_read(payload: &str) -> Vec<Step> {
    vec![
        Step::Company,
        Step::Payload(payload.to_string()),
        Step::Status,
        Step::Payload(payload.to_string()),
        Step::Status,
        Step::Company,
    ]
}

/// Turns the step list into simulator plans. Separated from `presence_plans`
/// so a test that varies one payload does not restate the framing of all six.
fn plans(steps: Vec<Step>) -> Vec<ScenarioPlan> {
    plans_answering(steps, &company_xml())
}

/// `plans` with `company` as the answer to every identity request.
fn plans_answering(steps: Vec<Step>, company: &str) -> Vec<ScenarioPlan> {
    steps
        .into_iter()
        .map(|step| match step {
            Step::Status => ScenarioPlan::new(Fixture::ProductStatus(
                tally_protocol_simulator::ProductStatus::TallyPrime,
            ))
            .with_framing(ResponseFraming::ContentLength),
            Step::Company => ScenarioPlan::new(Fixture::SyntheticXml(company.to_string()))
                .with_encoding(WireEncoding::Utf16Le)
                .with_framing(ResponseFraming::ContentLength),
            Step::Payload(body) => ScenarioPlan::new(Fixture::SyntheticXml(body))
                .with_encoding(WireEncoding::Utf16Le)
                .with_framing(ResponseFraming::ContentLength),
        })
        .collect()
}

/// The company list of a licensed TallyPrime 7.1 Silver install, whose licence
/// fields the numbering read's mode probe observes (a committed capture).
fn licensed_companies_xml() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    String::from_utf16(&words).expect("captured licensed company list")
}

/// The requests a call makes to check the book's numbering when it declares a
/// type Manual (#1691): the company's master mark (one read of six requests),
/// then the voucher-type numbering read (fourteen: the mode probe and identity,
/// the masters pair, the numbering pair, identity and mode again).
const SERIES_READ_REQUESTS: usize = 6 + 14;

/// `base` with the numbering check spliced in after the ledger catalogue read
/// (the first four identity requests and the six of the catalogue) and before
/// the window. `manual` names the voucher types the BOOK numbers Manual; every
/// other type reads Automatic, as in the captured series (protocol reference,
/// voucher-type numbering).
fn with_book_numbering(base: Vec<ScenarioPlan>, manual: &[&str]) -> Vec<ScenarioPlan> {
    // A type the book numbers Manual also prevents duplicate numbers here, as the
    // reference's rule requires; the captured defaults are used as captured below.
    with_book_numbering_answers(
        base,
        agent_import::numbering_fixtures::manual_answers_preventing_duplicates(
            CAPTURED_GUID,
            manual,
        ),
    )
}

/// `with_book_numbering` with the masters and numbering answers given.
fn with_book_numbering_answers(
    base: Vec<ScenarioPlan>,
    answers: (String, String),
) -> Vec<ScenarioPlan> {
    splice_numbering(base, answers, licensed_companies_xml(), high_water_xml())
}

/// The numbering check spliced in, with the licence answer of its mode probe
/// and the answer of the master-mark read given.
fn splice_numbering(
    base: Vec<ScenarioPlan>,
    (masters, numbering): (String, String),
    licensed: String,
    mark: String,
) -> Vec<ScenarioPlan> {
    // The master mark (a read of its own), then the numbering read: its mode
    // probe (the status, then the company list with its licence fields), the
    // identity check, the masters pair, the numbering pair, the identity check
    // and the mode probe again.
    let mut steps = paired_read(&mark);
    steps.extend([Step::Status, Step::Payload(licensed.clone()), Step::Company]);
    steps.extend([
        Step::Payload(masters.clone()),
        Step::Status,
        Step::Payload(masters),
        Step::Status,
    ]);
    steps.extend([
        Step::Payload(numbering.clone()),
        Step::Status,
        Step::Payload(numbering),
        Step::Status,
    ]);
    steps.extend([Step::Company, Step::Status, Step::Payload(licensed)]);
    let inserted = plans(steps);
    assert_eq!(inserted.len(), SERIES_READ_REQUESTS);
    let mut out = base;
    out.splice(10..10, inserted);
    out
}

fn presence_plans() -> Vec<ScenarioPlan> {
    let catalogue = catalogue_xml();
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    // Catalogue, then the marks, the census of the window (#1029) and the
    // voucher window, then the paired-snapshot catalogue reread.
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(&high_water_xml()));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&catalogue));
    plans(steps)
}

/// The voucher high-water mark the pre-flight volume bound reads before the
/// window (protocol reference §11c). Small enough that the window is read
/// whole after its census, in the synthetic shape the import tests already
/// replay, and no lower than the window's AlterIDs (12 and 13): the census is
/// spanned to the mark (#2145).
fn high_water_xml() -> String {
    format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY><GUID>{CAPTURED_GUID}</GUID><ALTVCHID>13</ALTVCHID><ALTMSTID>7</ALTMSTID></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>")
}

/// `presence_plans` on a book whose voucher mark needs a census (#985): the
/// census counts the window's two vouchers, the window fits one read, and that
/// read is admitted against the count.
fn counted_presence_plans() -> Vec<ScenarioPlan> {
    let catalogue = catalogue_xml();
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(
        &high_water_xml().replace("<ALTVCHID>13</ALTVCHID>", "<ALTVCHID>100</ALTVCHID>"),
    ));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&catalogue));
    plans(steps)
}

/// `presence_plans` with one marker written into JV-1's narration, the way an
/// earlier Bridge import would have left it.
fn marker_presence_plans(marker: &str) -> Vec<ScenarioPlan> {
    let catalogue = catalogue_xml();
    let window = window_xml().replace(
        "<VOUCHERNUMBER>JV-1</VOUCHERNUMBER>",
        &format!(
            "<VOUCHERNUMBER>JV-1</VOUCHERNUMBER><NARRATION>{}</NARRATION>",
            narration_with(marker)
        ),
    );
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(&high_water_xml()));
    // The census of the window (#1029), then the window.
    steps.extend(paired_read(&window));
    steps.extend(paired_read(&window));
    steps.extend(paired_read(&catalogue));
    plans(steps)
}

#[tokio::test]
async fn a_small_book_window_is_counted_so_a_proposal_nothing_resembles_is_absent() {
    let simulator = SequenceSimulator::spawn(with_book_numbering(presence_plans(), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers": [
                    // Already in the book, and the book agrees.
                    proposal("JV-1", "Bridge Nested Debtor WR4", "12.50"),
                    // Already in the book, posted short by 0.50.
                    proposal("JV-2", "Café Naïve Traders", "7.50"),
                    // Not in the book, and nothing resembles it.
                    proposal("JV-9", "नमस्ते ट्रेडर्स", "99.00"),
                ],
            }),
        )
        .await;
    // The book's mark is small, but `voucher_presence` counts every book that
    // has held a voucher (#1029): the census is the window's control total, so
    // the window is `complete` and a proposal nothing resembles is `absent`.
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["window"]["read"], "complete");
    assert_eq!(
        result["totals"],
        json!({"requested": 3, "present": 2, "possibly_present": 0, "absent": 1})
    );
    let items = result["items"].as_array().expect("items");
    assert_eq!(items[0]["presence"], "present", "{items:?}");
    assert_eq!(items[1]["presence"], "present", "{items:?}");
    assert_eq!(items[2]["presence"], "absent", "{items:?}");
    assert_eq!(
        response["structuredContent"]["evidence"]["state"],
        "complete"
    );
    let observed = simulator.finish().expect("requests");
    // 22 before the pre-flight volume bound, plus its high-water read and the
    // census of the window (#1029), six legs each.
    assert_eq!(observed.len(), 34 + SERIES_READ_REQUESTS);
}

/// #1029: the one window nothing counts is a nonempty one read from a company
/// whose mark says it never held a voucher. The window stays `partial`, so no
/// proposal is `absent`: the tool's own wiring from an uncounted window to
/// `possibly_present` (`window_not_proven_complete`) is pinned here, since a
/// small book is now counted.
#[tokio::test]
async fn an_uncounted_nonempty_window_issues_no_absent() {
    let catalogue = catalogue_xml();
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(
        &high_water_xml().replace("<ALTVCHID>13</ALTVCHID>", "<ALTVCHID>0</ALTVCHID>"),
    ));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&catalogue));
    let simulator = SequenceSimulator::spawn(with_book_numbering(plans(steps), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers": [proposal("JV-9", "नमस्ते ट्रेडर्स", "99.00")],
            }),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["window"]["read"], "partial");
    assert_eq!(
        result["totals"],
        json!({"requested": 1, "present": 0, "possibly_present": 1, "absent": 0})
    );
    assert_eq!(
        result["items"][0]["reason"], "window_not_proven_complete",
        "{result}"
    );
    assert_eq!(
        response["structuredContent"]["evidence"]["state"],
        "partial"
    );
    // The marks read, and no census: a mark of zero has nothing to count.
    assert_eq!(
        simulator.finish().expect("requests").len(),
        28 + SERIES_READ_REQUESTS
    );
}

/// #985, the same window on a book large enough to need a census: the census
/// is the window's source-side control total (ADR 0017), so the window is
/// `complete` and a proposal nothing resembles is `absent`.
#[tokio::test]
async fn a_nonempty_window_counted_by_its_census_can_issue_absent() {
    let simulator =
        SequenceSimulator::spawn(with_book_numbering(counted_presence_plans(), &["Journal"]))
            .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers": [
                    proposal("JV-1", "Bridge Nested Debtor WR4", "12.50"),
                    proposal("JV-2", "Café Naïve Traders", "7.50"),
                    proposal("JV-9", "नमस्ते ट्रेडर्स", "99.00"),
                ],
            }),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["window"]["read"], "complete", "{result}");
    let items = result["items"].as_array().expect("items");
    assert_eq!(items[0]["presence"], "present", "{items:?}");
    assert_eq!(items[1]["presence"], "present", "{items:?}");
    assert_eq!(items[2]["presence"], "absent", "{items:?}");
    let observed = simulator.finish().expect("requests");
    // The same 34 as a small book: the catalogue, marks, census, window and
    // repeated catalogue reads, six legs each, after the four identity legs.
    assert_eq!(observed.len(), 34 + SERIES_READ_REQUESTS);
}

/// The same window carrying a marker Bridge wrote, under `automatic` numbering.
///
/// This settles the reachability question ADR 0018's basis depends on. The
/// nonempty-window short-circuit used to refuse before any verdict was built,
/// so `PresenceBasis::NarrationMarker` could not be produced through this
/// adapter whatever the narration held -- the basis was contract-complete and
/// operationally dead. Numbering is `automatic` here deliberately: Tally
/// discards a supplied number under it, so the number can decide nothing and
/// the marker is the only basis left that can produce `present`. A `present`
/// therefore proves the marker path carries it, rather than restating the
/// voucher-number path the sibling test above already covers.
#[tokio::test]
async fn a_narration_marker_decides_a_present_from_a_nonempty_window() {
    let marker = agent_import::import_identity(BATCH, "txn-001").to_string();
    let simulator = SequenceSimulator::spawn(marker_presence_plans(&marker)).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"automatic"}],
                "vouchers": [{
                    "date": "20260901",
                    "voucher_type": "Journal",
                    "party": "Bridge Nested Debtor WR4",
                    "batch_id": BATCH,
                    "bridge_txn_id": "txn-001",
                    "entries": [
                        {"ledger":"Bridge Nested Debtor WR4","amount":"-12.50"},
                        {"ledger":"WR2 Sales","amount":"12.50"},
                    ],
                }],
            }),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    // The small book is counted (#1029), so the window is complete.
    assert_eq!(result["window"]["read"], "complete");
    let items = result["items"].as_array().expect("items");
    assert_eq!(items[0]["presence"], "present", "{items:?}");
    assert_eq!(items[0]["basis"], "narration_marker", "{items:?}");
}

/// The admission contract this tool enforces lives in `agent_catalog.rs`.
///
/// This comment used to say that file was **not** in the compatibility
/// surface, and that this test existed to cover it. It is pinned:
/// `agent_catalog.rs` entered the surface with the voucher-presence engine,
/// taking the slot the pin-list rationale (now in the module documentation of
/// bridge-tally-core's compatibility_surface_stays_whole test) had reserved for it by
/// name. The claim and the pin landed in the same squash, so there is no point
/// in master's history where it was true -- only, presumably, an earlier
/// moment on the branch that the squash flattened away.
///
/// The test is not redundant now, and the reason is worth being exact about,
/// because "the file is pinned" sounds like it subsumes this. A pin detects
/// that bytes changed; it does not judge how. Acknowledging the change is a
/// normal part of editing any pinned file, so an edit that loosened admission
/// and then added its acknowledgement passes the gate — correctly, because the
/// gate's question is whether the manifest describes the tree, not whether the
/// tree is sound.
///
/// So the two guard different things. The pin makes a change to this file
/// *visible*: a change needs an acknowledgement moving with it, which
/// `scripts/merge-gate.sh` enforces and CI reports (report-only until the check
/// is made enforcing).
/// This test makes a change *fail*, by digesting the parsed schema structure:
/// the acknowledgement records which pinned files a pull request changed and has
/// no idea how to update this digest, which is exactly why the two diverge. Its
/// sibling
/// `the_admission_contract_cannot_be_loosened_without_failing_something`
/// names the specific losses -- dropping `additionalProperties`, widening the
/// numbering enum, removing a required field -- where this one is blunter and
/// catches any structural change at all. The numeric bounds need neither,
/// since the schema references constants that live in pinned files.
///
/// Belt and braces, deliberately — not a leftover.
#[test]
fn every_admission_leaf_is_pinned_by_this_digest() {
    // The assertions below this one say what the contract *means*, and they
    // are worth reading. They cannot be complete: the parser drives itself
    // from the published schema, so every leaf in it is admission-relevant,
    // and a review found the previous version silently omitting
    // `entries.items.properties.amount.maxLength` among others. Enumerating
    // leaves is a list that goes stale; a digest over the whole schema cannot.
    //
    // This file is pinned into the compatibility surface, so changing the
    // schema now forces this constant to change, which moves the surface
    // digest, which is exactly the visibility the seal is for. If this fails
    // and the schema change was deliberate, update the constant *and* add the
    // acknowledgement (docs/release-process.md) — that pairing is the point, not
    // an inconvenience.
    const PINNED: &str = "b3610236b0541bceb4aaf73a66f474e1119606e8ab7846d05275deb0c5bd0570";
    let definitions = tool_definitions(true, false);
    let schema = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "voucher_presence"))
        .expect("voucher_presence tool")["inputSchema"]
        .clone();
    // `serde_json::Value` orders object keys, so this is canonical already,
    // and `sha256_json` is the digest this module already uses for evidence.
    let digest = sha256_json(&schema);
    assert_eq!(
        digest, PINNED,
        "the published admission contract changed; update this digest in the same commit that \
         carries the compatibility-surface acknowledgement (docs/release-process.md)"
    );
}

#[test]
fn the_admission_contract_cannot_be_loosened_without_failing_something() {
    let definitions = tool_definitions(true, false);
    let schema = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "voucher_presence"))
        .expect("voucher_presence tool")["inputSchema"]
        .clone();
    let voucher = &schema["properties"]["vouchers"]["items"];
    let numbering = &schema["properties"]["numbering"]["items"];

    // Nothing undeclared may be sent, at any level.
    for object in [
        &schema,
        voucher,
        numbering,
        &voucher["properties"]["entries"]["items"],
    ] {
        assert_eq!(
            object["additionalProperties"],
            json!(false),
            "an undeclared property would be accepted here"
        );
    }
    // The three numbering methods are the vocabulary; a fourth would mean the
    // crate's `Unknown` fallback silently absorbed it.
    assert_eq!(
        numbering["properties"]["numbering_method"]["enum"],
        json!(["manual", "automatic", "unknown"])
    );
    // A proposal without entries has no magnitude, and one without a date or
    // type cannot be placed in a window.
    assert_eq!(
        voucher["required"],
        json!(["date", "voucher_type", "entries"])
    );
    assert_eq!(
        numbering["required"],
        json!(["voucher_type", "numbering_method"])
    );
    assert_eq!(
        voucher["properties"]["entries"]["items"]["required"],
        json!(["ledger", "amount"])
    );
    // REMOTEID matching is unreachable from the shipped read, so the input
    // stays absent rather than accepted-and-degraded.
    assert!(voucher["properties"].get("remote_id").is_none());
    // Every bound the parser relies on is still stated, since the parser reads
    // them from here rather than restating them.
    for (path, expected) in [
        (
            &voucher["properties"]["voucher_type"]["maxLength"],
            agent_import::MAX_MASTER_NAME_CHARS,
        ),
        (
            &voucher["properties"]["voucher_number"]["maxLength"],
            agent_import::MAX_MASTER_NAME_CHARS,
        ),
        (
            &voucher["properties"]["party"]["maxLength"],
            agent_import::MAX_MASTER_NAME_CHARS,
        ),
    ] {
        assert_eq!(path.as_u64(), Some(expected as u64));
    }
    assert_eq!(
        voucher["properties"]["entries"]["maxItems"].as_u64(),
        Some(MAX_PRESENCE_ENTRIES as u64)
    );
}

/// A ledger the book posts to that the catalogue never listed proves the
/// catalogue short. Both catalogue reads agreeing only proves they agree.
///
/// Left unchecked this is the quiet failure: a proposal naming that ledger
/// binds `Unmatched`, so every party rule declines to run, and an `Absent`
/// gets authorised off a comparison that was never possible — which is the
/// duplicate this whole contract exists to prevent.
#[tokio::test]
async fn a_ledger_missing_from_the_catalogue_fails_closed() {
    let unlisted = window_xml().replace("WR2 Sales", "WR2 Sales Not In Catalogue");
    let catalogue = catalogue_xml();
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(&high_water_xml()));
    // The census of the window (#1029), then the window.
    steps.extend(paired_read(&unlisted));
    steps.extend(paired_read(&unlisted));
    let simulator = SequenceSimulator::spawn(with_book_numbering(plans(steps), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool_response(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"manual"}],
                // Dated and numbered away from both book rows, so nothing but
                // the party could have surfaced them. Without the guard this
                // returns `absent` and a caller imports a second copy.
                "vouchers": [proposal("JV-77", "WR2 Sales Not In Catalogue", "12.50")],
            }),
        )
        .await;
    assert_eq!(
        response.value["structuredContent"]["result"]["error"]["code"],
        "ledger_catalogue_incomplete"
    );
}

/// A party's entity shape is decided entirely by the caller's text, so the
/// tool must refuse it before spending a read — the promise every other
/// argument refusal on this tool already keeps.
///
/// The endpoint here is a *live simulator*, deliberately. Against an offline
/// server this assertion passes whether or not the guard exists, because a
/// failed connection also spends no bytes: the test could not tell "refused
/// before reading" from "the read did not work". With reads available, zero
/// bytes means the refusal really did come first.
#[tokio::test]
async fn a_party_with_too_many_identifiers_costs_no_read() {
    let party = (1..=33)
        .map(|index| format!("{:08}", 10_000_000 + index))
        .collect::<Vec<_>>()
        .join(" ");
    let simulator = SequenceSimulator::spawn(with_book_numbering(presence_plans(), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool_response(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers": [proposal("JV-1", &party, "12.50")],
            }),
        )
        .await;
    assert_eq!(
        response.value["structuredContent"]["result"]["error"]["code"],
        "master_identifiers_too_many"
    );
    assert_eq!(
        response.value["structuredContent"]["evidence"]["bytes"], 0,
        "an input that was always going to be refused must cost no read"
    );
}
/// The observations can outgrow the byte cap on their own, and `fit_response`
/// cannot reach them - it trims `items`, and `book` is a sibling. Worse, the
/// final framing serializes the payload twice, so the real cost is doubled.
///
/// The premise is asserted first: a `book` at the crate's documented maxima
/// really does exceed the budget. Without that, the degradation below would be
/// a control whose branch never fires.
#[test]
fn a_maximal_book_degrades_to_its_counts_rather_than_costing_the_report() {
    // Both bounds count *characters*, so the widest value they admit is a
    // four-byte one. A real Tally GUID is 36 ASCII bytes and nowhere near
    // this; the guard exists because the contract permits this, not because
    // the common case needs it.
    let key = "\u{1f600}".repeat(book_presence::MAX_BOOK_KEY_CHARS);
    let label = "\u{1f600}".repeat(book_presence::MAX_OBSERVATION_LABEL_CHARS);
    let groups = (0..book_presence::MAX_DUPLICATE_NUMBER_GROUPS)
        .map(|_| {
            json!({
                "voucher_type": label, "voucher_number": label,
                "book_keys": (0..book_presence::MAX_KEYS_PER_DUPLICATE_GROUP)
                    .map(|_| key.clone()).collect::<Vec<_>>(),
                "book_voucher_count": 10,
            })
        })
        .collect::<Vec<_>>();
    let book = json!({
        "duplicate_numbers": groups,
        "duplicate_number_group_count": book_presence::MAX_DUPLICATE_NUMBER_GROUPS,
        "duplicate_numbers_truncated": false,
        "unbalanced_vouchers": (0..book_presence::MAX_UNBALANCED_LISTED)
            .map(|_| key.clone()).collect::<Vec<_>>(),
        "unbalanced_voucher_count": book_presence::MAX_UNBALANCED_LISTED,
        "unmatched_book_vouchers": 0, "window_voucher_count": 20_000,
        "remote_id_observed": false,
    });
    let budget = 200_000 / OBSERVATION_BUDGET_DIVISOR;
    let full = book.to_string().len();
    assert!(
        full > budget,
        "the premise fails: a maximal book is {full} bytes against a budget of {budget}"
    );
    assert!(
        full * 2 > 200_000,
        "the doubled envelope should clear the default cap on observations alone"
    );

    let bounded = bounded_observations(book, budget);
    assert!(bounded.to_string().len() <= budget);
    // Every count survives, and the listing keeps as many rows as fit rather
    // than emptying: dropping the lot would satisfy a laxer assertion than
    // this one, so the retained count is bounded on both sides.
    let listed = bounded["duplicate_numbers"]
        .as_array()
        .expect("listed")
        .len();
    assert!(
        listed < book_presence::MAX_DUPLICATE_NUMBER_GROUPS,
        "nothing was trimmed"
    );
    assert!(
        listed > 0,
        "the whole listing was dropped rather than trimmed"
    );
    assert_eq!(bounded["listings_withheld_for_size"], json!(true));
    assert_eq!(bounded["duplicate_numbers_truncated"], json!(true));
    assert_eq!(
        bounded["duplicate_number_group_count"],
        json!(book_presence::MAX_DUPLICATE_NUMBER_GROUPS)
    );
    assert_eq!(bounded["window_voucher_count"], json!(20_000));

    // A book that fits comes back untouched, with no marker added.
    let small = json!({"duplicate_numbers": [], "window_voucher_count": 3});
    assert_eq!(bounded_observations(small.clone(), budget), small);

    // And a book that is over by a little keeps most of its listing rather
    // than losing all of it -- the row-by-row part, which a wholesale drop
    // would pass the assertions above without ever doing.
    let rows = (0..40).map(|_| json!(key)).collect::<Vec<_>>();
    let large = json!({"duplicate_numbers": [], "unbalanced_vouchers": rows,
        "unbalanced_voucher_count": 40, "window_voucher_count": 40});
    let kept = bounded_observations(large, 12_000);
    let listed = kept["unbalanced_vouchers"]
        .as_array()
        .expect("listed")
        .len();
    assert!(
        (1..40).contains(&listed),
        "expected a partial listing, kept {listed} of 40"
    );
    assert_eq!(kept["unbalanced_voucher_count"], json!(40));
    assert_eq!(kept["listings_withheld_for_size"], json!(true));
}

// ---------------------------------------------------------------------------
// Live replay — manual, owner-authorized, and read-only.
//
// The synthetic cycle above verifies the rules against data this repository
// invented. This replays the shape of the engagement that motivated the
// capability against a real book: twenty proposed invoices, most of which the
// book already holds, one of them differing in amount.
//
// Two properties make it safe to keep in a public repository:
//
//   * It **never writes.** The proposals are built from the book's own rows,
//     so the "already present" ones are present by construction and no voucher
//     is posted to produce them. That inverts one detail of the original
//     engagement and the assertion says so.
//   * It **emits no book content** — counts, bases and reason codes only. A
//     failure prints what went wrong, never a party name, number or amount.
//     The observation object is filtered to its scalar fields to keep that
//     true: its listed groups carry real voucher numbers, types and GUIDs,
//     and `--nocapture` output reaches terminals and CI logs.
// ---------------------------------------------------------------------------

/// How many faithful copies to propose, how many to perturb, how many to invent.
const REPLAY_PRESENT: usize = 15;
const REPLAY_DIFFERING: usize = 1;
const REPLAY_ABSENT: usize = 4;
/// The engagement's invoice was posted 36.13 short of its source document.
const SHORT_BY_PAISE: i64 = 3_613;
/// A party the book has never seen, so nothing it proposes can resemble a row
/// by party. Fabricated, and it must stay that way.
const REPLAY_UNKNOWN_PARTY: &str = "Bridge Replay Unknown Party";

fn live_env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("{key} must be set for the live replay"))
}

/// Confirms that a live nonempty window remains fail-closed until a source
/// cardinality control exists.
///
/// ```text
/// BRIDGE_TALLY_LIVE_PORT=9001 \
/// BRIDGE_TALLY_LIVE_COMPANY_GUID=<guid> \
/// BRIDGE_PRESENCE_LIVE_FROM=YYYYMMDD BRIDGE_PRESENCE_LIVE_TO=YYYYMMDD \
/// BRIDGE_PRESENCE_LIVE_MANUAL_TYPES=<comma-separated voucher type names, e.g. "Sales,Purchase"> \
/// cargo test -p bridge --lib replay_the_twenty_invoice_engagement -- --ignored --nocapture
/// ```
#[tokio::test]
#[ignore = "manual owner-authorized live read; needs the lab reachable on the given port"]
async fn replay_the_twenty_invoice_engagement() {
    let port = live_env("BRIDGE_TALLY_LIVE_PORT")
        .parse::<u16>()
        .expect("numeric port");
    let guid = live_env("BRIDGE_TALLY_LIVE_COMPANY_GUID");
    let from = live_env("BRIDGE_PRESENCE_LIVE_FROM");
    let to = live_env("BRIDGE_PRESENCE_LIVE_TO");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 4_000_000,
        redaction: Redaction::None,
        import_enabled: false,
        // Read-only, and stated in the settings rather than only in a comment.
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });

    // Scope the read to a manually numbered type. Presence by voucher number is
    // only meaningful under `Manual` -- under `Automatic` Tally discards the
    // supplied number -- and a real book is overwhelmingly automatic: every
    // month of the reference book holds ~150 automatic vouchers against ~50
    // manual ones. Reading the whole window and taking the first rows therefore
    // picks up automatic types and trips the manual-numbering precondition
    // below, which is why this replay had never been runnable against a real
    // book. One declared type per run keeps the selection honest.
    let selected_type = std::env::var("BRIDGE_PRESENCE_LIVE_VOUCHER_TYPE").ok();
    let mut request = json!({"company_guid": guid, "from": from, "to": to});
    if let Some(kind) = selected_type.as_deref() {
        request["voucher_type"] = json!(kind);
    }
    let read = server.call_tool("vouchers", request).await;
    // Carry the refusal into the failure text. Asserting on `isError` alone
    // reports that the read failed and withholds the one thing that says why,
    // which cost a full diagnosis round the first time this fired.
    assert_eq!(
        read["isError"],
        false,
        "the window read failed: {}",
        serde_json::to_string(&read).unwrap_or_default()
    );
    let rows = read["structuredContent"]["result"]["items"]
        .as_array()
        .expect("items")
        .clone();
    let posted = rows
        .iter()
        .filter(|row| {
            row["cancelled"] != json!(true)
                && row["optional"] != json!(true)
                && row["voucher_number"].is_string()
                && row["party"].is_string()
                && row["amounts"].as_array().is_some_and(|rows| rows.len() > 1)
        })
        .collect::<Vec<_>>();
    let needed = REPLAY_PRESENT + REPLAY_DIFFERING;
    assert!(
        posted.len() >= needed,
        "the window holds {} usable vouchers and the replay needs {needed}; widen the dates",
        posted.len()
    );

    // Paise, so the shortfall is exact. The read carries `bill_allocations`
    // and `is_deemed_positive` that the proposal schema does not declare, so
    // each entry is projected down to what a source document actually offers.
    let paise = |amount: &str| -> i64 {
        let (sign, digits) = match amount.strip_prefix('-') {
            Some(rest) => (-1, rest),
            None => (1, amount),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
        let fraction = format!("{fraction:0<2}");
        sign * (whole.parse::<i64>().expect("whole") * 100
            + fraction[..2].parse::<i64>().expect("fraction"))
    };
    let rupees = |value: i64| {
        format!(
            "{}{}.{:02}",
            if value < 0 { "-" } else { "" },
            value.abs() / 100,
            value.abs() % 100
        )
    };

    // Magnitude is the sum of the non-negative entries, so a shortfall must
    // come off that side to be a difference at all — and it must not push the
    // entry through zero, or the entry leaves the sum entirely and the
    // magnitude moves by its whole value rather than by the shortfall. The
    // test would still see *a* difference and still pass, measuring something
    // other than what it says it measures. So it is taken off the largest
    // positive entry, and only where that entry can absorb it.
    let widest_positive = |row: &Value, minimum: i64| -> Option<usize> {
        row["amounts"]
            .as_array()
            .expect("amounts")
            .iter()
            .enumerate()
            .map(|(at, entry)| (at, paise(entry["amount"].as_str().expect("amount"))))
            .filter(|(_, value)| *value > minimum)
            .max_by_key(|(_, value)| *value)
            .map(|(at, _)| at)
    };

    let proposal_from = |row: &Value, short_by: i64| {
        let target =
            (short_by > 0).then(|| widest_positive(row, short_by).expect("an entry to shorten"));
        let entries = row["amounts"]
            .as_array()
            .expect("amounts")
            .iter()
            .enumerate()
            .map(|(at, entry)| {
                let value = paise(entry["amount"].as_str().expect("amount"));
                let adjusted = if target == Some(at) {
                    value - short_by
                } else {
                    value
                };
                json!({"ledger": entry["ledger"], "amount": rupees(adjusted)})
            })
            .collect::<Vec<_>>();
        json!({
            "date": row["date"],
            "voucher_type": row["voucher_type"],
            "voucher_number": row["voucher_number"],
            "party": row["party"],
            "entries": entries,
        })
    };

    let mut proposals = posted
        .iter()
        .take(REPLAY_PRESENT)
        .map(|row| proposal_from(row, 0))
        .collect::<Vec<_>>();
    // The engagement's short-posted invoice was short in the *book*. This
    // harness may not write, so the shortfall is introduced on the proposal
    // side instead. The difference the report must find is the same one; only
    // which side is missing the GST head is reversed.
    // The row to shorten has to be able to absorb the shortfall. Picking
    // blindly is how the perturbation silently becomes a different one.
    let shortened = posted
        .iter()
        .skip(REPLAY_PRESENT)
        .find(|row| widest_positive(row, SHORT_BY_PAISE).is_some())
        .expect("a voucher whose invoice line exceeds the shortfall");
    proposals.push(proposal_from(shortened, SHORT_BY_PAISE));
    // A new customer's invoice, which the engagement also had. It must differ
    // from every book row in *party and amount*, not just in number: in a
    // one-day window every row shares the date, so a known party alone would
    // resemble something on date-and-party and withhold `absent` -- correctly,
    // and that is a property of the window rather than of the proposal.
    for index in 0..REPLAY_ABSENT {
        let short_by = (index as i64 + 1) * 7_777;
        let seed = posted
            .iter()
            .find(|row| widest_positive(row, short_by).is_some())
            .expect("a voucher whose invoice line exceeds each invented shortfall");
        let mut invented = proposal_from(seed, short_by);
        invented["voucher_number"] = json!(format!("BRIDGE-REPLAY-ABSENT-{index:02}"));
        invented["party"] = json!(REPLAY_UNKNOWN_PARTY);
        invented["entries"][0]["ledger"] = json!(REPLAY_UNKNOWN_PARTY);
        proposals.push(invented);
    }

    // The numbering method is an *assertion about the book*, and the harness
    // is not entitled to make it. Declaring an automatically numbered type
    // `manual` would let Tally's own numbers produce `present` and the replay
    // would pass on verdicts the contract says are not identity — evidence
    // manufactured by the test rather than found in the book. So the operator
    // names the manually numbered types and the replay refuses any other.
    let declared = live_env("BRIDGE_PRESENCE_LIVE_MANUAL_TYPES");
    let declared = declared
        .split(',')
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .collect::<BTreeSet<_>>();
    // `shortened` is whichever row past the faithful slice could absorb the
    // perturbation, not necessarily `posted[REPLAY_PRESENT]` -- so the types
    // in the declaration have to be read off the rows that actually became
    // proposals (the faithful fifteen plus `shortened`) rather than off the
    // first `needed` rows of `posted`, or a shortfall landing on a later type
    // leaves that type's proposal without a numbering declaration at all.
    let mut types = posted
        .iter()
        .take(REPLAY_PRESENT)
        .chain(std::iter::once(shortened))
        .filter_map(|row| row["voucher_type"].as_str())
        .collect::<Vec<_>>();
    types.sort_unstable();
    types.dedup();
    for kind in &types {
        assert!(
            declared.contains(kind),
            "a voucher type in this window was not declared manually numbered; \
             set BRIDGE_PRESENCE_LIVE_MANUAL_TYPES or narrow the window"
        );
    }
    let numbering = types
        .iter()
        .map(|kind| json!({"voucher_type": kind, "numbering_method": "manual"}))
        .collect::<Vec<_>>();

    let response = server
        .call_tool(
            "voucher_presence",
            json!({"company_guid": guid, "from": from, "to": to,
                "numbering": numbering, "vouchers": proposals}),
        )
        .await;
    // A nonempty window still cannot be proven complete -- no source-side
    // cardinality control exists -- but that now withholds exactly one verdict
    // instead of refusing the request. The window answers; nothing in it may
    // come back `absent`, because absence is the only claim that needs to have
    // seen the whole range.
    assert_eq!(
        response["isError"], false,
        "a nonempty window must answer rather than refuse: {response}"
    );
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["window"]["read"], "partial");
    assert_eq!(
        result["totals"]["absent"], 0,
        "no proposal may be reported absent from a window that was never \
         proven complete: {result}"
    );
    for item in result["items"].as_array().expect("items") {
        assert_ne!(
            item["presence"], "absent",
            "absent requires a proven-complete window: {item}"
        );
    }
    assert_eq!(
        response["structuredContent"]["evidence"]["state"],
        "partial"
    );
}

// ---------------------------------------------------------------------------
// ADR 0018 — reading the narration marker.
//
// These are the adapter's half of the basis. The crate never parses a marker;
// everything that decides what counts as one is here, so this is where it has
// to be pinned down.
// ---------------------------------------------------------------------------

/// A batch id has the shape `render_import_xml` generates for one.
const BATCH: &str = "bridge-2b1c9f4e-9d3a-4f71-8c2e-5a6b7c8d9e01";

fn narration_with(marker: &str) -> String {
    format!(
        "Invoice for the month {}{marker}]",
        agent_import::NARRATION_MARKER_PREFIX
    )
}

/// The one property the whole basis rests on: what the reader accepts is
/// exactly what the writer writes. If these two ever disagree, presence reports
/// every voucher Bridge imported as absent and a caller duplicates all of them.
#[test]
fn the_reader_accepts_exactly_what_the_writer_derives() {
    let identity = agent_import::import_identity(BATCH, "txn-001").to_string();
    let narration = narration_with(&identity);
    assert_eq!(
        observed_marker(Some(&narration)),
        ObservedMarker::Identifying(identity.as_str())
    );
    // And the derivation is a function of both halves, not of the label alone.
    assert_ne!(
        identity,
        agent_import::import_identity("bridge-other", "txn-001").to_string(),
        "the batch is what makes a reused caller label distinct"
    );
}

/// The safety property of ADR 0018 §3. An older scheme wrote the caller's
/// transaction label into the narration, and those labels are reused across
/// batches; matching one would pair a proposal with an unrelated voucher from
/// an unrelated import and drop an invoice without a trace.
#[test]
fn a_legacy_caller_label_is_never_an_identity() {
    for label in ["txn-001", "INV-2026-0001", "batch1_txn1"] {
        assert_eq!(
            observed_marker(Some(&narration_with(label))),
            ObservedMarker::Unidentified(&[]),
            "{label} is a caller label, not a batch-derived identity"
        );
    }
    // Nor is a canonical UUID of some *other* version. `valid_txn_id` admits
    // hex and hyphens, so a legacy-scheme write could legally have put a v4
    // UUID in a narration; only the version the writer stamps can have come
    // from the writer.
    assert_eq!(
        observed_marker(Some(&narration_with(
            "550e8400-e29b-41d4-a716-446655440000"
        ))),
        ObservedMarker::Unidentified(&[]),
        "a canonical v4 UUID is not something import_identity can emit"
    );

    // Nor is a UUID spelled some other way than the writer spells it.
    let identity = agent_import::import_identity(BATCH, "txn-001").to_string();
    for spelling in [
        identity.replace('-', ""),
        identity.to_ascii_uppercase(),
        format!("urn:uuid:{identity}"),
    ] {
        assert_eq!(
            observed_marker(Some(&narration_with(&spelling))),
            ObservedMarker::Unidentified(&[]),
            "only the canonical form can have come from the writer"
        );
    }
}

/// Two markers mean the voucher claims two imports, and a malformed one cannot
/// name any. Both are still Bridge writes, so neither reads as `Absent`.
#[test]
fn an_ambiguous_or_malformed_marker_is_a_bridge_write_without_a_name() {
    let identity = agent_import::import_identity(BATCH, "txn-001").to_string();
    let other = agent_import::import_identity(BATCH, "txn-002").to_string();
    let prefix = agent_import::NARRATION_MARKER_PREFIX;
    for narration in [
        format!("{prefix}{identity}] {prefix}{other}]"),
        format!("{prefix}{identity}"),
        format!("{prefix}]"),
        format!("{prefix}{identity} with a space]"),
    ] {
        assert_eq!(
            observed_marker(Some(&narration)),
            ObservedMarker::Unidentified(&[]),
            "narration {narration:?}"
        );
    }
    // A narration Bridge never touched is a different fact from one it did.
    assert_eq!(
        observed_marker(Some("Cheque deposited at the branch")),
        ObservedMarker::Absent
    );
    assert_eq!(observed_marker(None), ObservedMarker::Absent);
}

/// Half an import identity is a caller error, not something to quietly drop:
/// ignoring it would skip the strongest key this proposal has and let an
/// `absent` stand on a comparison that never ran.
#[tokio::test]
async fn an_import_identity_must_be_supplied_whole() {
    let entries =
        json!([{"ledger":"Cash","amount":"-1.00"},{"ledger":"WR2 Sales","amount":"1.00"}]);
    let numbering = json!([{"voucher_type":"Journal","numbering_method":"manual"}]);
    let directory = tempfile::tempdir().expect("directory");
    let server = offline_server(directory.path());
    for (half, refused) in [
        (json!({"batch_id": BATCH}), true),
        (json!({"bridge_txn_id": "txn-001"}), true),
        (
            json!({"batch_id": BATCH, "bridge_txn_id": "txn-001"}),
            false,
        ),
        (json!({}), false),
    ] {
        let mut voucher = json!({"date":"20260901","voucher_type":"Journal","entries":entries});
        for (key, value) in half.as_object().expect("object") {
            voucher[key] = value.clone();
        }
        let response = server
            .call_tool_response(
                "voucher_presence",
                json!({"company_guid":GUID,"from":"20260901","to":"20260930",
                    "numbering":numbering,"vouchers":[voucher]}),
            )
            .await;
        let code = response.value["structuredContent"]["result"]["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert_eq!(
            code == "presence_import_identity_incomplete",
            refused,
            "half {half} was not treated as {}",
            if refused { "an error" } else { "acceptable" }
        );
    }
}

/// The admission contract grew two properties, and both have to stay bounded.
/// Widening either is how a caller reaches a marker it chose rather than one
/// the writer derived.
#[test]
fn the_import_identity_inputs_are_bounded_where_they_are_published() {
    let definitions = tool_definitions(true, false);
    let voucher = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "voucher_presence"))
        .expect("voucher_presence tool")["inputSchema"]["properties"]["vouchers"]["items"]
        .clone();
    assert_eq!(voucher["additionalProperties"], json!(false));
    for key in ["batch_id", "bridge_txn_id"] {
        assert_eq!(
            voucher["properties"][key]["maxLength"],
            json!(64),
            "{key} is unbounded"
        );
        assert_eq!(voucher["properties"][key]["minLength"], json!(1));
    }
    // The transaction label's alphabet is the writer's, so a caller cannot
    // smuggle a shape the derivation never produces. Declaring it is not
    // enforcing it -- see the test below, which is the one that matters.
    assert_eq!(
        voucher["properties"]["bridge_txn_id"]["pattern"],
        json!("^[A-Za-z0-9_-]+$")
    );
    // Neither is required: a proposal that supplies no import identity behaves
    // exactly as it did before ADR 0018.
    assert_eq!(
        voucher["required"],
        json!(["date", "voucher_type", "entries"])
    );
    // And a marker still cannot be handed over directly.
    assert!(voucher["properties"].get("narration_marker").is_none());
    assert!(voucher["properties"].get("remote_id").is_none());
}

/// A batch id the writer could not have generated cannot have written a
/// marker, so deriving one from it yields an identity no book holds. Left
/// unchecked that is not a harmless miss: under automatic numbering, with
/// nothing resembling the proposal, the window reports `absent` and a caller
/// imports a second copy. A mistyped argument must say it is a mistyped
/// argument. Against the live simulator, so zero bytes means the refusal came
/// before the reads.
#[tokio::test]
async fn a_batch_id_the_writer_could_not_have_made_is_refused() {
    let simulator = SequenceSimulator::spawn(presence_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    for (batch, refused) in [
        (BATCH, false),
        // Plausible, nonblank, within bounds, and not a shape the writer emits.
        ("bridge-not-a-uuid", true),
        ("2b1c9f4e-9d3a-4f71-8c2e-5a6b7c8d9e01", true),
        ("bridge-2B1C9F4E-9D3A-4F71-8C2E-5A6B7C8D9E01", true),
        // Canonically spelled and RFC 4122 variant, but the wrong version:
        // `Uuid::new_v4()` never emits a nil or a v7 UUID, so hashing either
        // would derive an identity no book holds and read as `absent`.
        ("bridge-00000000-0000-0000-0000-000000000000", true),
        ("bridge-017f22e2-79b0-7cc3-98c4-dc0c0c07398f", true),
    ] {
        let mut voucher = proposal("JV-1", "Bridge Nested Debtor WR4", "12.50");
        voucher["batch_id"] = json!(batch);
        voucher["bridge_txn_id"] = json!("txn-001");
        let response = server
            .call_tool_response(
                "voucher_presence",
                json!({"company_guid": CAPTURED_GUID, "from":"20260901", "to":"20260930",
                    "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                    "vouchers":[voucher]}),
            )
            .await;
        let code = response.value["structuredContent"]["result"]["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert_eq!(
            code == "argument_invalid:batch_id",
            refused,
            "batch id {batch:?} produced {code:?}"
        );
        if refused {
            assert_eq!(
                response.value["structuredContent"]["evidence"]["bytes"], 0,
                "a batch id the writer could not have made must cost no read"
            );
        }
    }
}

/// The published nested transaction-label pattern is evaluated by the shared
/// schema validator before proposal parsing. Schema recursion keeps the declared
/// top-level argument code, so a bad nested label reports
/// `argument_invalid:vouchers`, rather than inventing a leaf-code contract.
/// The typed parser retains the writer's `valid_txn_id` check as a defensive
/// boundary. Against the live simulator, zero bytes proves the schema refusal
/// happened before any read.
#[tokio::test]
async fn a_transaction_label_outside_the_published_nested_schema_is_refused_before_reads() {
    let simulator = SequenceSimulator::spawn(presence_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    // A space is the case the writer rejects and the declared pattern names.
    for (label, refused) in [("txn 001", true), ("txn-001", false)] {
        let mut voucher = proposal("JV-1", "Bridge Nested Debtor WR4", "12.50");
        voucher["batch_id"] = json!("bridge-2b1c9f4e-9d3a-4f71-8c2e-5a6b7c8d9e01");
        voucher["bridge_txn_id"] = json!(label);
        let response = server
            .call_tool_response(
                "voucher_presence",
                json!({"company_guid": CAPTURED_GUID, "from":"20260901", "to":"20260930",
                    "numbering":[{"voucher_type":"Journal","numbering_method":"manual"}],
                    "vouchers":[voucher]}),
            )
            .await;
        let code = response.value["structuredContent"]["result"]["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert_eq!(
            code == "argument_invalid:vouchers",
            refused,
            "label {label:?} produced {code:?}"
        );
        if refused {
            assert_eq!(
                response.value["structuredContent"]["evidence"]["bytes"], 0,
                "a nested-schema refusal must cost no read"
            );
        }
    }
}

/// #683: the 7.2 lab book's captured day, read under that book's own captured base and masters
/// as `vouchers` reads it, reaches presence with every composite as its rupee amount, and a
/// proposal of one of its foreign-currency invoices is found by those amounts.
#[test]
fn a_captured_composite_window_is_matched_on_its_rupee_amounts() {
    use crate::agent::voucher_parse::{
        captured_72_book, captured_72_vouchers, parse_agent_rows_withholding, FOREX_72_COMPANY_GUID,
    };
    let parsed =
        parse_agent_rows_withholding(&captured_72_vouchers(), FOREX_72_COMPANY_GUID).unwrap();
    assert_eq!(parsed.iter().filter(|row| row.is_withheld()).count(), 8);
    let rows = rows_read_whole(parsed, Some(&captured_72_book()))
        .expect("every composite of the captured day is read");
    assert_eq!(rows.len(), 11);

    let window =
        book_window("20250401", "20250401", WindowRead::Complete, &rows).expect("book window");
    let entries = [
        ObservedEntry {
            ledger: "BRIDGE USD Customer",
            amount: "-8641.25",
        },
        ObservedEntry {
            ledger: "BRIDGE Export Sales",
            amount: "8641.25",
        },
    ];
    let proposals = ProposedVoucher::from_inputs([ProposedVoucherInput {
        position: 0,
        date: "20250401",
        voucher_type: "Sales",
        voucher_number: Some("2"),
        remote_id: None,
        narration_marker: None,
        party: Some("BRIDGE USD Customer"),
        entries: &entries,
    }])
    .expect("proposals");
    let catalogue = rows
        .iter()
        .flat_map(|row| row["amounts"].as_array().unwrap())
        .filter_map(|entry| entry["ledger"].as_str())
        .map(str::to_string)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let catalog = MasterCatalog::new(MasterClass::Ledger, &catalogue).expect("catalog");
    // Only a number on a type declared Manual names a voucher `present`; the book's own
    // numbering check is the tool's, before the window, and is not what this pins.
    let numbering =
        NumberingDeclaration::new([("Sales", NumberingMethod::Manual)]).expect("numbering");
    let request =
        PresenceRequest::new(&window, &catalog, &numbering, &proposals).expect("presence request");
    let (result, _) = presence_result(
        &book_presence::assess(&request),
        &catalogue,
        WindowRead::Complete,
        None,
        0,
        10,
        200_000,
    );
    let item = &result["items"][0];
    assert_eq!(item["presence"], "present", "{result}");
    assert!(
        item.get("differences")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty),
        "the rupee amounts compared equal: {result}"
    );
}

/// A composite left withheld (here, read under no book at all) refuses the window by its own
/// code: presence never passes over a voucher whose amounts it could not read.
#[test]
fn a_composite_left_unread_refuses_the_window() {
    use crate::agent::voucher_parse::{
        captured_72_vouchers, parse_agent_rows_withholding, FOREX_72_COMPANY_GUID,
    };
    let parsed =
        parse_agent_rows_withholding(&captured_72_vouchers(), FOREX_72_COMPANY_GUID).unwrap();
    assert_eq!(
        rows_read_whole(parsed, None).unwrap_err(),
        VoucherReadCode::ForeignCurrencyAmountUnparsed
    );
}

/// The 7.2 lab book's ledgers, as its captured vouchers name them, in the captured catalogue's
/// row shape: no ledger catalogue of that book is committed.
fn forex_72_catalogue() -> String {
    use crate::agent::voucher_parse::FOREX_72_COMPANY_GUID;
    let captured = catalogue_xml();
    let start = captured.find("<LEDGER ").expect("a captured row");
    let end = captured.rfind("</LEDGER>").expect("a captured row") + "</LEDGER>".len();
    let rows = [
        ("BRIDGE Export Sales", "Sales Accounts"),
        ("BRIDGE INR Customer", "Sundry Debtors"),
        ("BRIDGE Import Purchases", "Purchase Accounts"),
        ("BRIDGE Lab Bank", "Bank Accounts"),
        ("BRIDGE USD Customer", "Sundry Debtors"),
        ("BRIDGE USD Supplier", "Sundry Creditors"),
        ("Cash", "Cash-in-Hand"),
    ]
    .iter()
    .enumerate()
    .map(|(index, (name, parent))| {
        format!(
            concat!(
                "<LEDGER NAME=\"{name}\" RESERVEDNAME=\"\">",
                "<GUID TYPE=\"String\">{guid}-{id:08x}</GUID>",
                "<PARENT TYPE=\"String\">{parent}</PARENT>",
                "<BRIDGECOMPANYGUID TYPE=\"String\">{guid}</BRIDGECOMPANYGUID>",
                "<BRIDGECOMPANYNAME TYPE=\"String\">BRIDGE FOREXGROUP LAB</BRIDGECOMPANYNAME>",
                "<LANGUAGENAME.LIST><NAME.LIST TYPE=\"String\"><NAME>{name}</NAME></NAME.LIST>",
                "<LANGUAGEID> 1033</LANGUAGEID></LANGUAGENAME.LIST></LEDGER>"
            ),
            name = name,
            parent = parent,
            guid = FOREX_72_COMPANY_GUID,
            id = 0x100 + index,
        )
    })
    .collect::<String>();
    format!("{}{rows}{}", &captured[..start], &captured[end..])
}

/// #683 through the tool: the 7.2 lab book's captured day, then that book's captured currency
/// reads (the masters, the masters with `ORIGINALNAME`, the company's `CURRENCYNAME`), sent after
/// the window and only because it holds a composite. Every composite is read as its rupee
/// amount, so the call answers instead of refusing. Declared Automatic, the invoice is
/// `possibly_present` on its number, with that voucher among the candidates: `present` needs a
/// Manual series, and no series answer of this book is committed.
#[tokio::test]
async fn voucher_presence_reads_a_captured_composite_window_under_the_books_base() {
    use crate::agent::voucher_parse::{
        captured_72_vouchers, decoded_utf16le, FOREX_72_COMPANY_GUID,
    };
    use bridge_tally_protocol::native_outstandings::{
        render_company_base_currency_request, render_company_currency_request,
        render_company_currency_request_with_originalname,
    };
    let company = format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY NAME=\"BRIDGE FOREXGROUP LAB\"><GUID>{FOREX_72_COMPANY_GUID}</GUID><COMPANYNUMBER>1</COMPANYNUMBER><BOOKSFROM>20250401</BOOKSFROM></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>");
    let catalogue = forex_72_catalogue();
    // No lower than the captured day's AlterIDs (1 to 11): the census is spanned to the mark.
    let marks = high_water_xml()
        .replace(CAPTURED_GUID, FOREX_72_COMPANY_GUID)
        .replace("<ALTVCHID>13</ALTVCHID>", "<ALTVCHID>11</ALTVCHID>");
    let window = captured_72_vouchers();
    // The book's row in the captured extent answer's shape: no extent of this book is committed.
    let extent = {
        let captured = include_str!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/native-company-book-extents-with-number.utf8.xml"
        );
        let start = captured.find("<COMPANY NAME=").expect("a captured row");
        let end = captured.rfind("</COMPANY>").expect("a captured row") + "</COMPANY>".len();
        format!(
            concat!(
                "{head}<COMPANY NAME=\"BRIDGE FOREXGROUP LAB\" RESERVEDNAME=\"\">",
                "<LASTVOUCHERDATE TYPE=\"Date\">20250401</LASTVOUCHERDATE>",
                "<BOOKSFROM TYPE=\"Date\">20250401</BOOKSFROM>",
                "<NAME TYPE=\"String\">BRIDGE FOREXGROUP LAB</NAME>",
                "<GUID TYPE=\"String\">{guid}</GUID>",
                "<COMPANYNUMBER TYPE=\"Number\"> 1</COMPANYNUMBER>",
                "<ALTVCHID TYPE=\"Number\"> 11</ALTVCHID>",
                "<ALTMSTID TYPE=\"Number\"> 7</ALTMSTID></COMPANY>{tail}"
            ),
            head = &captured[..start],
            guid = FOREX_72_COMPANY_GUID,
            tail = &captured[end..],
        )
    };
    let currency_reads = [
        decoded_utf16le(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/native/currency_masters_forex_72.utf16le.xml"
        )),
        decoded_utf16le(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/native/currency_masters_originalname_forex_72.utf16le.xml"
        )),
        decoded_utf16le(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/native/company_base_currency_forex_72.utf16le.xml"
        )),
    ];
    let pair = |answer: &str| {
        [
            Step::Payload(answer.to_string()),
            Step::Status,
            Step::Payload(answer.to_string()),
            Step::Status,
        ]
    };
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(&marks));
    // The census of the window (#1029), then the window.
    steps.extend(paired_read(&window));
    steps.extend(paired_read(&window));
    // The base read: the identity bracket, the extent, the three currency reads, the extent
    // again and the bracket again, each read a pair.
    let base_read = steps.len();
    steps.push(Step::Company);
    steps.extend(pair(&extent));
    for answer in &currency_reads {
        steps.extend(pair(answer));
    }
    steps.extend(pair(&extent));
    steps.push(Step::Company);
    assert_eq!(steps.len() - base_read, 22);
    steps.extend(paired_read(&catalogue));
    let total = steps.len();
    let simulator = SequenceSimulator::spawn(plans_answering(steps, &company)).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": FOREX_72_COMPANY_GUID,
                "from": "20250401",
                "to": "20250401",
                "numbering": [{"voucher_type":"Sales","numbering_method":"automatic"}],
                "vouchers": [{
                    "date": "20250401",
                    "voucher_type": "Sales",
                    "voucher_number": "2",
                    "party": "BRIDGE USD Customer",
                    "entries": [
                        {"ledger": "BRIDGE USD Customer", "amount": "-8641.25"},
                        {"ledger": "BRIDGE Export Sales", "amount": "8641.25"},
                    ],
                }],
            }),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["window"]["read"], "complete", "{result}");
    let item = &result["items"][0];
    assert_eq!(item["presence"], "possibly_present", "{result}");
    assert_eq!(item["reason"], "number_not_decisive", "{result}");
    assert!(
        item["candidates"]
            .as_array()
            .is_some_and(|candidates| candidates.contains(&json!({
                "book_key": format!("{FOREX_72_COMPANY_GUID}-00000002"),
                "rule": "shared_voucher_number",
            }))),
        "{result}"
    );
    let observed = simulator.finish().expect("requests");
    assert_eq!(answered(&observed), total);
    let sent = observed
        .iter()
        .filter(|request| !request.method.is_empty())
        .collect::<Vec<_>>();
    // The currency reads follow the window, for the company the identity named.
    for (offset, request) in [
        (
            5,
            render_company_currency_request(
                &ValidatedCompanyName::new("BRIDGE FOREXGROUP LAB").unwrap(),
            ),
        ),
        (
            9,
            render_company_currency_request_with_originalname(
                &ValidatedCompanyName::new("BRIDGE FOREXGROUP LAB").unwrap(),
            ),
        ),
        (
            13,
            render_company_base_currency_request(
                &ValidatedCompanyName::new("BRIDGE FOREXGROUP LAB").unwrap(),
            ),
        ),
    ] {
        assert_eq!(
            sent[base_read + offset].request_body,
            bridge_tally_protocol::encode_tally_xml_request_utf16le(&request),
            "request {}",
            base_read + offset
        );
    }
}

/// The same through the tool with the book's currencies not served: the base read fails, and
/// the call refuses by that read's code, not as an amount it could not read.
#[tokio::test]
async fn voucher_presence_refuses_a_composite_window_whose_base_read_fails() {
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue_xml()));
    steps.extend(paired_read(&high_water_xml()));
    // The census of the window (#1029), then the window.
    steps.extend(paired_read(&window_with_composite_vouchers(1)));
    steps.extend(paired_read(&window_with_composite_vouchers(1)));
    let simulator = SequenceSimulator::spawn(plans(steps)).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260801",
                "to": "20260802",
                // Declared automatic: the refusal under test is the base read's code, which no numbering
                // changes, and the committed series answers hold no Sales row to check a manual declaration against.
                "numbering": [{"voucher_type":"Sales","numbering_method":"automatic"}],
                // Inside the captured window (1 Aug, Sales), which the check needs.
                "vouchers": [{
                    "date": "20260801",
                    "voucher_type": "Sales",
                    "voucher_number": "9",
                    "party": "Café Naïve Traders",
                    "entries": [
                        {"ledger": "Café Naïve Traders", "amount": "-7.00"},
                        {"ledger": "WR2 Sales", "amount": "7.00"},
                    ],
                }],
            }),
        )
        .await;
    simulator.cancel();
    let _ = simulator.finish();
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "company_currency_probe_failed",
        "{response}"
    );
}

// The book's own numbering is read before the window when a type is declared
// Manual, and a declaration the book does not bear out refuses the call (#1691).

const BOOK_SERIES_AUTO_RETAIN: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/voucher_type_numbering_m8r_x0_series.utf16le.xml"
);
const BOOK_SERIES_AUTO_RENUMBER: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/voucher_type_numbering_m8r_x4_series.utf16le.xml"
);

/// Requests before the series read: the four of the identity, the six of the
/// ledger catalogue.
const BEFORE_SERIES_READ: usize = 4 + 6;

/// The requests a cancelled run really received. Cancelling wakes the
/// simulator with a connection of its own, which it may record as an empty
/// entry with no method; counting that would make a "no window was read"
/// check depend on timing.
fn answered(observed: &[tally_protocol_simulator::ObservedRequest]) -> usize {
    observed
        .iter()
        .filter(|request| !request.method.is_empty())
        .count()
}

fn presence_server(simulator: &SequenceSimulator, directory: &std::path::Path) -> Server {
    Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

/// The September window of the captured book with one proposal Journal-typed,
/// under `numbering`.
async fn presence_under(server: &Server, numbering: Value) -> Value {
    server
        .call_tool(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": numbering,
                "vouchers": [proposal("JV-1", "Bridge Nested Debtor WR4", "12.50")],
            }),
        )
        .await
}

/// A refusal over the numbering: the code, the refused types, and the proof
/// that no window request was sent (only the identity, the catalogue and the
/// numbering check were).
fn assert_numbering_refusal(response: &Value, code: &str, refused: &[(&str, &str)], sent: usize) {
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], code, "{response}");
    let items = error["candidates"]
        .as_array()
        .unwrap_or_else(|| panic!("a refusal names the types it refuses: {response}"));
    let got = items
        .iter()
        .map(|row| {
            (
                row["voucher_type"].as_str().unwrap_or("").to_string(),
                row["book"]["state"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect::<Vec<_>>();
    let want = refused
        .iter()
        .map(|(name, state)| (name.to_string(), state.to_string()))
        .collect::<Vec<_>>();
    assert_eq!(got, want, "{response}");
    assert!(
        sent <= BEFORE_SERIES_READ + SERIES_READ_REQUESTS,
        "the window was read before the numbering was checked: {sent} requests"
    );
}

#[tokio::test]
async fn a_type_declared_manual_that_the_book_numbers_automatic_retain_is_refused_before_the_window(
) {
    let answers = agent_import::numbering_fixtures::captured_numbering_answers(
        CAPTURED_GUID,
        BOOK_SERIES_AUTO_RETAIN,
    );
    let simulator =
        SequenceSimulator::spawn(with_book_numbering_answers(presence_plans(), answers))
            .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Journal","numbering_method":"automatic"},
            {"voucher_type":"Receipt","numbering_method":"manual"},
        ]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Receipt", "observed")],
        sent,
    );
    let row = &response["structuredContent"]["result"]["error"]["candidates"][0];
    assert_eq!(row["book"]["method"], "automatic", "{response}");
    assert_eq!(row["book"]["sub_method"], "auto_retain", "{response}");
    assert_eq!(row["declared"], "manual", "{response}");
    assert_eq!(sent, BEFORE_SERIES_READ + SERIES_READ_REQUESTS);
}

#[tokio::test]
async fn a_type_declared_manual_that_the_book_numbers_auto_renumber_is_refused_before_the_window() {
    let answers = agent_import::numbering_fixtures::captured_numbering_answers(
        CAPTURED_GUID,
        BOOK_SERIES_AUTO_RENUMBER,
    );
    let simulator =
        SequenceSimulator::spawn(with_book_numbering_answers(presence_plans(), answers))
            .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Journal","numbering_method":"automatic"},
            {"voucher_type":"Receipt","numbering_method":"manual"},
        ]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Receipt", "observed")],
        sent,
    );
    let row = &response["structuredContent"]["result"]["error"]["candidates"][0];
    assert_eq!(row["book"]["sub_method"], "auto_renumber", "{response}");
}

#[tokio::test]
async fn a_type_declared_manual_that_the_book_does_not_hold_is_refused() {
    let simulator = SequenceSimulator::spawn(with_book_numbering(presence_plans(), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Journal","numbering_method":"manual"},
            {"voucher_type":"Sales","numbering_method":"manual"},
        ]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    // Journal is Manual in this book and is not named; Sales is not a type of it.
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Sales", "not_in_book")],
        sent,
    );
}

#[tokio::test]
async fn a_type_the_book_holds_as_manual_proceeds_and_the_book_s_reading_is_returned() {
    // The captured Manual series prints `Auto Retain` too: that is not a reason to refuse it.
    let simulator = SequenceSimulator::spawn(with_book_numbering(presence_plans(), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    assert_eq!(response["isError"], false, "{response}");
    let read = &response["structuredContent"]["result"]["numbering_read"];
    assert_eq!(read["state"], "read", "{response}");
    assert_eq!(read["read_before_window"], true, "{response}");
    assert_eq!(read["types"][0]["voucher_type"], "Journal", "{response}");
    assert_eq!(read["types"][0]["declared"], "manual", "{response}");
    assert_eq!(read["types"][0]["book"]["method"], "manual", "{response}");
    assert_eq!(
        read["types"][0]["book"]["duplicates"], "prevented",
        "{response}"
    );
    assert_eq!(read["types"][0]["agrees"], true, "{response}");
    let sent = answered(&simulator.finish().expect("requests"));
    assert_eq!(sent, 34 + SERIES_READ_REQUESTS);
}

#[tokio::test]
async fn a_type_the_book_holds_manual_with_duplicates_not_prevented_is_refused() {
    // The captured Receipt series: Manual, `PREVENTDUPLICATES` No (the default a type
    // switched to Manual reads), edited nowhere. A number is an identity only where
    // the book also refuses a second voucher with it.
    let simulator = SequenceSimulator::spawn(with_book_numbering_answers(
        presence_plans(),
        agent_import::numbering_fixtures::series_as_captured(CAPTURED_GUID),
    ))
    .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Journal","numbering_method":"automatic"},
            {"voucher_type":"Receipt","numbering_method":"manual"},
        ]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Receipt", "observed")],
        sent,
    );
    let row = &response["structuredContent"]["result"]["error"]["candidates"][0];
    assert_eq!(row["book"]["method"], "manual", "{response}");
    assert_eq!(row["book"]["duplicates"], "not_prevented", "{response}");
    assert_eq!(row["agrees"], false, "{response}");
}

#[tokio::test]
async fn a_type_the_book_holds_manual_with_duplicates_prevented_proceeds() {
    // The captured Payment series: Manual, `PREVENTDUPLICATES` Yes, edited nowhere.
    let simulator = SequenceSimulator::spawn(with_book_numbering_answers(
        presence_plans(),
        agent_import::numbering_fixtures::series_as_captured(CAPTURED_GUID),
    ))
    .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Journal","numbering_method":"automatic"},
            {"voucher_type":"Payment","numbering_method":"manual"},
        ]),
    )
    .await;
    assert_eq!(response["isError"], false, "{response}");
    let read = &response["structuredContent"]["result"]["numbering_read"];
    assert_eq!(read["types"][1]["book"]["method"], "manual", "{response}");
    assert_eq!(
        read["types"][1]["book"]["duplicates"], "prevented",
        "{response}"
    );
    assert_eq!(read["types"][1]["agrees"], true, "{response}");
    let sent = answered(&simulator.finish().expect("requests"));
    assert_eq!(sent, 34 + SERIES_READ_REQUESTS);
}

#[tokio::test]
async fn the_rows_of_types_declared_automatic_or_unknown_are_returned_and_agree_with_nothing() {
    let simulator = SequenceSimulator::spawn(with_book_numbering_answers(
        presence_plans(),
        agent_import::numbering_fixtures::series_as_captured(CAPTURED_GUID),
    ))
    .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Payment","numbering_method":"manual"},
            {"voucher_type":"Journal","numbering_method":"automatic"},
            {"voucher_type":"Contra","numbering_method":"unknown"},
        ]),
    )
    .await;
    simulator.cancel();
    let _ = simulator.finish();
    assert_eq!(response["isError"], false, "{response}");
    let read = &response["structuredContent"]["result"]["numbering_read"];
    assert!(read["master_mark"].is_u64(), "{response}");
    let rows = read["types"].as_array().expect("rows");
    let row = |name: &str| {
        rows.iter()
            .find(|row| row["voucher_type"] == name)
            .unwrap_or_else(|| panic!("{name} row: {response}"))
    };
    assert_eq!(row("Journal")["declared"], "automatic", "{response}");
    assert_eq!(row("Journal")["agrees"], Value::Null, "{response}");
    assert_eq!(row("Journal")["book"]["method"], "automatic", "{response}");
    assert_eq!(
        row("Journal")["book"]["duplicates"],
        "not_prevented",
        "{response}"
    );
    assert_eq!(row("Contra")["declared"], "unknown", "{response}");
    assert_eq!(row("Contra")["agrees"], Value::Null, "{response}");
    assert_eq!(row("Payment")["agrees"], true, "{response}");
}

#[test]
fn the_book_s_reading_of_a_series_the_check_cannot_use_is_shown_as_it_is() {
    use bridge_tally_protocol::native_voucher_type_numbering::{
        DuplicateSetting, NumberingSubMethod, SeriesNumberingMethod, VoucherTypeNumbering,
    };
    let observed = |method, duplicates| VoucherTypeNumbering::Observed { method, duplicates };
    let (book, passes) = book_numbering_json(Some(&VoucherTypeNumbering::FieldInvalid(
        "series_field_repeated",
    )));
    assert_eq!(book["state"], "field_invalid");
    assert_eq!(book["code"], "series_field_repeated");
    assert!(!passes);
    for (sub, printed) in [
        (NumberingSubMethod::Absent, "absent"),
        (
            NumberingSubMethod::Unrecognised("Odd".to_string()),
            "unrecognised",
        ),
    ] {
        let (book, passes) = book_numbering_json(Some(&observed(
            SeriesNumberingMethod::Automatic(sub),
            DuplicateSetting::NotPrevented,
        )));
        assert_eq!(book["sub_method"], printed);
        assert_eq!(book["duplicates"], "not_prevented");
        assert!(!passes);
    }
    // Manual passes only with duplicates prevented, whatever sub-method it prints.
    for (duplicates, expected) in [
        (DuplicateSetting::Prevented, true),
        (DuplicateSetting::NotPrevented, false),
    ] {
        let (_, passes) =
            book_numbering_json(Some(&observed(SeriesNumberingMethod::Manual, duplicates)));
        assert_eq!(passes, expected);
    }
}

#[tokio::test]
async fn a_call_that_declares_no_type_manual_reads_no_numbering_and_says_so() {
    let simulator = SequenceSimulator::spawn(presence_plans()).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"automatic"}]),
    )
    .await;
    assert_eq!(response["isError"], false, "{response}");
    let read = &response["structuredContent"]["result"]["numbering_read"];
    assert_eq!(read["state"], "not_read", "{response}");
    assert_eq!(read["reason"], "no_type_declared_manual", "{response}");
    let sent = answered(&simulator.finish().expect("requests"));
    assert_eq!(
        sent, 34,
        "an unchanged number of requests when nothing is declared Manual"
    );
}

#[tokio::test]
async fn a_numbering_read_that_fails_refuses_a_manual_declaration_before_the_window() {
    let unreadable = "<ENVELOPE><HEADER><STATUS>0</STATUS></HEADER><BODY><DATA>\
                      <LINEERROR>Could not read</LINEERROR></DATA></BODY></ENVELOPE>"
        .to_string();
    let simulator = SequenceSimulator::spawn(with_book_numbering_answers(
        presence_plans(),
        (unreadable.clone(), unreadable),
    ))
    .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "presence_numbering_unreadable",
        "{response}"
    );
    // It stopped inside the numbering read, where the masters answer is read:
    // the mark read (6), the mode probe and identity (3), the masters pair (4).
    assert_eq!(
        sent,
        BEFORE_SERIES_READ + 6 + 3 + 4,
        "stopped at another step"
    );
}

#[tokio::test]
async fn a_master_mark_read_that_fails_refuses_a_manual_declaration_with_its_own_code() {
    let unreadable = "<ENVELOPE><HEADER><STATUS>0</STATUS></HEADER><BODY><DATA>\
                      <LINEERROR>Could not read</LINEERROR></DATA></BODY></ENVELOPE>"
        .to_string();
    let (masters, numbering) =
        agent_import::numbering_fixtures::manual_answers_preventing_duplicates(
            CAPTURED_GUID,
            &["Journal"],
        );
    let simulator = SequenceSimulator::spawn(splice_numbering(
        presence_plans(),
        (masters, numbering),
        licensed_companies_xml(),
        unreadable,
    ))
    .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "agent_read_protocol_invalid",
        "{response}"
    );
    assert!(
        sent <= BEFORE_SERIES_READ + 6,
        "the window or the numbering was read after a failed mark: {sent}"
    );
}

#[tokio::test]
async fn a_declaration_whose_case_differs_from_the_book_s_type_name_is_not_a_match() {
    // Declarations match exactly (ADR 0017), so a Manual declaration written
    // `journal` is not the book's `Journal`.
    let simulator = SequenceSimulator::spawn(with_book_numbering(presence_plans(), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([
            {"voucher_type":"Journal","numbering_method":"automatic"},
            {"voucher_type":"journal","numbering_method":"manual"},
        ]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("journal", "not_in_book")],
        sent,
    );
}

#[tokio::test]
async fn a_type_with_several_series_is_not_read_as_manual() {
    let plans = agent_import::numbering_fixtures::with_series_text(
        with_book_numbering(presence_plans(), &["Journal"]),
        "Journal",
        "</VOUCHERNUMBERSERIES.LIST>",
        "</VOUCHERNUMBERSERIES.LIST><VOUCHERNUMBERSERIES.LIST></VOUCHERNUMBERSERIES.LIST>",
    );
    let simulator = SequenceSimulator::spawn(plans).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Journal", "series_count")],
        sent,
    );
    let row = &response["structuredContent"]["result"]["error"]["candidates"][0];
    assert_eq!(row["book"]["series"], 2, "{response}");
}

#[tokio::test]
async fn a_proposed_type_the_book_numbers_automatic_is_refused_before_the_window() {
    // The book numbers Journal Automatic (Tally assigns its own numbers), so a
    // Manual declaration for the type the proposals name is refused.
    let simulator =
        SequenceSimulator::spawn(with_book_numbering(presence_plans(), &[])).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Journal", "observed")],
        sent,
    );
    assert_eq!(sent, BEFORE_SERIES_READ + SERIES_READ_REQUESTS);
}

#[tokio::test]
async fn a_company_that_never_held_a_voucher_still_has_its_numbering_checked() {
    // No ALTVCHID: the book has never held a voucher. The numbering check needs
    // only the master axis, so it runs and refuses on the book's own reading,
    // not on the empty book (the build path refuses that book on purpose).
    let no_voucher_axis = high_water_xml().replace("<ALTVCHID>13</ALTVCHID>", "");
    let plans = splice_numbering(
        presence_plans(),
        agent_import::numbering_fixtures::numbering_answers(CAPTURED_GUID, &[]),
        licensed_companies_xml(),
        no_voucher_axis,
    );
    let simulator = SequenceSimulator::spawn(plans).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_numbering_refusal(
        &response,
        "presence_numbering_method_differs_from_book",
        &[("Journal", "observed")],
        sent,
    );
}

#[tokio::test]
async fn education_mode_refuses_a_manual_declaration_with_the_reads_own_code() {
    let education = licensed_companies_xml().replace(
        "<EDUMODE TYPE=\"Logical\">No</EDUMODE>",
        "<EDUMODE TYPE=\"Logical\">Yes</EDUMODE>",
    );
    assert_ne!(
        education,
        licensed_companies_xml(),
        "the capture names the mode"
    );
    let plans = splice_numbering(
        presence_plans(),
        agent_import::numbering_fixtures::numbering_answers(CAPTURED_GUID, &["Journal"]),
        education,
        high_water_xml(),
    );
    let simulator = SequenceSimulator::spawn(plans).expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    let response = presence_under(
        &server,
        json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
    )
    .await;
    simulator.cancel();
    let sent = answered(&simulator.finish().expect("requests"));
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "masters_education_unqualified",
        "{response}"
    );
    assert!(
        sent <= BEFORE_SERIES_READ + 6 + 3,
        "the read went past its mode probe: {sent} requests"
    );
}

#[tokio::test]
async fn a_manual_override_series_and_an_unrecognised_method_are_not_read_as_manual() {
    for (printed, method) in [
        ("Automatic (Manual Override)", "automatic_manual_override"),
        ("Something Else", "unrecognised"),
    ] {
        let plans = agent_import::numbering_fixtures::with_series_text(
            with_book_numbering(presence_plans(), &["Journal"]),
            "Journal",
            "<NUMBERINGMETHOD>Manual</NUMBERINGMETHOD>",
            &format!("<NUMBERINGMETHOD>{printed}</NUMBERINGMETHOD>"),
        );
        let simulator = SequenceSimulator::spawn(plans).expect("simulator");
        let directory = tempfile::tempdir().expect("directory");
        let server = presence_server(&simulator, directory.path());
        let response = presence_under(
            &server,
            json!([{"voucher_type":"Journal","numbering_method":"manual"}]),
        )
        .await;
        simulator.cancel();
        let sent = answered(&simulator.finish().expect("requests"));
        assert_numbering_refusal(
            &response,
            "presence_numbering_method_differs_from_book",
            &[("Journal", "observed")],
            sent,
        );
        let row = &response["structuredContent"]["result"]["error"]["candidates"][0];
        assert_eq!(row["book"]["method"], method, "{printed}: {response}");
    }
}

#[test]
fn the_numbering_rows_are_bounded_by_their_own_budget() {
    let row = |name: &str, agrees: bool| json!({"voucher_type": name, "declared": "manual", "book": {"state": "observed", "method": "manual"}, "agrees": agrees});
    // Fifty declared types with the longest names the schema admits: a sibling of
    // `items` that `fit_response` cannot trim, so it must bound itself.
    let long = "T".repeat(1024);
    let rows = (0..50)
        .map(|n| row(&format!("{long}{n}"), n % 2 == 0))
        .collect::<Vec<_>>();
    let bounded = bounded_numbering_rows(rows.clone(), 200_000 / NUMBERING_ROWS_SHARE);
    assert_eq!(bounded["types_omitted"], true);
    assert_eq!(bounded["declared"], 50);
    assert_eq!(bounded["agreeing"], 25);
    assert!(bounded.get("types").is_none());
    assert!(bounded.to_string().len() < 200, "{bounded}");
    // A few ordinary rows are returned whole.
    let few = vec![row("Journal", true), row("Payment", true)];
    let kept = bounded_numbering_rows(few.clone(), 200_000 / NUMBERING_ROWS_SHARE);
    assert_eq!(kept["types"], json!(few));
}

#[tokio::test]
async fn numbering_rows_that_would_not_fit_come_back_as_counts_through_the_tool() {
    let simulator = SequenceSimulator::spawn(with_book_numbering_answers(
        presence_plans(),
        agent_import::numbering_fixtures::series_as_captured(CAPTURED_GUID),
    ))
    .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = presence_server(&simulator, directory.path());
    // The rows' budget is one part in NUMBERING_ROWS_SHARE of the 200,000-byte response.
    // The most types a call may declare (50), 48 of them with 1,000-character names the
    // book does not hold and declared automatic, take about twice that.
    let mut declared = vec![
        json!({"voucher_type":"Journal","numbering_method":"automatic"}),
        json!({"voucher_type":"Payment","numbering_method":"manual"}),
    ];
    for n in 0..48 {
        let name = format!("{}{n:02}", "T".repeat(998));
        declared.push(json!({"voucher_type": name, "numbering_method": "automatic"}));
    }
    assert_eq!(declared.len(), 50);
    let rows_size: usize = declared.iter().map(|row| row.to_string().len()).sum();
    assert!(rows_size > 200_000 / NUMBERING_ROWS_SHARE, "{rows_size}");
    let response = presence_under(&server, Value::Array(declared.clone())).await;
    simulator.cancel();
    let _ = simulator.finish();
    assert_eq!(response["isError"], false, "{response}");
    let read = &response["structuredContent"]["result"]["numbering_read"];
    assert_eq!(read["types_omitted"], true, "{response}");
    assert_eq!(read["declared"], declared.len(), "{response}");
    assert_eq!(read["agreeing"], 1, "{response}");
    assert!(read.get("types").is_none(), "{response}");
}

/// A ledger renamed between the two catalogue reads refuses the report by the drift code (#2558).
/// The second catalogue is the first with one ledger renamed, so the two name sets differ.
#[tokio::test]
async fn a_catalogue_that_changes_between_its_two_reads_refuses_as_drifted() {
    let catalogue = catalogue_xml();
    let renamed = catalogue.replace("WR2 Sales", "WR2 Sales Renamed");
    assert_ne!(
        renamed, catalogue,
        "the capture names the ledger it renames"
    );
    let mut steps = vec![Step::Company, Step::Status, Step::Company, Step::Status];
    steps.extend(paired_read(&catalogue));
    steps.extend(paired_read(&high_water_xml()));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&window_xml()));
    steps.extend(paired_read(&renamed));
    let simulator = SequenceSimulator::spawn(with_book_numbering(plans(steps), &["Journal"]))
        .expect("simulator");
    let directory = tempfile::tempdir().expect("directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool_response(
            "voucher_presence",
            json!({
                "company_guid": CAPTURED_GUID,
                "from": "20260901",
                "to": "20260930",
                "numbering": [{"voucher_type":"Journal","numbering_method":"manual"}],
                "vouchers": [proposal("JV-1", "Bridge Nested Debtor WR4", "12.50")],
            }),
        )
        .await;
    assert_eq!(
        response.value["structuredContent"]["result"]["error"]["code"],
        ReadCode::LedgerSnapshotDrifted.as_str()
    );
}
