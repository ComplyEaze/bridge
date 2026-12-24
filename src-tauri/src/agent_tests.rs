use super::egress::EGRESS_TAIL_CHUNK_BYTES;
use super::failure_code::{AgentResponseCode, ReadCode, VoucherReadCode};
use super::*;
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use tally_protocol_simulator::{
    Fixture, ResponseFraming, ScenarioPlan, SequenceSimulator, WireEncoding,
};
use tokio::io::AsyncReadExt;

/// A date as `normalized_date` returns it.
fn day(text: &str) -> bridge_tally_core::TallyDate {
    bridge_tally_core::TallyDate::parse(text).unwrap()
}

pub(super) fn company_collection_xml() -> String {
    "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY NAME=\"BRIDGE SYNTHETIC BOOK\"><GUID>00000000-0000-4000-8000-000000000001</GUID><COMPANYNUMBER>1</COMPANYNUMBER><BOOKSFROM>20260401</BOOKSFROM></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>".to_string()
}

fn voucher_collection_xml() -> String {
    "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERNUMBER>PV-1</VOUCHERNUMBER><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>voucher-guid</GUID><ALLLEDGERENTRIES.LIST><LEDGERNAME>Expense</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-12.50</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Bank</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>12.50</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>".to_string()
}

#[test]
fn movement_native_parser_rejects_missing_flags_and_out_of_window_cancelled_rows() {
    let xml = voucher_collection_xml();
    assert!(parse_movement_vouchers(&xml, "20260901", "20260902", "voucher").is_err());
    let cancelled = xml.replace(
        "<GUID>",
        "<ISCANCELLED>Yes</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><GUID>",
    );
    assert!(
        parse_movement_vouchers(&cancelled, "20260901", "20260902", "voucher")
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        parse_movement_vouchers(&cancelled, "20260902", "20260902", "voucher")
            .err()
            .map(|failure| failure.code)
            .as_deref(),
        Some("window_not_honoured")
    );
}

#[test]
fn ordinary_vouchers_reject_missing_or_empty_core_fields_before_selection() {
    for (field, value) in [("DATE", "20260901"), ("VOUCHERTYPENAME", "Payment")] {
        for replacement in [
            String::new(),
            format!("<{field}></{field}>"),
            format!("<{field}> </{field}>"),
        ] {
            let xml = voucher_collection_xml()
                .replace(&format!("<{field}>{value}</{field}>"), &replacement);
            assert_eq!(
                parse_agent_rows(&xml, "voucher"),
                Err(ReadCode::ReadProtocolInvalid.into()),
                "{field}"
            );
        }
    }
}

#[test]
fn voucher_profiles_fetch_accounting_state_and_bill_allocations() {
    let request = render_agent_vouchers(
        &ValidatedCompanyName::new("Book").unwrap(),
        &tally_date("20260901"),
        &tally_date("20260902"),
        None,
    );
    let mut reader = quick_xml::Reader::from_str(&request);
    let mut fields = Vec::new();
    loop {
        match reader.read_event().unwrap() {
            quick_xml::events::Event::Start(event) if event.name().as_ref() == "FETCH" => {
                fields = reader
                    .read_text(event.name())
                    .unwrap()
                    .split(',')
                    .map(str::to_string)
                    .collect();
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    for field in [
        "ISCANCELLED",
        "ISOPTIONAL",
        // Allow-listing ISPOSTDATED in agent_voucher_scalars.rs is inert unless
        // it is also named here: Tally omits a field from COLLECTION XML that
        // the FETCH list does not name, no matter what the parser accepts.
        "ISPOSTDATED",
        // The ENTRY wildcard, which 2.4a proves correct on the instance where
        // curated allocation paths misreport New Ref/Agst Ref as On Account.
        // The narrower BILLALLOCATIONS.* is cheaper and measured equivalent
        // HERE, but untested THERE -- and an unverified narrowing is not worth
        // a payload saving when the failure is silently-wrong evidence.
        "ALLLEDGERENTRIES.*",
        // Same inertness trap as ISPOSTDATED above: allow-listing REFERENCE/
        // ISINVOICE/PARTYGSTIN in agent_voucher_scalars.rs without also naming
        // them here would leave reference/is_invoice/party_gstin permanently
        // absent. Protocol reference §8.2c captured all three cleanly on
        // TallyPrime 7.1 Silver alongside the existing fields.
        "REFERENCE",
        "ISINVOICE",
        "PARTYGSTIN",
        // Same inertness trap: `reference_date` is parsed only if the request names it (#1257).
        "REFERENCEDATE",
    ] {
        assert!(fields.iter().any(|value| value == field), "missing {field}");
    }
    for narrower in [
        "ALLLEDGERENTRIES.BILLALLOCATIONS.NAME",
        "ALLLEDGERENTRIES.BILLALLOCATIONS.BILLTYPE",
        "ALLLEDGERENTRIES.BILLALLOCATIONS.*",
    ] {
        assert!(
            !fields.iter().any(|value| value == narrower),
            "{narrower} must not be narrowed back in while 2.4a's instance is unverified"
        );
    }
    // A read should fetch what it returns: ledger_movement discards allocations.
    let movement = render_agent_movement_vouchers(
        &ValidatedCompanyName::new("Book").unwrap(),
        &tally_date("20260901"),
        &tally_date("20260902"),
    );
    assert!(
        !movement.contains("BILLALLOCATIONS"),
        "movement must not pay the allocation payload for data MovementEntry drops"
    );
    assert!(movement.contains("ALLLEDGERENTRIES.LEDGERNAME"));

    let xml = voucher_collection_xml().replace(
        "<GUID>",
        "<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><GUID>",
    );
    let vouchers = parse_movement_vouchers(&xml, "20260901", "20260902", "voucher").unwrap();
    assert_eq!(vouchers.len(), 1);
    assert_eq!(vouchers[0].ledger_entries.len(), 2);
    let cancelled = xml.replace("<ISCANCELLED>No", "<ISCANCELLED>Yes");
    assert!(
        parse_movement_vouchers(&cancelled, "20260901", "20260902", "voucher")
            .unwrap()
            .is_empty()
    );
}

fn settings(address: std::net::SocketAddr, data_dir: PathBuf) -> Settings {
    Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: address.port(),
        },
        data_dir,
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::MaskParties,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    }
}

#[test]
fn agent_voucher_profile_uses_literal_filters_and_redaction_never_reveals_party() {
    let request = render_agent_vouchers(
        &ValidatedCompanyName::new("BRIDGE SYNTHETIC BOOK").unwrap(),
        &tally_date("20260401"),
        &tally_date("20260430"),
        Some(99),
    );
    assert!(request.contains("<FILTERS>BridgeAgentWindow</FILTERS>"));
    assert!(request.contains("$AlterID > 99"));
    assert_eq!(
        redact_value(
            json!({"party":party_name("Acme Party"), "narration":"private"}),
            Redaction::MaskParties
        )["party"],
        "Ac…ty"
    );
    let definitions = tool_definitions(true, false);
    let outstandings = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "outstandings"))
        .expect("outstandings tool definition");
    assert_eq!(
        outstandings["inputSchema"]["required"],
        json!(["company_guid"])
    );
    assert_eq!(
        outstandings["inputSchema"]["properties"]["direction"]["enum"],
        json!(["receivable", "payable", "both"])
    );
    let recursively_redacted = redact_value(
        json!({"proof":{"name":party_name("Acme Party")},"changed":{"ledger":party_name("Cash Ledger")}}),
        Redaction::MaskParties,
    );
    assert_eq!(recursively_redacted["proof"]["name"], "Ac…ty");
    assert_eq!(recursively_redacted["changed"]["ledger"], "Ca…er");
    assert_eq!(negotiate_protocol("2024-11-05"), Ok("2024-11-05"));
    assert_eq!(negotiate_protocol("2023-01-01"), Ok("2025-06-18"));
    assert!(parse_agent_rows(
        "<ENVELOPE><BODY><RESPONSE>bad</RESPONSE></BODY></ENVELOPE>",
        "voucher"
    )
    .is_err());
}

/// Any redaction drops Tally's LINEERROR text, wherever it sits, and keeps
/// the count; with none it is shown.
#[test]
fn any_redaction_drops_tally_line_error_text_but_keeps_the_count() {
    let result = json!({"dispatch":{"response":{"outcome":{
        "counters":{"line_error_count":2},
        "tally_line_errors":[{"text":"Ledger 'Synthetic' does not exist!","truncated":false}],
        "tally_line_errors_omitted":1
    }}}});
    for redaction in [Redaction::MaskParties, Redaction::DropNarration] {
        let outcome = &redact_value(result.clone(), redaction)["dispatch"]["response"]["outcome"];
        assert!(outcome.get("tally_line_errors").is_none(), "{outcome}");
        assert!(
            outcome.get("tally_line_errors_omitted").is_none(),
            "{outcome}"
        );
        assert_eq!(outcome["counters"]["line_error_count"], 2);
    }
    assert_eq!(redact_value(result.clone(), Redaction::None), result);
}

#[test]
fn voucher_company_name_is_validated_and_xml_escaped_without_a_tdl_literal() {
    let request = render_agent_vouchers(
        &ValidatedCompanyName::new("Bridge, + खर्चा").unwrap(),
        &tally_date("20260901"),
        &tally_date("20260902"),
        None,
    );
    assert!(request.contains("<SVCURRENTCOMPANY>Bridge, + खर्चा</SVCURRENTCOMPANY>"));
    // A name no request can carry is refused by the type, before any builder sees it.
    assert!(matches!(
        ValidatedCompanyName::new("invalid\ncompany"),
        Err(bridge_tally_protocol::xml_read_profiles::ReadProfileValidationError::CompanyInvalid)
    ));
}

/// The decoded, unescaped text of the first `SVCURRENTCOMPANY` element in
/// `xml`. Panics if `xml` does not parse as well-formed XML, or has no such
/// element -- neither should ever happen for a request built from
/// `bridge_tally_protocol::xml_text::escape_text`.
fn decoded_svcurrentcompany(xml: &str) -> String {
    let mut reader = quick_xml::Reader::from_str(xml);
    loop {
        match reader
            .read_event()
            .expect("request must be well-formed XML")
        {
            quick_xml::events::Event::Start(event)
                if event.name().as_ref() == "SVCURRENTCOMPANY" =>
            {
                let raw = reader
                    .read_text(event.name())
                    .expect("SVCURRENTCOMPANY must have a matching close tag");
                return quick_xml::escape::unescape(&raw)
                    .expect("text must unescape")
                    .into_owned();
            }
            quick_xml::events::Event::Eof => {
                panic!("request has no SVCURRENTCOMPANY element:\n{xml}")
            }
            _ => {}
        }
    }
}

/// One table-driven check, across the app crate's remaining request family
/// that takes a company name (`agent_read_profiles`'s windowed voucher
/// requests), that a company name carrying every reserved XML character
/// round-trips through `escape_text` unchanged (bridge#832): the rendered
/// request parses as well-formed XML and `SVCURRENTCOMPANY` decodes back to
/// exactly the raw name.
#[test]
fn company_name_round_trips_through_xml_parsing_across_app_crate_renderer_families() {
    const NAME: &str = "BRIDGE ESCAPE & <LAB> \"Q\" 'A'";
    let requests: Vec<(&str, String)> = vec![(
        "agent_read_profiles::render_agent_vouchers",
        render_agent_vouchers(
            &ValidatedCompanyName::new(NAME).unwrap(),
            &tally_date("20260901"),
            &tally_date("20260902"),
            None,
        ),
    )];
    for (label, request) in requests {
        assert_eq!(
            decoded_svcurrentcompany(&request),
            NAME,
            "{label} did not round-trip the company name byte for byte"
        );
    }
}

#[test]
fn the_audit_voucher_part_is_the_agent_window_shape_with_its_own_fetch() {
    use bridge_tally_protocol::xml_read_profiles::{
        ReadOnlyProfile, ValidatedCompanyName, ValidatedDateRange, AUDIT_VOUCHER_FETCH,
    };
    // The audit part inherits the agent window's qualification (literal
    // `$Date` bounds, protocol reference §5.3) and every refusal keyed to it
    // only if it is that request byte for byte apart from the FETCH.
    for (company, from, to) in [
        ("BRIDGE SYNTHETIC BOOK", "20260330", "20260330"),
        (
            "Bridge & <Synthetic> \"Book\", + खर्चा",
            "20250401",
            "20260331",
        ),
    ] {
        let agent = render_agent_vouchers_in_span(
            &ValidatedCompanyName::new(company).unwrap(),
            &tally_date(from),
            &tally_date(to),
            None,
        );
        let (head, rest) = agent.split_once("<FETCH>").unwrap();
        let (_, tail) = rest.split_once("</FETCH>").unwrap();
        let expected = format!("{head}<FETCH>{AUDIT_VOUCHER_FETCH}</FETCH>{tail}");
        let validated = ValidatedCompanyName::new(company).unwrap();
        let window = ValidatedDateRange::new(from, to).unwrap();
        assert_eq!(
            ReadOnlyProfile::AuditVouchersV1 {
                company: &validated,
                window: &window,
            }
            .render(),
            expected
        );
    }
}

#[test]
fn built_batch_stays_in_band_when_its_egress_receipt_fails() {
    let mut response = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {
            "content": [{"type": "text", "text": ""}],
            "structuredContent": {
                "evidence": {"state": "complete"},
                "result": {"batch_id": "bridge-built"}
            },
            "isError": false
        }
    });
    assert!(attach_build_egress_failure(&mut response));
    assert_eq!(
        response["result"]["structuredContent"]["result"]["batch_id"],
        "bridge-built"
    );
    assert_eq!(
        response["result"]["structuredContent"]["result"]["egress_recorded"],
        false
    );
    assert_eq!(response["result"]["isError"], true);
    assert!(!attach_build_egress_failure(&mut json!({"result": {}})));
}

#[test]
fn tool_arguments_reject_unknown_keys_before_tool_dispatch() {
    assert_eq!(
        validate_tool_arguments(
            "vouchers",
            &json!({"company_guid":"company", "from":"2026-09-01", "to":"2026-09-02", "ledgre":"Cash"}),
        ),
        Err("argument_unknown".to_string())
    );
}

#[tokio::test]
async fn invalid_scope_arguments_are_rejected_before_any_tally_probe() {
    let directory = tempfile::tempdir().expect("agent directory");
    let server = Server::new(settings(
        "127.0.0.1:9".parse().unwrap(),
        directory.path().to_path_buf(),
    ));
    for (tool, args, code) in [
        (
            "outstandings",
            json!({"company_guid":"00000000-0000-4000-8000-000000000001", "direction":"receivble"}),
            "argument_invalid:direction",
        ),
        (
            "ledger_masters",
            json!({"company_guid":"00000000-0000-4000-8000-000000000001", "fields":"complaince"}),
            "argument_invalid:fields",
        ),
        (
            "ledger_movement",
            json!({"company_guid":"00000000-0000-4000-8000-000000000001", "from":"2026-09-01", "to":"2026-09-02", "limit":0}),
            "pagination_invalid",
        ),
        (
            "vouchers",
            json!({"company_guid":"00000000-0000-4000-8000-000000000001", "from":"2026-09-01", "to":"2026-09-02", "ledger":42}),
            "argument_invalid:ledger",
        ),
    ] {
        let response = server.call_tool(tool, args).await;
        let error = &response["structuredContent"]["result"]["error"];
        assert_eq!(error["code"], code, "{tool}");
        // Remediation is additive: a refusal with no documented next step keeps
        // exactly the two fields it always carried. This drives the real payload
        // assembly, so it fails if remediation is ever attached unconditionally.
        assert!(
            error.get("remediation").is_none(),
            "{tool} refusal gained unearned remediation: {error}"
        );
        assert_eq!(
            error["message"], "ComplyEaze Bridge refused this operation.",
            "{tool}"
        );
    }
}

#[test]
fn an_empty_book_refusal_carries_its_remediation_through_the_real_payload() {
    let directory = tempfile::tempdir().expect("agent directory");
    let server = Server::new(settings(
        "127.0.0.1:9".parse().unwrap(),
        directory.path().to_path_buf(),
    ));
    // Drives the real payload assembly, not `refusal_remediation` alone. Without
    // this, deleting the attachment in `finish_tool_response` would leave every
    // other test green while callers silently stopped receiving the guidance:
    // the sibling tests only assert remediation is ABSENT where it should be,
    // and that stays true when it is never attached at all.
    let response = server.finish_tool_response(
        "build_import_xml",
        &json!({"company_guid": "00000000-0000-4000-8000-000000000001"}),
        Utc::now(),
        Err(ToolFailure::from("empty_book_first_import".to_string())),
    );
    let error = &response.value["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "empty_book_first_import");
    assert_eq!(
        error["message"],
        "ComplyEaze Bridge refused this operation."
    );
    assert!(
        error["remediation"]
            .as_str()
            .expect("remediation attached to the refusal payload")
            .contains("cannot build or post the first voucher into this company yet"),
        "{error}"
    );
    assert_eq!(response.value["isError"], true);
}

#[test]
fn a_small_response_budget_keeps_the_refusal_code_and_drops_only_the_guidance() {
    let directory = tempfile::tempdir().expect("agent directory");
    let mut small = settings(
        "127.0.0.1:9".parse().unwrap(),
        directory.path().to_path_buf(),
    );
    // Just under the guidance threshold, and still roomy enough for the refusal
    // envelope itself — so this exercises the new guard rather than the
    // pre-existing too-large path, which would prove nothing about it.
    small.max_bytes = REMEDIATION_MIN_RESPONSE_BUDGET - 1;
    let server = Server::new(small);
    let response = server.finish_tool_response(
        "build_import_xml",
        &json!({"company_guid": "00000000-0000-4000-8000-000000000001"}),
        Utc::now(),
        Err(ToolFailure::from("empty_book_first_import".to_string())),
    );
    let error = &response.value["structuredContent"]["result"]["error"];
    // The code is what the caller cannot do without, so it must survive a budget
    // too small to carry the guidance as well.
    assert_eq!(error["code"], "empty_book_first_import");
    assert_eq!(
        error["message"],
        "ComplyEaze Bridge refused this operation."
    );
    assert!(
        error.get("remediation").is_none(),
        "guidance displaced the refusal budget: {error}"
    );
}

/// Every date refusal gives the one date next step (#1268), and a real one,
/// `from` after `to`, carries it to the caller.
#[tokio::test]
async fn every_date_refusal_names_the_dates_it_accepts() {
    let sentence = "Give each date as YYYYMMDD (YYYY-MM-DD also works), a real calendar day \
                    from 0001-01-01 to 9999-12-31, with from no later than to. A window that \
                    starts on 0001-01-01 or ends on 9999-12-31 cannot be widened to look for \
                    vouchers next to it, so read one inside those days.";
    for code in [
        "invalid_date",
        "invalid_date_range",
        "tally_date_overflow",
        "tally_date_underflow",
    ] {
        assert_eq!(refusal_remediation(code), Some(sentence), "{code}");
    }
    let directory = tempfile::tempdir().expect("agent directory");
    let server = Server::new(settings(
        "127.0.0.1:9".parse().unwrap(),
        directory.path().to_path_buf(),
    ));
    let response = server
        .call_tool(
            "ledger_movement",
            json!({"company_guid":"00000000-0000-4000-8000-000000000001",
                "from":"2026-09-02", "to":"2026-09-01"}),
        )
        .await;
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "invalid_date_range", "{response}");
    assert_eq!(error["remediation"], sentence, "{response}");
}

#[test]
fn remediation_is_present_only_where_a_concrete_next_step_exists() {
    let guidance = refusal_remediation("statement_password_file_permissions").expect("a next step");
    // The guidance must name the action to take, not restate the refusal.
    assert!(guidance.contains("(chmod 600)"), "{guidance}");
    // An exception: a company that has never held a voucher has no step ComplyEaze Bridge
    // can offer yet, so its guidance states the cause and sends no one to enter a voucher another
    // way (#1709).
    let empty = refusal_remediation("empty_book_first_import").expect("empty book guidance");
    assert!(
        empty.contains("cannot build or post the first voucher into this company yet"),
        "{empty}"
    );
    assert!(empty.contains("Nothing was sent to Tally"), "{empty}");
    assert!(!empty.contains("another route"), "{empty}");
    // Sparse by design. A code with no documented step gets None rather than
    // filler, because guidance that reads as authoritative and sends the caller
    // nowhere is worse than the general message.
    for code in [
        "pre_import_mark_unobserved",
        "agent_runtime_read_failed",
        "pagination_invalid",
        "masters_not_exact",
    ] {
        assert_eq!(refusal_remediation(code), None, "{code}");
    }
}

/// A password file someone else can read is refused with a step that fixes it
/// on each platform: on Windows a new copy, because a move keeps who can read it.
#[test]
fn a_shared_password_file_says_how_to_make_it_private() {
    let step = refusal_remediation("statement_password_file_permissions").expect("a next step");
    for phrase in [
        "did not read the password and parsed nothing",
        "(chmod 600)",
        "make a new copy of it in a folder of your own",
        "moving it keeps who can read it",
    ] {
        assert!(step.contains(phrase), "{phrase}: {step}");
    }
}

#[test]
fn a_read_deadline_is_named_rather_than_collapsed_into_the_generic_failure() {
    use bridge_tally_transport::TallyTransportError;

    // The real error is always wrapped by the time it reaches from_runtime, so
    // the chain walk — not a bare downcast — is what has to work.
    let wrapped = ToolFailure::from_runtime(
        GENERIC_RUNTIME_READ_FAILURE,
        anyhow::Error::new(TallyTransportError::RequestTimedOut)
            .context("reading the import verification window"),
    );
    assert_eq!(wrapped.code, "request_deadline_exceeded");

    // Unwrapped too, so the test does not depend on the wrapping to pass.
    let bare = ToolFailure::from_runtime(
        GENERIC_RUNTIME_READ_FAILURE,
        anyhow::Error::new(TallyTransportError::RequestTimedOut),
    );
    assert_eq!(bare.code, "request_deadline_exceeded");

    // Through the wrapper production actually uses. A real read failure reaches
    // from_runtime inside a `RuntimeReadFailure`, whose source is an
    // `anyhow::Error`; if the chain walk could not see through that, this branch
    // would be dead code that every direct-construction case above still passes.
    let wrapped_as_production_wraps_it = ToolFailure::from_runtime(
        GENERIC_RUNTIME_READ_FAILURE,
        crate::tally::runtime::with_read_evidence(
            anyhow::Error::new(TallyTransportError::RequestTimedOut),
            crate::tally::runtime::RuntimeReadEvidence::empty(),
        ),
    );
    assert_eq!(
        wrapped_as_production_wraps_it.code,
        "request_deadline_exceeded"
    );

    // A code that already NAMES the operation keeps it. Substituting there would
    // tell the caller why it failed while taking away what failed, which is a net
    // loss — `review_refuses_fresh_unreviewable_text_but_retains_dispatched_reconciliation`
    // caught exactly that on an earlier cut of this change.
    for operation in ["import_mode_probe_failed", "ledger_movement_read_failed"] {
        let failure = ToolFailure::from_runtime(
            operation,
            anyhow::Error::new(TallyTransportError::RequestTimedOut),
        );
        assert_eq!(
            failure.code, operation,
            "{operation} lost its operation name"
        );
    }

    // Scope guard the other way: this narrows ONE cause out of the catch-all, so
    // every other transport failure still reports the catch-all rather than this
    // change quietly re-labelling a dozen codes at once.
    for other in [
        TallyTransportError::ConnectionFailed,
        TallyTransportError::RequestFailed,
        TallyTransportError::ResponseTruncated,
        TallyTransportError::HttpStatus { status: 500 },
    ] {
        let failure = ToolFailure::from_runtime(GENERIC_RUNTIME_READ_FAILURE, other.into());
        assert_eq!(failure.code, GENERIC_RUNTIME_READ_FAILURE);
    }
}

#[test]
fn a_refusal_for_a_book_that_changed_during_the_read_says_to_run_it_again() {
    // Every code the change-during-read refusals use, as a code and as a cause (#1633). An arm
    // dropped from the match fails here by name; a new code has to be added to this list.
    for code in [
        "voucher_window_changed_during_read",
        "native_ledger_extent_changed",
        "party_ledger_extent_changed",
        "company_book_extent_changed",
        "company_features_extent_changed",
        "currency_extent_changed",
        "currency_to_master_extent_changed",
        "masters_extent_changed",
        "month_register_extent_changed",
        "stock_summary_extent_changed",
    ] {
        let step = refusal_remediation(code).unwrap_or_else(|| panic!("{code} has no next step"));
        assert!(
            step.contains("run the same request again once"),
            "{code}: {step}"
        );
        assert!(step.contains("books changed in Tally"), "{code}: {step}");
        // Through a shared operation code, the cause carries it.
        assert_eq!(
            remediation_for("native_outstandings_read_failed", Some(code)),
            Some(step),
            "{code}"
        );
    }
    // The connection's own code for each extent refusal it has today has the advice. The list is
    // written by hand: an extent refusal added later has to be added here.
    use crate::tally::connection::PairedReadValidationError as Paired;
    for refusal in [
        Paired::NativeLedgerExtent,
        Paired::PartyLedgerExtent,
        Paired::CompanyBookExtent,
        Paired::CompanyFeaturesExtent,
        Paired::CurrencyExtent,
        Paired::CurrencyToMasterExtent,
        Paired::MastersExtent,
        Paired::MonthRegisterExtent,
        Paired::StockSummaryExtent,
    ] {
        let code = refusal.safe_code();
        assert!(code.ends_with("_extent_changed"), "{code}");
        assert!(
            refusal_remediation(code).is_some(),
            "{code} has no next step"
        );
    }
    let snapshot = refusal_remediation("listing_snapshot_changed").expect("a next step");
    assert!(
        snapshot.contains("from the first page, without snapshot_id"),
        "{snapshot}"
    );
}

#[test]
fn a_read_refused_for_the_company_identity_names_that_cause_and_the_next_step() {
    use crate::tally::runtime::CompanyIdentityBracketError;
    use bridge_tally_protocol::outstandings_shared::OutstandingsError;

    let cases: [(anyhow::Error, &str, bool); 3] = [
        (
            CompanyIdentityBracketError::AbsentOrAmbiguous.into(),
            "company_identity_absent_or_ambiguous",
            true,
        ),
        (
            OutstandingsError::CompanyIdentityMismatch.into(),
            "company_identity_not_matched",
            true,
        ),
        // Named, but no next step: nothing measured says what a person should do about it.
        (
            CompanyIdentityBracketError::PresentationCollision.into(),
            "company_identity_presentation_collision",
            false,
        ),
    ];
    for (error, cause, has_next_step) in cases {
        // Wrapped as production wraps a read failure, so the chain walk is what is tested.
        let failure = ToolFailure::from_runtime(
            "ledger_movement_read_failed",
            crate::tally::runtime::with_read_evidence(
                error.context("reading the ledger movement"),
                crate::tally::runtime::RuntimeReadEvidence::empty(),
            ),
        );
        assert_eq!(failure.code, "ledger_movement_read_failed", "{cause}");
        assert_eq!(failure.cause, Some(cause));
        let step = remediation_for(&failure.code, failure.cause);
        assert_eq!(step.is_some(), has_next_step, "{cause}");
        if let Some(step) = step {
            assert!(
                step.contains("open the company in Tally"),
                "{cause}: {step}"
            );
            assert!(step.contains("list_companies"), "{cause}: {step}");
        }
    }

    // `company_identity_mismatch` is already the CODE verify_import and post_import answer with
    // when a saved batch's company no longer matches after Tally confirmed the company. Advice to
    // "repeat the request" would loop there, so it is not keyed on that code.
    assert_eq!(refusal_remediation("company_identity_mismatch"), None);

    // The invalid-identity outstandings error is a different fault and keeps no identity cause,
    // and so does a parse fault: only the two identity checks are named.
    for other in [
        OutstandingsError::InvalidCompanyIdentity,
        OutstandingsError::InvalidResponse("synthetic_parse_fault"),
        OutstandingsError::MasterWitnessAbsent,
    ] {
        let failure = ToolFailure::from_runtime("ledger_movement_read_failed", other.into());
        assert!(
            failure
                .cause
                .is_none_or(|cause| !cause.starts_with("company_identity")),
            "{:?}",
            failure.cause
        );
    }
}

/// A read for a company that is not among those open is refused as
/// `company_identity_not_found`, and the refusal says what to do about it.
#[test]
fn a_company_identity_not_found_names_the_next_step() {
    let step = remediation_for("company_identity_not_found", None).expect("a next step");
    assert!(step.contains("list_companies"), "{step}");
    assert!(step.contains("open it in Tally"), "{step}");
}

#[test]
fn ledger_master_fields_reject_unknown_schema_values() {
    assert_eq!(
        ledger_master_fields("complaince").map_err(ArgumentRefusal::code),
        Err("argument_invalid:fields".to_string())
    );
}

#[test]
fn ledger_movement_schema_exposes_offset_and_limit() {
    let definitions = tool_definitions(true, false);
    let movement = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "ledger_movement"))
        .expect("ledger movement tool definition");
    assert_eq!(
        movement["inputSchema"]["properties"]["offset"]["minimum"],
        0
    );
    assert_eq!(movement["inputSchema"]["properties"]["limit"]["minimum"], 1);
}

#[test]
fn mask_parties_walks_every_tool_sample_response_without_leaking_party_names() {
    let known_parties = [
        "Customer One",
        "Supplier Two",
        "PAN Holder",
        "Entry Ledger",
        "Mailing Firm",
        "Cost Centre One",
        "Cost Category One",
    ];
    let samples = [
        (
            "balance_sheet",
            json!({"result":{"profit_and_loss":{"ledger":{"name":party_name("Customer One")}}},"unclassified":[{"ledger":party_name("Supplier Two")}]}),
        ),
        (
            "build_import_xml",
            json!({"masters":[{"requested":party_name("Supplier Two"),"candidates":[party_name("Supplier Two")]}]}),
        ),
        ("egress_log", json!({"records":[]})),
        (
            "gst_by_counter_ledger",
            json!({"counter_ledgers":[{"ledger":party_name("Supplier Two"),"group":"Indirect Expenses"}]}),
        ),
        (
            "gst_uncertain_vouchers",
            json!({"items":[{"list":"uncertain","voucher_number":"BP/1","party":party_name("Customer One"),"amount":"1050.00","party_side":"debit"}]}),
        ),
        (
            "ledger_masters",
            json!({"items":[{"name":party_name("Customer One"),"compliance":mark_compliance_party_names(json!({"name_on_pan":"PAN Holder","bank_account_holder_name":"PAN Holder","bank_details":"PAN Holder","address":"Mailing Firm","mailing_details":{"observation":"entries","entries":[{"applicable_from":"20260401","mailing_name":"Mailing Firm","address_lines":["C/o Mailing Firm","1 Test Street"],"pin_code":"560001","state":"Karnataka","country":"India","other_content_skipped":false}]}}))}]}),
        ),
        (
            "ledger_movement",
            json!({"ledgers":[{"ledger":party_name("Entry Ledger")}]}),
        ),
        (
            "list_companies",
            json!({"companies":[{"name":"Bridge Books"}]}),
        ),
        (
            "masters",
            json!({"masters":[{"name":"Main Location","guid":"g-1","master_id":99,"alter_id":100,"parent":null}],"offset":0}),
        ),
        (
            "negative_ledgers",
            json!({"result":{"ledgers":[{"ledger":party_name("Customer One"),"side":"credit","amount":"10.00"}]}}),
        ),
        (
            "negative_stock",
            json!({"result":{"listed_items":[{"item":party_name("Stock Item One"),"quantity":{"state":"read","amount":"-3","unit":"Nos"},"rate":{"state":"present","value":"120.00"},"value":{"state":"present","value":"360.00"}}]}}),
        ),
        (
            "outstandings",
            json!({"top_parties":[{"party":party_name("Customer One")}],"open_bills":[{"party":party_name("Supplier Two")}],"unallocated":{"parties":[{"party":party_name("Supplier Two")}]}}),
        ),
        (
            "parse_bank_statement",
            json!({
                "cash_questions":[{"printed_as":party_name("Customer One")}],
                "counterparties":[{"party":party_name("Customer One"),"also_printed_as":[party_name("Supplier Two")],"ledger":party_name("Entry Ledger")}],
                "ledgers_to_validate":[party_name("Entry Ledger")],
            }),
        ),
        (
            "parse_bank_statement_csv",
            json!({
                "cash_questions":[{"printed_as":party_name("Customer One")}],
                "counterparties":[{"party":party_name("Customer One"),"also_printed_as":[party_name("Supplier Two")]}],
                "ledgers_to_validate":[party_name("Entry Ledger")],
            }),
        ),
        (
            "post_import",
            json!({"error":{"ledgers_changed":[party_name("Customer One"),party_name("Supplier Two")]}}),
        ),
        (
            "profit_and_loss",
            json!({"unclassified":[{"ledger":party_name("Entry Ledger")}]}),
        ),
        (
            "purchase_register",
            super::register::mark_register_row(
                json!({"party":"Customer One","tax_in_books":[{"ledger":"Customer One"}],"taxable_entries":[{"ledger":"Supplier Two"}],"party_entries":[{"ledger":"Customer One"}],"other_entries":[{"ledger":"Supplier Two"}]}),
            ),
        ),
        ("read_evidence", json!({"records":[]})),
        (
            "sales_register",
            super::register::mark_register_row(
                json!({"party":"Customer One","tax_in_books":[{"ledger":"Customer One"}],"taxable_entries":[{"ledger":"Supplier Two"}],"party_entries":[{"ledger":"Customer One"}],"other_entries":[{"ledger":"Supplier Two"}]}),
            ),
        ),
        (
            "stock_by_batch",
            json!({"result":{"items":[{"guid":"g-1","name":party_name("Customer One"),"state":"tied","lines":[{"godown":party_name("Supplier Two"),"batch":{"kind":"named","name":party_name("Customer One")},"quantity":{"amount":"5","unit":"Nos"}}],"godowns":[{"lines":[0],"quantity":{"amount":"5","unit":"Nos"},"source":"stock_query_lines_added"}]}]}}),
        ),
        (
            "stock_by_godown",
            json!({"result":{"godowns":[{"godown":party_name("Customer One"),"value":"5.00"}],"root_items":[{"item":party_name("Supplier Two"),"state":"tied","godowns":[{"godown":party_name("Customer One"),"value":"5.00"}]}]}}),
        ),
        (
            "stock_summary",
            json!({"items":[{"name":party_name("Customer One"),"guid":"g-1","parent":party_name("Supplier Two"),"base_unit":"Box","closing":{"value":"2500.00"}}],"offset":0}),
        ),
        ("tally_status", json!({"product":"TallyPrime"})),
        (
            "trial_balance",
            json!({"ledgers":[{"ledger":party_name("Entry Ledger")}]}),
        ),
        (
            "validate_masters",
            json!({"masters":[{"requested":party_name("Customer One"),"exact_live_spelling":party_name("Customer One"),"candidates":[party_name("Customer One")]}]}),
        ),
        ("verify_import", json!({"vouchers":[]})),
        (
            "voucher_presence",
            json!({"vouchers":[super::presence::mark_presence_party_names(json!({
                "party":{"party_state":"bound","catalog_name":"Customer One"},
                "presence":"present",
                "differences":[{"field":"party","proposed":"Customer One","observed":"Supplier Two"}],
            }))]}),
        ),
        ("voucher_schema", json!({"schema":{"type":"object"}})),
        (
            "vouchers",
            mark_voucher_party_names(
                json!({"party":"Customer One","party_ledger_name":"Customer One","amounts":[{"ledger":"Entry Ledger","cost_centre_allocations":[{"category":"Cost Category One","cost_centre":"Cost Centre One","amount":"-1.00"}]}]}),
            ),
        ),
    ];
    // Tools whose results carry no value marked as a party name, written out by
    // hand: a tool in neither this list nor the samples fails the check below by
    // name, so a new tool must either be given a sample or be listed here
    // deliberately. `acknowledge_post_review` writes one local record and its
    // module marks no party name; `local_data_report` returns only static
    // strings, counts, sizes and whole days; `cash_flow` returns only months,
    // amounts and counts of ledgers, and no ledger name; `company_features`
    // returns only three settings, a currency symbol and the company's own name;
    // `currencies` returns only Currency master names, mailing names, original
    // names and decimal places, and the company's own name;
    // `gst_status` returns only voucher numbers, dates, the voucher type's name
    // and ids, and no party or ledger name; `month_register` returns only
    // months, amounts and the report's name; `statement_tie_out` returns two
    // dates, three signed gaps and fixed sentences, and never a ledger name;
    // `voucher_read_cost` returns only a voucher mark, counts, seconds and
    // constant text, and the company's own name; the two master tools return
    // the batch id, the caller's own proposed ledger name inside the preview
    // (masked there under `mask_parties`), the company's own name and Bridge's
    // own states, and no name read from the book (a name that exists is
    // refused by code); the two stock item tools return the batch id, the
    // preview, which names the item, its sibling, the parent and the HSN
    // description read from the book (their own tests show those masked under
    // `mask_parties`), and Bridge's own states; `audit_test_run` returns only figure and finding ids,
    // numbers, the admitted test's fixed wording and the codes and counts of
    // failed book checks (its own test replays a book and looks for every
    // group, ledger and company name in the result).
    #[allow(unused_mut)] // only mutated when the `lab-writes` feature is compiled in
    let mut without_a_sample = vec![
        "acknowledge_post_review",
        "audit_test_run",
        "cash_flow",
        "company_features",
        "currencies",
        "gst_status",
        "local_data_report",
        "month_register",
        "post_ledger_creates",
        "post_stock_item",
        "prepare_ledger_creates",
        "prepare_stock_item",
        "statement_tie_out",
        "voucher_read_cost",
    ];
    // Read once: the catalogue keeps the lab tools only while BRIDGE_LAB_WRITES=1
    // is set as it is built, and another test changes that variable, so the
    // exemptions below must come from this same read (#1435).
    let registered = super::catalog::registered_tool_definitions(true, true)
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name").to_string())
        .collect::<BTreeSet<_>>();
    // The lab-only tools are compiled in with the `lab-writes` feature (#999), and registered
    // only while this read of the catalogue has them. `lab_read_inventory` is sampled: it marks a
    // unit's, godown's, stock group's and stock item's own name and a voucher's party with
    // `party_name`, which the tests in `agent_lab.rs` pin on the real parsers (the unit and stock
    // item names and the voucher's party). The sample is built in this test like the others, so it
    // tests the walk, not the tool.
    //
    // The names a stock item's `parent` and `base_unit`, a voucher entry's `stock_item` and `godown`
    // and a batch's `godown` carry are marked too (#999), so the sample uses party-like values for
    // them: a unit masked in `units` is masked as a `base_unit`, and the walk would see it if not.
    #[allow(unused_mut)] // only pushed to when the `lab-writes` feature is compiled in
    let mut lab_samples: Vec<(&str, Value)> = Vec::new();
    #[cfg(feature = "lab-writes")]
    if registered.contains("lab_read_inventory") {
        lab_samples.push((
            "lab_read_inventory",
            json!({
                "units": [{"name": party_name("Customer One"), "decimal_places": "3"}],
                "stock_items": [{
                    "name": party_name("Supplier Two"),
                    "parent": party_name("Customer One"),
                    "base_unit": party_name("Entry Ledger"),
                    "hsn_code": "2836",
                }],
                "vouchers": {
                    "items": [{
                        "party": party_name("Customer One"),
                        "inventory_entries": [{
                            "stock_item": party_name("Supplier Two"),
                            "godown": party_name("PAN Holder"),
                            "amount": "-8000.00",
                            "batch_allocations": [{"godown": party_name("Entry Ledger")}],
                        }],
                    }],
                    "offset": 0,
                },
            }),
        ));
    }
    // `lab_read_purchase_identity` returns no name beyond the company: a difference names the voucher's GUID and
    // the field, never its values (they stay in the exchange the lab keeps).
    #[cfg(feature = "lab-writes")]
    if registered.contains("lab_read_purchase_identity") {
        lab_samples.push((
            "lab_read_purchase_identity",
            json!({
                "agent": {"rows": 2, "response_chars": 120_000, "response_chars_per_row": 60_000, "window_honoured": true},
                "narrow": {"rows": 2, "response_chars": 16_000, "response_chars_per_row": 8_000, "window_honoured": true},
                "differences": {
                    "total": 1,
                    "listed": [{"guid": "synthetic-guid-00000001", "field": "party"}],
                    "listed_truncated": false,
                },
                "inconclusive": false,
            }),
        ));
    }
    // The two lab import tools stay without a sample, on purpose. Their results carry names as
    // plain strings that no marking reaches: the masters and vouchers the caller itself sent (as
    // `Kind:Name` strings and `ledger_line[<name>]`, a ledger's name among them) and names read
    // back from the target book. A sample would show a name that the walk cannot mask. The tools write only to a target admitted by `admit_lab_target`,
    // whose guard today is a deny list of other companies (#972); a client's ledger names could
    // appear unmasked only if that guard failed. Marking those names is a separate change.
    // `lab_voucher_key_probe` (#685) returns no name a walk could mark: identifiers, a date,
    // the voucher type's name and two flags, so it has no sample either.
    #[cfg(feature = "lab-writes")]
    without_a_sample.extend(
        [
            "lab_import_masters",
            "lab_import_vouchers",
            "lab_voucher_key_probe",
        ]
        .into_iter()
        .filter(|name| registered.contains(*name)),
    );
    let sampled = samples.iter().map(|(tool, _)| *tool).collect::<Vec<_>>();
    assert_eq!(
        sampled.len(),
        sampled.iter().collect::<BTreeSet<_>>().len(),
        "a tool has two samples: {sampled:?}"
    );
    // In name order, so two pull requests that add different tools add their
    // samples on different lines (#995).
    assert!(
        sampled.windows(2).all(|pair| pair[0] < pair[1]),
        "samples must be in tool-name order: {sampled:?}"
    );
    let covered = sampled
        .iter()
        .chain(&without_a_sample)
        .copied()
        .chain(lab_samples.iter().map(|(tool, _)| *tool))
        .collect::<Vec<_>>();
    assert_eq!(
        covered.len(),
        covered.iter().collect::<BTreeSet<_>>().len(),
        "a tool is both sampled and listed without a sample: {covered:?}"
    );
    let covered = covered
        .iter()
        .map(|tool| tool.to_string())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        registered.difference(&covered).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "a registered tool has no sample and is not listed as needing none"
    );
    assert_eq!(
        covered.difference(&registered).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "a sample or exemption names a tool that is not registered"
    );
    for (tool, sample) in samples.into_iter().chain(lab_samples) {
        let redacted = redact_value(sample, Redaction::MaskParties);
        assert_no_known_party_name(&redacted, &known_parties, tool);
    }
}

fn assert_no_known_party_name(value: &Value, known_parties: &[&str], tool: &str) {
    match value {
        Value::String(text) => assert!(
            known_parties.iter().all(|party| !text.contains(party)),
            "{tool} leaked a party name: {text}"
        ),
        Value::Array(values) => {
            for value in values {
                assert_no_known_party_name(value, known_parties, tool);
            }
        }
        Value::Object(values) => {
            assert!(
                !values.contains_key(PARTY_NAME_MARKER),
                "{tool} returned an unmaterialized PartyName marker"
            );
            for value in values.values() {
                assert_no_known_party_name(value, known_parties, tool);
            }
        }
        _ => {}
    }
}

#[test]
fn redaction_setting_defaults_only_when_unset_and_rejects_unknown_values() {
    assert_eq!(Redaction::from_setting(None), Ok(Redaction::None));
    assert_eq!(Redaction::parse("none"), Ok(Redaction::None));
    assert_eq!(Redaction::parse("mask_parties"), Ok(Redaction::MaskParties));
    assert_eq!(
        Redaction::parse("drop_narration"),
        Ok(Redaction::DropNarration)
    );
    assert_eq!(
        Redaction::parse("mask_everything"),
        Err(AgentSettingCode::RedactionSettingInvalid)
    );
}

#[tokio::test]
async fn malformed_tool_name_is_in_band_and_the_same_session_serves_the_next_request() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let (mut client, server_io) = tokio::io::duplex(4_096);
    let (server_read, mut server_write) = tokio::io::split(server_io);
    let serve = tokio::spawn(async move {
        serve_stdio(server, BufReader::new(server_read), &mut server_write).await
    });
    client.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n").await.expect("initialize");
    client
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\",\"params\":{}}\n",
        )
        .await
        .expect("write requests");
    client.shutdown().await.expect("close request stream");
    let mut output = String::new();
    client
        .read_to_string(&mut output)
        .await
        .expect("read responses");
    let output = output
        .split_once('\n')
        .expect("initialize response")
        .1
        .to_string();
    serve
        .await
        .expect("server task")
        .expect("session remains healthy");
    let responses = output
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("JSON-RPC response"))
        .collect::<Vec<_>>();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0]["error"]["code"], -32602);
    assert_eq!(responses[0]["error"]["message"], "tool_name_required");
    assert_eq!(responses[1]["id"], 2);
    assert_eq!(responses[1]["result"], json!({}));
}

#[tokio::test]
async fn egress_receipt_uses_the_final_jsonrpc_replacement_when_only_the_envelope_exceeds_cap() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let base_settings = Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    };
    let unframed = Server::new(base_settings.clone())
        .call_tool("voucher_schema", json!({}))
        .await;
    // The reply carries the call's own duration twice (once structured, once
    // as the content text), so a second call that takes up to four more
    // digits (9 ms against 10 s) is that many bytes longer than the first. The
    // cap must absorb that swing and still sit below what the JSON-RPC
    // envelope adds, or the tool's own cap fires before any framing and the
    // reply is an `isError` result with no `error` member.
    let unframed_text = unframed.to_string();
    assert_eq!(
        unframed_text.matches("duration_ms").count(),
        2,
        "the duration must appear exactly twice, or the margin below is wrong"
    );
    let duration_digit_margin = 2 * 4;
    let envelope_overhead = json!({"jsonrpc": "2.0", "id": 1, "result": unframed})
        .to_string()
        .len()
        + 1
        - unframed_text.len();
    assert!(
        duration_digit_margin < envelope_overhead,
        "the margin ({duration_digit_margin}) must stay below the envelope overhead ({envelope_overhead})"
    );
    let server = Server::new(Settings {
        max_bytes: unframed_text.len() + duration_digit_margin,
        ..base_settings
    });
    let (mut client, server_io) = tokio::io::duplex(16_384);
    let (server_read, mut server_write) = tokio::io::split(server_io);
    let serve = tokio::spawn(async move {
        serve_stdio(server, BufReader::new(server_read), &mut server_write).await
    });
    client.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n").await.expect("initialize");
    client
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"voucher_schema\",\"arguments\":{}}}\n",
        )
        .await
        .expect("write tool request");
    client.shutdown().await.expect("close request stream");
    let mut output = String::new();
    client
        .read_to_string(&mut output)
        .await
        .expect("read response");
    let output = output
        .split_once('\n')
        .expect("initialize response")
        .1
        .to_string();
    serve
        .await
        .expect("server task")
        .expect("session remains healthy");

    let response: Value = serde_json::from_str(output.trim_end()).expect("JSON-RPC response");
    assert_eq!(response["error"]["message"], "agent_response_too_large");
    let receipt_line =
        fs::read_to_string(directory.path().join("agent-egress.jsonl")).expect("egress receipt");
    let receipt: Value =
        serde_json::from_str(receipt_line.lines().next().unwrap()).expect("receipt JSON");
    assert_eq!(receipt["bytes_prepared"], output.len());
    assert_eq!(receipt["response_sha256"], sha256_hex(output.as_bytes()));
    assert_eq!(receipt["rows_prepared"], 0);
    assert_eq!(receipt["fields_prepared"], json!([]));
    assert_eq!(receipt["truncated"], false);
}

#[tokio::test]
async fn tools_call_notifications_are_refused_and_receipted_without_dispatch() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let (mut client, server_io) = tokio::io::duplex(4_096);
    let (server_read, mut server_write) = tokio::io::split(server_io);
    let serve = tokio::spawn(async move {
        serve_stdio(server, BufReader::new(server_read), &mut server_write).await
    });
    client
        .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"tools/call\",\"params\":{\"name\":\"list_companies\",\"arguments\":{}}}\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{}}\n")
        .await
        .expect("write notification and ping");
    client.shutdown().await.expect("close request stream");
    let mut output = String::new();
    client
        .read_to_string(&mut output)
        .await
        .expect("read response");
    serve
        .await
        .expect("server task")
        .expect("session remains healthy");
    assert_eq!(
        serde_json::from_str::<Value>(output.trim_end()).expect("ping response")["id"],
        1
    );
    let receipt = fs::read_to_string(directory.path().join("agent-egress.jsonl"))
        .expect("notification refusal receipt");
    assert!(receipt.contains("list_companies"));
    assert_eq!(receipt.lines().count(), 1);
}

#[tokio::test]
async fn pagination_rejects_present_invalid_values_in_helpers_and_row_tools() {
    assert_eq!(arg_usize(&json!({}), "limit", 20), Ok(20));
    for value in [json!(-1), json!(1.5), json!("10")] {
        assert_eq!(
            arg_usize(&json!({"limit": value}), "limit", 20),
            Err(AgentToolCode::PaginationInvalid)
        );
    }
    for key in ["limit", "top"] {
        let mut args = json!({});
        args[key] = json!(0);
        assert_eq!(
            arg_positive_usize(&args, key, 20),
            Err(AgentToolCode::PaginationInvalid)
        );
    }

    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server.call_tool("egress_log", json!({"limit": "10"})).await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        "pagination_invalid"
    );
}

#[test]
fn optional_filters_reject_non_string_values_before_widening_a_read() {
    assert_eq!(
        optional_string(&json!({"ledger": 42}), "ledger").map_err(ArgumentRefusal::code),
        Err("argument_invalid:ledger".to_string())
    );
    assert_eq!(
        optional_string(&json!({"voucher_type": []}), "voucher_type")
            .map_err(ArgumentRefusal::code),
        Err("argument_invalid:voucher_type".to_string())
    );
    assert_eq!(optional_string(&json!({}), "ledger"), Ok(None));
}

#[test]
fn configured_agent_limits_reject_malformed_or_out_of_range_values() {
    for value in ["not-a-number", "0", "10001"] {
        assert_eq!(
            parse_bounded_limit("BRIDGE_AGENT_MAX_ROWS", value, 1, 10_000),
            Err("limit_setting_invalid:BRIDGE_AGENT_MAX_ROWS".to_string())
        );
    }
    assert_eq!(
        parse_bounded_limit("BRIDGE_AGENT_MAX_BYTES", "256", 256, 5_000_000),
        Ok(256)
    );
}

#[test]
fn concurrent_egress_appends_leave_two_parseable_json_lines() {
    let directory = tempfile::tempdir().expect("temporary egress directory");
    let path = directory.path().join("agent-egress.jsonl");
    let first = path.clone();
    let second = path.clone();
    let first = std::thread::spawn(move || append_egress_line(&first, r#"{"tool":"one"}"#));
    let second = std::thread::spawn(move || append_egress_line(&second, r#"{"tool":"two"}"#));
    first.join().expect("first writer").expect("first append");
    second
        .join()
        .expect("second writer")
        .expect("second append");
    let lines = fs::read_to_string(path)
        .expect("egress file")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).expect("parseable receipt"))
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().any(|line| line["tool"] == "one"));
    assert!(lines.iter().any(|line| line["tool"] == "two"));
}

#[test]
fn egress_tail_waits_for_an_exclusive_append_lock() {
    let directory = tempfile::tempdir().expect("temporary egress directory");
    let path = directory.path().join("agent-egress.jsonl");
    let mut writer = OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(&path)
        .expect("writer");
    writer.lock().expect("writer lock");
    writer
        .write_all(b"{\"tool\":\"complete\"}\n")
        .expect("complete row");
    let reader_path = path.clone();
    let reader = std::thread::spawn(move || read_egress_tail(&reader_path, 1));
    std::thread::sleep(std::time::Duration::from_millis(1000));
    assert!(
        !reader.is_finished(),
        "tail read must wait for the writer lock"
    );
    writer.unlock().expect("writer unlock");
    assert_eq!(
        reader.join().expect("reader").expect("tail").records,
        vec!["{\"tool\":\"complete\"}"]
    );
}

#[test]
fn voucher_parser_keeps_pipe_characters_inside_structured_ledger_names() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><GUID>voucher-1</GUID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><ALLLEDGERENTRIES.LIST><LEDGERNAME>A|B</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-10</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let rows = parse_agent_rows(xml, "voucher").expect("voucher rows");
    assert_eq!(rows[0]["amounts"][0]["ledger"], "A|B");
    assert_eq!(rows[0]["amounts"][0]["amount"], "-10");
}

#[test]
fn voucher_and_changed_parsers_reject_incomplete_ledger_entries() {
    for entry in [
        "<AMOUNT>-10</AMOUNT><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>",
        "<LEDGERNAME>Expense</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>",
        "<LEDGERNAME>Expense</LEDGERNAME><AMOUNT>-10</AMOUNT>",
    ] {
        let xml = format!(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>voucher-guid</GUID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ALLLEDGERENTRIES.LIST>{entry}</ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
        );
        assert_eq!(
            parse_agent_rows(&xml, "voucher"),
            Err(ReadCode::ReadProtocolInvalid.into())
        );
        assert_eq!(
            parse_agent_changed_rows(&xml, "voucher"),
            Err(ReadCode::ReadProtocolInvalid.into())
        );
    }
}

#[test]
fn voucher_parsers_decode_entities_in_vouchers_and_change_feeds() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>voucher-guid</GUID><VOUCHERNUMBER>R&amp;D</VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ALLLEDGERENTRIES.LIST><LEDGERNAME>R&amp;D</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-10</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let vouchers = parse_agent_rows(xml, "voucher").expect("voucher rows");
    assert_eq!(vouchers[0]["voucher_number"], "R&D");
    assert_eq!(vouchers[0]["amounts"][0]["ledger"], "R&D");
    let changed = parse_agent_changed_rows(xml, "voucher").expect("changed voucher rows");
    assert_eq!(changed[0]["voucher_number"], "R&D");
    assert_eq!(changed[0]["amounts"][0]["ledger"], "R&D");
}

#[test]
fn voucher_parsers_preserve_entity_adjacent_whitespace() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>voucher-guid</GUID><VOUCHERNUMBER> before&amp;after </VOUCHERNUMBER><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ALLLEDGERENTRIES.LIST><LEDGERNAME> Input&amp;CGST </LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-10</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let vouchers = parse_agent_rows(xml, "voucher").expect("voucher rows");
    assert_eq!(vouchers[0]["voucher_number"], " before&after ");
    assert_eq!(vouchers[0]["amounts"][0]["ledger"], " Input&CGST ");
    let changed = parse_agent_changed_rows(xml, "voucher").expect("changed voucher rows");
    assert_eq!(changed[0]["voucher_number"], " before&after ");
    assert_eq!(changed[0]["amounts"][0]["ledger"], " Input&CGST ");
}

#[test]
fn voucher_ledger_filter_drops_mixed_response_rows_that_do_not_match_live_spelling() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><GUID>voucher-keep</GUID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><VOUCHERNUMBER>keep</VOUCHERNUMBER><ALLLEDGERENTRIES.LIST><LEDGERNAME>R and D</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-10</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER><VOUCHER><GUID>voucher-drop</GUID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><VOUCHERNUMBER>drop</VOUCHERNUMBER><ALLLEDGERENTRIES.LIST><LEDGERNAME>Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>10</AMOUNT></ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let rows = parse_agent_rows(xml, "voucher").expect("mixed voucher rows");
    let rows = filter_voucher_rows_for_ledger(rows, "R and D");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["voucher_number"], "keep");
}

#[test]
fn resolved_ledger_filter_keeps_only_the_exact_live_spelling() {
    let resolved = resolve_ledger_name(["AB", "A-B"].into_iter(), "AB")
        .expect("exact requested ledger resolves");
    let rows = filter_voucher_rows_for_ledger(
        vec![
            json!({"voucher_number":"exact","amounts":[{"ledger":"AB"}]}),
            json!({"voucher_number":"near","amounts":[{"ledger":"A-B"}]}),
        ],
        resolved.name(),
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["voucher_number"], "exact");
}

#[test]
fn voucher_window_is_validated_before_the_ledger_selector() {
    let rows = vec![
        json!({"date":"20260901","amounts":[{"ledger":"AB"}]}),
        json!({"date":"20260915","amounts":[{"ledger":"A-B"}]}),
    ];
    assert_eq!(
        validate_then_filter_voucher_rows(rows, "20260901", "20260902", Some("AB")),
        Err(ReadCode::WindowNotHonoured)
    );
}

#[test]
fn client_side_ledger_filter_accepts_unquoted_tdl_ledger_names() {
    for ledger in ["Input CGST 9%", "=BVL Zeta Formula", "खर्चा"] {
        let resolved = resolve_ledger_name([ledger].into_iter(), ledger)
            .expect("live ledger spelling resolves");
        let request = render_agent_vouchers(
            &ValidatedCompanyName::new("BRIDGE SYNTHETIC BOOK").unwrap(),
            &tally_date("20260901"),
            &tally_date("20260902"),
            None,
        );
        assert!(!request.contains(ledger), "ledger must not enter TDL");
        let rows = filter_voucher_rows_for_ledger(
            vec![json!({"amounts":[{"ledger": ledger}]})],
            resolved.name(),
        );
        assert_eq!(rows.len(), 1, "ledger remains selected after parsing");
    }
}

#[test]
fn changed_voucher_rows_require_typed_accounting_state() {
    let complete = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>voucher-guid</GUID><ALTERID>3</ALTERID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>Yes</ISOPTIONAL></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let rows = parse_agent_changed_rows(complete, "voucher").expect("changed voucher rows");
    assert_eq!(rows[0]["cancelled"], false);
    assert_eq!(rows[0]["optional"], true);

    let absent = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><GUID>voucher-guid</GUID><ALTERID>3</ALTERID><ISCANCELLED>No</ISCANCELLED></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    assert_eq!(
        parse_agent_changed_rows(absent, "voucher"),
        Err(VoucherReadCode::AccountingStateNotObserved.into())
    );
}

#[test]
fn changed_voucher_rows_require_a_stable_identity() {
    let missing = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><ALTERID>3</ALTERID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    assert_eq!(
        parse_agent_changed_rows(missing, "voucher"),
        Err(VoucherReadCode::CompanyIdentityInvalid.into())
    );

    let master_id = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><DATE>20260901</DATE><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME><MASTERID>3</MASTERID><ALTERID>3</ALTERID><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    assert_eq!(
        parse_agent_changed_rows(master_id, "voucher"),
        Err(VoucherReadCode::CompanyIdentityInvalid.into())
    );
}

#[test]
fn changed_voucher_rows_require_date_and_voucher_type() {
    for missing in [
        "<VOUCHERTYPENAME>Payment</VOUCHERTYPENAME>",
        "<DATE>20260901</DATE>",
    ] {
        let xml = format!(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><VOUCHER><GUID>voucher-guid</GUID>{missing}<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
        );
        assert_eq!(
            parse_agent_changed_rows(&xml, "voucher"),
            Err(VoucherReadCode::ChangeRowCoreFieldInvalid.into())
        );
    }
}

#[tokio::test]
async fn stored_evidence_records_have_individual_timestamps_and_durations() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    server.call_tool("voucher_schema", json!({})).await;
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    server.call_tool("voucher_schema", json!({})).await;
    let store = server.evidence.lock().expect("evidence records");
    let records = &store.records;
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.duration_ms.is_some()));
    assert_ne!(records[0].read_at, records[1].read_at);
}

#[test]
fn status_endpoint_uses_the_transport_canonical_loopback_origin() {
    for (host, expected) in [
        ("127.0.0.1", "http://127.0.0.1:9000"),
        ("::1", "http://[::1]:9000"),
    ] {
        assert_eq!(
            endpoint_origin(&TallyEndpointConfig {
                host: host.to_string(),
                port: 9000,
            }),
            Ok(expected.to_string())
        );
    }
}

#[test]
fn egress_log_tail_reads_only_the_last_bounded_chunks() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let path = directory.path().join("agent-egress.jsonl");
    let mut body = String::new();
    for index in 0..12_000 {
        body.push_str(&format!(
            "{{\"index\":{index},\"padding\":\"xxxxxxxxxxxxxxxxxxxxxxxx\"}}\n"
        ));
    }
    assert!(body.len() > EGRESS_TAIL_CHUNK_BYTES);
    fs::write(&path, body).expect("large egress fixture");
    let tail = read_egress_tail(&path, 2).expect("bounded tail");
    assert_eq!(tail.records.len(), 2);
    assert!(tail.records[0].contains("11999"));
    assert!(tail.records[1].contains("11998"));
    assert!(tail.truncated);
}

/// #1076, decision A: an exact spelling resolves, and so does the one ledger
/// that differs from the request only in ASCII case and ASCII spaces. Nothing
/// looser resolves: an underscore, a hyphen or a dropped symbol asks the user.
#[test]
fn a_ledger_resolves_only_on_its_spelling_or_ascii_case_and_spaces() {
    let names = ["Bank Charges", "Sales-Ledger"];
    assert_eq!(
        resolve_ledger_name(names.into_iter(), "  bank   CHARGES "),
        Ok(LedgerMatch::CaseOrSpacing {
            name: "Bank Charges".to_string()
        })
    );
    for looser in [
        "bank_charges",
        "BankCharges",
        "Sales Ledger",
        "missing ledger",
    ] {
        assert_eq!(
            resolve_ledger_name(names.into_iter(), looser),
            Err(LedgerRefusal::NotFound),
            "{looser}"
        );
    }
    // `a_b` reached both `A-B` and `AB` under the old key; neither is its
    // spelling, so nothing resolves, and an exact `AB` reaches only `AB`.
    let near = ["A-B", "AB"];
    assert_eq!(
        resolve_ledger_name(near.into_iter(), "a_b"),
        Err(LedgerRefusal::NotFound)
    );
    assert_eq!(
        resolve_ledger_name(near.into_iter(), "AB"),
        Ok(LedgerMatch::Exact {
            name: "AB".to_string(),
            similar: Vec::new()
        })
    );
}

/// An upgrade stores no value for the new posting key, so a host may pass the
/// manifest's placeholder unresolved, or an empty string: both read as off, and
/// the server keeps every read. A typo still fails loud.
#[test]
fn the_posting_setting_reads_an_absent_empty_or_unresolved_value_as_off() {
    assert_eq!(posting_setting(None), Ok(false));
    assert_eq!(posting_setting(Some("")), Ok(false));
    assert_eq!(posting_setting(Some(POSTING_PLACEHOLDER)), Ok(false));
    for on in ["1", "true"] {
        assert_eq!(posting_setting(Some(on)), Ok(true), "{on}");
    }
    for off in ["0", "false"] {
        assert_eq!(posting_setting(Some(off)), Ok(false), "{off}");
    }
    for bad in [
        "probe",
        "TRUE",
        "yes",
        " true",
        " ",
        // Another key's placeholder, the released posting key's included, is not this key's.
        "${user_config.accept_terms_2026_10_1}",
        "${user_config.enable_writes}",
        "${user_config.enable_posting_2026_10} ",
        "${user_config.enable_posting_2026_10",
    ] {
        assert_eq!(
            posting_setting(Some(bad)),
            Err(AgentSettingCode::BooleanSettingInvalid),
            "{bad:?} must still fail at settings admission"
        );
    }
}

/// The tax-audit setting: absent, empty or the unresolved placeholder is off, a plain boolean is
/// read, anything else fails loud; and the manifest maps exactly this key, off by default.
#[test]
fn the_tax_audit_setting_is_off_unless_turned_on_and_is_the_manifests_own() {
    let read = |value: Option<&str>| {
        audit_from_env(|name| {
            assert_eq!(name, AUDIT_SETTING_VARIABLE);
            value.map(std::ffi::OsString::from)
        })
    };
    assert_eq!(read(None), Ok(false));
    assert_eq!(read(Some("")), Ok(false));
    assert_eq!(read(Some(AUDIT_PLACEHOLDER)), Ok(false));
    assert_eq!(read(Some("false")), Ok(false));
    assert_eq!(read(Some("true")), Ok(true));
    assert_eq!(read(Some("1")), Ok(true));
    assert_eq!(
        read(Some("yes")),
        Err(AgentSettingCode::BooleanSettingInvalid)
    );
    let manifest: Value =
        serde_json::from_str(include_str!("../../packaging/mcpb/manifest.json")).unwrap();
    assert_eq!(
        manifest["server"]["mcp_config"]["env"][AUDIT_SETTING_VARIABLE].as_str(),
        Some(AUDIT_PLACEHOLDER)
    );
    assert_eq!(
        AUDIT_PLACEHOLDER,
        format!("${{user_config.{AUDIT_SETTING_KEY}}}")
    );
    let setting = &manifest["user_config"][AUDIT_SETTING_KEY];
    assert_eq!(setting["type"], "boolean");
    assert_eq!(setting["default"], false);
}

/// The placeholder the server tolerates is the one the manifest passes for the
/// posting setting, so the two cannot drift, and the released key is gone.
#[test]
fn the_tolerated_posting_placeholder_is_the_manifests_own_mapping() {
    let manifest: Value =
        serde_json::from_str(include_str!("../../packaging/mcpb/manifest.json")).unwrap();
    let mapped = &manifest["server"]["mcp_config"]["env"]["BRIDGE_AGENT_ENABLE_WRITES"];
    assert_eq!(
        mapped.as_str(),
        Some(format!("${{user_config.{POSTING_SETTING_KEY}}}").as_str())
    );
    assert_eq!(mapped.as_str(), Some(POSTING_PLACEHOLDER));
    assert!(manifest["user_config"][POSTING_SETTING_KEY].is_object());
    assert!(manifest["user_config"].get("enable_writes").is_none());
}

/// One setting governs every post (#1090). The retired batch setting counts only
/// while posting is on, and then it refuses `post_import` rather than posting.
#[test]
fn posting_follows_its_setting_and_the_retired_batch_setting_only_refuses() {
    assert_eq!(Posting::from_settings(false, false), Posting::Off);
    assert_eq!(Posting::from_settings(false, true), Posting::Off);
    assert_eq!(Posting::from_settings(true, false), Posting::On);
    assert_eq!(
        Posting::from_settings(true, true),
        Posting::RetiredSettingPresent
    );
    assert!(Posting::RetiredSettingPresent.enabled());
    assert!(!Posting::Off.enabled());
}

/// `Settings::from_env` reads posting through `posting_from_env`: the posting
/// key by its tolerant reader, and the retired batch setting by presence alone.
#[test]
fn posting_is_read_from_its_variable_and_the_retired_one_by_presence() {
    let read = |pairs: &[(&str, &str)]| {
        let pairs: std::collections::HashMap<String, std::ffi::OsString> = pairs
            .iter()
            .map(|(name, value)| (name.to_string(), (*value).into()))
            .collect();
        posting_from_env(|name| pairs.get(name).cloned())
    };
    const WRITES: &str = "BRIDGE_AGENT_ENABLE_WRITES";
    const RETIRED: &str = "BRIDGE_AGENT_ENABLE_BATCH_POST";
    assert_eq!(read(&[]), Ok(Posting::Off));
    assert_eq!(read(&[(WRITES, "true")]), Ok(Posting::On));
    assert_eq!(read(&[(WRITES, POSTING_PLACEHOLDER)]), Ok(Posting::Off));
    for retired in ["", "false", "true", "probe"] {
        assert_eq!(
            read(&[(WRITES, "true"), (RETIRED, retired)]),
            Ok(Posting::RetiredSettingPresent),
            "{retired:?}"
        );
        assert_eq!(
            read(&[(WRITES, "false"), (RETIRED, retired)]),
            Ok(Posting::Off),
            "{retired:?}"
        );
    }
    assert_eq!(
        read(&[(WRITES, "yes")]),
        Err(AgentSettingCode::BooleanSettingInvalid)
    );
    // The released extension key's placeholder is not the posting key's.
    assert_eq!(
        read(&[(WRITES, "${user_config.enable_writes}")]),
        Err(AgentSettingCode::BooleanSettingInvalid)
    );
}

/// Only the posting key tolerates a placeholder or an empty value: every other
/// boolean setting still refuses both.
#[test]
fn other_boolean_settings_still_refuse_an_unresolved_placeholder() {
    for refused in [POSTING_PLACEHOLDER, "", "yes"] {
        assert_eq!(
            boolean_setting(Some(refused)),
            Err(AgentSettingCode::BooleanSettingInvalid),
            "{refused:?}"
        );
    }
    assert_eq!(boolean_setting(None), Ok(false));
    assert_eq!(boolean_setting(Some("true")), Ok(true));
    assert_eq!(boolean_setting(Some("0")), Ok(false));
}

#[test]
fn tally_port_defaults_only_when_the_environment_value_is_absent() {
    assert_eq!(tally_port(None), Ok(9000));
    assert_eq!(tally_port(Some("9001".to_string())), Ok(9001));
    for port in [1, u16::MAX] {
        assert_eq!(tally_port(Some(port.to_string())), Ok(port));
    }
    for value in ["0", "65536", "-1", "", "not-a-port"] {
        assert_eq!(
            tally_port(Some(value.to_string())),
            Err(AgentSettingCode::PortSettingInvalid),
            "{value} must fail at settings admission"
        );
    }
}

#[test]
fn only_change_feed_responses_may_trim_cursor_rows() {
    for (tool, key) in [
        ("verify_import", "vouchers"),
        ("validate_masters", "masters"),
    ] {
        let response = json!({"result": {key: [{"value": "x".repeat(512)}]}});
        assert_eq!(
            enforce_response_byte_cap(response, 128),
            Err(AgentResponseCode::TooLarge),
            "{tool} must not have rows trimmed without a change-feed cursor"
        );
    }
}

#[test]
fn ledger_movement_evidence_changes_when_a_voucher_response_changes() {
    let evidence = |response| Evidence {
        request_sha256: "request".into(),
        response_sha256: sha256_hex(response),
        bytes: response.len(),
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    };
    let baseline = combine_evidence(evidence(b"ledger"), evidence(b"voucher-one"));
    let changed = combine_evidence(evidence(b"ledger"), evidence(b"voucher-two"));
    assert_ne!(baseline.response_sha256, changed.response_sha256);
}

#[test]
fn ledger_masters_evidence_changes_when_a_ledger_response_changes() {
    let identity = Evidence {
        request_sha256: "company-request".into(),
        response_sha256: "company-response".into(),
        bytes: 10,
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    };
    let read = |response| {
        evidence_from_runtime_read(RuntimeReadEvidence::paired(
            "ledger-request",
            sha256_hex(response),
            response.len(),
        ))
    };
    let baseline = combine_evidence(identity.clone(), read(b"ledger-one"));
    let changed = combine_evidence(identity, read(b"ledger-two"));

    assert_ne!(baseline.response_sha256, changed.response_sha256);
    assert!(changed.bytes > 10, "the ledger read bytes are retained");
}

#[test]
fn ledger_movement_rejects_a_window_before_the_observed_books_from() {
    assert_eq!(
        ensure_movement_window_within_books(&day("20260331"), &day("20260401")),
        Err(AgentToolCode::WindowPrecedesBooksFrom)
    );
    assert_eq!(
        ensure_movement_window_within_books(&day("20260401"), &day("20260401")),
        Ok(())
    );
}

#[test]
fn ledger_movement_opening_export_is_pinned_to_admitted_books_from() {
    use bridge_tally_protocol::native_outstandings::{
        render_native_ledger_export_request, NativeLedgerExportPeriod,
        NativeLedgerExportPeriodError,
    };
    use bridge_tally_protocol::outstandings_shared::DateBoundaryProfile;

    let books_from = bridge_tally_core::TallyDate::parse("20260401").expect("BooksFrom");
    let last_voucher = bridge_tally_core::TallyDate::parse("20260915").expect("last voucher");
    let matching = NativeLedgerExportPeriod::new(
        DateBoundaryProfile::EducationRestricted,
        books_from,
        last_voucher.clone(),
    )
    .expect("an admitted BOOKSFROM period");
    let request =
        render_native_ledger_export_request(&ValidatedCompanyName::new("Book").unwrap(), &matching);
    assert!(request.contains("<SVFROMDATE TYPE=\"Date\">20260401</SVFROMDATE>"));

    assert_eq!(
        NativeLedgerExportPeriod::new(
            DateBoundaryProfile::EducationRestricted,
            bridge_tally_core::TallyDate::parse("20260415").expect("mismatched date"),
            last_voucher,
        ),
        Err(NativeLedgerExportPeriodError::UnsupportedBoundary),
        "an unsupported opening boundary is rejected before Tally can substitute its display period",
    );
}

#[test]
fn ledger_movement_marks_an_unobserved_post_books_opening_partial() {
    let (row, partial) = ledger_movement_row(
        LedgerMovementRow {
            name: "Customer A".to_string(),
            parent: Some("Sundry Debtors".to_string()),
            opening: None,
            debit: "10".to_string(),
            credit: "0".to_string(),
            vouchers_touching: 1,
        },
        Redaction::None,
    )
    .expect("partial movement row");
    assert!(partial);
    assert_eq!(row["opening"], Value::Null);
    assert_eq!(row["closing"], Value::Null);
    assert_eq!(row["state"], "partial");
    assert_eq!(row["reason"], "opening_balance_not_observed");
}

#[test]
fn outstandings_top_ranking_uses_all_open_bills_not_the_report_cap() {
    let bills = (1..=12)
        .map(|index| OpenBillRow {
            party: format!("Party {index:02}"),
            reference: format!("REF-{index}"),
            bill_date: "20260901".to_string(),
            due_date: "20260901".to_string(),
            amount: bridge_tally_core::ExactDecimal::parse(index.to_string())
                .expect("synthetic amount"),
            age_days: Some(index),
            kind: ExposureDirection::Receivable,
        })
        .collect::<Vec<_>>();
    let ranked = ranked_parties_from_exposure(&bills, &[], 12).expect("ranked parties");
    assert_eq!(ranked.len(), 12);
    let ranked = redact_value(json!({"parties": ranked}), Redaction::None);
    assert_eq!(ranked["parties"][0]["party"], "Party 12");
    assert_eq!(ranked["parties"][11]["party"], "Party 01");
}

#[test]
fn outstandings_top_ranking_includes_wholly_unallocated_parties() {
    let bills = vec![OpenBillRow {
        party: "Billed Party".to_string(),
        reference: "B-1".to_string(),
        bill_date: "20260901".to_string(),
        due_date: "20260901".to_string(),
        amount: bridge_tally_core::ExactDecimal::parse("40".to_string()).expect("synthetic amount"),
        age_days: Some(1),
        kind: ExposureDirection::Receivable,
    }];
    let unallocated = vec![UnallocatedParty {
        party: "Unallocated Party".to_string(),
        amount: bridge_tally_core::ExactDecimal::parse("100".to_string())
            .expect("synthetic amount"),
        direction: ExposureDirection::Receivable,
        opening_balance: None,
        composition: None,
    }];

    let ranked = redact_value(
        json!({"parties": ranked_parties_from_exposure(&bills, &unallocated, 2).expect("ranking")}),
        Redaction::None,
    );
    assert_eq!(ranked["parties"][0]["party"], "Unallocated Party");
    assert_eq!(ranked["parties"][0]["gross_billed"], "0");
    assert_eq!(ranked["parties"][0]["unallocated_receivable"], "100");
    assert_eq!(ranked["parties"][0]["gross_exposure"], "100");
}

#[test]
fn payable_outstandings_views_exclude_mixed_receivable_rows() {
    let bill = |party: &str, amount: &str, age_days, kind| OpenBillRow {
        party: party.to_string(),
        reference: format!("{party}-REF"),
        bill_date: "20260901".to_string(),
        due_date: "20260901".to_string(),
        amount: bridge_tally_core::ExactDecimal::parse(amount.to_string())
            .expect("synthetic amount"),
        age_days: Some(age_days),
        kind,
    };
    let mixed_bills = vec![
        bill("Customer A", "100", 12, ExposureDirection::Receivable),
        bill("Supplier B", "200", 45, ExposureDirection::Payable),
    ];
    let payable_bills = mixed_bills
        .into_iter()
        .filter(|bill| direction_matches(bill.kind, "payable"))
        .collect::<Vec<_>>();
    assert_eq!(payable_bills.len(), 1);
    assert_eq!(payable_bills[0].party, "Supplier B");
    assert_eq!(
        outstanding_totals_from_open_bills(&payable_bills).expect("payable totals"),
        json!({"scope":"open_bills_only", "receivable":"0", "payable":"200", "gross_billed":"200"})
    );
    assert_eq!(
        ageing_buckets_from_open_bills(&payable_bills).expect("payable ageing"),
        json!({"unaged":"0", "days_0_30":"0", "days_31_60":"200", "days_61_90":"0", "days_90_plus":"0"})
    );
    let ranked = redact_value(
        json!({"parties": ranked_parties_from_exposure(&payable_bills, &[], 10).expect("payable ranking")}),
        Redaction::None,
    );
    assert_eq!(ranked["parties"][0]["party"], "Supplier B");
    let mixed_unallocated = vec![
        UnallocatedParty {
            party: "Customer A".to_string(),
            amount: bridge_tally_core::ExactDecimal::parse("30".to_string())
                .expect("synthetic amount"),
            direction: ExposureDirection::Receivable,
            opening_balance: None,
            composition: None,
        },
        UnallocatedParty {
            party: "Supplier B".to_string(),
            amount: bridge_tally_core::ExactDecimal::parse("40".to_string())
                .expect("synthetic amount"),
            direction: ExposureDirection::Payable,
            opening_balance: None,
            composition: None,
        },
    ];
    let payable_unallocated = mixed_unallocated
        .into_iter()
        .filter(|party| direction_matches(party.direction, "payable"))
        .collect::<Vec<_>>();
    assert_eq!(payable_unallocated.len(), 1);
    assert_eq!(payable_unallocated[0].party, "Supplier B");
    assert_eq!(
        unallocated_totals_from_parties(&payable_unallocated).expect("payable unallocated"),
        json!({"receivable":"0", "payable":"40", "gross_unallocated":"40", "by_composition": {"not_bill_wise_ledger":{"receivable":"0","payable":"0"}, "bill_wise_ledger_components_not_separated":{"receivable":"0","payable":"0"}, "composition_not_observed":{"receivable":"0","payable":"40"}}})
    );
}

#[test]
fn future_due_open_bills_remain_unaged() {
    let bill = OpenBillRow {
        party: "Customer".to_string(),
        reference: "FUTURE".to_string(),
        bill_date: "20260910".to_string(),
        due_date: "20260910".to_string(),
        amount: bridge_tally_core::ExactDecimal::parse("25".to_string()).expect("amount"),
        age_days: None,
        kind: ExposureDirection::Receivable,
    };
    assert_eq!(
        ageing_buckets_from_open_bills(&[bill]).expect("ageing buckets"),
        json!({"unaged":"25", "days_0_30":"0", "days_31_60":"0", "days_61_90":"0", "days_90_plus":"0"})
    );
}

#[test]
fn unallocated_parties_are_bounded_without_dropping_the_aggregate() {
    let (page, truncated, next_offset) =
        paginate_open_bills(vec![json!({"party":"A"}), json!({"party":"B"})], 0, 1);
    assert_eq!(page.len(), 1);
    assert!(truncated);
    assert_eq!(next_offset, Some(1));

    let mut response = json!({
        "result": {
            "unallocated": {
                "count": 2,
                "amount": "30",
                "parties": [json!({"party":"A"}), json!({"party":"B"})],
                "truncated": false,
                "next_offset": null,
            }
        }
    });
    assert!(truncate_response_items(&mut response).expect("trims unallocated parties"));
    assert_eq!(response["result"]["unallocated"]["count"], 2);
    assert_eq!(response["result"]["unallocated"]["amount"], "30");
    assert_eq!(
        response["result"]["unallocated"]["parties"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(response["result"]["unallocated"]["next_offset"], 1);
}

#[test]
fn byte_trimming_keeps_each_cursor_relative_to_its_requested_offset() {
    for key in ["items", "open_bills", "ledgers"] {
        let mut response = json!({"result": {"offset": 500}});
        response["result"][key] = json!(vec![json!({"row": 1}); 101]);
        assert!(truncate_response_items(&mut response).expect("trims result page"));
        assert_eq!(response["result"][key].as_array().map(Vec::len), Some(100));
        assert_eq!(response["result"]["next_offset"], 600);
    }

    let mut response = json!({
        "result": {
            "offset": 500,
            "unallocated": {
                "parties": vec![json!({"party": "Supplier"}); 101],
                "next_offset": 601,
            }
        }
    });
    assert!(truncate_response_items(&mut response).expect("trims unallocated page"));
    assert_eq!(
        response["result"]["unallocated"]["parties"]
            .as_array()
            .map(Vec::len),
        Some(100)
    );
    assert_eq!(response["result"]["unallocated"]["next_offset"], 600);
}

#[tokio::test]
async fn imports_are_hidden_and_refused_without_explicit_live_evidence_opt_in() {
    let disabled_tools = tool_definitions(false, false);
    let names = disabled_tools
        .as_array()
        .expect("tool list")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect::<Vec<_>>();
    assert!(!names.contains(&"build_import_xml"));
    assert!(tool_definitions(true, false)
        .as_array()
        .expect("tool list")
        .iter()
        .any(|tool| tool["name"] == "build_import_xml"));
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server.call_tool("build_import_xml", json!({})).await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        "import_unverified_on_live_tally"
    );
}

/// A batch that mixes a Journal with a bank voucher is refused before any live
/// read, and the refusal says how to split it (#1082). The endpoint is a closed
/// port, so a refusal that came from a read would carry a transport code
/// instead of this one.
#[tokio::test]
async fn a_batch_mixing_a_journal_with_a_bank_voucher_says_how_to_split_it() {
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: true,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let mixed = json!({"company_guid":"00000000-0000-4000-8000-000000000001","vouchers":[
        {"bridge_txn_id":"txn-001","date":"2026-09-01","voucher_type":"Journal","entries":[{"ledger":"Expense","amount":"12.50","side":"Dr"},{"ledger":"Income","amount":"12.50","side":"Cr"}]},
        {"bridge_txn_id":"txn-002","date":"2026-09-02","voucher_type":"Payment","entries":[{"ledger":"Expense","amount":"7.50","side":"Dr"},{"ledger":"Bank","amount":"7.50","side":"Cr"}]}
    ]});
    // The typed refusal itself: its code, and no evidence, so no read was made.
    let failure = server
        .build_import_xml(&mixed)
        .await
        .err()
        .expect("a mixed batch is refused");
    assert_eq!(failure.code, "voucher_type_shapes_mixed");
    assert!(failure.cause.is_none());
    assert!(failure.evidence.is_none());
    // The same refusal as a caller receives it, with its remediation.
    let response = server.call_tool("build_import_xml", mixed).await;
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "voucher_type_shapes_mixed", "{response}");
    assert_eq!(
        error["remediation"],
        "A batch holds Journals only, or Payment, Receipt and Contra vouchers only \
         (those three may share a batch), or one invoice alone: a Sales invoice, Credit \
         Note, Debit Note or Purchase. Split the vouchers into one batch of each kind and \
         build them separately; nothing was written or sent.",
        "{response}"
    );
    assert_eq!(response["isError"], true);
    assert!(!directory.path().join("imports").exists());
    // The tool text states the rule before a caller meets the refusal.
    let definitions = super::catalog::registered_tool_definitions(true, false);
    let description = definitions
        .as_array()
        .and_then(|tools| tools.iter().find(|tool| tool["name"] == "build_import_xml"))
        .expect("build_import_xml is registered")["description"]
        .as_str()
        .expect("tool description");
    // The rule is one whole sentence of the description, not a fragment of one.
    assert!(
        description.split(". ").any(|sentence| sentence
            == "A batch holds Journals only, or Payment, Receipt and Contra vouchers only \
                (those three may share one): a batch mixing the two is refused as \
                voucher_type_shapes_mixed, so build one batch of each"),
        "build_import_xml does not state the mixed-batch rule as its own sentence"
    );
}

#[test]
fn outstandings_receipt_counts_wholly_unallocated_party_rows() {
    let response = json!({
        "result": {
            "top_parties": [{"party":"On-account"}],
            "open_bills": [],
            "unallocated": {"parties": [{"party":"On-account"}]},
        }
    });
    assert_eq!(response_row_count(&response), Some(1));
}

#[test]
fn open_bill_paging_marks_remaining_rows_and_returns_a_cursor() {
    let (page, truncated, next_offset) = paginate_open_bills(vec!["a", "b", "c"], 0, 2);
    assert_eq!(page, vec!["a", "b"]);
    assert!(truncated);
    assert_eq!(next_offset, Some(2));

    let (last_page, last_truncated, last_next_offset) =
        paginate_open_bills(vec!["a", "b", "c"], 2, 2);
    assert_eq!(last_page, vec!["c"]);
    assert!(!last_truncated);
    assert_eq!(last_next_offset, None);
}

#[test]
fn response_byte_cap_covers_both_complete_content_representations() {
    let input = json!({"truncated":false,"result":{"offset":0,"items":[{"name":"first"},{"name":"second"}]}});
    let cap =
        json!({"truncated":true,"result":{"offset":0,"items":[{"name":"first"}],"next_offset":1}})
            .to_string()
            .len();
    let (bounded, truncated, rows) = enforce_response_byte_cap(input, cap).expect("one row fits");
    assert!(truncated);
    assert_eq!(rows, 1);
    assert_eq!(bounded["result"]["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(bounded["result"]["next_offset"], 1);
    assert_eq!(
        enforce_response_byte_cap(json!({"result":{"items":[{"name":"x".repeat(500)}]}}), 32),
        Err(AgentResponseCode::TooLarge)
    );

    let one_item = json!({
        "content":[{"type":"text","text":""}],
        "structuredContent":{"company":{"name":"Book"},"evidence":{"state":"complete"},"truncated":true,"result":{"offset":0,"items":[{"name":"first"}],"next_offset":1}},
        "isError":false,
    });
    let mut one_item = one_item;
    enforce_mcp_result_byte_cap(&mut one_item, 10_000, "vouchers", 1).expect("summary");
    let cap = json!({"jsonrpc":"2.0","id":1,"result":one_item})
        .to_string()
        .len()
        + 1;
    let mut response = json!({
        "jsonrpc":"2.0",
        "id":1,
        "result":{
            "content":[{"type":"text","text":""}],
            "structuredContent":{"company":{"name":"Book"},"evidence":{"state":"complete"},"truncated":false,"result":{"offset":0,"items":[{"name":"first"},{"name":"second"}]}},
            "isError":false,
        }
    });
    enforce_mcp_result_byte_cap(&mut response["result"], 10_000, "vouchers", 2).expect("summary");
    enforce_jsonrpc_response_byte_cap(&mut response, cap).expect("one page row fits");
    assert!(response.to_string().len() <= cap);
    assert_eq!(
        response["result"]["structuredContent"]["result"]["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(
        serde_json::from_str::<Value>(response["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap(),
        response["result"]["structuredContent"]
    );
}

#[test]
fn accounting_day_uses_tally_host_local_calendar_at_utc_midnight() {
    let east = chrono::FixedOffset::east_opt(5 * 3600 + 30 * 60).expect("offset");
    let local = east
        .with_ymd_and_hms(2026, 9, 5, 0, 15, 0)
        .single()
        .expect("local timestamp");
    assert_eq!(format_tally_date(local), "20260905");
}

#[test]
fn voucher_window_rejects_out_of_range_rows_and_requires_a_wider_empty_check() {
    assert!(!window_honoured(
        &[json!({"date":"20260915"})],
        "20260901",
        "20260902"
    ));
    assert!(window_honoured(&[], "20260901", "20260902"));
    assert_eq!(
        widened_window(&day("20260901"), &day("20260902")),
        Ok((day("20260831"), day("20260903")))
    );
}

/// #861: the empty-window check reads a day either side of the window. At
/// either end of the calendar there is none, so it is refused by `TallyDate`'s
/// own code rather than sent on as a date that is not eight digits.
#[test]
fn widening_a_window_at_the_calendar_edge_is_refused_by_its_typed_code() {
    assert_eq!(
        widened_window(&day("20260901"), &day("99991231")),
        Err("tally_date_overflow".to_string())
    );
    assert_eq!(
        widened_window(&day("00010101"), &day("20260902")),
        Err("tally_date_underflow".to_string())
    );
    assert_eq!(
        widened_window(&day("99991230"), &day("99991230")),
        Ok((day("99991229"), day("99991231")))
    );
}

/// A tool's date is parsed once, at the boundary, by `normalized_date`: a date
/// no `YYYYMMDD` can name is refused there by its typed code, so no window
/// below it can hold one (#1245; formerly asserted where the window was read).
#[test]
fn a_tool_date_that_is_not_a_tally_date_is_refused_at_the_boundary() {
    for text in [
        "20261301",
        "20260229",
        "2026-13-01",
        "2026090",
        "",
        "2026-09-0x",
    ] {
        assert_eq!(
            normalized_date(text),
            Err(ReadCode::InvalidDate),
            "{text:?}"
        );
    }
    // Every `-` is dropped before parsing, as before #1245.
    assert_eq!(normalized_date("2026-09-01"), Ok(day("20260901")));
    assert_eq!(normalized_date("20240229"), Ok(day("20240229")));
}

#[test]
fn empty_voucher_window_corroboration_handles_all_three_control_branches() {
    // what a widened read found: a voucher inside the window, one anywhere in the widened window
    assert_eq!(
        corroborate_empty_by_days(false, true, None),
        Ok((true, Some("empty_window_wider_read_nonempty")))
    );
    assert_eq!(
        corroborate_empty_by_days(true, true, None),
        Err(AgentToolCode::WindowContradicted)
    );
    assert_eq!(
        corroborate_empty_by_days(false, false, Some(0)),
        Ok((false, Some("company_has_no_vouchers")))
    );
    assert_eq!(
        corroborate_empty_by_days(false, false, Some(1)),
        Ok((true, Some("empty_uncorroborated")))
    );
    // nothing found and no mark to decide on
    assert_eq!(
        corroborate_empty_by_days(false, false, None),
        Err(AgentToolCode::VoucherCheckpointInvalid)
    );
    // the rows of a data read are in the window by their own day, ends included
    for (date, inside) in [
        ("20260831", false),
        ("20260901", true),
        ("20260902", true),
        ("20260903", false),
    ] {
        assert_eq!(
            row_in_window(&json!({"date": date}), "20260901", "20260902"),
            inside,
            "{date}"
        );
    }
}

#[tokio::test]
async fn simulator_company_read_records_evidence_while_down_endpoint_is_typed() {
    let company_plan = || {
        ScenarioPlan::new(Fixture::SyntheticXml(company_collection_xml()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let status_plan = || {
        ScenarioPlan::new(Fixture::ProductStatus(
            tally_protocol_simulator::ProductStatus::TallyPrime,
        ))
        .with_framing(ResponseFraming::ContentLength)
    };
    let simulator = SequenceSimulator::spawn(vec![
        company_plan(),
        status_plan(),
        company_plan(),
        status_plan(),
    ])
    .expect("synthetic loopback server");
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(settings(
        simulator.address(),
        directory.path().to_path_buf(),
    ));
    let response = server.call_tool("list_companies", json!({})).await;
    assert_eq!(
        response["structuredContent"]["result"]["companies"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert!(response["structuredContent"]["evidence"]["request_sha256"].is_string());
    assert_eq!(simulator.finish().expect("simulator result").len(), 4);

    let down = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".to_string(),
            port: 9,
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let down_response = down.call_tool("tally_status", json!({})).await;
    assert!(down_response["structuredContent"]["result"]["error"]["code"].is_string());
}

#[tokio::test]
async fn voucher_read_evidence_uses_utf16_transport_bytes() {
    // The captured vouchers carry AlterIDs 101602 and 101603. Every census is spanned to the
    // company's mark (#2145), so they are given the AlterIDs 1 and 2 under the synthetic mark of 2
    // this test serves; nothing else in the capture changes, and each edit is checked to apply.
    let captured = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/unit_a_optional_voucher_live.xml"
    );
    let mut captured_vouchers = captured.to_string();
    for (from, to) in [("101602", "1"), ("101603", "2")] {
        let from = format!("<ALTERID TYPE=\"Number\"> {from}</ALTERID>");
        assert_eq!(captured_vouchers.matches(&from).count(), 1, "{from}");
        captured_vouchers =
            captured_vouchers.replace(&from, &format!("<ALTERID TYPE=\"Number\"> {to}</ALTERID>"));
    }
    let captured_vouchers = captured_vouchers.as_str();
    let company_bytes = include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-companies.utf16le.xml");
    let company_xml = String::from_utf16(
        &company_bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let company_plan = || {
        ScenarioPlan::new(Fixture::SyntheticXml(company_xml.clone()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let voucher_plan = || {
        ScenarioPlan::new(Fixture::SyntheticXml(captured_vouchers.to_string()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let status_plan = || {
        ScenarioPlan::new(Fixture::ProductStatus(
            tally_protocol_simulator::ProductStatus::TallyPrime,
        ))
        .with_framing(ResponseFraming::ContentLength)
    };
    // The pre-flight volume bound (protocol reference §11c) reads the voucher
    // high-water mark first. A small synthetic mark keeps this window whole, so
    // the test still isolates the byte accounting it exists for.
    let high_water_xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY><GUID>bb8ad19e-6aef-4239-a917-87fec0c6215e</GUID><ALTVCHID>2</ALTVCHID><ALTMSTID>7</ALTMSTID></COMPANY></COLLECTION></DATA></BODY></ENVELOPE>";
    let high_water_plan = || {
        ScenarioPlan::new(Fixture::SyntheticXml(high_water_xml.to_string()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let simulator = SequenceSimulator::spawn(vec![
        company_plan(),
        status_plan(),
        company_plan(),
        status_plan(),
        company_plan(),
        high_water_plan(),
        status_plan(),
        high_water_plan(),
        status_plan(),
        // The census of the window (#1029), then the window, both of the
        // captured vouchers.
        company_plan(),
        company_plan(),
        voucher_plan(),
        status_plan(),
        voucher_plan(),
        status_plan(),
        company_plan(),
        company_plan(),
        voucher_plan(),
        status_plan(),
        voucher_plan(),
        status_plan(),
        company_plan(),
    ])
    .expect("synthetic loopback server");
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(settings(
        simulator.address(),
        directory.path().to_path_buf(),
    ));
    let response = server
        .call_tool(
            "vouchers",
            json!({"company_guid":"bb8ad19e-6aef-4239-a917-87fec0c6215e","from":"2026-04-01","to":"2026-04-01"}),
        )
        .await;
    assert_eq!(
        response["structuredContent"]["result"]["items"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    let rows = response["structuredContent"]["result"]["items"]
        .as_array()
        .unwrap();
    assert!(rows.iter().any(|row| row["optional"] == true));
    assert!(rows
        .iter()
        .all(|row| row["cancelled"].is_boolean() && row["optional"].is_boolean()));
    let expected_bytes = bridge_tally_protocol::encode_tally_xml_request_utf16le(&company_xml)
        .len()
        + bridge_tally_protocol::encode_tally_xml_request_utf16le(high_water_xml).len()
        // The census and the window both serve the captured vouchers.
        + 2 * bridge_tally_protocol::encode_tally_xml_request_utf16le(captured_vouchers).len();
    assert_eq!(
        response["structuredContent"]["evidence"]["bytes"],
        expected_bytes * 2
    );
    assert_ne!(
        response["structuredContent"]["evidence"]["bytes"],
        company_xml.len() + high_water_xml.len() + 2 * captured_vouchers.len()
    );
    // 16 before the census (#1029) and its six legs.
    assert_eq!(simulator.finish().expect("simulator result").len(), 22);
}

/// `vouchers` over an empty window on a company whose high-water row carries
/// the given axes: identity, then the bracketed window, widened window and
/// company high-water reads (#550).
/// `vouchers` over an empty window, in the order the bounded read sends
/// (protocol reference §11c): the company marks, the window, the widened
/// window (which reuses those marks), then the empty-window corroboration's own
/// mark read. A marks response the bound cannot read refuses at the first,
/// before the window: `refused_at_preflight` scripts only that far.
async fn empty_window_vouchers_with_high_water(
    high_water: String,
    refused_at_preflight: bool,
) -> (Value, usize) {
    let utf16 = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let company_xml = utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-companies.utf16le.xml"
    ));
    let empty_xml = utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    ));
    let plan = |xml: &str| {
        ScenarioPlan::new(Fixture::SyntheticXml(xml.to_string()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength)
    };
    let status = || {
        ScenarioPlan::new(Fixture::ProductStatus(
            tally_protocol_simulator::ProductStatus::TallyPrime,
        ))
        .with_framing(ResponseFraming::ContentLength)
    };
    let bracketed = |xml: &str| {
        vec![
            plan(&company_xml),
            plan(xml),
            status(),
            plan(xml),
            status(),
            plan(&company_xml),
        ]
    };
    let mut plans = vec![plan(&company_xml), status(), plan(&company_xml), status()];
    plans.extend(bracketed(&high_water));
    if !refused_at_preflight {
        plans.extend(bracketed(&empty_xml));
        plans.extend(bracketed(&empty_xml));
        plans.extend(bracketed(&high_water));
    }
    let simulator = SequenceSimulator::spawn(plans).expect("synthetic loopback server");
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(settings(
        simulator.address(),
        directory.path().to_path_buf(),
    ));
    let response = server
        .call_tool(
            "vouchers",
            json!({"company_guid":"bb8ad19e-6aef-4239-a917-87fec0c6215e","from":"2026-04-01","to":"2026-04-30"}),
        )
        .await;
    let requests = simulator.finish().expect("simulator result").len();
    (response, requests)
}

fn company_high_water_fixture() -> String {
    include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-company-book-extents-with-number.utf8.xml"
    )
    .to_string()
}

#[tokio::test]
async fn an_empty_book_corroborates_an_empty_voucher_window() {
    // Negative-only fault injection into a captured response: the live
    // never-held-a-voucher shape (#550) keeps ALTMSTID and omits ALTVCHID.
    let captured = company_high_water_fixture();
    let empty_book = captured.replacen("<ALTVCHID TYPE=\"Number\"> 101605</ALTVCHID>", "", 1);
    assert_ne!(empty_book, captured);
    let (response, requests) = empty_window_vouchers_with_high_water(empty_book, false).await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["items"], json!([]));
    assert_eq!(
        response["structuredContent"]["evidence"]["state"],
        "complete"
    );
    // Master's 22, plus the six legs of the bound's opening mark read.
    assert_eq!(requests, 28);
}

#[tokio::test]
async fn a_high_water_row_with_neither_axis_still_refuses_the_empty_window() {
    let captured = company_high_water_fixture();
    let neither = captured
        .replacen("<ALTVCHID TYPE=\"Number\"> 101605</ALTVCHID>", "", 1)
        .replacen("<ALTMSTID TYPE=\"Number\"> 328</ALTMSTID>", "", 1);
    // Exactly one of each axis removed: the requested company's row.
    assert_eq!(
        neither.matches("<ALTVCHID").count() + 1,
        captured.matches("<ALTVCHID").count()
    );
    assert_eq!(
        neither.matches("<ALTMSTID").count() + 1,
        captured.matches("<ALTMSTID").count()
    );
    // Refused at the bound's opening mark read, under the same code.
    let (response, _) = empty_window_vouchers_with_high_water(neither, true).await;
    assert_eq!(response["isError"], true, "{response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        "master_checkpoint_not_observed"
    );
}

#[tokio::test]
async fn tally_status_does_not_infer_product_from_status_banner() {
    let simulator = SequenceSimulator::spawn(vec![
        ScenarioPlan::new(Fixture::ProductStatus(
            tally_protocol_simulator::ProductStatus::TallyPrime,
        )),
        ScenarioPlan::new(Fixture::SyntheticXml(company_collection_xml()))
            .with_encoding(WireEncoding::Utf16Le)
            .with_framing(ResponseFraming::ContentLength),
    ])
    .expect("synthetic loopback server");
    let directory = tempfile::tempdir().expect("temporary agent directory");
    let server = Server::new(settings(
        simulator.address(),
        directory.path().to_path_buf(),
    ));
    let response = server.call_tool("tally_status", json!({})).await;
    assert_eq!(
        response["structuredContent"]["result"]["product"],
        "not_observed"
    );
    assert_eq!(
        response["structuredContent"]["evidence"]["state"],
        "complete"
    );
    assert_eq!(simulator.finish().expect("simulator result").len(), 2);
}

#[test]
fn native_cmpinfo_counters_are_not_voucher_or_master_rows() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let xml = String::from_utf16(&words).expect("captured UTF-16LE response");
    assert!(parse_agent_rows(&xml, "voucher")
        .expect("native empty vouchers")
        .is_empty());
    assert!(parse_agent_changed_rows(&xml, "voucher")
        .expect("native empty changed vouchers")
        .is_empty());
    assert_eq!(
        parse_company_high_water(&xml, "missing-guid"),
        Err(super::failure_code::CompanyCheckpointCode::HighWaterIdentityAbsent.into())
    );
}

#[test]
fn native_captured_vouchers_keep_direct_amounts_and_padded_identifiers() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let xml = String::from_utf16(&words).expect("captured UTF-16LE response");
    let rows = parse_agent_changed_rows(&xml, "61c6de69-1748-461c-ad3f-162cb949df9f")
        .expect("captured native vouchers");
    assert_eq!(rows.len(), 3);
    for (row, (id, amount)) in rows
        .iter()
        .zip([(1, "-101.01"), (2, "-102.02"), (3, "-103.03")])
    {
        assert_eq!(row["alter_id"], id);
        assert_eq!(row["amounts"].as_array().unwrap().len(), 2);
        assert_eq!(row["amounts"][0]["amount"], amount);
    }
    assert_eq!(
        parse_movement_vouchers(
            &xml,
            "20260801",
            "20260801",
            "61c6de69-1748-461c-ad3f-162cb949df9f"
        )
        .unwrap()
        .len(),
        3
    );
}

#[test]
fn evidence_reads_disclose_requested_limits_and_permanent_retention_eviction() {
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.path().into(),
        max_rows: 1000,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    assert!(!server.read_evidence(&json!({"limit":1})).unwrap().truncated);
    let record = |index: usize| Evidence {
        request_sha256: index.to_string(),
        response_sha256: "observed".into(),
        bytes: 0,
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    };
    for index in 0..3 {
        server.record_evidence(record(index));
    }
    let limited = server.read_evidence(&json!({"limit":2})).unwrap();
    assert!(limited.truncated);
    assert_eq!(
        limited.payload["result"]["records"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        limited.payload["result"]["records"][0]["request_sha256"],
        "2"
    );
    assert!(!server.read_evidence(&json!({"limit":3})).unwrap().truncated);
    for index in 3..MAX_EVIDENCE_RECORDS {
        server.record_evidence(record(index));
    }
    assert!(
        !server
            .read_evidence(&json!({"limit":MAX_EVIDENCE_RECORDS}))
            .unwrap()
            .truncated
    );
    server.record_evidence(record(MAX_EVIDENCE_RECORDS));
    let evicted = server
        .read_evidence(&json!({"limit":MAX_EVIDENCE_RECORDS + 1}))
        .unwrap();
    assert!(evicted.truncated);
    let rows = evicted.payload["result"]["records"].as_array().unwrap();
    assert_eq!(rows.len(), MAX_EVIDENCE_RECORDS);
    assert_eq!(rows.last().unwrap()["request_sha256"], "1");
}

#[tokio::test]
async fn diagnostic_history_reads_honor_the_configured_global_row_cap() {
    for max_rows in [1, 2] {
        let directory = tempfile::tempdir().unwrap();
        let server = Server::new(Settings {
            endpoint: TallyEndpointConfig {
                host: "127.0.0.1".into(),
                port: 9,
            },
            data_dir: directory.path().into(),
            max_rows,
            max_bytes: 200_000,
            redaction: Redaction::None,
            import_enabled: false,
            posting: Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        for index in 0..3 {
            server.record_evidence(Evidence {
                request_sha256: index.to_string(),
                response_sha256: "observed".into(),
                bytes: 0,
                state: "complete",
                read_at: None,
                duration_ms: None,
                reason_code: None,
            });
            append_egress_line(
                &directory.path().join("agent-egress.jsonl"),
                &json!({"index": index}).to_string(),
            )
            .unwrap();
        }
        for tool in ["read_evidence", "egress_log"] {
            for (args, expected) in [
                (json!({}), max_rows),
                (json!({"limit":256}), max_rows),
                (json!({"limit":1}), 1),
            ] {
                let response = server.call_tool(tool, args).await;
                assert_eq!(response["isError"], false, "{tool}");
                let content = &response["structuredContent"];
                assert_eq!(
                    content["result"]["records"].as_array().unwrap().len(),
                    expected,
                    "{tool} max_rows={max_rows}"
                );
                assert_eq!(
                    content["truncated"], true,
                    "omitted records remain explicit: {tool}"
                );
            }
        }
    }
}

#[test]
fn preparation_without_posting_lists_the_import_tools_but_not_post_import() {
    // The MCPB bundle's default since the posting-default-off decision:
    // BRIDGE_AGENT_ENABLE_IMPORT=true, BRIDGE_AGENT_ENABLE_WRITES=false.
    let names = |definitions: Value| {
        definitions
            .as_array()
            .expect("tool list")
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_string))
            .collect::<std::collections::BTreeSet<_>>()
    };
    let preparing = names(tool_definitions(true, false));
    for tool in ["build_import_xml", "parse_bank_statement", "verify_import"] {
        assert!(preparing.contains(tool), "{tool}");
    }
    assert!(!preparing.contains("post_import"));
    assert!(!preparing.contains("acknowledge_post_review"));
    // The posting opt-in adds posting and recording a review of a doubted
    // post (#239), and nothing else.
    let posting = names(tool_definitions(true, true));
    assert_eq!(
        posting.difference(&preparing).cloned().collect::<Vec<_>>(),
        [
            "acknowledge_post_review".to_string(),
            "post_import".to_string()
        ]
    );
}
