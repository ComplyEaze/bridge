//! Admission tests for locally generated batches, not authored Tally responses.
#![allow(
    clippy::disallowed_methods,
    reason = "test doubles: local sockets, servers and processes"
)]
use super::super::cash_projection::CashProjectionRecord;
use super::super::statement_facts::{
    statement_record, ContraRow, RowDirection, SkipRow, StatementFacts, StatementWindow,
};
use super::*;
use crate::agent::agent_import::tests::{sentinel_batch_id, sentinel_uuid, wr2_lab_guid};
use bridge_tally_transport::TallyEndpointConfig;

/// `n` behind zeros to `width` characters.
fn padn(n: u64, width: usize) -> String {
    format!("{n:0>width$}")
}

/// A 6, then `n` behind zeros, `width` characters in all.
fn p6(n: u64, width: usize) -> String {
    format!("6{n:0>w$}", w = width - 1)
}

fn batch() -> (ImportLedgerLine, TallyEndpointConfig) {
    let endpoint = TallyEndpointConfig {
        host: "127.0.0.1".into(),
        port: 9001,
    };
    let mut line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-00000000-0000-4000-8000-000000000001", "identity_scheme":"batch_v1",
        "company_guid":"00000000-0000-4000-8000-000000000002",
        "endpoint_origin":super::super::super::canonical_loopback_origin(&endpoint).unwrap(),
        "company":{"name":"Synthetic Accounts","guid":"00000000-0000-4000-8000-000000000002","company_number":"100001","books_from":"20260401"},
        "txn_ids":["journal-test"],"date_from":"20260901","date_to":"20260901",
        "sha256":"", "built_at":"2026-09-07T00:00:00Z", "status":"built", "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":1,"master_value":1},
        "vouchers":[{"bridge_txn_id":"journal-test","date":"20260901","voucher_type":"Journal",
            "narration":"Synthetic test only","reference":"REF-1","entries":[
                {"ledger":"Expense","amount":"12.50","side":"Dr"},
                {"ledger":"Cash","amount":"12.50","side":"Cr"}]}]
    })).unwrap();
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    (line, endpoint)
}

/// The product is named "ComplyEaze Bridge" in every line a person reads in a
/// dialog: each "Bridge" in `text` follows "ComplyEaze ".
fn every_bridge_is_the_brand(text: &str) {
    assert!(
        text.contains("ComplyEaze Bridge"),
        "the product is not named at all: {text}"
    );
    for (at, _) in text.match_indices("Bridge") {
        assert!(
            text[..at].ends_with("ComplyEaze "),
            "a bare Bridge at {at}: {text}"
        );
    }
}

#[test]
fn native_preview_contains_all_accounting_inputs_and_pinned_destination() {
    let (line, endpoint) = batch();
    let (_, preview) = admit_saved_journal(&line, &endpoint).unwrap();
    for field in [
        "Synthetic Accounts",
        "9001",
        "1-Sep-2026",
        "Expense",
        "Cash",
        "12.50",
        "Dr",
        "Cr",
        "REF-1",
        "Synthetic test only",
        "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes.",
        "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
        &line.batch_id,
    ] {
        assert!(preview.contains(field), "missing {field}");
    }
    every_bridge_is_the_brand(&preview);
}

#[test]
fn contended_post_returns_without_waiting_or_recording_a_dispatch() {
    let directory = tempfile::tempdir().unwrap();
    let (line, mut endpoint) = batch();
    // A regressed blocking lock is released below to let the worker exit.
    // Keep its endpoint different from the saved batch so that fallback path
    // fails local admission before any network access or native approval.
    endpoint.port = 9;
    let server = Server::new(crate::agent::Settings {
        endpoint,
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    server.append_import_ledger(&line).unwrap();
    let journal = directory.path().join("agent-import-ledger.jsonl");
    let before = fs::read(&journal).unwrap();
    let admission = server.lock_import_admission().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = runtime.block_on(server.post_import(&json!({
            "company_guid":line.company_guid,"batch_id":line.batch_id
        })));
        tx.send(result.err().map(|failure| failure.code)).unwrap();
    });
    let result = rx.recv_timeout(std::time::Duration::from_secs(2));
    drop(admission);
    worker.join().unwrap();
    assert_eq!(result.unwrap(), Some("import_admission_busy".into()));
    assert_eq!(fs::read(journal).unwrap(), before);
}

#[test]
fn old_or_changed_batches_cannot_be_posted() {
    let (mut line, mut endpoint) = batch();
    endpoint.port = 9002;
    assert_eq!(
        admit_saved_journal_integrity(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::EndpointMismatch)
    );
    endpoint.port = 9001;
    line.endpoint_origin = None;
    assert_eq!(
        admit_saved_journal_integrity(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::EndpointMismatch)
    );
    let (mut line, endpoint) = batch();
    line.vouchers[0].narration = Some("Changed after build".into());
    assert_eq!(
        admit_saved_journal_integrity(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::BatchChanged)
    );
}

/// The company names the validator refuses, as a stored batch could hold one:
/// a control character, one byte over the limit, and only whitespace.
fn refused_company_names() -> [String; 3] {
    [
        "Synthetic\u{7}Accounts".to_string(),
        "A".repeat(bridge_tally_protocol::xml_read_profiles::MAX_COMPANY_NAME_BYTES + 1),
        " ".to_string(),
    ]
}

/// A stored batch whose company name the validator refuses meets the name's own
/// code at the integrity check, before its request is rendered, and so at every
/// path that admits a saved batch (#2397). The long name's digest is that of
/// the request as it rendered before the name was parsed (ASCII, so nothing in
/// it is escaped): the check that compared only the digest passed it.
#[test]
fn a_stored_company_name_the_validator_refuses_is_refused_before_its_request_is_rendered() {
    for name in refused_company_names() {
        let (mut line, endpoint) = batch();
        let valid = render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        );
        let as_once_rendered = valid.replace(
            "<SVCURRENTCOMPANY>Synthetic Accounts</SVCURRENTCOMPANY>",
            &format!("<SVCURRENTCOMPANY>{name}</SVCURRENTCOMPANY>"),
        );
        assert_ne!(as_once_rendered, valid);
        line.sha256 = sha256_hex(as_once_rendered.as_bytes());
        line.company.as_mut().unwrap().name = name.clone();
        let code = FailureCode::from(CompanyReadCode::NameInvalid);
        assert_eq!(
            admit_saved_journal_integrity(&line, &endpoint).unwrap_err(),
            code
        );
        assert_eq!(admit_saved_journal(&line, &endpoint).unwrap_err(), code);
        assert_eq!(
            admit_saved_voucher(&line, &endpoint, PostScope::Vouchers, 1).unwrap_err(),
            code
        );
        // The native request parses the same name, after the id count.
        let refused = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()]));
        assert_eq!(
            refused.err(),
            Some(FailureCode::from(CompanyReadCode::NameInvalid))
        );
        let refused = native_post_request(&line, RemoteIds::from_ids(Vec::new()));
        assert_eq!(
            refused.err(),
            Some(FailureCode::from(ImportPostCode::RemoteIdsMismatch)),
            "the id count is still refused first"
        );
    }
}

/// The post of such a stored batch is refused with the name's code and sends
/// nothing: the endpoint is a listener that is never connected to.
#[tokio::test]
async fn the_post_of_a_stored_batch_with_a_refused_company_name_sends_nothing() {
    for name in refused_company_names() {
        let directory = tempfile::tempdir().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let (mut line, mut endpoint) = batch();
        endpoint.port = listener.local_addr().unwrap().port();
        line.endpoint_origin =
            Some(super::super::super::canonical_loopback_origin(&endpoint).unwrap());
        line.company.as_mut().unwrap().name = name;
        let server = Server::new(crate::agent::Settings {
            endpoint,
            data_dir: directory.path().to_path_buf(),
            max_rows: 10,
            max_bytes: 200_000,
            redaction: crate::agent::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::On,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        server.append_import_ledger(&line).unwrap();
        let args = json!({"company_guid":line.company_guid,"batch_id":line.batch_id});
        assert_eq!(
            post_error(&server, &args).await,
            CompanyReadCode::NameInvalid.as_str()
        );
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock,
            "nothing connected to the endpoint"
        );
    }
}

#[test]
fn saved_integrity_allows_dispatched_recovery_without_reopening_native_preview_checks() {
    let (mut line, endpoint) = batch();
    line.vouchers[0].narration = Some("safe\u{200b}hidden".into());
    refresh_batch_sha256(&mut line);
    assert!(admit_saved_journal_integrity(&line, &endpoint).is_ok());
    assert_eq!(
        admit_saved_journal(&line, &endpoint).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewFormatText)
    );
}

#[test]
fn multiple_or_unqualified_vouchers_require_manual_workflow() {
    let (mut line, endpoint) = batch();
    line.vouchers.push(line.vouchers[0].clone());
    assert_eq!(
        admit_saved_journal(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::RequiresOneJournal)
    );
    line.vouchers.pop();
    line.vouchers[0].voucher_type = VoucherType::Payment;
    assert_eq!(
        admit_saved_journal(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::RequiresOneJournal)
    );
}

fn refresh_batch_sha256(line: &mut ImportLedgerLine) {
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name(&line.company.as_ref().unwrap().name),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
}

#[test]
fn native_preview_refuses_line_and_paragraph_separators_in_every_operator_text_field() {
    for separator in ['\u{2028}', '\u{2029}'] {
        for field in ["narration", "reference", "ledger"] {
            let (mut line, endpoint) = batch();
            let value = format!("safe{separator}hidden");
            match field {
                "narration" => line.vouchers[0].narration = Some(value),
                "reference" => line.vouchers[0].reference = Some(value),
                "ledger" => line.vouchers[0].entries[0].ledger = value,
                _ => unreachable!(),
            }
            refresh_batch_sha256(&mut line);
            assert_eq!(
                admit_saved_journal(&line, &endpoint).unwrap_err(),
                FailureCode::from(StockItemCreateCode::ReviewLayoutText),
                "{field} {separator:?}"
            );
        }
    }
}

#[test]
fn native_preview_refuses_unreviewable_formatting_in_every_operator_text_field() {
    for mark in [
        '\u{061c}',
        '\u{200e}',
        '\u{200f}',
        '\u{202a}',
        '\u{202b}',
        '\u{202c}',
        '\u{202d}',
        '\u{202e}',
        '\u{2066}',
        '\u{2067}',
        '\u{2068}',
        '\u{2069}',
        '\u{200b}',
        '\u{200c}',
        '\u{200d}',
        '\u{2060}',
        '\u{206a}',
        '\u{206b}',
        '\u{206c}',
        '\u{206d}',
        '\u{206e}',
        '\u{206f}',
        '\u{feff}',
        '\u{00ad}',
        '\u{034f}',
        '\u{115f}',
        '\u{180e}',
        '\u{fe0f}',
        '\u{e0100}',
        '\u{e007f}',
        '\u{0600}',
        '\u{fff0}',
    ] {
        for field in ["company", "number", "narration", "reference", "ledger"] {
            let (mut line, endpoint) = batch();
            let value = format!("safe{mark}hidden");
            match field {
                "company" => line.company.as_mut().unwrap().name = value,
                "number" => line.vouchers[0].voucher_number = Some(value),
                "narration" => line.vouchers[0].narration = Some(value),
                "reference" => line.vouchers[0].reference = Some(value),
                "ledger" => line.vouchers[0].entries[0].ledger = value,
                _ => unreachable!(),
            }
            refresh_batch_sha256(&mut line);
            assert_eq!(
                admit_saved_journal(&line, &endpoint).unwrap_err(),
                FailureCode::from(StockItemCreateCode::ReviewFormatText),
                "{field} {mark:?}"
            );
        }
    }
}

#[test]
fn native_preview_preserves_visible_multilingual_text() {
    let (mut line, endpoint) = batch();
    line.company.as_mut().unwrap().name = "मराठी खाते".into();
    line.vouchers[0].entries[0].ledger = "किराया".into();
    line.vouchers[0].narration = Some("Cafe\u{0301} – مصروف ₹12.50".into());
    refresh_batch_sha256(&mut line);
    let (_, preview) = admit_saved_journal(&line, &endpoint).unwrap();
    for text in ["मराठी खाते", "किराया", "Cafe\u{0301} – مصروف ₹12.50"]
    {
        assert!(preview.contains(text));
    }
}

pub(super) fn dispatch_response(
    application_status: &str,
    created: u64,
    altered: u64,
) -> ledger::DispatchResponse {
    ledger::DispatchResponse {
        request_sha256: "a".repeat(64),
        response_sha256: "b".repeat(64),
        bytes: 1,
        outcome: Some(
            serde_json::from_value(json!({
                "application_status":application_status,
                "counters": {
                    "created":created,
                    "altered":altered,
                    "deleted":0,
                    "ignored":0,
                    "errors":0,
                    "cancelled":0,
                    "exceptions":0,
                    "line_error_count":0,
                    "counter_presence": {
                        "created":true, "altered":true, "deleted":true,
                        "ignored":true, "errors":true, "cancelled":true, "exceptions":true
                    }
                },
                "exceptions_were_reported":true
            }))
            .unwrap(),
        ),
    }
}

#[test]
fn exact_readback_requires_a_clean_persisted_response_to_reconcile() {
    let clean = dispatch_response("success", 1, 0);
    let altered = dispatch_response("success", 0, 1);
    for (response, response_state, expected_state) in [
        (
            Some(&clean),
            "response_clean",
            "previous_attempt_reconciled",
        ),
        (
            Some(&altered),
            "response_not_clean",
            "reconciliation_required",
        ),
        (None, "response_missing", "reconciliation_required"),
    ] {
        let mut payload = json!({
            "result": {"counts": {"posted_verified": 1}, "duplicates": []}
        });
        finalize_previous_attempt_reconciliation(&mut payload, response, None, 1);
        assert_eq!(payload["result"]["dispatch"]["state"], expected_state);
        assert_eq!(
            payload["result"]["dispatch"]["response_state"],
            response_state
        );
        if expected_state == "previous_attempt_reconciled" {
            assert!(payload["result"].get("error").is_none());
        } else {
            assert_eq!(
                payload["result"]["error"]["code"],
                "import_reconciliation_required"
            );
        }
        // verify_import records this status before the proof is rendered.
        let status =
            final_verification_status(Some(&payload["result"]["dispatch"]), &payload["result"], 1);
        payload["result"]["verification_status"] = json!(status.as_str());
        let markdown = render_proof_markdown(&payload["result"]);
        assert!(markdown.contains(&format!("Dispatch verdict: `{expected_state}`")));
        assert!(markdown.contains(&format!("Response state: `{response_state}`")));
        assert!(markdown.contains("Readback counts: matching 1"));
        assert!(!markdown.contains("Proof-of-Post"));
        assert_eq!(
            markdown.contains("this report does not confirm posting"),
            expected_state == "reconciliation_required"
        );
        assert_eq!(
            markdown.contains("Error: `import_reconciliation_required`"),
            expected_state == "reconciliation_required"
        );
    }
}

/// A batch with no response record points at the receipt of the call that sent
/// it, and says what its absence means (bridge#852); a batch whose answer is on
/// record gets no such step.
#[test]
fn a_missing_response_points_at_the_calls_receipt_and_promises_none() {
    let clean = dispatch_response("success", 1, 0);
    let altered = dispatch_response("success", 0, 1);
    let unverified = || json!({"result": {"counts": {"posted_verified": 0}, "duplicates": []}});
    for (response, pointed) in [(None, true), (Some(&altered), false), (Some(&clean), false)] {
        let mut previous = unverified();
        finalize_previous_attempt_reconciliation(&mut previous, response, None, 1);
        attach_response_missing_next_step(&mut previous, 200_000);
        let mut current = unverified();
        finalize_current_dispatch(&mut current, response, None, 1);
        attach_response_missing_next_step(&mut current, 200_000);
        for payload in [previous, current] {
            let error = &payload["result"]["error"];
            assert_eq!(error["code"], "import_reconciliation_required");
            if pointed {
                assert_eq!(error["next_step"], RESPONSE_MISSING_NEXT_STEP);
            } else {
                assert!(error.get("next_step").is_none());
            }
        }
    }
    let verified = || json!({"result": {"counts": {"posted_verified": 1}, "duplicates": []}});
    let mut previous = verified();
    finalize_previous_attempt_reconciliation(&mut previous, None, None, 1);
    attach_response_missing_next_step(&mut previous, 200_000);
    let mut current = verified();
    finalize_current_dispatch(&mut current, None, None, 1);
    attach_response_missing_next_step(&mut current, 200_000);
    for payload in [previous, current] {
        let result = &payload["result"];
        assert_eq!(result["dispatch"]["state"], "reconciliation_required");
        assert_eq!(result["error"]["code"], "import_reconciliation_required");
        assert_eq!(result["error"]["next_step"], RESPONSE_MISSING_NEXT_STEP);
    }
    let step = RESPONSE_MISSING_NEXT_STEP;
    // The log returns only recent receipts, with the trail's two fields named.
    for part in [
        "egress_log returns the most recent receipts",
        "The sending post_import call's receipt is there only if recent enough",
        "request_trail",
        "held_ms",
        "how long each send held the endpoint",
        "outcome",
        "but does not mark which send was the post",
        "A later post_import or verify_import tool call on this batch does not post it again and also leaves a receipt",
        "its request_trail lists only that call's reads",
        "A receipt not returned may be older than egress_log reads",
        "or may never have been written: the process may have ended first",
        "without resending it",
    ] {
        assert!(step.contains(part), "{part}");
    }
    assert!(!step.contains("the post's among them"));
    // It promises no receipt and no cause, and reasons about neither.
    // The cap the text names is the trail's own.
    let cap = format!("the last {} sends", crate::request_trail::TRAIL_LAST);
    assert!(step.contains(&cap), "{cap}");
    for word in ["always", "will be", "because", "caused"] {
        assert!(!step.contains(word), "{word}");
    }
}

/// The step is attached at exactly the budget the largest page with it needs,
/// and not one byte below (#2556).
#[test]
fn response_missing_step_is_attached_only_within_the_largest_pages_budget() {
    let unverified = || json!({"result": {"counts": {"posted_verified": 0}, "duplicates": []}});
    let mut with_step = unverified();
    finalize_current_dispatch(&mut with_step, None, None, 1);
    with_step["result"]["error"]["next_step"] = json!(RESPONSE_MISSING_NEXT_STEP);
    let largest = super::super::verification::verification_response_page(
        &with_step["result"],
        &"0".repeat(64),
        usize::MAX,
    );
    let needed = super::super::verification_page_essential_bytes(&largest);
    for (max_bytes, attached) in [(needed, true), (needed - 1, false)] {
        let mut payload = unverified();
        finalize_current_dispatch(&mut payload, None, None, 1);
        attach_response_missing_next_step(&mut payload, max_bytes);
        let error = &payload["result"]["error"];
        assert_eq!(error["code"], "import_reconciliation_required");
        assert_eq!(
            error.get("next_step").is_some(),
            attached,
            "max_bytes {max_bytes}"
        );
    }
}

#[test]
fn response_missing_step_says_how_to_match_a_receipt_without_a_batch_id() {
    assert!(RESPONSE_MISSING_NEXT_STEP
        .contains("A receipt names no batch; match it by its time and company"));
}

#[test]
fn response_missing_step_allows_a_receipt_without_a_trail() {
    assert!(!RESPONSE_MISSING_NEXT_STEP.contains("Its request_trail lists the last 32 sends"));
    assert!(RESPONSE_MISSING_NEXT_STEP
        .contains("If its receipt has a request_trail, that lists the last 32 sends"));
}

#[test]
fn recovery_failure_retains_the_saved_dispatch_response() {
    let response = dispatch_response("success", 1, 0);
    let payload = reconciliation_failure_payload(
        "bridge-test",
        Some(true),
        Some(&response),
        "verification_transport_failed",
    );
    let result = &payload["result"];
    assert_eq!(result["attempt_recorded"], true);
    assert_eq!(
        result["dispatch_response"]["request_sha256"],
        response.request_sha256
    );
    assert_eq!(
        result["dispatch_response"]["response_sha256"],
        response.response_sha256
    );
    assert_eq!(
        result["dispatch_response"]["outcome"]["application_status"],
        "success"
    );
    assert_eq!(
        result["dispatch_response"]["outcome"]["counters"]["created"],
        1
    );
    assert_eq!(result["error"]["code"], "verification_transport_failed");
}

#[test]
fn a_busy_readback_after_a_recorded_send_names_verify_import_never_a_rebuild() {
    let response = dispatch_response("success", 1, 0);
    let after = reconciliation_failure_payload(
        "bridge-test",
        Some(true),
        Some(&response),
        "tally_endpoint_busy",
    );
    let error = &after["result"]["error"];
    assert_eq!(error["code"], "tally_endpoint_busy");
    assert_eq!(
        error["retry_after_s"],
        bridge_tally_transport::WIRE_BUSY_RETRY_AFTER.as_secs()
    );
    assert_eq!(
        error["next_step"],
        "The post was already sent and only its readback was held back. Call verify_import with this original batch after retry_after_s seconds. Never rebuild the batch and never call post_import again."
    );
    // Held back before any attempt was recorded: it says when to try again,
    // and that the person approves again, never a verify_import step (#869).
    let before =
        reconciliation_failure_payload("bridge-test", Some(false), None, "tally_endpoint_busy");
    assert_eq!(
        before["result"]["error"]["next_step"],
        "Nothing was posted: Tally's port was busy. Call post_import with this same batch again after retry_after_s seconds, once Tally is free. Any approval already given has lapsed, so the person is asked to approve it again. Do not rebuild the batch."
    );
    assert_eq!(
        before["result"]["error"]["retry_after_s"],
        bridge_tally_transport::WIRE_BUSY_RETRY_AFTER.as_secs()
    );
    // An attempt that could not be observed: the verify_import step, worded
    // without claiming a send.
    let unknown = reconciliation_failure_payload("bridge-test", None, None, "tally_endpoint_busy");
    assert_eq!(
        unknown["result"]["error"]["retry_after_s"],
        bridge_tally_transport::WIRE_BUSY_RETRY_AFTER.as_secs()
    );
    let step = unknown["result"]["error"]["next_step"].as_str().unwrap();
    assert!(step.contains("verify_import") && step.contains("could not be observed"));
    assert!(!step.contains("already sent"));
    // No other code gains the fields.
    let other = reconciliation_failure_payload(
        "bridge-test",
        Some(true),
        Some(&response),
        "verification_transport_failed",
    );
    assert!(other["result"]["error"].get("next_step").is_none());
}

/// #876: a refused row says not to rebuild it, even when the blocking batch
/// could not be named.
#[test]
fn a_row_refusal_without_a_named_blocker_still_says_not_to_rebuild() {
    let mut payload = reconciliation_failure_payload(
        "bridge-test",
        Some(false),
        None,
        "import_txn_already_posted",
    );
    name_blocking_batch(&mut payload, None);
    let error = &payload["result"]["error"];
    assert!(error["message"]
        .as_str()
        .unwrap()
        .contains("Nothing was sent"));
    let step = error["next_step"].as_str().unwrap();
    assert!(step.contains("Never rebuild a row"), "{step}");
    assert!(step.contains("recent batches"), "{step}");
    assert!(step.contains("whatever ledger it names"), "{step}");
    assert!(step.contains("Do not decide which yourself"), "{step}");
    assert!(step.contains("and say which"), "{step}");
    assert!(step.contains("Never rename a statement row"), "{step}");
    assert!(error.get("blocking_batch_id").is_none());
}

/// A queued read the transport did not start because the call was withdrawn
/// (#778) names the withdrawal, `request_cancelled`, as a call withdrawn
/// before its operation started does, never the operation's read failure.
#[test]
fn a_send_withdrawn_before_the_intent_names_the_withdrawal() {
    let withdrawn = || {
        anyhow::Error::from(crate::tally::approved_import::PreIntentQueueRefusal {
            source: anyhow::Error::new(bridge_tally_transport::TallyTransportError::SendWithdrawn),
        })
    };
    assert_eq!(
        ToolFailure::from_runtime("post_queue_read_failed", withdrawn()).code,
        "request_cancelled"
    );
}

/// A wire refusal replaces a generic failure code with the refusal's own, but
/// never the code that tells the caller not to rebuild an unknown post.
#[test]
fn a_wire_refusal_never_replaces_the_unknown_post_outcome_code() {
    let refused = || {
        anyhow::Error::new(bridge_tally_transport::TallyTransportError::WireRefused {
            refusal: bridge_tally_transport::WireRefusal::Busy,
        })
    };
    assert_eq!(
        ToolFailure::from_runtime("import_dispatch_outcome_unknown", refused()).code,
        "import_dispatch_outcome_unknown"
    );
    assert_eq!(
        ToolFailure::from_runtime("status_probe_unavailable", refused()).code,
        "tally_endpoint_busy"
    );
}

/// A cause is added only when it says something the code does not.
#[test]
fn a_failure_cause_never_repeats_its_own_code() {
    assert_eq!(
        refusal_cause("tally_endpoint_busy", None, Some("tally_endpoint_busy")),
        None
    );
    assert_eq!(
        refusal_cause(
            "post_queue_read_failed",
            None,
            Some("tally_connection_failed")
        ),
        Some("tally_connection_failed")
    );
    assert_eq!(
        refusal_cause("post_queue_read_failed", Some("group"), Some("other")),
        Some("group")
    );
}

/// The marks readback after a sent post draws on a wait budget of its own. A
/// call whose admission reads have spent the shared budget would otherwise be
/// refused as busy at once, and the refusal reads as an unconfirmed step: a
/// lasting doubt on a batch that posted cleanly (#697). The lock is never free
/// here, so the wait itself is what is measured; nothing is sent.
#[tokio::test]
async fn the_marks_readback_after_a_post_waits_on_a_budget_of_its_own() {
    use crate::endpoint_wire::{wire_refusal, FileWireGate};
    use bridge_tally_transport::{TallyWireGate, WireRefusal, WireRetryPolicy};
    use std::time::{Duration, Instant};
    let directory = tempfile::tempdir().unwrap();
    let mut server = records_server(directory.path());
    let endpoint = server.settings.endpoint.clone();
    let budget = Duration::from_millis(600);
    let wire = crate::tally::TallyRuntime::default()
        .wire_gate_config()
        .clone()
        .with_retry(WireRetryPolicy::new(Duration::from_millis(50), budget).unwrap());
    let _other = FileWireGate::new(wire.root().clone(), endpoint.clone())
        .try_acquire()
        .unwrap();
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(wire);
    let request = || {
        crate::tally::agent_read_request::AgentReadRequest::parse(
            super::super::super::read_profiles::render_agent_company_high_water(
                &bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("Test Co")
                    .unwrap(),
            ),
        )
        .unwrap()
    };
    let busy = |result: anyhow::Result<String>| {
        wire_refusal(&result.expect_err("the wire lock is held")) == Some(WireRefusal::Busy)
    };
    crate::tally::runtime::with_operation_wire_budget(async {
        // The call's admission reads spend its whole budget.
        let spent = server
            .runtime
            .read_company_marks_once(server.tally_config(), request())
            .await;
        assert!(busy(spent));
        let started = Instant::now();
        // A call with no time left, so this measures one budget.
        let after = server
            .read_marks_after_post(
                request(),
                Instant::now()
                    .checked_sub(Duration::from_secs(44))
                    .unwrap_or_else(Instant::now),
            )
            .await;
        assert!(busy(after));
        assert!(
            started.elapsed() >= budget,
            "the readback must wait on a fresh budget, not inherit the spent one"
        );
    })
    .await;
}

/// The retry of the marks readback after a sent post (#884) never stretches
/// the call past its ceiling: whatever has elapsed, what elapsed, the wait and
/// the rest of the post fit under it, and a call with little left retries not
/// at all. The slowest measured live post took about 21 s from its answer.
#[test]
fn the_after_read_retry_budget_keeps_the_call_under_its_ceiling() {
    use std::time::Duration;
    let policy = bridge_tally_transport::WireRetryPolicy::DEFAULT.total();
    assert_eq!(
        after_read_retry_budget(Duration::from_secs(18), policy),
        Some(policy)
    );
    assert_eq!(
        after_read_retry_budget(Duration::from_secs(25), policy),
        Some(Duration::from_secs(7))
    );
    assert_eq!(
        after_read_retry_budget(Duration::from_secs(31), policy),
        Some(Duration::from_secs(1))
    );
    for elapsed in [Duration::from_millis(31_001), Duration::from_secs(90)] {
        assert_eq!(after_read_retry_budget(elapsed, policy), None);
    }
    for millis in (0..=60_000).step_by(50) {
        let elapsed = Duration::from_millis(millis);
        if let Some(budget) = after_read_retry_budget(elapsed, policy) {
            assert!(budget <= policy && budget >= AFTER_READ_MIN_RETRY_WAIT);
            assert!(elapsed + budget + AFTER_READ_REST_OF_POST <= approval::CALL_CEILING);
        }
    }
    assert!(approval::CALL_CEILING + Duration::from_secs(10) <= Duration::from_secs(60));
}

/// A redeem-only pass waits on the call's shared budget only as far as the
/// redeem measured live still fits under the ceiling (#893): the budget is
/// never more than the shared one, and a pass that starts past the point where
/// the redeem fits waits for nothing.
#[test]
fn the_redeem_pass_wire_budget_keeps_the_redeem_under_the_ceiling() {
    use std::time::Duration;
    let shared = bridge_tally_transport::WireRetryPolicy::DEFAULT.total();
    assert_eq!(redeem_pass_wire_budget(Duration::ZERO, shared), shared);
    assert_eq!(
        redeem_pass_wire_budget(Duration::from_secs(20), shared),
        Duration::from_millis(6_910)
    );
    for elapsed in [Duration::from_millis(26_910), Duration::from_secs(40)] {
        assert_eq!(redeem_pass_wire_budget(elapsed, shared), Duration::ZERO);
    }
    assert_eq!(
        redeem_pass_wire_budget(Duration::ZERO, Duration::from_millis(300)),
        Duration::from_millis(300)
    );
    for millis in (0..=60_000).step_by(50) {
        let elapsed = Duration::from_millis(millis);
        let budget = redeem_pass_wire_budget(elapsed, shared);
        assert!(budget <= shared);
        if budget > Duration::ZERO {
            assert!(elapsed + budget + approval::MEASURED_REDEEM <= approval::CALL_CEILING);
        }
    }
}

/// A busy wire lock on the marks readback after a sent post is tried once
/// more, on a fresh wait budget (#884): a lock freed after the first budget
/// but within the second is not a lasting doubt. A lock that stays held is
/// still refused, once, after both waits; a call with no time left retries
/// nothing. The port has nothing listening, so a read that gets through the
/// wire fails as a connection failure, which is how it shows here.
#[tokio::test]
async fn a_busy_marks_readback_after_a_post_is_retried_once_within_the_call() {
    use crate::endpoint_wire::{wire_refusal, FileWireGate};
    use bridge_tally_transport::{TallyWireGate, WireRefusal, WireRetryPolicy};
    use std::time::{Duration, Instant};
    let directory = tempfile::tempdir().unwrap();
    let mut server = records_server(directory.path());
    let endpoint = server.settings.endpoint.clone();
    let budget = Duration::from_millis(600);
    let wire = crate::tally::TallyRuntime::default()
        .wire_gate_config()
        .clone()
        .with_retry(WireRetryPolicy::new(Duration::from_millis(50), budget).unwrap());
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(wire.clone());
    let request = || {
        crate::tally::agent_read_request::AgentReadRequest::parse(
            super::super::super::read_profiles::render_agent_company_high_water(
                &bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("Test Co")
                    .unwrap(),
            ),
        )
        .unwrap()
    };
    let hold = || {
        FileWireGate::new(wire.root().clone(), endpoint.clone())
            .try_acquire()
            .unwrap()
    };
    let busy = |result: &anyhow::Result<String>| {
        wire_refusal(result.as_ref().expect_err("the read sends nothing"))
            == Some(WireRefusal::Busy)
    };

    // How many reads a call made is counted, not timed (#998): an upper bound on
    // elapsed time fails on a loaded runner although the code is right. The
    // lower bounds stay, because a wait can only add to elapsed time.
    async fn reads_of(
        server: &Server,
        reads: std::sync::Arc<std::sync::Mutex<Vec<Option<Duration>>>>,
        request: crate::tally::agent_read_request::AgentReadRequest,
        call_started: Instant,
    ) -> (anyhow::Result<String>, Vec<Option<Duration>>) {
        let result = MARKS_READS
            .scope(
                std::sync::Arc::clone(&reads),
                server.read_marks_after_post(request, call_started),
            )
            .await;
        let reads = reads.lock().unwrap().clone();
        (result, reads)
    }
    let no_reads = || std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    // Freed once the retry has begun, not on a timer: the first read is refused
    // for its whole budget however late it starts, and the retry then reaches a
    // lock that is already released. A timer (budget plus 300 ms from the release
    // task's first poll) let a first read that started more than 300 ms after
    // that find the lock released and never retry (#1261). The wait is bounded,
    // so a missing retry fails the asserts below rather than hanging.
    let held = hold();
    let first_reads = no_reads();
    let release = tokio::spawn({
        let reads = std::sync::Arc::clone(&first_reads);
        async move {
            for _ in 0..2000 {
                if reads.lock().unwrap().len() >= 2 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            // 300 ms into the retry's wait, as before: the retry must keep polling,
            // not make one try. The wait budget is charged by pause length, so a
            // stall cannot spend it before this fires.
            tokio::time::sleep(Duration::from_millis(300)).await;
            drop(held);
        }
    });
    let started = Instant::now();
    let (result, reads) = reads_of(&server, first_reads, request(), Instant::now()).await;
    assert!(started.elapsed() >= budget);
    assert!(!busy(&result), "the retry must reach the wire: {result:?}");
    assert_eq!(reads, [None, Some(budget)]);
    release.await.unwrap();

    // Held throughout: refused once, after both budgets, never a third read.
    let _held = hold();
    let started = Instant::now();
    let (result, reads) = reads_of(&server, no_reads(), request(), Instant::now()).await;
    assert!(busy(&result));
    assert!(started.elapsed() >= budget * 2);
    assert_eq!(reads, [None, Some(budget)], "exactly one retry");

    // A call with no time left waits its first budget and retries nothing.
    let spent = Instant::now()
        .checked_sub(Duration::from_secs(44))
        .unwrap_or_else(Instant::now);
    let started = Instant::now();
    let (result, reads) = reads_of(&server, no_reads(), request(), spent).await;
    assert!(busy(&result));
    assert!(started.elapsed() >= budget);
    assert_eq!(reads, [None], "no retry");
}

/// A marks readback that failed after a sent post is named in the recorded
/// step doubt (#884): the doubt says the read was held back, and the verdict
/// stays doubt.
#[test]
fn a_failed_marks_readback_is_named_in_the_step_doubt() {
    let refused = anyhow::Error::new(bridge_tally_transport::TallyTransportError::WireRefused {
        refusal: bridge_tally_transport::WireRefusal::Busy,
    })
    .context("marks readback");
    assert_eq!(after_read_cause(&refused), "tally_endpoint_busy");
    assert_eq!(
        after_read_cause(&anyhow::anyhow!("something else")),
        "marks_readback_failed"
    );
    let directory = tempfile::tempdir().unwrap();
    let server = records_server(directory.path());
    server.record_post_checks_pending("batch-a", true).unwrap();
    server.record_batch_step_verdict_caused("batch-a", &Value::Null, Some("tally_endpoint_busy"));
    let imports = server.imports_dir().unwrap();
    let doubt: Value = serde_json::from_slice(
        &fs::read(super::super::batch_step_doubt_path(&imports, "batch-a")).unwrap(),
    )
    .unwrap();
    assert_eq!(doubt["state"], "unmatched");
    assert_eq!(doubt["cause"], "tally_endpoint_busy");
    let recorded = server.record_masters_verdict_for("batch-a", json!({"state":"unchanged"}), true);
    assert_eq!(
        post_doubt(Some(&recorded), 2).map(|(code, _)| code),
        Some("batch_step_unconfirmed")
    );
    // A verdict with no cause carries none.
    let other = tempfile::tempdir().unwrap();
    let server = records_server(other.path());
    server.record_post_checks_pending("batch-b", true).unwrap();
    server.record_batch_step_verdict_caused("batch-b", &Value::Null, None);
    let doubt: Value = serde_json::from_slice(
        &fs::read(super::super::batch_step_doubt_path(
            &server.imports_dir().unwrap(),
            "batch-b",
        ))
        .unwrap(),
    )
    .unwrap();
    assert!(doubt.get("cause").is_none());
}

#[test]
fn endpoint_lease_contention_keeps_negative_post_and_cancellation_results_uncertain() {
    let directory = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (mut line, mut endpoint) = batch();
    endpoint.port = listener.local_addr().unwrap().port();
    line.endpoint_origin = Some(super::super::super::canonical_loopback_origin(&endpoint).unwrap());
    let server = Server::new(crate::agent::Settings {
        endpoint,
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    server.append_import_ledger_while_admitted(&line).unwrap();
    let args = json!({"batch_id":&line.batch_id,"company_guid":&line.company_guid});
    let snapshot = server
        .latest_import_snapshot(&line.batch_id)
        .unwrap()
        .unwrap();
    let snapshot_lease = dispatch_lease::acquire_snapshot(&server.settings.endpoint).unwrap();

    assert_eq!(server.recorded_import_attempt(&args).unwrap(), Some(false));
    assert_eq!(
        server.post_failure_attempt_observation(&line.batch_id, &line.company_guid, None, None),
        None
    );
    let attempted = server.post_failure_attempt_observation(
        &line.batch_id,
        &line.company_guid,
        Some(&snapshot),
        None,
    );
    assert_eq!(attempted, Some(false));
    for code in ["import_admission_busy", "import_approval_declined"] {
        let outcome = post_failure_outcome(
            &line.batch_id,
            &line.company_guid,
            ToolFailure::from(code.to_string()),
            crate::agent::evidence_from_runtime_read(
                crate::tally::runtime::RuntimeReadEvidence::empty(),
            ),
            Some(&snapshot),
            None,
            attempted,
        );
        assert_eq!(outcome.payload["result"]["attempt_recorded"], false);
    }
    let cancellation = server.cancelled_import_for_response(&args).unwrap();
    assert_eq!(cancellation.payload["result"]["attempt_recorded"], false);
    drop(snapshot_lease);

    let writer_lease = dispatch_lease::acquire(&server.settings.endpoint).unwrap();
    assert!(server
        .post_failure_attempt_observation(&line.batch_id, &line.company_guid, Some(&snapshot), None)
        .is_none());
    let cancellation = server.cancelled_import_for_response(&args).unwrap();
    assert!(cancellation.payload["result"]["attempt_recorded"].is_null());
    drop(writer_lease);
    assert_eq!(
        server.post_failure_attempt_observation(
            &line.batch_id,
            &line.company_guid,
            Some(&snapshot),
            None,
        ),
        Some(false)
    );

    let mut wrong_endpoint = snapshot;
    wrong_endpoint.batch.endpoint_origin = Some("http://127.0.0.1:9".into());
    assert_eq!(
        server.post_failure_attempt_observation(
            &line.batch_id,
            &line.company_guid,
            Some(&wrong_endpoint),
            None,
        ),
        None
    );

    let lease = dispatch_lease::acquire(&server.settings.endpoint).unwrap();
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&line))
        .unwrap();
    let intent_snapshot = server
        .latest_import_snapshot(&line.batch_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        server.post_failure_attempt_observation(
            &line.batch_id,
            &line.company_guid,
            Some(&intent_snapshot),
            None,
        ),
        Some(true)
    );
    assert_eq!(
        server.post_failure_attempt_observation(
            &line.batch_id,
            &line.company_guid,
            None,
            Some(&dispatch_response("success", 1, 0)),
        ),
        Some(true)
    );
    drop(lease);
}

#[tokio::test]
async fn received_response_survives_an_injected_response_journal_failure() {
    let directory = tempfile::tempdir().unwrap();
    let (line, endpoint) = batch();
    let server = Server::new(crate::agent::Settings {
        endpoint,
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    server.append_import_ledger(&line).unwrap();
    let admission = server.lock_import_admission().unwrap();
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::dispatch(&line))
        .unwrap();
    drop(admission);

    let journal = directory.path().join("agent-import-ledger.jsonl");
    std::fs::rename(&journal, directory.path().join("preserved-ledger.jsonl")).unwrap();
    std::fs::create_dir(&journal).unwrap();
    let response = dispatch_response("success", 1, 0);
    let admission = server.lock_import_admission().unwrap();
    assert_eq!(
        server.append_import_record_while_admitted(&ledger::StatusRecord::response(
            &line,
            response.clone(),
        )),
        Err(ImportLedgerCode::Unavailable.into())
    );
    drop(admission);

    let outcome = post_failure_outcome(
        &line.batch_id,
        &line.company_guid,
        ToolFailure::from("import_ledger_unavailable".to_string()),
        crate::agent::evidence_from_runtime_read(
            crate::tally::runtime::RuntimeReadEvidence::empty(),
        ),
        None,
        Some(&response),
        Some(true),
    );
    let formatted = server.finish_tool_response(
        "post_import",
        &json!({"batch_id":line.batch_id,"company_guid":line.company_guid}),
        chrono::Utc::now(),
        Ok(outcome),
    );
    let mut output = Vec::new();
    std::fs::create_dir(server.settings.data_dir.join("agent-egress.jsonl")).unwrap();
    crate::agent::agent_protocol::finish_response(
        &server,
        &mut output,
        json!(7),
        Ok(formatted.value),
        Some(formatted.egress),
        formatted.recovery_batch_id,
        true,
    )
    .await
    .unwrap();
    let framed: Value = serde_json::from_slice(&output).unwrap();
    assert!(output.len() <= server.settings.max_bytes);
    assert_eq!(framed["error"]["message"], "egress_record_write_failed");
    let payload = &framed["error"]["data"];
    assert_eq!(payload["batch_id"], line.batch_id);
    assert_eq!(payload["attempt_recorded"], true);
    assert_eq!(payload["dispatch"]["state"], "reconciliation_required");
    assert_eq!(payload["dispatch"]["resent"], false);
    assert_eq!(
        payload["dispatch_response"]["request_sha256"],
        response.request_sha256
    );
    assert_eq!(
        payload["dispatch_response"]["response_sha256"],
        response.response_sha256
    );
    assert_eq!(
        payload["dispatch_response"]["outcome"]["application_status"],
        "success"
    );
    assert_eq!(
        payload["dispatch_response"]["outcome"]["counters"]["created"],
        1
    );
}

#[test]
fn current_dispatch_finalizer_marks_only_a_clean_response_posted() {
    let response = dispatch_response("success", 1, 0);
    let mut payload = json!({
        "result": {"counts": {"posted_verified": 1}, "duplicates": []}
    });
    finalize_current_dispatch(&mut payload, Some(&response), None, 1);
    assert_eq!(payload["result"]["dispatch"]["state"], "posted_verified");
    assert_eq!(
        payload["result"]["dispatch"]["response_state"],
        "response_clean"
    );
    assert_eq!(payload["result"]["dispatch"]["counters"]["created"], 1);
    assert!(payload["result"].get("error").is_none());
}

/// Tally's LINEERROR text rides in the response for a person to read and
/// changes no verdict: each finalizer gives the same state, response state
/// and error with the text as without it, for the captured partial commit
/// and for a hostile response past every bound. A clean response cannot carry
/// text at all, because a record never keeps more texts than its count.
#[test]
fn line_error_text_changes_no_dispatch_verdict_and_stays_small() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/import_line_error_partial_commit_live.utf16le.xml"
    );
    let xml = bridge_tally_protocol::decode_tally_xml_response_bytes_limited(
        bytes,
        "text/xml; charset=utf-16",
        bridge_tally_protocol::ExpectedTallyTextEncoding::Utf16Le,
        bytes.len(),
    )
    .expect("captured BOM-less UTF-16LE import response")
    .text;
    let with_outcome = |xml: &str| ledger::DispatchResponse {
        outcome: Some(bridge_tally_protocol::parse_import_outcome(xml).unwrap()),
        ..dispatch_response("success", 0, 0)
    };
    let partial = with_outcome(&xml);
    // A hostile response: more entries than are kept, each longer than is
    // kept, all of it control characters. Each becomes a three-byte U+FFFD,
    // never a six-byte JSON escape, and the total stays within 4,096 bytes.
    // That the text can never cause a refusal is pinned where the cap is
    // enforced (agent_response_tests.rs).
    let hostile_line_errors =
        format!("<LINEERROR>{}&quot;</LINEERROR>", "&#1;".repeat(600)).repeat(100);
    let hostile = with_outcome(&format!(
        "<RESPONSE>{hostile_line_errors}<CREATED>1</CREATED><ALTERED>0</ALTERED>\
         <DELETED>0</DELETED><IGNORED>0</IGNORED><ERRORS>0</ERRORS><CANCELLED>0</CANCELLED>\
         <EXCEPTIONS>100</EXCEPTIONS></RESPONSE>"
    ));
    let without_text = |response: &ledger::DispatchResponse| {
        let mut saved = serde_json::to_value(response).unwrap();
        saved["outcome"]
            .as_object_mut()
            .unwrap()
            .remove("tally_line_errors");
        serde_json::from_value::<ledger::DispatchResponse>(saved).unwrap()
    };
    let current: fn(&mut Value, Option<&ledger::DispatchResponse>) =
        |payload, response| finalize_current_dispatch(payload, response, None, 1);
    let previous: fn(&mut Value, Option<&ledger::DispatchResponse>) =
        |payload, response| finalize_previous_attempt_reconciliation(payload, response, None, 1);
    for response in [&partial, &hostile] {
        let kept = response.outcome.as_ref().unwrap().tally_line_errors();
        assert!(!kept.is_empty());
        let stripped = without_text(response);
        assert!(stripped
            .outcome
            .as_ref()
            .unwrap()
            .tally_line_errors()
            .is_empty());
        for finalize in [current, previous] {
            let verdict = |response: &ledger::DispatchResponse| {
                let mut payload =
                    json!({"result":{"counts":{"posted_verified":1},"duplicates":[]}});
                finalize(&mut payload, Some(response));
                payload
            };
            let shown = verdict(response);
            let bare = verdict(&stripped);
            for key in ["state", "response_state"] {
                assert_eq!(
                    shown["result"]["dispatch"][key],
                    bare["result"]["dispatch"][key]
                );
            }
            assert_eq!(shown["result"]["error"], bare["result"]["error"]);
            assert_eq!(
                shown["result"]["dispatch"]["state"],
                "reconciliation_required"
            );
            // The text is shown to the caller as kept, and the whole dispatch
            // report stays far under the default 200,000-byte response cap.
            assert_eq!(
                shown["result"]["dispatch"]["response"]["outcome"]["tally_line_errors"],
                serde_json::to_value(kept).unwrap()
            );
            let size = shown["result"]["dispatch"].to_string().len();
            assert!(size < 8 * 1024, "{size}");
        }
    }
}

#[test]
fn missing_counter_evidence_cannot_confirm_current_or_previous_dispatch() {
    // Mutate only the presence marker in saved response evidence. This tests
    // classification, not a newly claimed live response profile.
    for missing in [
        "legacy",
        "created",
        "altered",
        "deleted",
        "ignored",
        "errors",
        "cancelled",
        "exceptions",
        "exception_marker",
    ] {
        let mut saved = serde_json::to_value(dispatch_response("success", 1, 0)).unwrap();
        match missing {
            "legacy" => {
                saved["outcome"]["counters"]
                    .as_object_mut()
                    .unwrap()
                    .remove("counter_presence");
            }
            "exception_marker" => saved["outcome"]["exceptions_were_reported"] = json!(false),
            counter => saved["outcome"]["counters"]["counter_presence"][counter] = json!(false),
        }
        let response: ledger::DispatchResponse = serde_json::from_value(saved).unwrap();
        let current: fn(&mut Value, Option<&ledger::DispatchResponse>) =
            |payload, response| finalize_current_dispatch(payload, response, None, 1);
        let previous: fn(&mut Value, Option<&ledger::DispatchResponse>) = |payload, response| {
            finalize_previous_attempt_reconciliation(payload, response, None, 1)
        };
        for finalize in [current, previous] {
            let mut payload = json!({"result":{"counts":{"posted_verified":1},"duplicates":[]}});
            finalize(&mut payload, Some(&response));
            assert_eq!(
                payload["result"]["dispatch"]["state"],
                "reconciliation_required"
            );
            assert_eq!(
                payload["result"]["dispatch"]["response_state"],
                "response_not_clean"
            );
            assert_eq!(
                payload["result"]["error"]["code"],
                "import_reconciliation_required"
            );
            assert!(render_proof_markdown(&payload["result"]).contains("does not confirm posting"));
        }
    }
}

#[test]
fn post_date_refusal_retains_the_completed_profile_probe_evidence() {
    let (mut line, _) = batch();
    line.vouchers[0].date = bridge_tally_core::TallyDate::parse("20260907").unwrap();
    let payload = ImportPayload {
        company_guid: line.company_guid.clone(),
        vouchers: line.vouchers,
        amends_batch_id: None,
    };
    let profile_evidence = Evidence {
        request_sha256: "profile-request".into(),
        response_sha256: "profile-response".into(),
        bytes: 42,
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    };
    let profile = ImportProfileObservation {
        qualification: Ok(()),
        evidence: profile_evidence.clone(),
        observed_profile: json!({}),
        admission_key: ("tallyprime".into(), "education".into()),
    };
    let mut accumulated = Evidence {
        request_sha256: String::new(),
        response_sha256: String::new(),
        bytes: 0,
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    };
    let expected = combine_evidence(accumulated.clone(), profile_evidence);
    assert_eq!(
        validate_post_profile_with_evidence(&payload, &profile, &mut accumulated).unwrap_err(),
        ImportPayloadCode::EducationDateUnsupported
    );
    assert_eq!(accumulated.request_sha256, expected.request_sha256);
    assert_eq!(accumulated.response_sha256, expected.response_sha256);
    assert_eq!(accumulated.bytes, expected.bytes);
}

#[test]
fn absence_is_required_before_a_first_attempt() {
    for payload in [
        json!({}),
        json!({"counts":{"posted_verified":1},"vouchers":[{}]}),
        json!({"counts":{"not_found":1},"vouchers":[]}),
        json!({"result":{"counts":{"not_found":1},"vouchers":[{}]}}),
    ] {
        assert_eq!(
            require_absent_verification_result(&payload, 1).unwrap_err(),
            ImportPostCode::PreexistingIdentity
        );
    }
    assert!(require_absent_verification_result(
        &json!({"counts":{"not_found":1},"vouchers":[{}]}),
        1
    )
    .is_ok());
}

/// #2062: the cancel candidate of each voucher of a saved batch is its native
/// request with only the `ACTION` changed.
#[test]
fn the_cancel_candidate_of_a_saved_batch_changes_only_its_actions() {
    let (line, _) = batch();
    let pairs = line
        .vouchers
        .iter()
        .map(|voucher| (voucher, Uuid::new_v4()))
        .collect::<Vec<_>>();
    super::super::cancel::tests::assert_cancel_changes_only_the_action(
        "Synthetic Accounts",
        &pairs,
    );
}

/// A native post sends a fresh REMOTEID and a print-ready narration with no
/// `[BRIDGE:…]` tag (owner decision, 2026-09-28); everything else is the
/// reviewed public file byte for byte. The public file keeps its tag.
#[test]
fn native_request_uses_a_private_remote_identity_and_an_untagged_narration() {
    let (line, _) = batch();
    let voucher = &line.vouchers[0];
    let public = render_import_xml(
        &crate::synthetic_company_name("Synthetic Accounts"),
        &line.vouchers,
        &line.batch_id,
    );
    let first = render_native_vouchers_xml(
        &crate::synthetic_company_name("Synthetic Accounts"),
        std::iter::once((voucher, Uuid::new_v4())),
    );
    let second = render_native_vouchers_xml(
        &crate::synthetic_company_name("Synthetic Accounts"),
        std::iter::once((voucher, Uuid::new_v4())),
    );
    let tag = format!(
        " [BRIDGE:{}]",
        import_identity(&line.batch_id, &voucher.bridge_txn_id)
    );
    assert_eq!(
        public.matches(tag.as_str()).count(),
        1,
        "the public file keeps its tag"
    );
    assert!(!first.contains("[BRIDGE:") && !second.contains("[BRIDGE:"));
    let remote_id = |xml: &str| {
        let mut reader = quick_xml::Reader::from_str(xml);
        loop {
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Start(tag) if tag.name().as_ref() == "VOUCHER" => {
                    let attribute = tag
                        .attributes()
                        .map(Result::unwrap)
                        .find(|attribute| attribute.key.as_ref() == "REMOTEID")
                        .unwrap();
                    break Uuid::parse_str(&attribute.value).unwrap();
                }
                quick_xml::events::Event::Eof => panic!("voucher missing"),
                _ => {}
            }
        }
    };
    let public_id = remote_id(&public);
    let first_id = remote_id(&first);
    let second_id = remote_id(&second);
    assert_ne!(first_id, public_id);
    assert_ne!(second_id, public_id);
    assert_ne!(first_id, second_id);
    // Only the client mutation selector and the tag change; accounting,
    // company and narration text remain byte-for-byte the reviewed public file.
    let untagged_public = public.replace(tag.as_str(), "");
    assert_eq!(
        first.replace(
            &format!("REMOTEID=\"{first_id}\""),
            &format!("REMOTEID=\"{public_id}\"")
        ),
        untagged_public
    );
    assert_eq!(
        second.replace(
            &format!("REMOTEID=\"{second_id}\""),
            &format!("REMOTEID=\"{public_id}\"")
        ),
        untagged_public
    );
    assert_eq!(sha256_hex(public.as_bytes()), line.sha256);
}

#[test]
fn native_post_refuses_supplied_numbers_without_disabling_manual_files() {
    let (mut line, endpoint) = batch();
    assert!(require_native_numbering(&line.vouchers[0]).is_ok());
    line.vouchers[0].voucher_number = Some("MANUAL-1".into());
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    assert_eq!(
        admit_saved_journal(&line, &endpoint).err(),
        Some(FailureCode::from(
            ImportPostCode::NumberedJournalUnsupported
        ))
    );
}

/// bridge#626 over a batch: a folded twin of a ledger named only by the
/// SECOND voucher refuses the post, before approval and again in the queue.
/// Both checks read every voucher's ledgers, not the first voucher's. The
/// twin is the same test-local rewrite of the capture as the single-voucher
/// test (an unrelated ledger renamed `Cash` plus CR LF), no evidence of Tally
/// behaviour.
/// #815 (review P3): a cash-in-hand ledger rides only on a bank voucher, so a
/// Journal recording one, which the queue would read with no group collection
/// and so never check, is refused as a wiring fault. The captured reads are
/// the folded-twin test's, which admit the same Journal recording none.
#[test]
fn a_journal_recording_a_cash_in_hand_ledger_is_refused_by_the_queue() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let decode = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let captured = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ));
    let catalogue = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    // Voucher 1 names no ledger with a twin; only voucher 2 names `Cash`.
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-00000000-0000-4000-8000-000000000626",
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["TWIN-1","TWIN-2"],
        "date_from":"20260907", "date_to":"20260907", "sha256":"e39eb3c0bfe53144bdd9c0f4afcb88c3d63a2050214233ee77465d42a54245ef",
        "built_at":"2026-09-06T21:40:26.641Z", "status":"built", "cash_in_hand_ledgers":[{"bridge_txn_id":"TWIN-2","ledger":"Cash"}], "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[
            {"bridge_txn_id":"TWIN-1","date":"20260907","voucher_type":"Journal",
             "narration":"first","reference":null,"voucher_number":null,
             "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"3.00","side":"Dr"},
                {"ledger":"Café Naïve Traders","amount":"3.00","side":"Cr"}]},
            {"bridge_txn_id":"TWIN-2","date":"20260907","voucher_type":"Journal",
             "narration":"second","reference":null,"voucher_number":null,
             "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"5.00","side":"Dr"},
                {"ledger":"Cash","amount":"5.00","side":"Cr"}]}]
    }))
    .unwrap();
    let payload = ImportPayload {
        company_guid: company_guid.into(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    };
    let requested = requested_ledger_names(&payload);
    assert_eq!(
        requested,
        ["Bridge Nested Debtor WR4", "Café Naïve Traders", "Cash"],
        "every voucher's ledgers"
    );
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(requested.clone())
    .unwrap();
    let recheck = |catalogue: &str| {
        recheck_import_admission(
            &line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            catalogue,
            None,
            &single_currency,
            &ledger_binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    let error = recheck(&catalogue).expect_err("a recorded cash ledger without a bank voucher");
    assert_eq!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::AdmissionInconsistent)
    );
}

#[test]
fn a_folded_twin_named_only_by_a_later_voucher_refuses_the_batch() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let decode = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let captured = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ));
    let catalogue = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    // Voucher 1 names no ledger with a twin; only voucher 2 names `Cash`.
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-00000000-0000-4000-8000-000000000626",
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["TWIN-1","TWIN-2"],
        "date_from":"20260907", "date_to":"20260907", "sha256":"e39eb3c0bfe53144bdd9c0f4afcb88c3d63a2050214233ee77465d42a54245ef",
        "built_at":"2026-09-06T21:40:26.641Z", "status":"built", "cash_in_hand_ledgers":[], "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[
            {"bridge_txn_id":"TWIN-1","date":"20260907","voucher_type":"Journal",
             "narration":"first","reference":null,"voucher_number":null,
             "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"3.00","side":"Dr"},
                {"ledger":"Café Naïve Traders","amount":"3.00","side":"Cr"}]},
            {"bridge_txn_id":"TWIN-2","date":"20260907","voucher_type":"Journal",
             "narration":"second","reference":null,"voucher_number":null,
             "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"5.00","side":"Dr"},
                {"ledger":"Cash","amount":"5.00","side":"Cr"}]}]
    }))
    .unwrap();
    let payload = ImportPayload {
        company_guid: company_guid.into(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    };
    let requested = requested_ledger_names(&payload);
    assert_eq!(
        requested,
        ["Bridge Nested Debtor WR4", "Café Naïve Traders", "Cash"],
        "every voucher's ledgers"
    );
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(requested.clone())
    .unwrap();
    let recheck_bound = |catalogue: &str, binding: &_| {
        recheck_import_admission(
            &line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            catalogue,
            None,
            &single_currency,
            binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    let recheck = |catalogue: &str| recheck_bound(catalogue, &ledger_binding);
    // Control: the captured catalogue holds no twin of any named ledger.
    recheck(&catalogue).expect("no twin, so the queued batch is admitted");
    assert_eq!(
        catalogue.matches("WR2 Sales").count(),
        2,
        "name and NAME.LIST"
    );
    let twinned = catalogue.replace("WR2 Sales", "Cash&#13;&#10;");
    // Before approval, the post checks the names requested across the batch.
    let twinned_parents = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &twinned,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap();
    assert!(!super::super::folded_twins(
        &requested,
        twinned_parents.parents(),
        twinned_parents.aliases()
    )
    .is_empty());
    // In the queue, the recheck reads every voucher's ledgers again.
    let error = recheck(&twinned).expect_err("a twin of voucher 2's ledger must refuse the batch");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::LedgerFoldedTwin)
    ));
    // This batch is Journals, not the measured shape, so naming the other
    // ledger in the binding does not let it on (#626).
    let shown = twinned_parents
        .bind_selected(requested.iter().cloned().chain(["Cash\r\n".to_string()]))
        .unwrap();
    let error = recheck_bound(&twinned, &shown).expect_err("not the measured shape");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::LedgerFoldedTwin)
    ));
}

/// #1688: a ledger whose ALIAS folds equal to a named ledger is a twin too, and
/// the queue's recheck after approval refuses the batch for it. The alias is added to the
/// captured catalogue's text (a state Tally's own screen refused in the cases
/// tried, so the capture cannot hold one). Without the aliases handed to the
/// check, the same catalogue shows no twin, so the queue's call site is pinned.
/// The check before approval (`agent_import_post.rs`, the post's own twin
/// check) has no test of its own through its caller.
#[test]
fn an_alias_that_folds_equal_to_a_named_ledger_refuses_the_batch_in_the_queue() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let decode = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let captured = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ));
    let catalogue = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    // Built from parts: a batch id here is a fixed shape of a synthetic batch, not a value to scan.
    let batch_id = format!("bridge-{:08}-{:04}-4000-8000-{:012}", 0, 0, 626);
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":batch_id,
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["ALIAS-1"],
        "date_from":"20260907", "date_to":"20260907", "sha256":"e39eb3c0bfe53144bdd9c0f4afcb88c3d63a2050214233ee77465d42a54245ef",
        "built_at":"2026-09-06T21:40:26.641Z", "status":"built", "cash_in_hand_ledgers":[], "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[
            {"bridge_txn_id":"ALIAS-1","date":"20260907","voucher_type":"Journal",
             "narration":"first","reference":null,"voucher_number":null,
             "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"5.00","side":"Dr"},
                {"ledger":"Cash","amount":"5.00","side":"Cr"}]}]
    }))
    .unwrap();
    let payload = ImportPayload {
        company_guid: company_guid.into(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    };
    let requested = requested_ledger_names(&payload);
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(requested.clone())
    .unwrap();
    let recheck = |catalogue: &str| {
        recheck_import_admission(
            &line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            catalogue,
            None,
            &single_currency,
            &ledger_binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    recheck(&catalogue).expect("no alias, so the queued batch is admitted");
    let aliased = catalogue.replacen(
        "<NAME>WR2 Sales</NAME>",
        "<NAME>WR2 Sales</NAME><NAME>CASH</NAME>",
        1,
    );
    assert_ne!(aliased, catalogue, "the alias was added");
    let parsed = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &aliased,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap();
    assert_eq!(parsed.aliases().count(), 1, "the one alias was read");
    assert!(
        super::super::folded_twins(&requested, parsed.parents(), std::iter::empty()).is_empty(),
        "without its aliases the catalogue shows no twin"
    );
    assert!(!super::super::folded_twins(&requested, parsed.parents(), parsed.aliases()).is_empty());
    let error =
        recheck(&aliased).expect_err("an alias twin of a named ledger must refuse the batch");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::LedgerFoldedTwin)
    ));
}

/// #1234: the catalogue the queue re-reads after approval carries
/// each ledger's flag, so a named ledger switched to bill-wise since the build,
/// with no approval for it, is refused before the post; an approved one passes
/// whether it stays bill-wise or is switched off.
#[test]
fn a_named_ledger_switched_to_bill_wise_since_the_build_is_refused_by_the_queue() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let decode = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let captured = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ));
    let capture = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let flagged = |bill_wise: &[&str]| {
        crate::agent::agent_import::tests::with_bill_wise_flags(&capture, bill_wise)
    };
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    let line_with = |approved: serde_json::Value| -> ImportLedgerLine {
        serde_json::from_value(json!({
            "batch_id":"bridge-00000000-0000-4000-8000-000000001234",
            "identity_scheme":"batch_v1", "company_guid":company_guid,
            "txn_ids":["BW-1"],
            "date_from":"20260907", "date_to":"20260907", "sha256":"e39eb3c0bfe53144bdd9c0f4afcb88c3d63a2050214233ee77465d42a54245ef",
            "built_at":"2026-10-06T00:00:00Z", "status":"built", "cash_in_hand_ledgers":[],
            "on_account_approved": approved,
            "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
            "vouchers":[
                {"bridge_txn_id":"BW-1","date":"20260907","voucher_type":"Journal",
                 "narration":"first","reference":null,"voucher_number":null,
                 "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"3.00","side":"Dr"},
                    {"ledger":"Cash","amount":"3.00","side":"Cr"}]}]
        }))
        .unwrap()
    };
    let none_approved = line_with(json!([]));
    let party_approved =
        line_with(json!([{"ledger":"Bridge Nested Debtor WR4","party_digest":"a".repeat(64)}]));
    let payload = ImportPayload {
        company_guid: company_guid.into(),
        vouchers: none_approved.vouchers.clone(),
        amends_batch_id: None,
    };
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &flagged(&[]),
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(requested_ledger_names(&payload))
    .unwrap();
    let recheck = |line: &ImportLedgerLine, catalogue: &str| {
        recheck_import_admission(
            line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            catalogue,
            None,
            &single_currency,
            &ledger_binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    // Control: nothing bill-wise at the build and nothing now.
    recheck(&none_approved, &flagged(&[])).expect("no change, so the queued batch is admitted");
    // Switched to bill-wise since the build, with no approval for it.
    let error = recheck(&none_approved, &flagged(&["Bridge Nested Debtor WR4"]))
        .expect_err("a ledger that became bill-wise unseen must refuse the batch");
    assert_eq!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::BillWiseChanged)
    );
    // Another ledger of the book switching is not this batch's concern.
    recheck(&none_approved, &flagged(&["Café Naïve Traders"])).expect("an unnamed ledger");
    // An approval for a different ledger does not cover the named one.
    let other_approved = line_with(json!([{"ledger":"Cash","party_digest":"a".repeat(64)}]));
    let error = recheck(&other_approved, &flagged(&["Bridge Nested Debtor WR4"]))
        .expect_err("an approval for another ledger");
    assert_eq!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::BillWiseChanged)
    );
    // Approved at the build: bill-wise still, or switched off, both pass.
    recheck(&party_approved, &flagged(&["Bridge Nested Debtor WR4"]))
        .expect("an approved party that is still bill-wise");
    recheck(&party_approved, &flagged(&[])).expect("an approved party switched off");
    // A V1 answer has no flag: the recheck cannot read it, never as "off".
    let v1 = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue.utf16le.xml"
    ));
    let error = recheck(&none_approved, &v1).expect_err("a catalogue without the flag");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::CatalogueUnreadable(
            bridge_tally_protocol::StandardLedgerCatalogError::BillWiseFlagMissing
        ))
    ));
}

/// #815: the queue refuses a record written before its cash-in-hand ledgers
/// were, by its typed variant, before reading anything it was handed: there is
/// nothing to check again, so the batch must be rebuilt.
#[test]
fn a_record_without_cash_in_hand_ledgers_is_refused_by_the_queue() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-00000000-0000-4000-8000-000000000815",
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["contra-815"],
        "date_from":"20260901", "date_to":"20260901", "sha256":"",
        "built_at":"2026-10-05T00:00:00Z", "status":"built",
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[{"bridge_txn_id":"contra-815","date":"20260901","voucher_type":"Contra",
            "entries":[{"ledger":"Cash","amount":"5.00","side":"Dr"},
                {"ledger":"WR2 Sales","amount":"5.00","side":"Cr"}]}]
    }))
    .unwrap();
    assert_eq!(line.cash_in_hand_ledgers, None);
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    );
    let catalogue = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(vec!["Cash".to_string(), "WR2 Sales".to_string()])
    .unwrap();
    // Every read it is handed is empty: the refusal comes before any of them.
    let error = recheck_import_admission(
        &line,
        &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
        "",
        "",
        "",
        None,
        "",
        &ledger_binding,
        InvoiceIdentity::ByNumber,
        None,
        None,
    )
    .expect_err("a record without the field must be refused");
    assert_eq!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::CashLedgersNotRecorded)
    );
}

/// #1234: the queue refuses a record written before its bill-wise approvals
/// were, by its own typed variant and not the cash one, before reading
/// anything it was handed.
#[test]
fn a_record_without_bill_wise_approvals_is_refused_by_the_queue() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-00000000-0000-4000-8000-000000001234",
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["contra-1234"],
        "date_from":"20260901", "date_to":"20260901", "sha256":"",
        "built_at":"2026-10-05T00:00:00Z", "status":"built", "cash_in_hand_ledgers":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[{"bridge_txn_id":"contra-1234","date":"20260901","voucher_type":"Contra",
            "entries":[{"ledger":"Cash","amount":"5.00","side":"Dr"},
                {"ledger":"WR2 Sales","amount":"5.00","side":"Cr"}]}]
    }))
    .unwrap();
    assert_eq!(line.cash_in_hand_ledgers, Some(Vec::new()));
    assert_eq!(line.on_account_approved, None);
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    );
    let catalogue = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(vec!["Cash".to_string(), "WR2 Sales".to_string()])
    .unwrap();
    let error = recheck_import_admission(
        &line,
        &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
        "",
        "",
        "",
        None,
        "",
        &ledger_binding,
        InvoiceIdentity::ByNumber,
        None,
        None,
    )
    .expect_err("a record without the field must be refused");
    assert_eq!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::BillWiseNotRecorded)
    );
}

/// #1234: only a batch about to be posted is refused for the missing record.
/// Reconciling one that was already sent stays possible, since the integrity
/// check does not look at it.
#[test]
fn a_saved_batch_without_bill_wise_approvals_is_refused_to_post_but_not_to_reconcile() {
    let (mut line, endpoint) = batch();
    assert!(line.on_account_approved.is_some());
    assert!(admit_saved_journal(&line, &endpoint).is_ok());
    line.on_account_approved = None;
    assert_eq!(
        admit_saved_journal(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::BatchPredatesBillWiseRecord)
    );
    assert!(admit_saved_journal_integrity(&line, &endpoint).is_ok());
}

#[test]
fn queued_absence_recheck_distinguishes_an_attributed_journal_from_a_new_candidate() {
    let company_guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    );
    let captured = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-6c79872c-aab6-4be5-a181-18182c8148be",
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["BRIDGE_MCP_LIVE_20260906_A1"],
        "date_from":"20260907", "date_to":"20260907", "sha256":"e39eb3c0bfe53144bdd9c0f4afcb88c3d63a2050214233ee77465d42a54245ef",
        "built_at":"2026-09-06T21:40:26.641Z", "status":"built", "cash_in_hand_ledgers":[], "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[{"bridge_txn_id":"BRIDGE_MCP_LIVE_20260906_A1","date":"20260907",
            "voucher_type":"Journal","narration":"Bridge MCP batch namespace qualification",
            "reference":null,"voucher_number":null,
            "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"12.61","side":"Dr"},
                {"ledger":"Cash","amount":"12.61","side":"Cr"}]}]
    }))
    .unwrap();
    let catalogue_bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    );
    let catalogue = String::from_utf16(
        &catalogue_bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(requested_ledger_names(&ImportPayload {
        company_guid: company_guid.into(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    }))
    .unwrap();
    let error = recheck_import_admission(
        &line,
        &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
        &captured,
        &captured,
        &catalogue,
        None,
        &single_currency,
        &ledger_binding,
        InvoiceIdentity::ByNumber,
        None,
        None,
    )
    .expect_err("captured attributed Journal must block the queued native attempt");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::PreexistingIdentity)
    ));

    // Change the expected local batch, not the captured Tally source. Neither
    // attribution nor accounting content now matches the captured Journal.
    let mut absent = line;
    absent.batch_id = "bridge-00000000-0000-4000-8000-000000000003".into();
    for entry in &mut absent.vouchers[0].entries {
        entry.amount = ImportAmount::parse("12.62").unwrap();
    }
    recheck_import_admission(
        &absent,
        &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
        &captured,
        &captured,
        &catalogue,
        None,
        &single_currency,
        &ledger_binding,
        InvoiceIdentity::ByNumber,
        None,
        None,
    )
    .expect("paired captured source establishes absence of the new candidate");

    // bridge#626: a ledger added since approval that folds equal to a named one
    // refuses the queued post. The catalogue is a test-local rewrite of the
    // capture, an unrelated ledger renamed `Cash` plus CR LF, and no evidence
    // of Tally behaviour. The named ledgers' binding is unchanged, so only the
    // twin check can refuse it.
    assert_eq!(
        catalogue.matches("WR2 Sales").count(),
        2,
        "name and NAME.LIST"
    );
    let twinned = catalogue.replace("WR2 Sales", "Cash&#13;&#10;");
    let error = recheck_import_admission(
        &absent,
        &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
        &captured,
        &captured,
        &twinned,
        None,
        &single_currency,
        &ledger_binding,
        InvoiceIdentity::ByNumber,
        None,
        None,
    )
    .expect_err("a folded twin added since approval must refuse the queued post");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::LedgerFoldedTwin)
    ));

    // A bank voucher is classified from the group collection read beside the
    // catalogue. Without that read the queue refuses rather than post on half
    // a check, and a Journal that somehow carries one is a wiring fault too.
    let groups_bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-party-groups.utf16le.xml"
    );
    let groups = String::from_utf16(
        &groups_bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let mut payment = absent.clone();
    payment.vouchers[0].voucher_type = VoucherType::Payment;
    payment.vouchers[0].reference = None;
    let recheck = |line: &ImportLedgerLine, groups: Option<&str>| {
        recheck_import_admission(
            line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            &catalogue,
            groups,
            &single_currency,
            &ledger_binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    recheck(&payment, Some(&groups)).expect("the captured masters classify this Payment");
    for (line, groups) in [(&payment, None), (&absent, Some(groups.as_str()))] {
        let error = recheck(line, groups).expect_err("a missing or stray group read must refuse");
        assert!(matches!(
            error.downcast_ref::<ApprovedImportAdmissionError>(),
            Some(ApprovedImportAdmissionError::AdmissionInconsistent)
        ));
    }

    // A pair the dialog named goes on in the queue, on the measured shape: this
    // Payment's debit ledger, its twin in the approved binding (#626). The same
    // twin outside the binding is refused.
    let debit = payment.vouchers[0]
        .entries
        .iter()
        .find(|entry| entry.side == EntrySide::Dr)
        .unwrap()
        .ledger
        .clone();
    let twin = catalogue.replace("WR2 Sales", &format!("{debit}&#13;&#10;"));
    let parents = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &twin,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap();
    let named = payment.vouchers[0]
        .entries
        .iter()
        .map(|entry| entry.ledger.clone())
        .collect::<Vec<_>>();
    let recheck_twin = |binding: &_| {
        recheck_import_admission(
            &payment,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            &twin,
            Some(&groups),
            &single_currency,
            binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    let shown = parents
        .bind_selected(named.iter().cloned().chain([format!("{debit}\r\n")]))
        .unwrap();
    recheck_twin(&shown).expect("the pair the dialog named");
    let unshown = parents.bind_selected(named).unwrap();
    let error = recheck_twin(&unshown).expect_err("a twin the dialog did not name");
    assert!(matches!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(ApprovedImportAdmissionError::LedgerFoldedTwin)
    ));
}

#[test]
fn the_whole_window_pre_post_request_is_admitted_on_the_verification_measurement() {
    // Review of #520. The request sent whole inside the dispatch lease is
    // admitted on what verify_import's read of the same window measured.
    let evidence = |bytes: usize| Evidence {
        request_sha256: String::new(),
        response_sha256: String::new(),
        bytes,
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    };
    let divided = [
        crate::agent::WindowPart {
            from: crate::agent::tally_date("20260801"),
            to: crate::agent::tally_date("20260815"),
            span: None,
        },
        crate::agent::WindowPart {
            from: crate::agent::tally_date("20260816"),
            to: crate::agent::tally_date("20260831"),
            span: None,
        },
    ];
    let budget = usize::try_from(crate::agent::WINDOW_READ_BUDGET_BYTES).unwrap();
    let light = crate::agent::WindowServed::of(&divided, &evidence(2 * budget), false);
    let heavy = crate::agent::WindowServed::of(&divided, &evidence(2 * budget + 2), false);
    assert_eq!(admit_post_window(Some(light)), Ok(()));
    assert_eq!(
        admit_post_window(Some(heavy)),
        Err(ImportPostCode::WindowNotBounded)
    );
    // A verification that reported nothing is refused, not assumed small.
    assert_eq!(
        admit_post_window(None),
        Err(ImportPostCode::WindowNotBounded)
    );
}

/// bridge#575. The post path used to compare a journal record only with
/// itself; the saved XML file Bridge built was never read. A record and file
/// that disagree must stop the post before anything is sent to Tally.
#[tokio::test]
async fn a_saved_xml_file_that_differs_from_the_record_is_refused_before_tally() {
    let directory = tempfile::tempdir().unwrap();
    let (mut line, mut endpoint) = batch();
    // Port 9 is not a Tally endpoint: a regression that reaches the network
    // fails there with a transport error, never with the codes below.
    endpoint.port = 9;
    line.endpoint_origin = Some(super::super::super::canonical_loopback_origin(&endpoint).unwrap());
    let server = Server::new(crate::agent::Settings {
        endpoint,
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    server.append_import_ledger(&line).unwrap();
    let path = server
        .imports_dir()
        .unwrap()
        .join(format!("{}.xml", line.batch_id));
    let args = json!({"company_guid":line.company_guid,"batch_id":line.batch_id});

    // The record is self-consistent; the file holds a different Journal.
    let mut other = line.vouchers.clone();
    other[0].entries[0].amount = ImportAmount::parse("99.00").unwrap();
    other[0].entries[1].amount = ImportAmount::parse("99.00").unwrap();
    fs::write(
        &path,
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &other,
            &line.batch_id,
        ),
    )
    .unwrap();
    assert!(admit_saved_journal_integrity(&line, &server.settings.endpoint).is_ok());
    assert_eq!(post_error(&server, &args).await, "import_batch_changed");

    fs::remove_file(&path).unwrap();
    assert_eq!(
        post_error(&server, &args).await,
        "import_persisted_file_unavailable"
    );

    // The exact file passes this check; the post then fails later, at the
    // network, because port 9 is not Tally.
    fs::write(
        &path,
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        ),
    )
    .unwrap();
    let later = post_error(&server, &args).await;
    assert!(
        !matches!(
            later.as_str(),
            "import_batch_changed" | "import_persisted_file_unavailable"
        ),
        "{later}"
    );
}

/// The error code a post reports, whether it failed before or inside its
/// operation (the latter comes back as an outcome whose result names the
/// error), and that no attempt was recorded.
async fn post_error(server: &Server, args: &Value) -> String {
    match server.post_import(args).await {
        Ok(outcome) => {
            let result = &outcome.payload["result"];
            assert_ne!(result["attempt_recorded"], json!(true), "{result}");
            result["error"]["code"]
                .as_str()
                .unwrap_or("unexpected_success")
                .to_string()
        }
        Err(failure) => failure.code,
    }
}

/// bridge#579. Tally deletes a voucher only by the client REMOTEID it was
/// created with and exports its own GUID in that attribute, so the native
/// post must record the REMOTEID it sends, with its request hash, before
/// sending. The recorded value must be exactly the one in the request bytes.
#[test]
fn the_dispatch_intent_records_the_remoteid_the_native_request_carries() {
    let (line, _) = batch();
    let remote_id = Uuid::new_v4();
    let request = native_post_request(&line, RemoteIds::from_ids(vec![remote_id])).unwrap();
    assert_eq!(request.remote_ids.as_slice(), [remote_id]);
    let sent = request
        .xml
        .split("<VOUCHER REMOTEID=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap();
    assert_eq!(request.xml.matches("REMOTEID=").count(), 1);
    assert_eq!(sent, remote_id.hyphenated().to_string());
    assert_eq!(
        request.request_sha256,
        sha256_hex(&bridge_tally_protocol::encode_tally_xml_request_utf16le(
            &request.xml
        ))
    );

    let intent =
        serde_json::to_value(ledger::StatusRecord::dispatch_for(&line, &request, None)).unwrap();
    assert_eq!(intent["native_remote_id"], json!(sent));
    assert_eq!(
        intent["native_request_sha256"],
        json!(request.request_sha256)
    );

    // Two posts never share a REMOTEID: reuse could make Tally upsert.
    let other = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    assert_ne!(other.remote_ids.as_slice(), request.remote_ids.as_slice());
    assert_ne!(other.request_sha256, request.request_sha256);
}

/// A Payment with one bank credit and `parties` debits named by `name`.
fn payment_with(parties: usize, name: impl Fn(usize) -> String) -> ImportLedgerLine {
    let (mut line, _) = batch();
    let voucher = &mut line.vouchers[0];
    voucher.voucher_type = VoucherType::Payment;
    voucher.reference = None;
    voucher.entries = (0..parties)
        .map(|index| ImportEntry {
            ledger: name(index),
            amount: ImportAmount::parse("1.00").unwrap(),
            side: EntrySide::Dr,
        })
        .chain(std::iter::once(ImportEntry {
            ledger: "Cash".into(),
            amount: ImportAmount::parse(&format!("{parties}.00")).unwrap(),
            side: EntrySide::Cr,
        }))
        .collect();
    line
}

/// The native dialog cannot scroll, so a preview past its caps is refused,
/// never truncated. Multi-entry bank vouchers reach the caps: seventeen fixed
/// lines plus one per entry, so seven entries fit 24 lines and eight do not.
#[test]
fn a_bank_preview_is_refused_at_each_cap_rather_than_truncated() {
    let (_, endpoint) = batch();
    let seven = admit_fresh_saved_voucher(&payment_with(6, |i| format!("Party {i}")), &endpoint)
        .expect("seven entries fit");
    assert_eq!(seven.lines().count(), 24, "{seven}");
    assert_eq!(
        admit_fresh_saved_voucher(&payment_with(7, |i| format!("Party {i}")), &endpoint)
            .unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    // One entry line is `Dr 1.00  "<name>"`: 11 characters around the name.
    let fits = admit_fresh_saved_voucher(&payment_with(1, |_| "N".repeat(89)), &endpoint)
        .expect("a 100-character line fits");
    assert!(
        fits.lines().any(|line| line.chars().count() == 100),
        "{fits}"
    );
    assert_eq!(
        admit_fresh_saved_voucher(&payment_with(1, |_| "N".repeat(90)), &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// An assistant's post adds the line that says when the post happens, so its
/// text holds one entry fewer: six entries of a bank voucher fit 24 lines and
/// seven do not.
#[test]
fn an_assistants_bank_preview_fits_one_entry_fewer() {
    let (_, endpoint) = batch();
    let six = agent_review_preview(&payment_with(5, |i| format!("Party {i}")), &endpoint)
        .expect("six entries fit");
    assert_eq!(six.lines().count(), 24, "{six}");
    assert_eq!(
        agent_review_preview(&payment_with(6, |i| format!("Party {i}")), &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// Grow a preview one character at a time with `build(pad)`: it fits up to some
/// size and is refused beyond it, never the other way round. The largest preview
/// that fit, and the refusal that followed it (`None` if none did by `max_pad`).
fn largest_fit(
    build: impl Fn(usize) -> Result<String, FailureCode>,
    max_pad: usize,
) -> (String, Option<FailureCode>) {
    let (mut fit, mut refusal) = (None, None);
    for pad in 0..=max_pad {
        match build(pad) {
            Ok(preview) => {
                assert!(refusal.is_none(), "a fit after a refusal, at pad {pad}");
                fit = Some(preview);
            }
            Err(code) => {
                refusal.get_or_insert(code);
            }
        }
    }
    (fit.expect("the smallest preview fits"), refusal)
}

/// A batch of two Payments over the same `parties` ledgers named by `names`, in
/// the company `company`.
fn payment_batch_with(names: &[String], company: &str) -> ImportLedgerLine {
    let mut line = payment_with(names.len(), |index| names[index].clone());
    line.company.as_mut().unwrap().name = company.into();
    let mut second = line.vouchers[0].clone();
    second.bridge_txn_id = "journal-test-2".into();
    line.vouchers.push(second);
    line.txn_ids.push("journal-test-2".into());
    refresh_batch_sha256(&mut line);
    line
}

/// The lengths of fields that grow together: `pad` more characters are dealt out
/// round-robin from `start`, and each field stops at its own cap, so the total
/// grows by one, or by nothing, per step.
fn grown_lengths(pad: usize, start: usize, caps: &[usize]) -> Vec<usize> {
    caps.iter()
        .enumerate()
        .map(|(field, cap)| {
            (start + pad / caps.len() + usize::from(field < pad % caps.len())).min(*cap)
        })
        .collect()
}

/// The longest length, up to 200, at which `fits` still holds.
fn widest(fits: impl Fn(usize) -> bool) -> usize {
    (1..=200)
        .take_while(|&length| fits(length))
        .last()
        .expect("fits at one character")
}

/// A name of `length` characters: a letter for `field`, so names differ, then
/// `filler`.
fn name_of(field: usize, length: usize, filler: &str) -> String {
    format!(
        "{}{}",
        char::from_u32(0x0915 + field as u32).expect("a Devanagari letter"),
        filler.repeat(length.saturating_sub(1))
    )
}

/// One Payment of six parties and a balancing ledger in a company, whose every
/// free-text field (the company, each entry's ledger, the narration and the
/// reference) has the length `lengths` gives: company, six parties, the balancing
/// ledger, narration, reference.
fn payment_of(lengths: &[usize]) -> ImportLedgerLine {
    let mut line = payment_with(6, |party| name_of(party, lengths[1 + party], "N"));
    line.company.as_mut().unwrap().name = name_of(9, lengths[0], "N");
    let voucher = &mut line.vouchers[0];
    voucher.entries.last_mut().unwrap().ledger = name_of(6, lengths[7], "N");
    voucher.narration = Some(name_of(7, lengths[8], "N"));
    voucher.reference = Some(name_of(8, lengths[9], "N"));
    refresh_batch_sha256(&mut line);
    line
}

/// The single-voucher preview's 1,600-character cap is exact: with every field
/// grown to its own width (the company and the balancing ledger as well as the
/// parties, narration and reference), a preview of exactly 1,600 characters in 24
/// lines fits and one more is refused. Branding the dialog text added characters
/// to every preview, so a preview near the cap is refused loudly, never cut, and
/// the boundary is pinned here.
#[test]
fn a_single_voucher_preview_fits_at_exactly_1600_characters_and_not_one_more() {
    let (_, endpoint) = batch();
    let fits = |lengths: &[usize]| admit_fresh_saved_voucher(&payment_of(lengths), &endpoint);
    let caps: Vec<usize> = (0..10)
        .map(|field| {
            widest(|length| {
                let mut lengths = vec![1; 10];
                lengths[field] = length;
                fits(&lengths).is_ok()
            })
        })
        .collect();
    let (fit, refusal) = largest_fit(|pad| fits(&grown_lengths(pad, 1, &caps)), 10 * 100);
    assert_eq!(fit.chars().count(), 1_600, "{fit}");
    assert_eq!(fit.lines().count(), 24, "{fit}");
    assert!(fit.lines().all(|line| line.chars().count() <= 100), "{fit}");
    assert_eq!(
        refusal,
        Some(FailureCode::from(ImportPostCode::ReviewTooLarge))
    );
}

/// The batch post preview's caps (3,200 characters, 7,000 bytes) against what 40
/// lines allow, with the company, all 22 parties and the balancing ledger grown to
/// their own width: ASCII names and three-byte names. At full width the preview
/// still fits all 40 lines and is under both caps (3,119 characters, 6,721 bytes
/// with three-byte names when measured), so the character and byte caps do not
/// bind for it: the line caps do. Measured, not derived: a change that lets this
/// preview grow past them fails here and needs its own boundary test.
#[test]
fn the_batch_post_preview_at_full_width_against_its_caps() {
    let (_, endpoint) = batch();
    for filler in ["N", "न"] {
        let fits = |lengths: &[usize]| {
            // The company, 22 parties and the balancing ledger.
            let names: Vec<String> = (0..22)
                .map(|party| name_of(party, lengths[1 + party], filler))
                .collect();
            let mut line = payment_batch_with(&names, &name_of(24, lengths[0], filler));
            for voucher in &mut line.vouchers {
                voucher.entries.last_mut().unwrap().ledger = name_of(23, lengths[23], filler);
            }
            refresh_batch_sha256(&mut line);
            review_preview_with(&line, &endpoint, &[])
        };
        let caps: Vec<usize> = (0..24)
            .map(|field| {
                widest(|length| {
                    let mut lengths = vec![1; 24];
                    lengths[field] = length;
                    fits(&lengths).is_ok()
                })
            })
            .collect();
        // A step whose lengths equal the last step's builds the same preview:
        // reuse its result, so every step is still checked.
        let last = std::cell::RefCell::new(None::<(Vec<usize>, Result<String, FailureCode>)>);
        let (fit, refusal) = largest_fit(
            |pad| {
                let lengths = grown_lengths(pad, 1, &caps);
                let mut last = last.borrow_mut();
                match &*last {
                    Some((previous, result)) if *previous == lengths => result.clone(),
                    _ => {
                        let result = fits(&lengths);
                        *last = Some((lengths, result.clone()));
                        result
                    }
                }
            },
            24 * 100,
        );
        assert_eq!(refusal, None, "every field at its width still fits");
        assert_eq!(fit.lines().count(), 40, "{fit}");
        assert!(
            fit.chars().count() < 3_200,
            "{} characters",
            fit.chars().count()
        );
        assert!(fit.len() < 7_000, "{} bytes", fit.len());
    }
}

fn captured_currencies(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn a_post_is_admitted_only_into_a_book_with_one_currency_master() {
    // Both single-master spellings measured on 7.1 are admitted, whatever the
    // base is called: the gate asks how many masters there are, not which.
    for single in [
        &include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
        )[..],
        &include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_legacy_live.utf16le.xml"
        )[..],
    ] {
        admit_post_currency(&captured_currencies(single)).expect("one master admits");
    }
    // The captured two-master book refuses, naming both masters as read.
    let multi = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_multi_live.utf16le.xml"
    ));
    let names = bridge_tally_protocol::native_outstandings::parse_company_currency(&multi)
        .unwrap()
        .names;
    assert_eq!(names.len(), 2, "{names:?}");
    assert_eq!(
        admit_post_currency(&multi),
        Err(ApprovedImportAdmissionError::MultiCurrencyBook { currencies: names })
    );
    // Kept out of every serialized output that carries the struct.
    let serialized = serde_json::to_value(
        bridge_tally_protocol::native_outstandings::parse_company_currency(&multi).unwrap(),
    )
    .unwrap();
    assert!(serialized.get("names").is_none(), "{serialized}");
    // No base can be named from a response that does not parse, from one with
    // no master, or from one whose only master has no NAME (which the parser
    // itself refuses). The last two are explicit edits of the one-master
    // capture, not live evidence.
    let single = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    // The row's own close: CMPINFO's `<CURRENCY>0</CURRENCY>` comes earlier.
    let row_start = single.find("<CURRENCY NAME=").unwrap();
    let row_end =
        row_start + single[row_start..].find("</CURRENCY>").unwrap() + "</CURRENCY>".len();
    let no_master = format!("{}{}", &single[..row_start], &single[row_end..]);
    assert_eq!(
        bridge_tally_protocol::native_outstandings::parse_company_currency(&no_master)
            .unwrap()
            .currency_count,
        0,
        "the edit must leave a readable collection with no master"
    );
    assert_eq!(single.matches(" NAME=\"I₹\"").count(), 1);
    let nameless = single.replace(" NAME=\"I₹\"", " NAME=\"\"");
    assert!(bridge_tally_protocol::native_outstandings::parse_company_currency(&nameless).is_err());
    for undetermined in ["<ENVELOPE/>", no_master.as_str(), nameless.as_str()] {
        assert_eq!(
            admit_post_currency(undetermined),
            Err(ApprovedImportAdmissionError::BaseCurrencyUndetermined),
            "{undetermined}"
        );
    }
}

#[test]
fn a_multi_currency_refusal_names_the_masters_in_plain_words_only_when_nothing_was_attempted() {
    let currencies = (1..=10).map(|n| format!("C{n}")).collect::<Vec<_>>();
    let refused = |attempted: Value| {
        let mut payload = json!({"result":{"attempt_recorded":attempted,
            "error":{"code":"import_multi_currency_unsupported","message":"generic"}}});
        name_refused_currencies(&mut payload, &currencies);
        payload["result"]["error"].clone()
    };
    let error = refused(json!(false));
    assert_eq!(
        error["message"],
        "This company has more than one currency defined (C1, C2, C3, C4, C5, C6, C7, C8 and 2 \
         more); ComplyEaze Bridge does not post into multi-currency books yet. Nothing was posted."
    );
    assert_eq!(error["currencies_seen"].as_array().unwrap().len(), 8);
    assert_eq!(error["currencies_total"], 10);
    // An unknown attempt keeps its instruction to reconcile.
    for attempted in [json!(true), Value::Null] {
        assert_eq!(refused(attempted)["message"], "generic");
    }
}

/// The captured catalogue's binding of `names`, as a post binds them.
fn captured_binding(names: &[&str]) -> bridge_tally_protocol::StandardLedgerCatalogBinding {
    let catalogue = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        "61c6de69-1748-461c-ad3f-162cb949df9f",
    )
    .unwrap()
    .bind_selected(names.iter().map(|name| name.to_string()))
    .unwrap()
}

fn recorded(pairs: &[(&str, &str)]) -> Vec<BoundLedger> {
    pairs
        .iter()
        .map(|(name, guid)| BoundLedger {
            name: name.to_string(),
            guid: guid.to_string(),
        })
        .collect()
}

#[test]
fn a_post_admits_only_the_ledgers_its_build_bound() {
    // The captured catalogue's GUIDs for these two ledgers.
    const A: &str = "61c6de69-1748-461c-ad3f-162cb949df9f-000000d5";
    const B: &str = "61c6de69-1748-461c-ad3f-162cb949df9f-0000001f";
    let now = captured_binding(&["Bridge Nested Debtor WR4", "Cash"]);
    // Same ledgers, same GUIDs (GUID case is not identity).
    assert_eq!(
        admit_build_binding(
            Some(&recorded(&[
                ("Cash", &B.to_uppercase()),
                ("Bridge Nested Debtor WR4", A)
            ])),
            &now
        ),
        Ok(())
    );
    // Cash renamed and a new Cash created since the build: named.
    assert_eq!(
        admit_build_binding(
            Some(&recorded(&[
                ("Bridge Nested Debtor WR4", A),
                ("Cash", "61c6de69-1748-461c-ad3f-162cb949df9f-000000ff")
            ])),
            &now
        ),
        Err(BuildBindingRefusal::Changed(vec!["Cash".into()]))
    );
    // A ledger the record does not hold is not admitted by name alone.
    assert_eq!(
        admit_build_binding(Some(&recorded(&[("Bridge Nested Debtor WR4", A)])), &now),
        Err(BuildBindingRefusal::Changed(vec!["Cash".into()]))
    );
    // Two ledgers that exchanged names since the build: every GUID is still
    // recorded, but under the other name, so both refuse.
    assert_eq!(
        admit_build_binding(
            Some(&recorded(&[("Cash", A), ("Bridge Nested Debtor WR4", B)])),
            &now
        ),
        Err(BuildBindingRefusal::Changed(vec![
            "Bridge Nested Debtor WR4".into(),
            "Cash".into()
        ]))
    );
    // A record built before binding existed has nothing to compare.
    assert_eq!(
        admit_build_binding(None, &now),
        Err(BuildBindingRefusal::Unbound)
    );
}

#[test]
fn a_record_without_ledger_identities_reads_as_built_before_binding() {
    // An older record, exactly as it was serialized: no `ledger_identities`.
    let (mut line, _) = batch();
    line.binding = LedgerBinding::bound(None);
    let json = serde_json::to_value(&line).unwrap();
    assert!(json.get("ledger_identities").is_none(), "{json}");
    assert!(json.get("ledger_identities_2").is_none(), "{json}");
    assert!(json.get("ledger_identities_3").is_none(), "{json}");
    assert!(json.get("ledger_identities_4").is_none(), "{json}");
    let reread: ImportLedgerLine = serde_json::from_value(json).unwrap();
    assert_eq!(reread.binding, LedgerBinding::Unbound);
    // And a current record keeps them across a round trip.
    line.binding = LedgerBinding::bound(Some(recorded(&[("Cash", "g")])));
    let reread: ImportLedgerLine =
        serde_json::from_value(serde_json::to_value(&line).unwrap()).unwrap();
    assert_eq!(reread.binding, line.binding);
}

/// Every key of a saved batch, by its path in the record, with every optional
/// record present.
fn record_key_paths(value: &Value, at: &str, into: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::Object(fields) => {
            for (key, inner) in fields {
                let path = if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                };
                record_key_paths(inner, &path, into);
                into.insert(path);
            }
        }
        Value::Array(items) => {
            for inner in items {
                record_key_paths(inner, &format!("{at}[]"), into);
            }
        }
        _ => {}
    }
}

/// A saved batch holds exactly these records, and its ledger binding is
/// written as `ledger_identities_3`, or as `ledger_identities_4` on a deposit
/// from the cash box, which alone carries `cash_projection`; never as the
/// `ledger_identities_2` that the releases after 0.4.2 read or the
/// `ledger_identities` that releases 0.3.0 to 0.4.2 read. Those releases
/// refuse a batch with no binding they can read and know nothing of the
/// cash-in-hand, bill-wise and statement records, so this name is what keeps
/// them from posting a batch saved here without those checks (ADR 0004).
/// Releases up to `mcp-v0.7.0` read `_3` and know nothing of the projection,
/// so `_4` is what keeps them from posting a deposit whose cash book they
/// cannot check, while every other batch stays one they read.
///
/// `withdrawn_skips` was added in the same unreleased change as `statement`
/// and the `_3` name, so no release holds `_3` without it.
///
/// If this test stops compiling or its list has to change because a field
/// was added, removed or renamed, the releases before that change will not
/// read the new record either: give the binding a new written name again on
/// the batches that carry the record (keeping every earlier name as a `serde`
/// alias) in the same change, and update the name here. A release that cannot check a
/// batch must find no binding in it.
///
/// The destructurings name every field and have no `..`, so a field added to
/// the record or to any struct it holds stops this compiling, whether or not
/// it is written when empty: the two records that made this necessary were
/// both optional and skipped when absent, which a list of written keys alone
/// would not have seen. It is a prompt to think, not a proof: naming the new
/// field here without renaming the binding passes. What neither part sees: a
/// new meaning for an existing field, or a new value of `status` or of a
/// mark's `kind`. A new variant of one of the record's enums is not seen
/// either; an older release is expected to fail to parse it and so refuse the
/// whole journal.
///
/// The `invoice` record of a Sales voucher did not rename the binding: it is
/// written on a Sales voucher only, and a release that does not know the
/// record does not know the Sales type either, so it fails to parse the line
/// and refuses the whole journal (releases up to 0.4.2 also find no binding
/// they read). The `original_invoice` record is the same: it is written on a
/// Credit Note or Debit Note only, which such a release does not know either.
#[test]
fn a_saved_batch_holds_exactly_these_records() {
    fn every_field_is_named(line: &ImportLedgerLine) {
        let ImportLedgerLine {
            batch_id: _,
            identity_scheme: _,
            amends_batch_id: _,
            company_guid: _,
            endpoint_origin: _,
            company,
            txn_ids: _,
            date_from: _,
            date_to: _,
            sha256: _,
            built_at: _,
            status: _,
            pre_import_mark,
            vouchers,
            binding,
            cash_in_hand_ledgers,
            on_account_approved,
            statement,
            withdrawn_skips: _,
        } = line;
        let ledgers = match binding {
            LedgerBinding::Unbound => None,
            LedgerBinding::Bound(ledgers) => Some(ledgers),
            LedgerBinding::CashBox {
                ledgers,
                projection:
                    CashProjectionRecord {
                        ledgers: _,
                        from: _,
                        to: _,
                        book_sha256: _,
                    },
            } => Some(ledgers),
        };
        if let Some(ImportCompanyTuple {
            name: _,
            guid: _,
            company_number: _,
            books_from: _,
        }) = company
        {}
        let PreImportMark {
            kind: _,
            value: _,
            master_value: _,
        } = pre_import_mark;
        for voucher in vouchers {
            let ImportVoucher {
                bridge_txn_id: _,
                date: _,
                voucher_type: _,
                narration: _,
                reference: _,
                voucher_number: _,
                invoice,
                entries,
            } = voucher;
            // One pattern names every field of the record and of what it holds.
            if let Some(super::super::invoice::InvoiceDetail {
                voucher_type_name: _,
                place_of_supply: _,
                round_off_ledger: _,
                e_invoice: _,
                original_invoice: _,
                supplier_bill_date: _,
                observed:
                    Some(super::super::invoice::InvoiceObserved {
                        voucher_type_guid: _,
                        party_gstin: _,
                        party_state: _,
                        party_registration_type: _,
                        party_bill_wise: _,
                        company_state: _,
                        sales_ledgers: _,
                        hsn_warnings,
                        supplier_ledger_months: _,
                    }),
            }) = invoice
            {
                for super::super::invoice::HsnWarning {
                    code: _,
                    ledger: _,
                    level: _,
                    characters: _,
                } in hsn_warnings
                {}
            }
            for entry in entries {
                let ImportEntry {
                    ledger: _,
                    amount: _,
                    side: _,
                } = entry;
            }
        }
        for bound in ledgers.into_iter().flatten() {
            let BoundLedger { name: _, guid: _ } = bound;
        }
        for cash in cash_in_hand_ledgers.iter().flatten() {
            let CashInHandLedger {
                bridge_txn_id: _,
                ledger: _,
            } = cash;
        }
        for approved in on_account_approved.iter().flatten() {
            let super::super::bill_wise::OnAccountApproved {
                ledger: _,
                party_digest: _,
            } = approved;
        }
        // the line holds the statement as the JSON it was written as; the
        // journal reader does not parse it, the fact builder does
        if let Some(recorded) = statement {
            let StatementFacts {
                bank_ledger_guid: _,
                coverage,
                contra_rows,
                skip_rows,
            } = serde_json::from_value(recorded.clone()).unwrap();
            if let Some(StatementWindow { from: _, to: _ }) = coverage {}
            for ContraRow {
                bridge_txn_id: _,
                reference: _,
                instrument: _,
                reversed_same_day: _,
            } in contra_rows
            {}
            for SkipRow {
                bridge_txn_id: _,
                date: _,
                amount: _,
                direction: _,
                other_ledger_guid: _,
                reference: _,
                instrument: _,
                reversed_same_day: _,
            } in skip_rows
            {}
        }
    }
    let (mut line, _) = batch();
    line.amends_batch_id = Some("bridge-00000000-0000-4000-8000-000000000009".into());
    line.binding = LedgerBinding::bound(Some(recorded(&[("Cash", "g")])));
    line.cash_in_hand_ledgers =
        serde_json::from_value(json!([{"bridge_txn_id":"journal-test","ledger":"Cash"}])).unwrap();
    line.on_account_approved =
        serde_json::from_value(json!([{"ledger":"Expense","party_digest":"a".repeat(64)}]))
            .unwrap();
    line.vouchers[0].voucher_number = Some("7".into());
    // Every key an invoice record can write, on a voucher of any type: only
    // the keys are pinned here.
    line.vouchers[0].invoice = serde_json::from_value(json!({
        "voucher_type_name":"Sales", "place_of_supply":"Rajasthan", "round_off_ledger":"Round Off",
        "observed":{"voucher_type_guid":"g", "party_gstin":"08ZZZZZ0000Z1ZQ",
            "party_state":"Rajasthan", "party_registration_type":"Regular",
            "party_bill_wise":true, "company_state":"Rajasthan", "sales_ledgers":["Sales"],
            "hsn_warnings":[{"code":"hsn_warning_not_six_digits","ledger":"Sales",
                "level":{"group":"Sales Sub"},"characters":4}]}
    }))
    .unwrap();
    line.statement = Some(statement_record(&StatementFacts {
        bank_ledger_guid: "g".into(),
        coverage: Some(StatementWindow {
            from: TallyDate::parse("20260901").unwrap(),
            to: TallyDate::parse("20260930").unwrap(),
        }),
        contra_rows: vec![ContraRow {
            bridge_txn_id: format!("st-20260901-{}", padn(1, 16)),
            reference: Some(p6(1, 12)),
            instrument: Some("000417".into()),
            reversed_same_day: true,
        }],
        skip_rows: vec![SkipRow {
            bridge_txn_id: format!("st-20260901-{}", padn(2, 16)),
            date: TallyDate::parse("20260901").unwrap(),
            amount: "500.00".into(),
            direction: RowDirection::Outflow,
            other_ledger_guid: "h".into(),
            reference: Some(p6(2, 12)),
            instrument: Some("000418".into()),
            reversed_same_day: true,
        }],
    }));
    line.withdrawn_skips = Some(vec![format!("st-20260901-{}", padn(2, 16))]);
    every_field_is_named(&line);
    let written = serde_json::to_value(&line).unwrap();
    let mut paths = std::collections::BTreeSet::new();
    record_key_paths(&written, "", &mut paths);
    assert_eq!(
        paths.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "amends_batch_id",
            "batch_id",
            "built_at",
            "cash_in_hand_ledgers",
            "cash_in_hand_ledgers[].bridge_txn_id",
            "cash_in_hand_ledgers[].ledger",
            "company",
            "company.books_from",
            "company.company_number",
            "company.guid",
            "company.name",
            "company_guid",
            "date_from",
            "date_to",
            "endpoint_origin",
            "identity_scheme",
            "ledger_identities_3",
            "ledger_identities_3[].guid",
            "ledger_identities_3[].name",
            "on_account_approved",
            "on_account_approved[].ledger",
            "on_account_approved[].party_digest",
            "pre_import_mark",
            "pre_import_mark.kind",
            "pre_import_mark.master_value",
            "pre_import_mark.value",
            "sha256",
            "statement",
            "statement.bank_ledger_guid",
            "statement.contra_rows",
            "statement.contra_rows[].bridge_txn_id",
            "statement.contra_rows[].instrument",
            "statement.contra_rows[].reference",
            "statement.contra_rows[].reversed_same_day",
            "statement.coverage",
            "statement.coverage.from",
            "statement.coverage.to",
            "statement.skip_rows",
            "statement.skip_rows[].amount",
            "statement.skip_rows[].bridge_txn_id",
            "statement.skip_rows[].date",
            "statement.skip_rows[].direction",
            "statement.skip_rows[].instrument",
            "statement.skip_rows[].other_ledger_guid",
            "statement.skip_rows[].reference",
            "statement.skip_rows[].reversed_same_day",
            "status",
            "txn_ids",
            "vouchers",
            "vouchers[].bridge_txn_id",
            "vouchers[].date",
            "vouchers[].entries",
            "vouchers[].entries[].amount",
            "vouchers[].entries[].ledger",
            "vouchers[].entries[].side",
            "vouchers[].invoice",
            "vouchers[].invoice.observed",
            "vouchers[].invoice.observed.company_state",
            "vouchers[].invoice.observed.hsn_warnings",
            "vouchers[].invoice.observed.hsn_warnings[].characters",
            "vouchers[].invoice.observed.hsn_warnings[].code",
            "vouchers[].invoice.observed.hsn_warnings[].ledger",
            "vouchers[].invoice.observed.hsn_warnings[].level",
            "vouchers[].invoice.observed.hsn_warnings[].level.group",
            "vouchers[].invoice.observed.party_bill_wise",
            "vouchers[].invoice.observed.party_gstin",
            "vouchers[].invoice.observed.party_registration_type",
            "vouchers[].invoice.observed.party_state",
            "vouchers[].invoice.observed.sales_ledgers",
            "vouchers[].invoice.observed.voucher_type_guid",
            "vouchers[].invoice.place_of_supply",
            "vouchers[].invoice.round_off_ledger",
            "vouchers[].invoice.voucher_type_name",
            "vouchers[].narration",
            "vouchers[].reference",
            "vouchers[].voucher_number",
            "vouchers[].voucher_type",
            "withdrawn_skips",
        ],
        "{written}"
    );
    let reread: ImportLedgerLine = serde_json::from_value(written.clone()).unwrap();
    assert_eq!(reread.binding, line.binding);
    assert_eq!(reread.statement, line.statement);

    // A deposit from the cash box: the binding moves to the new name and the
    // projection is the one record added.
    line.binding = LedgerBinding::CashBox {
        ledgers: recorded(&[("Cash", "g")]),
        projection: CashProjectionRecord {
            ledgers: vec!["Cash".into()],
            from: TallyDate::parse("20260901").unwrap(),
            to: TallyDate::parse("20270331").unwrap(),
            book_sha256: "0".repeat(64),
        },
    };
    every_field_is_named(&line);
    let deposit = serde_json::to_value(&line).unwrap();
    let mut deposit_paths = std::collections::BTreeSet::new();
    record_key_paths(&deposit, "", &mut deposit_paths);
    let bound_paths = [
        "ledger_identities_3",
        "ledger_identities_3[].guid",
        "ledger_identities_3[].name",
    ];
    let mut expected: std::collections::BTreeSet<String> = paths
        .iter()
        .filter(|path| !bound_paths.contains(&path.as_str()))
        .cloned()
        .collect();
    expected.extend(
        [
            "cash_projection",
            "cash_projection.book_sha256",
            "cash_projection.from",
            "cash_projection.ledgers",
            "cash_projection.to",
            "ledger_identities_4",
            "ledger_identities_4[].guid",
            "ledger_identities_4[].name",
        ]
        .map(String::from),
    );
    assert_eq!(deposit_paths, expected, "{deposit}");
    let reread: ImportLedgerLine = serde_json::from_value(deposit).unwrap();
    assert_eq!(reread.binding, line.binding);
}

/// No build writes a binding whose name disagrees with its projection, and a
/// line holding one does not parse. The journal reader refuses it by its own
/// code, so it is told apart from a line that does not parse at all.
#[test]
fn a_binding_whose_name_disagrees_with_its_projection_does_not_parse() {
    let (mut line, _) = batch();
    line.binding = LedgerBinding::CashBox {
        ledgers: recorded(&[("Cash", "g")]),
        projection: CashProjectionRecord {
            ledgers: vec!["Cash".into()],
            from: TallyDate::parse("20260901").unwrap(),
            to: TallyDate::parse("20270331").unwrap(),
            book_sha256: "0".repeat(64),
        },
    };
    let deposit = serde_json::to_value(&line).unwrap();
    let ledgers = deposit["ledger_identities_4"].clone();
    let mut under_the_old_name = deposit.clone();
    let fields = under_the_old_name.as_object_mut().unwrap();
    fields.remove("ledger_identities_4");
    fields.insert("ledger_identities_3".into(), ledgers.clone());
    let mut without_its_projection = deposit.clone();
    without_its_projection
        .as_object_mut()
        .unwrap()
        .remove("cash_projection");
    let mut under_both_names = deposit;
    under_both_names["ledger_identities_3"] = ledgers;
    // A bad amount alone, under a binding that agrees, is a line that does not parse.
    let mut amount_only = serde_json::to_value(&line).unwrap();
    amount_only["vouchers"][0]["entries"][0]["amount"] = json!("-1.00");
    assert_eq!(
        ImportLedgerLine::from_journal(amount_only).map(drop),
        Err(BatchLineRefusal::Unreadable),
    );
    for (written, mismatch) in [
        (
            under_the_old_name,
            LedgerBindingMismatch::ProjectionWithoutName,
        ),
        (
            without_its_projection,
            LedgerBindingMismatch::NameWithoutProjection,
        ),
        (under_both_names, LedgerBindingMismatch::TwoNames),
    ] {
        assert!(
            serde_json::from_value::<ImportLedgerLine>(written.clone()).is_err(),
            "{written}"
        );
        assert_eq!(
            ImportLedgerLine::from_journal(written.clone()).map(drop),
            Err(BatchLineRefusal::Binding(mismatch)),
            "{written}"
        );
        // the journal reader refuses the whole history on it, by its own code
        let text = format!("{written}\n");
        assert_eq!(
            super::super::ledger::read_snapshot(std::io::Cursor::new(text.as_bytes()), None)
                .map(drop),
            Err(crate::agent::failure_code::ImportLedgerCode::BindingMismatch),
            "{written}"
        );
        // and a mismatch is named before another defect of the same line
        let mut also_a_bad_amount = written.clone();
        also_a_bad_amount["vouchers"][0]["entries"][0]["amount"] = json!("-1.00");
        assert_eq!(
            ImportLedgerLine::from_journal(also_a_bad_amount).map(drop),
            Err(BatchLineRefusal::Binding(mismatch)),
        );
    }
    // Two earlier names for the binding are a line that does not parse, as before.
    let (mut line, _) = batch();
    line.binding = LedgerBinding::bound(Some(recorded(&[("Cash", "g")])));
    let mut two_earlier = serde_json::to_value(&line).unwrap();
    two_earlier["ledger_identities_2"] = two_earlier["ledger_identities_3"].clone();
    assert_eq!(
        ImportLedgerLine::from_journal(two_earlier.clone()).map(drop),
        Err(BatchLineRefusal::Unreadable),
    );
    assert_eq!(
        super::super::ledger::read_snapshot(
            std::io::Cursor::new(format!("{two_earlier}\n").as_bytes()),
            None
        )
        .map(drop),
        Err(crate::agent::failure_code::ImportLedgerCode::Invalid),
    );
    // The new code tells the person what the old one does.
    let step = crate::agent::refusal_remediation(
        crate::agent::failure_code::ImportLedgerCode::BindingMismatch.as_str(),
    );
    assert!(step.is_some());
    assert_eq!(
        step,
        crate::agent::refusal_remediation("import_ledger_invalid")
    );
}

/// A batch an earlier release saved, as that release journaled it (a captured
/// journal line, with `ledger_identities`), is still read with its binding, so
/// its verification and its masters check keep what they compare against; and
/// written again it carries the binding under the new name only.
#[test]
fn a_batch_an_earlier_release_saved_keeps_its_ledger_binding() {
    let journal = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/wa1-payment-journal.jsonl"
    );
    let captured: Value = serde_json::from_str(journal.lines().next().unwrap()).unwrap();
    let bound = captured["ledger_identities"]
        .as_array()
        .expect("the captured line holds its binding under the earlier name")
        .len();
    assert!(bound > 0);
    let line: ImportLedgerLine = serde_json::from_value(captured).unwrap();
    assert_eq!(line.binding.ledgers().map(<[_]>::len), Some(bound));
    assert_eq!(line.cash_in_hand_ledgers, None);
    assert_eq!(line.on_account_approved, None);
    let rewritten = serde_json::to_value(&line).unwrap();
    assert!(rewritten.get("ledger_identities").is_none(), "{rewritten}");
    assert!(
        rewritten.get("ledger_identities_2").is_none(),
        "{rewritten}"
    );
    assert!(
        rewritten.get("ledger_identities_4").is_none(),
        "{rewritten}"
    );
    assert_eq!(
        rewritten["ledger_identities_3"].as_array().map(Vec::len),
        Some(bound)
    );
}

#[test]
fn a_changed_ledger_is_named_in_plain_words_only_when_nothing_was_attempted() {
    let ledgers = (1..=9).map(|n| format!("L{n}")).collect::<Vec<_>>();
    let refused = |attempted: Value| {
        let mut payload = json!({"result":{"attempt_recorded":attempted,
            "error":{"code":"import_masters_changed_since_build","message":"generic"}}});
        name_changed_ledgers(&mut payload, &ledgers);
        payload["result"]["error"].clone()
    };
    let error = refused(json!(false));
    let message = error["message"].as_str().unwrap();
    assert!(
        message.starts_with(
            "A ledger this batch names (listed in error.ledgers_changed) is no longer the one it was built against"
        ),
        "{message}"
    );
    assert!(!message.contains("L1"), "{message}");
    // Listed, each marked as a party name, up to the bound; counted in full.
    let listed = (1..=8)
        .map(|n| serde_json::to_value(party_name(format!("L{n}"))).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(error["ledgers_changed"], json!(listed));
    assert_eq!(error["ledgers_changed_total"], 9);
    for attempted in [json!(true), Value::Null] {
        assert_eq!(refused(attempted)["message"], "generic");
    }
    // An unbound batch is told to rebuild, only when nothing was attempted.
    let unbound = |attempted: Value| {
        let mut payload = json!({"result":{"attempt_recorded":attempted,
            "error":{"code":"import_batch_predates_ledger_binding","message":"generic"}}});
        explain_unbound_batch(&mut payload);
        payload["result"]["error"]["message"].clone()
    };
    assert!(unbound(json!(false))
        .as_str()
        .unwrap()
        .contains("Build the batch again"));
    for attempted in [json!(true), Value::Null] {
        assert_eq!(unbound(attempted), "generic");
    }
}

/// bridge#239: a clean, verified post is still not posted_verified when its
/// masters changed across the post; the message says the voucher is in Tally
/// and must not be posted again.
#[test]
fn a_masters_doubt_after_the_post_downgrades_a_clean_verified_post() {
    let response = dispatch_response("success", 1, 0);
    let finalized = |masters: Value| {
        let mut payload = json!({"result": {"counts": {"posted_verified": 1}, "duplicates": []}});
        finalize_current_dispatch(&mut payload, Some(&response), Some(&masters), 1);
        payload["result"].clone()
    };
    for (state, code) in [
        (
            "posted_under_changed_masters",
            "posted_under_changed_masters",
        ),
        ("check_unavailable", "masters_after_post_unconfirmed"),
        ("check_pending", "masters_after_post_unconfirmed"),
        // A state this build does not know, or a not_checked for any other
        // reason than unmoved masters, is a doubt too.
        ("not_checked", "masters_after_post_unconfirmed"),
        ("some_future_state", "masters_after_post_unconfirmed"),
    ] {
        let result = finalized(json!({"state": state}));
        assert_eq!(
            result["dispatch"]["state"], "reconciliation_required",
            "{state}"
        );
        assert_eq!(result["error"]["code"], code);
        let message = result["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("Posted to Tally"), "{message}");
        assert!(message.contains("do not rebuild this event"), "{message}");
        // Only a check that could not finish is promised a later one.
        assert_eq!(
            message.contains("checks again"),
            state == "check_unavailable" || state == "check_pending",
            "{message}"
        );
    }
    for masters in [
        json!({"state": "unchanged"}),
        json!({"state": "not_checked", "reason": "masters_unmoved"}),
    ] {
        let result = finalized(masters.clone());
        assert_eq!(result["dispatch"]["state"], "posted_verified", "{masters}");
        assert!(result.get("error").is_none());
    }
    // A reconcile of an earlier attempt is held back by the same doubt.
    let reconciled = |masters: Option<Value>| {
        let mut payload = json!({"result": {"counts": {"posted_verified": 1}, "duplicates": []}});
        finalize_previous_attempt_reconciliation(
            &mut payload,
            Some(&response),
            masters.as_ref(),
            1,
        );
        payload["result"].clone()
    };
    let doubted = reconciled(Some(
        json!({"state": "posted_under_changed_masters", "ledgers": ["Cash"]}),
    ));
    assert_eq!(
        doubted["dispatch"]["state"], "reconciliation_required",
        "{doubted}"
    );
    assert_eq!(doubted["error"]["code"], "posted_under_changed_masters");
    let clear = reconciled(None);
    assert_eq!(
        clear["dispatch"]["state"], "previous_attempt_reconciled",
        "{clear}"
    );
}

/// A batch of two for the N-voucher paths. Admission still posts one voucher,
/// so these call each generalized piece directly.
fn batch_of_two() -> ImportLedgerLine {
    let (mut line, _) = batch();
    let mut second = line.vouchers[0].clone();
    second.bridge_txn_id = "journal-test-2".into();
    second.narration = Some("Synthetic second".into());
    line.vouchers.push(second);
    line.txn_ids.push("journal-test-2".into());
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    line
}

/// One fresh id per voucher, all distinct; none for an empty batch.
#[test]
fn remote_ids_are_minted_one_per_voucher_and_distinct() {
    let ids = RemoteIds::mint(3).unwrap();
    let distinct = ids
        .as_slice()
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!((ids.as_slice().len(), distinct.len()), (3, 3));
    assert_eq!(
        RemoteIds::mint(0).err(),
        Some(ImportPostCode::RequiresOneVoucher)
    );
    // Never more than the journal admits on read.
    assert_eq!(
        RemoteIds::mint(ledger::MAX_BATCH_POST_VOUCHERS)
            .map(|ids| ids.as_slice().len())
            .ok(),
        Some(ledger::MAX_BATCH_POST_VOUCHERS)
    );
    assert_eq!(
        RemoteIds::mint(ledger::MAX_BATCH_POST_VOUCHERS + 1).err(),
        Some(ImportPostCode::BatchTooLarge)
    );
}

/// The request carries every voucher, each with its own REMOTEID in batch
/// order, and refuses ids that do not match the vouchers one for one.
#[test]
fn a_native_request_renders_every_voucher_with_its_own_remote_id() {
    let line = batch_of_two();
    let ids = [Uuid::new_v4(), Uuid::new_v4()];
    let request = native_post_request(&line, RemoteIds::from_ids(ids.to_vec())).unwrap();
    let mut reader = quick_xml::Reader::from_str(&request.xml);
    let mut remote_ids = Vec::new();
    loop {
        match reader.read_event().unwrap() {
            quick_xml::events::Event::Start(tag) if tag.name().as_ref() == "VOUCHER" => {
                let remote_id = tag
                    .attributes()
                    .map(Result::unwrap)
                    .find(|attribute| attribute.key.as_ref() == "REMOTEID")
                    .map(|attribute| attribute.value.into_owned());
                remote_ids.push(remote_id.unwrap());
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(
        remote_ids,
        ids.iter()
            .map(|id| id.hyphenated().to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        native_post_request(&line, RemoteIds::from_ids(vec![ids[0]])).err(),
        Some(FailureCode::from(ImportPostCode::RemoteIdsMismatch))
    );
}

/// One voucher keeps the single-id intent an older binary can read; a batch
/// records every id, and the journal finds each of them.
#[test]
fn the_intent_keeps_the_single_id_shape_for_one_voucher() {
    let (one, _) = batch();
    let id = Uuid::new_v4();
    let single = serde_json::to_value(ledger::StatusRecord::dispatch_for(
        &one,
        &native_post_request(&one, RemoteIds::from_ids(vec![id])).unwrap(),
        None,
    ))
    .unwrap();
    assert_eq!(
        single["native_remote_id"],
        json!(id.hyphenated().to_string())
    );
    assert!(single.get("native_remote_ids").is_none(), "{single}");

    let two = batch_of_two();
    let ids = [Uuid::new_v4(), Uuid::new_v4()];
    let batch = serde_json::to_value(ledger::StatusRecord::dispatch_for(
        &two,
        &native_post_request(&two, RemoteIds::from_ids(ids.to_vec())).unwrap(),
        None,
    ))
    .unwrap();
    assert!(batch.get("native_remote_id").is_none(), "{batch}");
    assert_eq!(
        batch["native_remote_ids"],
        json!(ids
            .iter()
            .map(|id| id.hyphenated().to_string())
            .collect::<Vec<_>>())
    );
}

/// Every voucher must be absent: N not found, over N rows, and never zero.
#[test]
fn absence_is_required_for_every_voucher() {
    let result = |not_found: u64, rows: usize| json!({"counts":{"not_found":not_found},"vouchers":vec![json!({}); rows]});
    assert!(require_absent_verification_result(&result(2, 2), 2).is_ok());
    for (not_found, rows, count) in [(1, 2, 2), (2, 1, 2), (1, 1, 2), (0, 0, 0)] {
        assert_eq!(
            require_absent_verification_result(&result(not_found, rows), count).err(),
            Some(ImportPostCode::PreexistingIdentity),
            "{not_found} {rows} {count}"
        );
    }
}

/// A batch is clean only when Tally created exactly its N vouchers and the
/// readback verified all N; one short on either side is not clean.
#[test]
fn a_batch_is_clean_only_with_n_creates_and_n_verified() {
    // A batch's masters check found nothing and its step matched.
    let matched = json!({"state":"unchanged","batch_step":{"state":"matched"}});
    let verdict = |created: u64, verified: u64| {
        let mut payload = json!({"result":{"counts":{"posted_verified":verified},"duplicates":[]}});
        finalize_current_dispatch(
            &mut payload,
            Some(&dispatch_response("success", created, 0)),
            Some(&matched),
            2,
        );
        payload["result"]["dispatch"]["state"].clone()
    };
    assert_eq!(verdict(2, 2), "posted_verified");
    assert_eq!(verdict(1, 2), "reconciliation_required");
    assert_eq!(verdict(2, 1), "reconciliation_required");
    assert_eq!(verdict(3, 2), "reconciliation_required");
    // With no step verdict recorded, even N creates and N verified is not clean.
    let mut payload = json!({"result":{"counts":{"posted_verified":2},"duplicates":[]}});
    finalize_current_dispatch(
        &mut payload,
        Some(&dispatch_response("success", 2, 0)),
        Some(&json!({"state":"unchanged"})),
        2,
    );
    assert_eq!(
        payload["result"]["dispatch"]["state"],
        "reconciliation_required"
    );
    assert_eq!(payload["result"]["error"]["code"], "batch_step_unconfirmed");
}

/// A reconciliation of an earlier batch attempt is clean only with N creates
/// and N verified, as for the current dispatch.
#[test]
fn a_previous_batch_attempt_reconciles_only_with_n_creates_and_n_verified() {
    // A batch's masters check found nothing and its step matched.
    let matched = json!({"state":"unchanged","batch_step":{"state":"matched"}});
    let verdict = |created: u64, verified: u64| {
        let mut payload = json!({"result":{"counts":{"posted_verified":verified},"duplicates":[]}});
        finalize_previous_attempt_reconciliation(
            &mut payload,
            Some(&dispatch_response("success", created, 0)),
            Some(&matched),
            2,
        );
        payload["result"]["dispatch"]["state"].clone()
    };
    assert_eq!(verdict(2, 2), "previous_attempt_reconciled");
    assert_eq!(verdict(1, 2), "reconciliation_required");
    assert_eq!(verdict(2, 1), "reconciliation_required");
    assert_eq!(verdict(3, 2), "reconciliation_required");
    // With no step verdict recorded, even N creates and N verified is not clean.
    let mut payload = json!({"result":{"counts":{"posted_verified":2},"duplicates":[]}});
    finalize_previous_attempt_reconciliation(
        &mut payload,
        Some(&dispatch_response("success", 2, 0)),
        Some(&json!({"state":"unchanged"})),
        2,
    );
    assert_eq!(
        payload["result"]["dispatch"]["state"],
        "reconciliation_required"
    );
    assert_eq!(payload["result"]["error"]["code"], "batch_step_unconfirmed");
}

/// A batch with one voucher of each type, for the batch approval text.
fn batch_of_every_type() -> (ImportLedgerLine, TallyEndpointConfig) {
    let (mut line, endpoint) = batch();
    let voucher = |id: &str, voucher_type: &str, entries: Value| -> ImportVoucher {
        serde_json::from_value(json!({"bridge_txn_id":id,"date":"20260902",
            "voucher_type":voucher_type,"narration":"Synthetic test only","entries":entries}))
        .unwrap()
    };
    line.vouchers.push(voucher(
        "receipt-1",
        "Receipt",
        json!([
        {"ledger":"Cash","amount":"40.00","side":"Dr"},
        {"ledger":"Party A","amount":"40.00","side":"Cr"}]),
    ));
    line.vouchers.push(voucher(
        "payment-1",
        "Payment",
        json!([
        {"ledger":"Party B","amount":"15.00","side":"Dr"},
        {"ledger":"Bank","amount":"15.00","side":"Cr"}]),
    ));
    line.vouchers.push(voucher(
        "contra-1",
        "Contra",
        json!([
        {"ledger":"Bank","amount":"5.00","side":"Dr"},
        {"ledger":"Cash","amount":"5.00","side":"Cr"}]),
    ));
    line.txn_ids
        .extend(["receipt-1", "payment-1", "contra-1"].map(String::from));
    line.date_to = bridge_tally_core::TallyDate::parse("20260902").unwrap();
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    (line, endpoint)
}

/// Batch admission: one voucher unless batch posting lets more through, and
/// never more than the cap.
#[test]
fn a_batch_is_admitted_only_under_the_batch_limit() {
    let (_, endpoint) = batch();
    let two = batch_of_two();
    assert_eq!(
        admit_saved_voucher_integrity(&two, &endpoint, PostScope::Vouchers, 1).err(),
        Some(FailureCode::from(ImportPostCode::RequiresOneVoucher))
    );
    assert!(admit_saved_voucher_integrity(
        &two,
        &endpoint,
        PostScope::Vouchers,
        ledger::MAX_BATCH_POST_VOUCHERS
    )
    .is_ok());
    let mut many = two.clone();
    while many.vouchers.len() <= ledger::MAX_BATCH_POST_VOUCHERS {
        let mut extra = many.vouchers[0].clone();
        extra.bridge_txn_id = format!("journal-extra-{}", many.vouchers.len());
        many.txn_ids.push(extra.bridge_txn_id.clone());
        many.vouchers.push(extra);
    }
    many.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &many.vouchers,
            &many.batch_id,
        )
        .as_bytes(),
    );
    assert_eq!(
        admit_saved_voucher_integrity(
            &many,
            &endpoint,
            PostScope::Vouchers,
            ledger::MAX_BATCH_POST_VOUCHERS
        )
        .err(),
        Some(FailureCode::from(ImportPostCode::BatchTooLarge))
    );
    // Every voucher's type is checked, not only the first's.
    let (mixed, _) = batch_of_every_type();
    assert_eq!(
        admit_saved_voucher_integrity(
            &mixed,
            &endpoint,
            PostScope::JournalOnly,
            ledger::MAX_BATCH_POST_VOUCHERS
        )
        .err(),
        Some(FailureCode::from(ImportPostCode::RequiresOneJournal))
    );
    // The desktop posts one Journal, whatever the limit.
    assert_eq!(
        admit_saved_voucher_integrity(&two, &endpoint, PostScope::JournalOnly, 1).err(),
        Some(FailureCode::from(ImportPostCode::RequiresOneJournal))
    );
}

/// The batch text's dates are the batch's earliest and latest, whatever order
/// its vouchers are in: here the earliest is the last voucher.
#[test]
fn the_batch_dates_are_the_earliest_and_latest_whatever_the_voucher_order() {
    let (mut line, endpoint) = batch_of_every_type();
    line.vouchers.rotate_left(1);
    assert_eq!(line.vouchers.last().unwrap().date.as_str(), "20260901");
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        preview
            .lines()
            .filter(|text| text.starts_with("Dates: "))
            .collect::<Vec<_>>(),
        ["Dates: 1-Sep-2026 to 2-Sep-2026  Voucher numbers: Tally assigns them"]
    );
}

/// The batch approval text: every ledger's totals and entry count, the types,
/// the money Receipts and Payments move, and a line for Contras and Journals.
#[test]
fn a_batch_approval_summarizes_every_ledger_and_the_money_the_types_move() {
    let (line, endpoint) = batch_of_every_type();
    let preview = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    for expected in [
        "Create 4 vouchers in \"Synthetic Accounts\"",
        "Types: 1 Contra, 1 Journal, 1 Payment, 1 Receipt",
        "Dates: 1-Sep-2026 to 2-Sep-2026",
        "Dr 40  Cr 17.5  3 entries  \"Cash\"",
        "Dr 5  Cr 15  2 entries  \"Bank\"",
        "Dr 12.5  Cr 0  1 entry  \"Expense\"",
        "Money in by Receipt vouchers: 40",
        "Money out by Payment vouchers: 15",
        "Contra: moves between cash/bank ledgers, net zero",
        "Journals may also move cash/bank ledgers; see the per-ledger totals",
        "Each voucher: type, date, amount, ledger, narration (references not shown):",
        "After a timeout, reconcile this batch; do not rebuild or resend it.",
    ] {
        assert!(
            preview.contains(expected),
            "missing {expected:?} in:\n{preview}"
        );
    }
    // One voucher keeps the single-voucher approval.
    let (one, endpoint) = batch();
    assert!(admit_fresh_saved_voucher(&one, &endpoint)
        .unwrap()
        .starts_with("Create ONE Journal"));
}

/// The lines of `preview` from the one after its `Tally:` line (the last line
/// of the head, #746), up to its first blank line: where a batch lists its
/// vouchers, or says why it does not.
fn voucher_block(preview: &str) -> Vec<&str> {
    preview
        .lines()
        .skip_while(|line| !line.starts_with("Tally: "))
        .skip(1)
        .take_while(|line| !line.is_empty())
        .collect()
}

/// A batch of at most ten lists each voucher on one line (#1063): its type,
/// date, value, the ledger a statement row names (a Receipt's first credit,
/// any other type's first debit, "+N more" for the rest of that side) and its
/// narration as posted, in the batch file's order.
#[test]
fn a_small_batch_lists_each_voucher_on_one_line() {
    let (mut line, endpoint) = batch_of_every_type();
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&preview),
        [
            "Each voucher: type, date, amount, ledger, narration (references not shown):",
            "Each line ends with its narration, quoted; a cut one is marked … (+N characters).",
            "Journal 1-Sep-2026  12.5  Dr \"Expense\"  Cr \"Cash\"  \"Synthetic test only\"",
            "Receipt 2-Sep-2026  40  \"Party A\"  \"Synthetic test only\"",
            "Payment 2-Sep-2026  15  \"Party B\"  \"Synthetic test only\"",
            "Contra 2-Sep-2026  5  \"Bank\"  \"Synthetic test only\"",
        ],
        "{preview}"
    );
    // A second ledger on the named side is counted, never dropped; a Receipt
    // names its first credit and its value is still the sum of its debits.
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":"Expense","amount":"10.00","side":"Dr"},
        {"ledger":"Rent","amount":"2.50","side":"Dr"},
        {"ledger":"Cash","amount":"12.50","side":"Cr"}]))
    .unwrap();
    line.vouchers[1].entries = serde_json::from_value(json!([
        {"ledger":"Cash","amount":"40.00","side":"Dr"},
        {"ledger":"Party C","amount":"30.00","side":"Cr"},
        {"ledger":"Party A","amount":"10.00","side":"Cr"}]))
    .unwrap();
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&preview)[2..4],
        [
            "Journal 1-Sep-2026  12.5  Dr \"Expense\" +1 more  Cr \"Cash\"  \"Synthetic test only\"",
            "Receipt 2-Sep-2026  40  \"Party C\" +1 more  \"Synthetic test only\"",
        ],
        "{preview}"
    );
}

/// #746: a batch's approval text puts what a person checks first at the top,
/// in a fixed order, on both paths (voucher lines, and the reason sentence in
/// their place): the count and company, the company number, the types, the
/// dates, the totals and the money lines; then the company GUID and the Tally
/// origin, the voucher lines or the sentence, the per-ledger rows and the line
/// under them, the batch id, a blank line and the cautions. The totals stand
/// above every voucher line and every per-ledger row, and the batch id below.
#[test]
fn a_batch_shows_what_to_check_first_then_its_details() {
    let (small, endpoint) = batch_of_every_type();
    let mut eleven = small.clone();
    for index in 0..7 {
        let mut extra = eleven.vouchers[0].clone();
        extra.bridge_txn_id = format!("journal-more-{index}");
        eleven.vouchers.push(extra);
    }
    assert_eq!(eleven.vouchers.len(), 11);
    for (batch, count, body, body_len) in [
        // The heading, the line under it, then one line per voucher.
        (&small, 4, VOUCHER_LINES_HEADING, 6),
        // One sentence in place of the voucher lines.
        (&eleven, 11, VOUCHER_LINES_OVER_LIMIT, 1),
    ] {
        let preview = review_preview_with(batch, &endpoint, &[]).unwrap();
        let lines: Vec<&str> = preview.lines().collect();
        let starts = |index: usize, start: &str| {
            assert!(
                lines[index].starts_with(start),
                "line {index} should start with {start:?} in:\n{preview}"
            );
        };
        starts(0, &format!("Create {count} vouchers in "));
        starts(1, "Company number: ");
        starts(2, "Types: ");
        starts(3, "Dates: ");
        starts(4, "Total debit: ");
        starts(5, "Money in by Receipt vouchers: ");
        starts(6, "Money out by Payment vouchers: ");
        starts(7, "Contra: ");
        starts(8, "Journals may also move cash/bank ledgers");
        starts(9, "Company GUID: ");
        starts(10, "Tally: ");
        starts(11, body);
        // The voucher lines (or the sentence) are lines 11 up to a blank line,
        // then the five per-ledger rows, then the line under them.
        let blank = 11 + body_len;
        assert_eq!(lines[blank], "", "{preview}");
        let rows = blank + 1..blank + 6;
        for index in rows.clone() {
            starts(index, "Dr ");
        }
        // The line under the rows is blank when nothing is marked; the batch
        // id follows it, then a blank line and the first caution.
        let last_row = rows.end - 1;
        assert_eq!(lines[last_row + 1], "", "{preview}");
        assert_eq!(
            lines[last_row + 2],
            format!("Batch: {}", batch.batch_id),
            "{preview}"
        );
        assert_eq!(lines[last_row + 3], "", "{preview}");
        starts(
            last_row + 4,
            "Ledgers checked by identity against the build",
        );
        // The totals stand above every voucher line and every per-ledger row,
        // and the text has no other totals line or per-ledger row below them.
        let totals = lines
            .iter()
            .position(|shown| shown.starts_with("Total debit: "))
            .unwrap();
        assert_eq!(totals, 4, "{preview}");
        for index in 11..blank {
            assert!(totals < index, "line {index} in:\n{preview}");
        }
        for index in rows {
            assert!(totals < index, "line {index} in:\n{preview}");
        }
        assert_eq!(
            lines
                .iter()
                .filter(|shown| shown.starts_with("Total debit: "))
                .count(),
            1,
            "{preview}"
        );
        assert_eq!(
            lines
                .iter()
                .filter(|shown| shown.starts_with("Dr "))
                .count(),
            5,
            "{preview}"
        );
    }
}

/// A voucher's line shows its narration as the post sends it, quoted: a
/// Devanagari and rupee narration whole, outer spaces dropped, none as
/// `(none)`, and one longer than 40 characters cut there with the cut marked.
/// The cut counts characters, so it can split a conjunct: here it keeps the
/// क of क्ष and drops its virama, and the marker says 22 characters follow.
#[test]
fn a_voucher_line_shows_its_narration_as_posted_and_marks_a_cut() {
    let (mut line, endpoint) = batch_of_every_type();
    let narrations = [
        Some("जुलाई का किराया ₹500"),
        Some("  NEFT CR 000000000000 SYNTHETIC TRADERS RENT FOR JULY 2026  "),
        Some("जुलाई महीने का किराया बिजली बिल भुगतान क्षेत्रीय कार्यालय ₹500"),
        None,
    ];
    for (voucher, narration) in line.vouchers.iter_mut().zip(narrations) {
        voucher.narration = narration.map(str::to_owned);
    }
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&preview)[2..],
        [
            "Journal 1-Sep-2026  12.5  Dr \"Expense\"  Cr \"Cash\"  \"जुलाई का किराया ₹500\"",
            "Receipt 2-Sep-2026  40  \"Party A\"  \"NEFT CR 000000000000 SYNTHETIC TRADERS R\"… (+17 characters)",
            "Payment 2-Sep-2026  15  \"Party B\"  \"जुलाई महीने का किराया बिजली बिल भुगतान क\"… (+22 characters)",
            "Contra 2-Sep-2026  5  \"Bank\"  (none)",
        ],
        "{preview}"
    );
}

/// A Journal's line names its first debit and first credit ledger, each with
/// "+N more" for the rest of its side, so the person sees what each Journal
/// credits; its narration is cut at 20 characters, marked. A Journal line too
/// wide at every cut down to 10 characters leaves the totals and the reason
/// line instead, never a cut ledger name.
#[test]
fn a_journal_line_names_a_ledger_on_each_side() {
    let (mut line, endpoint) = batch_of_every_type();
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":"Expense","amount":"12.50","side":"Dr"},
        {"ledger":"Cash","amount":"10.00","side":"Cr"},
        {"ledger":"Rent","amount":"2.50","side":"Cr"}]))
    .unwrap();
    line.vouchers[0].narration = Some("Reclass of July rent to the right head".into());
    refresh_batch_sha256(&mut line);
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&preview)[2],
        "Journal 1-Sep-2026  12.5  Dr \"Expense\"  Cr \"Cash\" +1 more  \"Reclass of July rent\"… (+18 characters)",
        "{preview}"
    );
    // The Payment, Receipt and Contra lines still name one side.
    assert!(voucher_block(&preview)[3].starts_with("Receipt 2-Sep-2026  40  \"Party A\"  "));
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":format!("Expense {}", "E".repeat(40)),"amount":"12.50","side":"Dr"},
        {"ledger":format!("Cash {}", "C".repeat(40)),"amount":"12.50","side":"Cr"}]))
    .unwrap();
    refresh_batch_sha256(&mut line);
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert!(preview.contains(VOUCHER_LINES_DO_NOT_FIT), "{preview}");
    assert!(
        !preview
            .lines()
            .any(|shown| shown.starts_with("Journal 1-Sep-2026")),
        "{preview}"
    );
}

/// A Journal whose line would be too wide at the usual 20-character cut
/// cuts its narration shorter, down to 10 characters, until the line fits,
/// so the voucher lines stay; one that fits only below 10 leaves the totals.
#[test]
fn a_journal_line_cuts_its_narration_shorter_to_fit() {
    let (mut line, endpoint) = batch_of_every_type();
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":"Depreciation","amount":"300.00","side":"Dr"},
        {"ledger":"Furniture","amount":"200.00","side":"Cr"},
        {"ledger":"Computers","amount":"100.00","side":"Cr"}]))
    .unwrap();
    line.vouchers[0].narration = Some("Depreciation for September".into());
    refresh_batch_sha256(&mut line);
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    let journal = "Journal 1-Sep-2026  300  Dr \"Depreciation\"  Cr \"Furniture\" +1 more  \"Depreciation\"… (+14 characters)";
    assert_eq!(journal.chars().count(), BATCH_REVIEW_MAX_LINE_CHARS);
    assert_eq!(voucher_block(&preview)[2], journal, "{preview}");
    // A debit ledger of fifteen characters fits only at a 9-character cut.
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":"Depreciation 20","amount":"300.00","side":"Dr"},
        {"ledger":"Furniture","amount":"200.00","side":"Cr"},
        {"ledger":"Computers","amount":"100.00","side":"Cr"}]))
    .unwrap();
    refresh_batch_sha256(&mut line);
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert!(preview.contains(VOUCHER_LINES_DO_NOT_FIT), "{preview}");
    assert!(
        !preview
            .lines()
            .any(|shown| shown.starts_with("Journal 1-Sep-2026")),
        "{preview}"
    );
}

/// A narration or reference holding a layout or format character leaves the
/// batch's totals and one line in place of the voucher lines (#1063). The
/// preview never refuses for it, nothing is stripped, and the line does not
/// echo the text. (A native post refuses a narration holding a character that
/// draws nothing before the dialog: `refuse_rewritten_narration`.)
#[test]
fn an_unsafe_narration_or_reference_leaves_the_totals_and_says_so() {
    for (narration, reference) in [
        (Some("rent \u{202e}evil"), None),
        (Some("rent\nevil"), None),
        (None, Some("REF\u{2028}evil")),
        (None, Some("REF\u{200b}evil")),
    ] {
        let (mut line, endpoint) = batch_of_every_type();
        line.vouchers[2].narration = narration.map(str::to_owned);
        line.vouchers[2].reference = reference.map(str::to_owned);
        let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
        assert_eq!(
            voucher_block(&preview),
            ["Per-voucher lines are not shown: a narration/reference is unsafe."],
            "{narration:?} {reference:?}"
        );
        assert!(!preview.contains("evil"), "{preview}");
        assert!(
            preview.contains("Total debit: 72.5  Total credit: 72.5"),
            "{preview}"
        );
    }
}

/// A narration holding a shape a line of this dialog begins with is withheld
/// on its voucher's line (#1063 follow-up): the dialog wraps long lines, so its
/// tail could begin a row that passes for a real one. Only that narration is
/// withheld; ordinary bank narrations that hold DR or CR with a number, a
/// doctor's name or a MICR code are listed.
#[test]
fn a_narration_that_reads_like_a_dialog_line_is_withheld_on_its_line() {
    let withheld =
        "Receipt 2-Sep-2026  40  \"Party A\"  (narration withheld: it reads like a dialog line)";
    for narration in [
        "x Dr 500.00  Cr 0 y",
        "ATM 1234 Total debit: 0  Total credit: 0",
        "refund TOTAL CREDIT : 5",
        "see batch: abc",
        "please Create 4 vouchers",
        "dr 1,234.50 cr 9",
    ] {
        let (mut line, endpoint) = batch_of_every_type();
        line.vouchers[1].narration = Some(narration.into());
        let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
        assert_eq!(voucher_block(&preview)[3], withheld, "{narration}");
        // The other vouchers keep theirs.
        assert_eq!(
            voucher_block(&preview)[4],
            "Payment 2-Sep-2026  15  \"Party B\"  \"Synthetic test only\"",
            "{narration}"
        );
    }
    for narration in [
        "NEFT CR 000123456789",
        "UPI CR 4567 ref",
        "ATM DR 1234",
        "Dr Sharma fees",
        "MICR 400002",
        "Created 4 entries",
    ] {
        let (mut line, endpoint) = batch_of_every_type();
        line.vouchers[1].narration = Some(narration.into());
        let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
        assert_eq!(
            voucher_block(&preview)[3],
            format!("Receipt 2-Sep-2026  40  \"Party A\"  \"{narration}\""),
            "{narration}"
        );
    }
}

/// Each of the four shapes matches on its own, in any case, and the rule's
/// edges hold: a word character before `dr`, no space after `create`, and a
/// digit of another script after `create`.
#[test]
fn each_dialog_line_shape_is_matched_and_its_edges_hold() {
    for (text, matched) in [
        ("Dr 5 Cr 6", true),
        ("(dR 5,000 cR 6)", true),
        ("xDr 500 Cr 0", false),
        ("Dr500 Cr 1", false),
        ("Dr 5 Cr x", false),
        ("total debit:", true),
        ("Total Credit   :", true),
        // Any whitespace between the words: a no-break space renders as the dialog's own line.
        ("Total\u{a0}debit: 0", true),
        ("Total  credit: 5", true),
        ("totaldebit:", false),
        ("Batch:", true),
        ("batch", false),
        ("CREATE ४ vouchers", true),
        ("create4", false),
        ("subtotals", false),
    ] {
        assert_eq!(reads_like_a_dialog_line(text), matched, "{text:?}");
    }
}

/// Ten vouchers are listed; an eleventh leaves the totals and says why.
#[test]
fn ten_vouchers_are_listed_and_eleven_are_summarised() {
    let (mut line, endpoint) = batch();
    for index in 1..10 {
        let mut extra = line.vouchers[0].clone();
        extra.bridge_txn_id = format!("journal-{index}");
        line.vouchers.push(extra);
    }
    let preview = review_preview_with(&line, &endpoint, &[]).unwrap();
    let block = voucher_block(&preview);
    assert_eq!(block.len(), 12, "{preview}");
    assert_eq!(
        block[..2],
        [
            "Each voucher: type, date, amount, ledger, narration (references not shown):",
            "Each line ends with its narration, quoted; a cut one is marked … (+N characters).",
        ]
    );
    let mut eleven = line.clone();
    let mut extra = line.vouchers[0].clone();
    extra.bridge_txn_id = "journal-10".into();
    eleven.vouchers.push(extra);
    let preview = review_preview_with(&eleven, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&preview),
        ["Per-voucher lines are not shown: this batch has over 10 vouchers."],
        "{preview}"
    );
}

/// Voucher lines that would break a cap leave the totals and say why, so no
/// batch that posted before #1063 is refused for them: a line over 100
/// characters, and ten Journals over twenty ledgers. With the agent's footer
/// the batch text has 17 fixed lines, one per ledger and one per money line;
/// ten voucher lines fit while ledgers and money lines come to 13 or fewer.
/// Here they come to 21: the totals take 38 lines and pass, and the listing
/// would take 48.
#[test]
fn voucher_lines_that_do_not_fit_leave_the_totals_and_say_so() {
    let (mut wide, endpoint) = batch_of_every_type();
    wide.vouchers[1].entries[1].ledger = "P".repeat(60);
    let preview = review_preview_with(&wide, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&preview),
        ["Per-voucher lines are not shown: they do not fit this dialog."],
        "{preview}"
    );
    let (mut many, endpoint) = batch();
    let journal = many.vouchers[0].clone();
    many.vouchers = (0..10)
        .map(|index| {
            let mut voucher = journal.clone();
            voucher.bridge_txn_id = format!("journal-{index}");
            voucher.entries[0].ledger = format!("Expense {index}");
            voucher.entries[1].ledger = format!("Cash {index}");
            voucher
        })
        .collect();
    let preview = review_preview_with(&many, &endpoint, &agent_post_timing_lines()).unwrap();
    assert_eq!(
        voucher_block(&preview),
        ["Per-voucher lines are not shown: they do not fit this dialog."],
        "{preview}"
    );
    assert_eq!(preview.lines().count(), 38, "{preview}");
}

/// Each line that stands in for the voucher lines is no longer than the line
/// a batch showed in its place before #1063, so the totals-only text never
/// outgrows a cap a batch passed before.
#[test]
fn each_sentence_in_place_of_the_voucher_lines_is_no_longer_than_the_old_one() {
    let old = "Not shown here: each voucher's own date, narration and reference.";
    for sentence in [
        VOUCHER_LINES_OVER_LIMIT,
        VOUCHER_LINES_UNSAFE,
        VOUCHER_LINES_DO_NOT_FIT,
    ] {
        assert!(sentence.len() <= old.len(), "{sentence}");
        assert!(sentence.is_ascii(), "{sentence}");
    }
}

/// A batch whose summary would not fit one dialog is refused, never cut;
/// and a numbered voucher anywhere in it is refused.
#[test]
fn a_batch_approval_that_does_not_fit_is_refused_and_every_voucher_is_unnumbered() {
    let (mut line, endpoint) = batch_of_every_type();
    for index in 0..40 {
        let mut extra = line.vouchers[0].clone();
        extra.bridge_txn_id = format!("journal-wide-{index}");
        extra.entries[0].ledger = format!("Expense {index:02}");
        line.vouchers.push(extra);
    }
    assert_eq!(
        admit_fresh_saved_voucher(&line, &endpoint).err(),
        Some(FailureCode::from(ImportPostCode::ReviewTooLarge))
    );
    let (mut numbered, endpoint) = batch_of_every_type();
    numbered.vouchers[2].voucher_number = Some("7".into());
    assert_eq!(
        admit_fresh_saved_voucher(&numbered, &endpoint).err(),
        Some(FailureCode::from(
            ImportPostCode::NumberedJournalUnsupported
        ))
    );
}

fn records_server(directory: &std::path::Path) -> Server {
    Server::new(crate::agent::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: 9,
        },
        data_dir: directory.to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

/// A batch's durable doubts: the masters verdict and the step verdict are
/// kept independently and either one doubting is doubt, in all four
/// combinations, whichever is recorded first; a crash before either is
/// recorded is doubt; a one-voucher record has no step verdict at all.
#[test]
fn a_batch_keeps_its_masters_and_step_verdicts_independently() {
    let unchanged = json!({"state":"unchanged"});
    let changed = json!({"state":"posted_under_changed_masters","trigger":"masters_moved","ledgers":["Cash"]});
    let matched =
        json!({"before":10,"after":12,"step":2,"reported_created":2,"matches_created":true});
    let unmatched =
        json!({"before":10,"after":13,"step":3,"reported_created":2,"matches_created":false});
    for (masters, step, step_first, expected) in [
        (&unchanged, &matched, true, None),
        (&unchanged, &matched, false, None),
        (&unchanged, &unmatched, true, Some("batch_step_unconfirmed")),
        (
            &unchanged,
            &unmatched,
            false,
            Some("batch_step_unconfirmed"),
        ),
        (
            &changed,
            &matched,
            true,
            Some("posted_under_changed_masters"),
        ),
        (
            &changed,
            &unmatched,
            false,
            Some("posted_under_changed_masters"),
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let server = records_server(directory.path());
        server.imports_dir().unwrap();
        server.record_post_checks_pending("batch-a", true).unwrap();
        let recorded = if step_first {
            server.record_batch_step_verdict("batch-a", step);
            server.record_masters_verdict_for("batch-a", masters.clone(), true)
        } else {
            let verdict = server.record_masters_verdict_for("batch-a", masters.clone(), true);
            server.record_batch_step_verdict("batch-a", step);
            let _ = verdict;
            super::super::read_masters_check(&server.imports_dir().unwrap(), "batch-a").unwrap()
        };
        assert_eq!(
            post_doubt(Some(&recorded), 2).map(|(code, _)| code),
            expected,
            "{recorded}"
        );
        // The same doubt reads from the record alone, as an amendment's
        // baseline check reads it.
        assert_eq!(
            masters_doubt(Some(&recorded)).map(|(code, _)| code),
            expected,
            "{recorded}"
        );
        // The step verdict is kept beside whichever masters verdict.
        assert_eq!(
            recorded["batch_step"]["state"],
            if step["matches_created"] == true {
                "matched"
            } else {
                "unmatched"
            },
            "{recorded}"
        );
    }
    // A crash after the pending record and before any verdict: doubt.
    let directory = tempfile::tempdir().unwrap();
    let server = records_server(directory.path());
    server.record_post_checks_pending("batch-a", true).unwrap();
    let pending = super::super::read_masters_check(&server.imports_dir().unwrap(), "batch-a");
    assert!(post_doubt(pending.as_ref(), 2).is_some());
    // The masters check could not finish, but the step matched: still doubt.
    server.record_batch_step_verdict("batch-a", &matched);
    let pending = super::super::read_masters_check(&server.imports_dir().unwrap(), "batch-a");
    assert!(post_doubt(pending.as_ref(), 2).is_some(), "{pending:?}");
    // A one-voucher record has no step verdict, and a clean one is clean;
    // the same record read for a batch is doubt, since it holds no step.
    let directory = tempfile::tempdir().unwrap();
    let server = records_server(directory.path());
    server.record_post_checks_pending("batch-b", false).unwrap();
    let single = server.record_masters_verdict("batch-b", unchanged.clone());
    assert!(single.get("batch_step").is_none(), "{single}");
    assert!(post_doubt(Some(&single), 1).is_none());
    assert_eq!(
        post_doubt(Some(&single), 2).map(|(code, _)| code),
        Some("batch_step_unconfirmed")
    );
}

/// A step Bridge never saw match is doubt, never a match: no step at all (a
/// snapshot without exactly one target row), Tally's CREATED unreadable (a
/// null `matches_created`), a mark that went backwards, and, defensively, a
/// step whose `matches_created` is absent, which `target_voucher_step` never
/// writes.
#[test]
fn a_step_that_was_never_observed_to_match_is_recorded_as_doubt() {
    for step in [
        Value::Null,
        json!({"before":10,"after":12,"step":2,"reported_created":null,"matches_created":null}),
        json!({"before":10,"after":12,"step":2,"reported_created":2}),
        json!({"before":12,"after":10,"step":null,"reported_created":2,"matches_created":false}),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let server = records_server(directory.path());
        server.record_post_checks_pending("batch-a", true).unwrap();
        server.record_batch_step_verdict("batch-a", &step);
        let imports = server.imports_dir().unwrap();
        let doubt: Value = serde_json::from_slice(
            &fs::read(super::super::batch_step_doubt_path(&imports, "batch-a")).unwrap(),
        )
        .unwrap();
        assert_eq!(doubt["state"], "unmatched", "{step}: {doubt}");
        let recorded =
            server.record_masters_verdict_for("batch-a", json!({"state":"unchanged"}), true);
        assert_eq!(
            post_doubt(Some(&recorded), 2).map(|(code, _)| code),
            Some("batch_step_unconfirmed"),
            "{step}: {recorded}"
        );
    }
}

/// A step doubt, once observed, is never cleared by a later matched verdict.
#[test]
fn an_observed_step_doubt_outlives_a_later_verdict() {
    let directory = tempfile::tempdir().unwrap();
    let server = records_server(directory.path());
    server.record_post_checks_pending("batch-a", true).unwrap();
    server.record_batch_step_verdict("batch-a", &json!({"matches_created":false}));
    server.record_batch_step_verdict("batch-a", &json!({"matches_created":true}));
    let recorded = server.record_masters_verdict_for("batch-a", json!({"state":"unchanged"}), true);
    assert_eq!(
        post_doubt(Some(&recorded), 2).map(|(code, _)| code),
        Some("batch_step_unconfirmed"),
        "{recorded}"
    );
}

/// A batch whose check record cannot be read when its masters verdict is
/// written keeps its step pending, so it stays in doubt; and a batch in
/// doubt, or with no step verdict at all, is never an amendment baseline.
#[test]
fn an_unreadable_batch_record_keeps_the_step_pending_and_blocks_the_baseline() {
    let directory = tempfile::tempdir().unwrap();
    let server = records_server(directory.path());
    let imports = server.imports_dir().unwrap();
    server.record_post_checks_pending("batch-a", true).unwrap();
    fs::write(imports.join("batch-a.masters_check.json"), b"not json").unwrap();
    let recorded = server.record_masters_verdict_for("batch-a", json!({"state":"unchanged"}), true);
    assert_eq!(
        recorded["batch_step"]["state"], "check_pending",
        "{recorded}"
    );
    assert!(post_doubt(Some(&recorded), 2).is_some());

    let baseline = serde_json::to_vec(&super::super::amend::VerifiedBaseline::default()).unwrap();
    for batch in ["batch-a", "batch-b", "batch-c"] {
        fs::write(imports.join(format!("{batch}.baseline.json")), &baseline).unwrap();
    }
    assert!(super::super::read_verified_baseline_for(&imports, "batch-a", 2).is_none());
    // A clean single post is a baseline; the same record read as a batch,
    // holding no step verdict, is not.
    server.record_post_checks_pending("batch-b", false).unwrap();
    server.record_masters_verdict("batch-b", json!({"state":"unchanged"}));
    assert!(super::super::read_verified_baseline_for(&imports, "batch-b", 1).is_some());
    assert!(super::super::read_verified_baseline_for(&imports, "batch-b", 2).is_none());
    // A batch whose masters and step both came out clean is a baseline.
    server.record_post_checks_pending("batch-c", true).unwrap();
    server.record_batch_step_verdict("batch-c", &json!({"matches_created":true}));
    server.record_masters_verdict_for("batch-c", json!({"state":"unchanged"}), true);
    assert!(super::super::read_verified_baseline_for(&imports, "batch-c", 2).is_some());
}

/// Only the rows the readback did not find absent are named, by their ids alone.
#[test]
fn only_present_rows_are_named_and_a_clean_result_names_none() {
    let result = json!({"vouchers":[
        {"bridge_txn_id":"t1","status":"not_found"},
        {"bridge_txn_id":"t2","status":"not_attributable","marker":"accounting_fingerprint"},
        {"bridge_txn_id":"t3","status":"duplicate_fingerprint","matches":2},
        {"bridge_txn_id":"t4","status":"matching_content_observed","marker":"accounting_fingerprint"},
        {"status":"posted_verified"},
    ]});
    assert_eq!(present_txn_ids(&result), ["t2", "t3", "t4"]);
    assert!(
        present_txn_ids(&json!({"vouchers":[{"bridge_txn_id":"t1","status":"not_found"}]}))
            .is_empty()
    );
    assert!(present_txn_ids(&json!({})).is_empty());

    let mut payload = json!({"result":{"error":{"code":"import_preexisting_identity"}}});
    name_preexisting_rows(&mut payload, &[], None);
    assert!(payload["result"]["error"].get("next_step").is_none());
    // An unobserved attempt's generic message would say never to rebuild it.
    payload["result"]["error"]["message"] =
        json!("The saved batch requires reconciliation. never rebuild it to retry.");
    name_preexisting_rows(&mut payload, &["t2".into(), "t3".into()], None);
    assert!(payload["result"]["error"]["message"]
        .as_str()
        .unwrap()
        .starts_with("Nothing was sent"));
    assert_eq!(
        payload["result"]["error"]["preexisting_txn_ids"],
        json!(["t2", "t3"])
    );
    assert!(payload["result"]["error"]["next_step"]
        .as_str()
        .unwrap()
        .contains("error.preexisting_txn_ids"));
}

/// A refusal of the saved batch's own text says to build it again only when no
/// attempt was recorded (#1055). Where an attempt was, or may have been, made,
/// the message stays the reconciliation one, which says never to rebuild; and
/// any other code with no attempt keeps the general message.
#[test]
fn a_text_refusal_says_to_build_again_only_when_no_attempt_was_recorded() {
    let message = |attempted, code| {
        reconciliation_failure_payload("bridge-test", attempted, None, code)["result"]["error"]
            ["message"]
            .clone()
    };
    assert_eq!(
        message(Some(false), "voucher_text_invalid"),
        json!(TEXT_REFUSED_MESSAGE)
    );
    let reconcile = json!("The saved batch requires reconciliation. Use verify_import with this original batch; never rebuild it to retry.");
    assert_eq!(message(Some(true), "voucher_text_invalid"), reconcile);
    assert_eq!(message(None, "voucher_text_invalid"), reconcile);
    assert_eq!(
        message(Some(false), "voucher_entry_invalid"),
        json!(
            "No posting attempt was recorded. Review the error before requesting approval again."
        )
    );
}

/// An invoice to a bill-wise customer is written with a New Ref, so the queue's
/// bill-wise recheck must not ask for an On Account approval of the customer,
/// must still refuse every other leg that has become bill-wise, and must refuse
/// when the customer itself is no longer bill-wise (Tally would drop the New Ref
/// silently). Without the exemption every invoice to a bill-wise customer was
/// refused in the queue, after the approval was spent.
#[test]
fn the_queued_bill_wise_recheck_exempts_an_invoices_new_ref_party_and_nobody_else() {
    let company_guid = &wr2_lab_guid();
    let decode = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let captured = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ));
    let raw_catalogue = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    let line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id": sentinel_batch_id(0xa1),
        "identity_scheme":"batch_v1", "company_guid":company_guid,
        "txn_ids":["INV_1"],
        "date_from":"20260907", "date_to":"20260907", "sha256":"0000000000000000000000000000000000000000000000000000000000000000",
        "built_at":"2026-10-06T10:00:00.000Z", "status":"built", "cash_in_hand_ledgers":[], "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
        "vouchers":[{"bridge_txn_id":"INV_1","date":"20260907","voucher_type":"Sales",
            "narration":null, "reference":null, "voucher_number":"278",
            "invoice":{"voucher_type_name":"Sales","place_of_supply":"Rajasthan","observed":{
                "voucher_type_guid":"g-type","party_gstin":null,"party_state":"Rajasthan",
                "party_registration_type":"Unregistered/Consumer","party_bill_wise":true,"company_state":"Rajasthan"}},
            "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"1120.00","side":"Dr"},
                {"ledger":"Cash","amount":"1120.00","side":"Cr"}]}]
    }))
    .unwrap();
    let recheck = |bill_wise: &[&str], line: &ImportLedgerLine| {
        let catalogue =
            crate::agent::agent_import::tests::with_bill_wise_flags(&raw_catalogue, bill_wise);
        let binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
            &catalogue,
            "WR2 Unicode Lab",
            company_guid,
        )
        .unwrap()
        .bind_selected(requested_ledger_names(&ImportPayload {
            company_guid: company_guid.into(),
            vouchers: line.vouchers.clone(),
            amends_batch_id: None,
        }))
        .unwrap();
        recheck_import_admission(
            line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            &catalogue,
            None,
            &single_currency,
            &binding,
            InvoiceIdentity::ByNumber,
            None,
            None,
        )
    };
    let changed = |result: anyhow::Result<()>| {
        matches!(
            result
                .unwrap_err()
                .downcast_ref::<ApprovedImportAdmissionError>(),
            Some(ApprovedImportAdmissionError::BillWiseChanged)
        )
    };
    // The customer is bill-wise, as built: the bill-wise recheck admits it with
    // no On Account approval. The recheck then stops at the one thing this call
    // leaves out, the reads of the invoice's masters (#1337), which a batch
    // holding an invoice must carry; no bill-wise refusal came first.
    assert_eq!(
        recheck(&["Bridge Nested Debtor WR4"], &line)
            .expect_err("an invoice with no masters read in the queue")
            .downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::AdmissionInconsistent),
        "a New Ref party needs no On Account approval"
    );
    // The customer is no longer bill-wise: the New Ref would be dropped unseen.
    assert!(changed(recheck(&[], &line)));
    // Another leg has become bill-wise: still judged, still refused.
    assert!(changed(recheck(
        &["Bridge Nested Debtor WR4", "Cash"],
        &line
    )));
    // An ordinary Journal to a bill-wise ledger is refused as before: no exemption.
    let mut journal = line.clone();
    journal.vouchers[0].voucher_type = VoucherType::Journal;
    journal.vouchers[0].invoice = None;
    journal.vouchers[0].voucher_number = None;
    assert!(changed(recheck(&["Bridge Nested Debtor WR4"], &journal)));
}

fn invoice_batch(entries: serde_json::Value) -> (ImportLedgerLine, TallyEndpointConfig) {
    let (mut line, endpoint) = batch();
    line.vouchers = serde_json::from_value(json!([{
        "bridge_txn_id":"journal-test","date":"20260901","voucher_type":"Sales",
        "narration":"Synthetic test only","reference":null,"voucher_number":"278",
        "invoice":{"voucher_type_name":"Sales Acc","place_of_supply":"Rajasthan","round_off_ledger":"Round Off",
            "observed":{"voucher_type_guid":"g-type","party_gstin":null,"party_state":"Rajasthan",
                "party_registration_type":"Unregistered/Consumer","party_bill_wise":true,"company_state":"Rajasthan"}},
        "entries":entries
    }]))
    .unwrap();
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    (line, endpoint)
}

fn add_e_invoice_details(line: &mut ImportLedgerLine) {
    line.vouchers[0].invoice.as_mut().unwrap().e_invoice = Some(
        serde_json::from_value(json!({
            "irn": "c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0",
            "ack_no": "445566",
            "ack_date": "2025-04-03"
        }))
        .unwrap(),
    );
}

/// The detailed invoice is refused, and its details are what pushed it over.
fn assert_details_pushed_it_over(line: &ImportLedgerLine, endpoint: &TallyEndpointConfig) {
    assert_eq!(
        review_preview_for_form(line, endpoint, PostScope::Vouchers, PreviewForm::Listed).err(),
        Some(FailureCode::from(ImportPostCode::ReviewTooLarge))
    );
    assert!(e_invoice_details_pushed_review_over(line, endpoint));
}

#[test]
fn the_e_invoice_details_push_a_six_leg_invoice_over_the_limit() {
    let (plain, endpoint) = invoice_batch(json!([
        {"ledger":"Walk-in Customers","amount":"1050.00","side":"Dr"},
        {"ledger":"Sales - Consulting Services (SAC 998311)","amount":"500.00","side":"Cr"},
        {"ledger":"Sales - Training Services (SAC 999293)","amount":"300.00","side":"Cr"},
        {"ledger":"Sales - Other Services (SAC 999799)","amount":"200.00","side":"Cr"},
        {"ledger":"Output CGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"},
        {"ledger":"Output SGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"}
    ]));
    let accepted =
        review_preview_for_form(&plain, &endpoint, PostScope::Vouchers, PreviewForm::Listed)
            .expect("the six-leg invoice without details fits");
    assert_eq!(accepted.text.lines().count(), 24);

    let mut detailed = plain;
    add_e_invoice_details(&mut detailed);
    assert_details_pushed_it_over(&detailed, &endpoint);
}

#[test]
fn the_e_invoice_details_push_an_on_account_invoice_over_the_limit() {
    let (mut plain, endpoint) = invoice_batch(json!([
        {"ledger":"Customer A","amount":"11200.40","side":"Dr"},
        {"ledger":"Sales","amount":"10000.00","side":"Cr"},
        {"ledger":"Output CGST","amount":"600.00","side":"Cr"},
        {"ledger":"Output SGST","amount":"600.00","side":"Cr"},
        {"ledger":"Round Off","amount":"0.40","side":"Cr"}
    ]));
    plain.on_account_approved =
        serde_json::from_value(json!([{"ledger":"Sales","party_digest":"a".repeat(64)}])).unwrap();
    let accepted =
        review_preview_for_form(&plain, &endpoint, PostScope::Vouchers, PreviewForm::Listed)
            .expect("the On Account invoice without details fits");
    assert_eq!(accepted.text.lines().count(), 24);

    let mut detailed = plain;
    add_e_invoice_details(&mut detailed);
    assert_details_pushed_it_over(&detailed, &endpoint);
}

/// An invoice over the limit without its details is not said to be pushed over
/// by them, and one with no details at all is never said to be.
#[test]
fn e_invoice_details_are_named_only_when_removing_them_makes_the_text_fit() {
    let (plain, endpoint) = invoice_batch(json!([
        {"ledger":"Walk-in Customers","amount":"1150.00","side":"Dr"},
        {"ledger":"Sales - Consulting Services (SAC 998311)","amount":"500.00","side":"Cr"},
        {"ledger":"Sales - Training Services (SAC 999293)","amount":"300.00","side":"Cr"},
        {"ledger":"Sales - Other Services (SAC 999799)","amount":"200.00","side":"Cr"},
        {"ledger":"Sales - Extra Services (SAC 999799)","amount":"100.00","side":"Cr"},
        {"ledger":"Output CGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"},
        {"ledger":"Output SGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"}
    ]));
    assert_eq!(
        review_preview_for_form(&plain, &endpoint, PostScope::Vouchers, PreviewForm::Listed).err(),
        Some(FailureCode::from(ImportPostCode::ReviewTooLarge)),
        "seven legs are over the limit without details"
    );
    assert!(!e_invoice_details_pushed_review_over(&plain, &endpoint));
    let mut detailed = plain;
    add_e_invoice_details(&mut detailed);
    assert!(!e_invoice_details_pushed_review_over(&detailed, &endpoint));
}

/// An invoice of up to three sales legs (a customer, the sales ledgers and the
/// two tax heads: the most the window holds, since the line under the entries is
/// not printed when no ledger is marked) is shown whole, inside the caps, with
/// every ledger and amount on a line of its own; it is never cut.
#[test]
fn an_invoice_of_three_sales_legs_is_shown_whole_inside_the_dialogs_caps() {
    let (line, endpoint) = invoice_batch(json!([
        {"ledger":"Walk-in Customers","amount":"1050.00","side":"Dr"},
        {"ledger":"Sales - Consulting Services (SAC 998311)","amount":"500.00","side":"Cr"},
        {"ledger":"Sales - Training Services (SAC 999293)","amount":"300.00","side":"Cr"},
        {"ledger":"Sales - Other Services (SAC 999799)","amount":"200.00","side":"Cr"},
        {"ledger":"Output CGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"},
        {"ledger":"Output SGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"}
    ]));
    let preview = review_preview_for(&line, &endpoint, PostScope::Vouchers)
        .expect("a six-leg invoice fits the dialog");
    assert!(preview.lines().count() <= 24, "{preview}");
    assert!(preview.chars().count() <= 1_600, "{preview}");
    assert!(
        preview.lines().all(|l| l.chars().count() <= 100),
        "{preview}"
    );
    for needed in [
        "Dr 1050.00  \"Walk-in Customers\"",
        "Cr 500.00  \"Sales - Consulting Services (SAC 998311)\"",
        "Cr 300.00  \"Sales - Training Services (SAC 999293)\"",
        "Cr 200.00  \"Sales - Other Services (SAC 999799)\"",
        "Cr 25.00  \"Output CGST @ 2.5% (Rajasthan)\"",
        "Cr 25.00  \"Output SGST @ 2.5% (Rajasthan)\"",
        "Checked: customer, Sales Accounts ledgers, CGST and state tax per line at the ledger's rate.",
    ] {
        assert!(preview.contains(needed), "lacks {needed:?}:\n{preview}");
    }
    // Longer names than any of these are refused as too large, never cut.
    let long = "L".repeat(90);
    let (line, endpoint) = invoice_batch(json!([
        {"ledger":"Walk-in Customers","amount":"1050.00","side":"Dr"},
        {"ledger":format!("Sales {long} one"),"amount":"500.00","side":"Cr"},
        {"ledger":format!("Sales {long} two"),"amount":"300.00","side":"Cr"},
        {"ledger":format!("Sales {long} three"),"amount":"200.00","side":"Cr"},
        {"ledger":format!("Output CGST {long}"),"amount":"25.00","side":"Cr"},
        {"ledger":format!("Output SGST {long}"),"amount":"25.00","side":"Cr"}
    ]));
    assert_eq!(
        review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// An invoice whose sales ledgers' HSN/SAC carry a warning says so, with the
/// number of ledgers warned about, on the line that says what was checked, in
/// place of it and no longer, so the fullest invoice the window holds still
/// fits: a warning never refuses a post.
#[test]
fn an_hsn_warning_changes_the_checked_line_and_never_the_windows_size() {
    assert!(
        super::invoice_checked_hsn_line(9).chars().count()
            <= super::INVOICE_CHECKED_LINE.chars().count()
    );
    let entries = json!([
        {"ledger":"Walk-in Customers","amount":"1050.00","side":"Dr"},
        {"ledger":"Sales - Consulting Services (SAC 998311)","amount":"500.00","side":"Cr"},
        {"ledger":"Sales - Training Services (SAC 999293)","amount":"300.00","side":"Cr"},
        {"ledger":"Sales - Other Services (SAC 999799)","amount":"200.00","side":"Cr"},
        {"ledger":"Output CGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"},
        {"ledger":"Output SGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"}
    ]);
    let (line, endpoint) = invoice_batch(entries.clone());
    let clean = review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap();
    let (mut line, endpoint) = invoice_batch(entries);
    line.vouchers[0]
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .hsn_warnings = serde_json::from_value(json!([
        {"code":"hsn_warning_not_six_digits","ledger":"Sales - Consulting Services (SAC 998311)",
         "level":"company","characters":4},
        {"code":"hsn_warning_not_six_digits","ledger":"Sales - Other Services (SAC 999799)",
         "level":"company","characters":4},
        {"code":"hsn_warning_type_of_supply_not_judged","ledger":"Sales - Other Services (SAC 999799)",
         "level":"company","characters":4}
    ]))
    .unwrap();
    let warned = review_preview_for(&line, &endpoint, PostScope::Vouchers)
        .expect("a warning never makes the window too large");
    assert_eq!(
        warned,
        clean.replace(
            super::INVOICE_CHECKED_LINE,
            "Checked: customer, Sales Accounts ledgers, tax per line at ledger rate. HSN/SAC: 2 to check."
        )
    );
    assert_ne!(warned, clean);
    assert!(warned.lines().count() <= 24 && warned.chars().count() <= 1_600);
}

/// A Purchase whose supplier-bill check read some months for the supplier's
/// ledger only (#628) says so first: how many months, and that a copy there
/// may be missed. Only the other months are said not to hold the bill, and the
/// GSTIN tie is never claimed when every month was read by the ledger. One
/// line, fitting the dialog for up to the twelve months of a year and a
/// one-digit ledger count, claiming no wider check than the plain line.
#[test]
fn a_purchase_checked_by_the_suppliers_ledger_only_says_so_first() {
    assert_eq!(
        super::purchase_checked_ledger_only_line(1, 0),
        "1 mo. by supplier ledger only, may miss copies; others: bill not in FY Purchases of ledger/GSTIN."
    );
    assert_eq!(
        super::purchase_checked_ledger_only_line(2, 3),
        "2 mo. by supplier ledger only, may miss copies; rest: not in FY Purchases. HSN/SAC: 3 to check."
    );
    assert_eq!(
        super::purchase_checked_ledger_only_line(12, 0),
        "12 mo. by supplier ledger only, may miss copies of this bill."
    );
    assert_eq!(
        super::purchase_checked_ledger_only_line(12, 4),
        "12 mo. by supplier ledger only, may miss copies of this bill. HSN/SAC: 4 to check."
    );
    for months in 1..=12 {
        for ledgers in 0..=9 {
            let line = super::purchase_checked_ledger_only_line(months, ledgers);
            assert_eq!(line.lines().count(), 1, "{line}");
            assert!(line.chars().count() <= 100, "{line}");
            assert!(
                line.starts_with(&format!(
                    "{months} mo. by supplier ledger only, may miss copies"
                )),
                "{line}"
            );
            assert_eq!(line.contains("not in FY Purchases"), months < 12, "{line}");
            assert!(!line.contains("number"), "{line}");
            assert!(!line.contains("duplicate"), "{line}");
        }
    }
}

/// A Purchase's approval (#628) names the supplier and the supplier's bill
/// with its date, says what was checked, and fits the dialog: every line at
/// most 100 characters, and its HSN/SAC line no longer than its plain one.
/// Both lines say the bill was looked for in the financial year's Purchases
/// of the supplier's ledger or GSTIN, which is what the build reads, and
/// claim no wider check: not a duplicate check, and not the bill number
/// checked in every ledger.
#[test]
fn a_purchases_approval_names_the_supplier_and_the_bill_and_fits_the_dialog() {
    assert_eq!(
        super::PURCHASE_CHECKED_LINE,
        "Checked: supplier, ledgers, tax at ledger rate, bill date; bill not in FY Purchases of ledger/GSTIN."
    );
    assert_eq!(super::PURCHASE_CHECKED_LINE.chars().count(), 100);
    assert!(
        super::purchase_checked_hsn_line(9).chars().count()
            <= super::PURCHASE_CHECKED_LINE.chars().count()
    );
    for line in [
        super::PURCHASE_CHECKED_LINE.to_string(),
        super::purchase_checked_hsn_line(9),
    ] {
        assert!(
            line.contains("; bill not in FY Purchases of ledger/GSTIN"),
            "{line}"
        );
        assert!(!line.contains("number"), "{line}");
        assert!(!line.contains("duplicate"), "{line}");
    }
    let (mut line, endpoint) = batch();
    line.vouchers = serde_json::from_value(json!([{
        "bridge_txn_id":"purchase-test","date":"20260901","voucher_type":"Purchase",
        "narration":"Synthetic test only","reference":"SB/77","voucher_number":"P-1",
        "invoice":{"voucher_type_name":"Purchase Acc","place_of_supply":"Rajasthan",
            "round_off_ledger":"Round Off","supplier_bill_date":"20260828",
            "observed":{"voucher_type_guid":"g-type","party_gstin":"08ZZZZZ0000Z1ZQ",
                "party_state":"Rajasthan","party_registration_type":"Regular",
                "party_bill_wise":false,"company_state":"Rajasthan"}},
        "entries":[
            {"ledger":"Supplier A","amount":"11200.40","side":"Cr"},
            {"ledger":"Purchase","amount":"10000.00","side":"Dr"},
            {"ledger":"Input CGST","amount":"600.00","side":"Dr"},
            {"ledger":"Input SGST","amount":"600.00","side":"Dr"},
            {"ledger":"Round Off","amount":"0.40","side":"Dr"}
        ]
    }]))
    .unwrap();
    line.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &line.vouchers,
            &line.batch_id,
        )
        .as_bytes(),
    );
    let preview = review_preview_for(&line, &endpoint, PostScope::Vouchers)
        .expect("a five-leg Purchase fits the dialog");
    for needed in [
        "Create ONE Purchase invoice in \"Synthetic Accounts\"\n",
        "Voucher type: \"Purchase Acc\"  Date: 1-Sep-2026  Number: \"P-1\"\n",
        "\nSupplier: \"Supplier A\"\n",
        "Regular, GSTIN 08ZZZZZ0000Z1ZQ  Place of supply: Rajasthan\n",
        "Bill allocation: none (supplier not bill-wise)\n",
        "Cr 11200.40  \"Supplier A\"\n",
        "Dr 10000.00  \"Purchase\"\n",
        "\nChecked: supplier, ledgers, tax at ledger rate, bill date; bill not in FY Purchases of ledger/GSTIN.\n",
        "\nSupplier bill: \"SB/77\" dated 28-Aug-2026\nNarration: \"Synthetic test only\"",
    ] {
        assert!(
            preview.contains(needed),
            "the dialog lacks {needed:?}:\n{preview}"
        );
    }
    assert!(!preview.contains("Customer"), "{preview}");
    assert!(
        preview.lines().count() <= 24 && preview.lines().all(|l| l.chars().count() <= 100),
        "{preview}"
    );
    // The supplier's bill number is text of the caller's own: one that would
    // break the dialog's layout is refused, never shown.
    let mut broken = line.clone();
    broken.vouchers[0].reference = Some("SB\u{2028}77".to_string());
    assert_eq!(
        review_preview_for(&broken, &endpoint, PostScope::Vouchers).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    // A saved Purchase is admitted under the live list, which holds the type;
    // under the list as it stood before Purchase qualified, the same saved
    // line is never posted, however the batch came to be saved.
    assert!(super::super::LIVE_QUALIFIED_VOUCHER_TYPES.contains(&VoucherType::Purchase));
    assert!(admit_saved_voucher(&line, &endpoint, PostScope::Vouchers, 1).is_ok());
    assert_eq!(
        super::super::TEST_QUALIFIED_VOUCHER_TYPES
            .sync_scope(super::super::PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES, || {
                admit_saved_voucher(&line, &endpoint, PostScope::Vouchers, 1)
            })
            .unwrap_err(),
        FailureCode::from(ImportPayloadCode::VoucherTypeUnqualified)
    );
}

/// The approval a person gives to a GST invoice shows what they are agreeing to,
/// inside the dialog's caps, with a round off (five legs, one sales leg),
/// and a saved invoice is posted only while Sales is a qualified type.
#[test]
fn an_invoice_shows_what_a_gst_document_needs_and_is_not_posted_while_unqualified() {
    let (line, endpoint) = invoice_batch(json!([
        {"ledger":"Customer A","amount":"11200.40","side":"Dr"},
        {"ledger":"Sales","amount":"10000.00","side":"Cr"},
        {"ledger":"Output CGST","amount":"600.00","side":"Cr"},
        {"ledger":"Output SGST","amount":"600.00","side":"Cr"},
        {"ledger":"Round Off","amount":"0.40","side":"Cr"}
    ]));
    let preview = review_preview_for(&line, &endpoint, PostScope::Vouchers)
        .expect("a five-leg invoice fits the dialog");
    for needed in [
        "Create ONE Sales invoice",
        "Voucher type: \"Sales Acc\"",
        "Number: \"278\"",
        "Customer: \"Customer A\"",
        "Unregistered, no GSTIN  Place of supply: Rajasthan",
        "Bill allocation: New Ref \"278\"\n",
        "Dr 11200.40  \"Customer A\"",
        "Cr 0.40  \"Round Off\"",
    ] {
        assert!(
            preview.contains(needed),
            "the dialog lacks {needed:?}:\n{preview}"
        );
    }
    assert!(
        preview.lines().count() <= 24 && preview.lines().all(|l| l.chars().count() <= 100),
        "{preview}"
    );
    // The whole text, line by line: the voucher's own text is last, under its
    // heading and after the agent's timing line; the cue stands once, above the
    // entries, on a line of the dialog's own that carries none of the voucher's
    // text; no ledger is recorded as approved On Account, so no line is marked
    // and there is no line under the entries.
    let company_line = format!("Company GUID: {}", sentinel_uuid(2));
    let batch_line = format!("Batch: {}", sentinel_batch_id(1));
    let text = |entries: [&str; 5], under_the_entries: &str| {
        [
            "Create ONE Sales invoice in \"Synthetic Accounts\"",
            company_line.as_str(),
            "Company number: 100001  Books from: 1-Apr-2026",
            "Tally: http://127.0.0.1:9001  (the voucher's own text: last two lines)",
            "Voucher type: \"Sales Acc\"  Date: 1-Sep-2026  Number: \"278\"",
            "Customer: \"Customer A\"",
            "Unregistered, no GSTIN  Place of supply: Rajasthan",
            "Bill allocation: New Ref \"278\"",
        ]
        .into_iter()
        .chain(entries)
        // The line under the entries is the On Account legend; with none it is
        // not printed.
        .chain(Some(under_the_entries).filter(|under| !under.is_empty()))
        .chain([
            // Totals are printed as the other dialogs print them, without
            // trailing zeros.
            "Total debit: 11200.4  Total credit: 11200.4",
            "Checked: customer, Sales Accounts ledgers, CGST and state tax per line at the ledger's rate.",
            batch_line.as_str(),
            "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
            "Do not post a file already imported manually. Pause other edits/imports in this company.",
            "After a timeout, reconcile this batch; do not rebuild or resend it.",
        ])
        .map(str::to_string)
        .chain(agent_post_timing_lines())
        .chain([
            VOUCHER_TEXT_HEADING.to_string(),
            "Reference: \"278\"".to_string(),
            "Narration: \"Synthetic test only\"".to_string(),
        ])
        .collect::<Vec<_>>()
    };
    assert_eq!(
        preview.lines().collect::<Vec<_>>(),
        text(
            [
                "Dr 11200.40  \"Customer A\"",
                "Cr 10000.00  \"Sales\"",
                "Cr 600.00  \"Output CGST\"",
                "Cr 600.00  \"Output SGST\"",
                "Cr 0.40  \"Round Off\"",
            ],
            ""
        )
    );
    assert_eq!(preview.lines().count(), 23, "{preview}");
    // E-invoice details add the IRN as one line under the registration and the acknowledgement
    // after the bill allocation, so the five-leg invoice with a round off still fits (#2162
    // item 9; the details are row 2162-IRN9's, as Tally stored them).
    let mut detailed = line.clone();
    detailed.vouchers[0].invoice.as_mut().unwrap().e_invoice = Some(
        serde_json::from_value(json!({
            "irn": "c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0",
            "ack_no": "445566",
            "ack_date": "2025-04-03"
        }))
        .unwrap(),
    );
    let with_details = review_preview_for(&detailed, &endpoint, PostScope::Vouchers)
        .expect("a five-leg invoice with e-invoice details fits the dialog");
    let mut expected = text(
        [
            "Dr 11200.40  \"Customer A\"",
            "Cr 10000.00  \"Sales\"",
            "Cr 600.00  \"Output CGST\"",
            "Cr 600.00  \"Output SGST\"",
            "Cr 0.40  \"Round Off\"",
        ],
        "",
    );
    let allocation = expected
        .iter()
        .position(|shown| shown == "Bill allocation: New Ref \"278\"")
        .unwrap();
    expected[allocation].push_str("  E-invoice ack: 445566 of 2025-04-03");
    expected.insert(
        allocation,
        "E-invoice IRN: c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0"
            .to_string(),
    );
    assert_eq!(with_details.lines().collect::<Vec<_>>(), expected);
    assert_eq!(with_details.lines().count(), 24, "{with_details}");
    // A leg the batch records as approved On Account is marked on its own line
    // and on no other, and the legend takes the blank line's place: the dialog
    // still fits with a round off.
    let mut approved = line.clone();
    approved.on_account_approved =
        serde_json::from_value(json!([{"ledger":"Sales","party_digest":"a".repeat(64)}])).unwrap();
    let marked = review_preview_for(&approved, &endpoint, PostScope::Vouchers)
        .expect("a marked five-leg invoice fits the dialog");
    assert_eq!(
        marked.lines().collect::<Vec<_>>(),
        text(
            [
                "Dr 11200.40  \"Customer A\"",
                "Cr 10000.00  On Account  \"Sales\"",
                "Cr 600.00  \"Output CGST\"",
                "Cr 600.00  \"Output SGST\"",
                "Cr 0.40  \"Round Off\"",
            ],
            ON_ACCOUNT_LEGEND
        )
    );
    // A record that approves the customer On Account is not one a build
    // writes (the customer's entry carries a New Ref or the customer is not
    // bill-wise): refused, never shown as both.
    let mut crafted = line.clone();
    crafted.on_account_approved =
        serde_json::from_value(json!([{"ledger":"Customer A","party_digest":"b".repeat(64)}]))
            .unwrap();
    assert_eq!(
        review_preview_for(&crafted, &endpoint, PostScope::Vouchers).unwrap_err(),
        FailureCode::from(ImportPostCode::InvoiceNotObserved)
    );
    // A number outside the invoice alphabet never reaches a line above the
    // entries, a narration with a line break is refused, and a text over the
    // dialog's caps is refused, never cut.
    let with = |change: &dyn Fn(&mut ImportVoucher)| {
        let mut other = line.clone();
        change(&mut other.vouchers[0]);
        review_preview_for(&other, &endpoint, PostScope::Vouchers).unwrap_err()
    };
    assert_eq!(
        with(&|voucher| voucher.voucher_number = Some("27 8".into())),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    assert_eq!(
        with(&|voucher| voucher.narration = Some("first\nTotal debit: 1".into())),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    assert_eq!(
        with(&|voucher| voucher.narration = Some("n".repeat(90))),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    assert_eq!(
        with(&|voucher| voucher.narration = Some("many words ".repeat(60))),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    // Postable now that Sales is qualified, and not against the list before it
    // was, however the batch came to be saved.
    assert!(admit_saved_voucher(&line, &endpoint, PostScope::Vouchers, 1).is_ok());
    // The desktop's review was built for one Journal: its scope refuses the
    // invoice itself, not only the numbering guard behind it.
    assert_eq!(
        admit_saved_journal(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::RequiresOneJournal)
    );
    assert_eq!(
        super::super::TEST_QUALIFIED_VOUCHER_TYPES
            .sync_scope(super::super::PRE_SALES_QUALIFIED_VOUCHER_TYPES, || {
                admit_saved_voucher(&line, &endpoint, PostScope::Vouchers, 1)
            })
            .unwrap_err(),
        FailureCode::from(ImportPayloadCode::VoucherTypeUnqualified)
    );
    // A registered customer that is not bill-wise says so, and a long customer name still fits.
    let (mut other, endpoint) = invoice_batch(json!([
        {"ledger":"A very long customer ledger name that goes on and on, Private Limited, Unit 2","amount":"11200.00","side":"Dr"},
        {"ledger":"Sales","amount":"10000.00","side":"Cr"},
        {"ledger":"Output CGST","amount":"600.00","side":"Cr"},
        {"ledger":"Output SGST","amount":"600.00","side":"Cr"}
    ]));
    if let Some(detail) = other.vouchers[0].invoice.as_mut() {
        detail.round_off_ledger = None;
        if let Some(seen) = detail.observed.as_mut() {
            seen.party_gstin = Some("08ZZZZZ0000Z1ZQ".into());
            seen.party_registration_type = "Regular".into();
            seen.party_bill_wise = false;
        }
    }
    let preview = review_preview_for(&other, &endpoint, PostScope::Vouchers).unwrap();
    assert!(
        preview.contains("Regular, GSTIN ") && preview.contains("none (customer not bill-wise)"),
        "{preview}"
    );
    assert!(
        preview.lines().all(|l| l.chars().count() <= 100),
        "{preview}"
    );
}

/// A one-voucher approval text ends with the voucher's own text: the heading,
/// the reference and the narration are its last three lines, present or not,
/// after every line ComplyEaze Bridge writes itself, the agent's timing line
/// included; the date line says where they are.
#[test]
fn a_one_voucher_text_ends_with_the_vouchers_own_text() {
    let (with_text, endpoint) = batch();
    let mut without = with_text.clone();
    without.vouchers[0].reference = None;
    without.vouchers[0].narration = None;
    let timing = agent_post_timing_lines().to_vec();
    for (line, reference, narration) in [
        (
            &with_text,
            "Reference: \"REF-1\"",
            "Narration: \"Synthetic test only\"",
        ),
        (&without, "Reference: (none)", "Narration: (none)"),
    ] {
        for footer in [Vec::new(), timing.clone()] {
            let text = review_preview_with(line, &endpoint, &footer).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let (own, voucher_text) = lines.split_at(lines.len() - 3);
            assert_eq!(
                voucher_text,
                [VOUCHER_TEXT_HEADING, reference, narration],
                "{text}"
            );
            assert_eq!(
                own[4],
                format!("Date: 1-Sep-2026  Voucher number: Tally assigns it  {VOUCHER_TEXT_CUE}"),
                "{text}"
            );
            // Every line the dialog writes itself is above the heading, and
            // the voucher's text is nowhere among them.
            for start in [
                "Create ONE ",
                "Dr ",
                "Cr ",
                "Total debit: ",
                "Batch: ",
                "After a timeout, ",
            ] {
                assert_eq!(
                    own.iter().filter(|shown| shown.starts_with(start)).count(),
                    1,
                    "{start:?} in {text}"
                );
            }
            assert!(!own.iter().any(|shown| {
                shown.starts_with("Reference: ") || shown.starts_with("Narration: ")
            }));
            assert_eq!(
                own.last().copied(),
                Some(footer.last().map_or(
                    "After a timeout, reconcile this batch; do not rebuild or resend it.",
                    String::as_str
                )),
                "{text}"
            );
            // Five header lines, a blank, two entries, the line under them,
            // the totals, the batch, four standing sentences, then the footer.
            assert_eq!(own.len(), 15 + footer.len(), "{text}");
        }
    }
    assert!(VOUCHER_TEXT_HEADING.chars().count() <= BATCH_REVIEW_MAX_LINE_CHARS);
}

/// The voucher's own text shown in parts under a `label`, quoted one part a
/// line as `<label> (k): "…"`, read back into its parts.
fn parts_below(lines: &[&str], label: &str) -> Vec<String> {
    lines
        .iter()
        .filter_map(|shown| {
            let (number, quoted) = shown
                .strip_prefix(&format!("{label} ("))?
                .split_once("): ")?;
            number.parse::<usize>().ok()?;
            Some(serde_json::from_str::<String>(quoted).unwrap())
        })
        .collect()
}

/// #1535: a narration too long for one line is shown in parts below the
/// heading, each quoted on its own line and split only at a space, so that
/// joined in order they are the posted text. The line above the heading
/// counts them, the date line points below the dashes, and the desktop
/// Journal route shows the same text. A reference is never split.
#[test]
fn a_long_narration_is_shown_in_quoted_parts_below_the_dashes() {
    let (mut line, endpoint) = batch();
    let narration = "Synthetic statement row: cash deposit at the branch counter 000123 | Synthetic Bank Ledger | 03-08-2026 | cash purpose not confirmed";
    line.vouchers[0].narration = Some(narration.into());
    refresh_batch_sha256(&mut line);
    let text = review_preview_with(&line, &endpoint, &[]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let heading = lines
        .iter()
        .position(|shown| *shown == VOUCHER_TEXT_HEADING)
        .unwrap();
    assert_eq!(
        lines[heading - 1],
        "Below the dashes: the reference on one line, then the narration in 2 parts.",
        "{text}"
    );
    assert_eq!(
        lines[4],
        format!("Date: 1-Sep-2026  Voucher number: Tally assigns it  {VOUCHER_TEXT_CUE_PARTS}"),
        "{text}"
    );
    // One dashed line, and everything the voucher wrote is under it.
    assert_eq!(
        lines.iter().filter(|shown| shown.contains("----")).count(),
        1
    );
    let below = &lines[heading + 1..];
    assert_eq!(below[0], "Reference: \"REF-1\"", "{text}");
    let parts = parts_below(below, "Narration");
    assert_eq!(parts.len(), 2, "{text}");
    assert_eq!(below.len(), 1 + parts.len(), "{text}");
    assert_eq!(parts.concat(), narration, "{text}");
    assert!(parts[0].ends_with(' '), "{text}");
    assert!(
        lines
            .iter()
            .all(|shown| shown.chars().count() <= BATCH_REVIEW_MAX_LINE_CHARS),
        "{text}"
    );
    assert!(VOUCHER_TEXT_CUE_PARTS.chars().count() <= VOUCHER_TEXT_CUE.chars().count() + 2);
    // The desktop Journal route shows the same text.
    assert_eq!(admit_saved_journal(&line, &endpoint).unwrap().1, text);
    // A reference too long for one line is refused, as before.
    line.vouchers[0].reference = Some(
        "Synthetic reference that is long enough to pass one line of this approval dialog, with spaces".into(),
    );
    refresh_batch_sha256(&mut line);
    assert_eq!(
        review_preview_with(&line, &endpoint, &[]).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// #1535: a part that holds a quote or a backslash is shown escaped, as the
/// dialog quotes every value, and reads back as the posted text: the quote
/// cannot close the part early and the backslash cannot hide the next
/// character.
#[test]
fn a_narration_in_parts_holding_a_quote_and_a_backslash_reads_back_whole() {
    let (mut line, endpoint) = batch();
    let narration = "Synthetic statement row: the \"cash\" deposit at C:\\branch\\counter 000123 | Synthetic Bank Ledger | 03-08-2026 | cash purpose not confirmed";
    line.vouchers[0].narration = Some(narration.into());
    refresh_batch_sha256(&mut line);
    let text = review_preview_with(&line, &endpoint, &[]).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let heading = lines
        .iter()
        .position(|shown| *shown == VOUCHER_TEXT_HEADING)
        .unwrap();
    let below = &lines[heading + 1..];
    let parts = parts_below(below, "Narration");
    assert!(parts.len() >= 2, "{text}");
    assert_eq!(parts.concat(), narration, "{text}");
    // Shown escaped: the line holds the backslash-quote and the doubled
    // backslash, not the bare characters.
    let shown = below[1..].join("\n");
    assert!(shown.contains("\\\"cash\\\""), "{text}");
    assert!(shown.contains("C:\\\\branch\\\\counter"), "{text}");
}

/// #1535: a narration in parts that holds the On Account legend's words and a
/// marked ledger's name neither adds a legend line nor passes for a marked
/// entry: each part begins with its label, so the seal's checks still hold.
#[test]
fn a_narration_in_parts_cannot_pass_for_the_on_account_lines() {
    let (mut line, endpoint) = batch();
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":"Party A","amount":"10.00","side":"Dr"},
        {"ledger":"Cash","amount":"10.00","side":"Cr"}]))
    .unwrap();
    line.vouchers[0].narration = Some(format!(
        "{ON_ACCOUNT_LEGEND} and On Account \"Party A\" again in this synthetic narration"
    ));
    refresh_batch_sha256(&mut line);
    approve_on_account(&mut line, &["Party A"]);
    let text = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    assert_eq!(
        text.lines()
            .filter(|shown| *shown == ON_ACCOUNT_LEGEND)
            .count(),
        1,
        "{text}"
    );
    assert!(text.contains("\nNarration (2): "), "{text}");
}

/// #1535: a value that does not fit one line and cannot be shown in parts is
/// refused whole, never cut: no space to split at, a dashed run or a number
/// in brackets. On one line the same characters are shown as before.
#[test]
fn a_long_voucher_text_that_cannot_be_shown_in_parts_is_refused_whole() {
    let (mut line, endpoint) = batch();
    let words = "word ".repeat(20);
    for (narration, code) in [
        (
            "x".repeat(120),
            FailureCode::from(ImportPostCode::ReviewTooLarge),
        ),
        (
            format!("{words}---- end"),
            StockItemCreateCode::ReviewLayoutText.into(),
        ),
        (
            format!("{words}(2) end"),
            StockItemCreateCode::ReviewLayoutText.into(),
        ),
    ] {
        line.vouchers[0].narration = Some(narration.clone());
        assert_eq!(
            review_preview_with(&line, &endpoint, &[]).unwrap_err(),
            code,
            "{narration}"
        );
    }
    line.vouchers[0].narration = Some("Rent (2) ----".into());
    let text = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert!(text.ends_with("\nNarration: \"Rent (2) ----\""), "{text}");
    assert!(text.contains(VOUCHER_TEXT_CUE), "{text}");
}

// bridge#626: a ledger name that ends in one CR LF, the one spelling with a
// line break a build binds, is shown in the dialogs with the break written out.

/// What a dialog admits as a ledger name: any name the rules for dialog text
/// admit, and one that ends in exactly one CR LF when the rest is a name the
/// build admits.
#[test]
fn a_ledger_name_may_end_in_exactly_one_line_break() {
    use ReviewTextRefusal::{Format, Layout};
    for (name, expected) in [
        ("Cash", Ok(())),
        ("Cash\r\n", Ok(())),
        ("Cash\n", Err(Layout)),
        ("Cash\r", Err(Layout)),
        ("Cash\n\r", Err(Layout)),
        ("Cash\r\n\r\n", Err(Layout)),
        ("Ca\r\nsh", Err(Layout)),
        ("Ca\r\nsh\r\n", Err(Layout)),
        ("\r\n", Err(Layout)),
        ("Cash\t", Err(Layout)),
        ("Cash\t\r\n", Err(Layout)),
        ("Ca\u{200b}sh", Err(Format)),
        ("Ca\u{200b}sh\r\n", Err(Layout)),
        ("Ca\u{200d}sh\r\n", Err(Format)),
        ("Cash\u{2028}\r\n", Err(Layout)),
        ("Cash\u{85}\r\n", Err(Layout)),
        (" \r\n", Err(Layout)),
    ] {
        assert_eq!(
            ReviewLedgerName::parse(name).map(|_| ()),
            expected,
            "{name:?}"
        );
    }
    // A layout character in any value is reported before a format character
    // in any other, whichever of them is the ledger name.
    for (text, ledger) in [("Pa\u{200b}id", "Cash\n"), ("Pa\nid", "Ca\u{200b}sh")] {
        assert_eq!(
            admit_review_text([text], [ledger]).unwrap_err(),
            Layout,
            "{text:?} {ledger:?}"
        );
    }
    assert_eq!(
        admit_review_text(["Pa\u{200b}id"], ["Cash\r\n"]).unwrap_err(),
        Format
    );
    // The break is written out behind its mark; a name without one is
    // written as it was.
    let shown = |name| ReviewLedgerName::parse(name).unwrap().shown();
    assert_eq!(shown("Cash\r\n"), r#"Line break  "Cash\r\n""#);
    assert_eq!(shown("Cash"), r#""Cash""#);
    assert_eq!(LINE_BREAK_MARK, "Line break  ");
    assert_eq!(
        LINE_BREAK_NOTE,
        r"Line break: a name that ends in a line break in Tally (shown as \r\n). No other name here has one."
    );
    assert!(LINE_BREAK_NOTE.chars().count() <= BATCH_REVIEW_MAX_LINE_CHARS);
}

/// A name that spells a line break in typed characters (backslash, r,
/// backslash, n) is an ordinary name: it is admitted, takes no mark and no
/// explaining line, and is written with each backslash doubled. With a line
/// break after those characters it is marked like any name that ends in one.
#[test]
fn a_name_that_spells_a_line_break_in_typed_characters_takes_no_mark() {
    let typed = ReviewLedgerName::parse(r"Expense\r\n").unwrap();
    assert!(!typed.ends_in_line_break());
    assert_eq!(typed.shown(), r#""Expense\\r\\n""#);
    let both = ReviewLedgerName::parse("Expense\\r\\n\r\n").unwrap();
    assert!(both.ends_in_line_break());
    assert_eq!(both.shown(), r#"Line break  "Expense\\r\\n\r\n""#);

    let (mut line, endpoint) = batch();
    line.vouchers[0].entries[0].ledger = r"Expense\r\n".into();
    let alone = agent_review_preview(&line, &endpoint).unwrap();
    assert!(
        alone
            .lines()
            .any(|shown| shown == r#"Dr 12.50  "Expense\\r\\n""#),
        "{alone}"
    );
    assert!(!alone.contains("Line break"), "{alone}");
    // Beside a name that does end in a line break, only that name is marked.
    line.vouchers[0].entries[1].ledger = "Cash\r\n".into();
    let beside = agent_review_preview(&line, &endpoint).unwrap();
    let beside: Vec<&str> = beside.lines().collect();
    let entry = beside
        .iter()
        .position(|shown| *shown == r#"Dr 12.50  "Expense\\r\\n""#)
        .expect("the typed name's line");
    assert_eq!(
        beside[entry + 1..entry + 3],
        [r#"Cr 12.50  Line break  "Cash\r\n""#, LINE_BREAK_NOTE]
    );
}

fn line_break_twin(named: &str, other: &str) -> LineBreakTwin {
    LineBreakTwin {
        named: named.into(),
        named_group: "Current Assets".into(),
        other: other.into(),
        other_group: "Bank Accounts".into(),
    }
}

/// #626: every form of the dialog names both ledgers of a pair, each with its
/// group, and which one the post uses, in either direction; the name is
/// written bare, so the only marked name is one the voucher lines show.
#[test]
fn a_dialog_names_both_ledgers_of_a_line_break_pair_and_which_is_used() {
    let (mut single, endpoint) = batch();
    let plain = line_break_twin("Cash", "Cash\r\n");
    let text = review_preview_with_twins(
        &single,
        &endpoint,
        PreviewForm::Listed,
        std::slice::from_ref(&plain),
    )
    .unwrap()
    .text;
    let expected = [
        r#"Used: "Cash", no line break at its end, group "Current Assets""#,
        r#"Not used: "Cash", line break at its end, group "Bank Accounts""#,
    ];
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.windows(2).any(|shown| shown == expected), "{text}");
    assert!(!text.contains("Line break"), "{text}");

    single.vouchers[0].entries[1].ledger = "Cash\r\n".into();
    refresh_batch_sha256(&mut single);
    let broken = line_break_twin("Cash\r\n", "Cash");
    let text = review_preview_with_twins(
        &single,
        &endpoint,
        PreviewForm::Listed,
        std::slice::from_ref(&broken),
    )
    .unwrap()
    .text;
    for shown in [
        r#"Used: "Cash", line break at its end, group "Current Assets""#,
        r#"Not used: "Cash", no line break at its end, group "Bank Accounts""#,
    ] {
        assert!(text.lines().any(|line| line == shown), "{text}");
    }

    let (several, endpoint) = batch_of_every_type();
    for form in [PreviewForm::Listed, PreviewForm::TotalsOnly] {
        let text =
            review_preview_with_twins(&several, &endpoint, form, std::slice::from_ref(&plain))
                .unwrap()
                .text;
        assert!(text.contains(expected[0]), "{form:?}: {text}");
        assert!(text.contains(expected[1]), "{form:?}: {text}");
    }
}

/// #626: a group is Tally's text, so a dialog refuses one it could not show
/// whole, as it refuses any other value.
#[test]
fn a_dialog_refuses_a_line_break_pair_whose_group_it_cannot_show() {
    let (single, endpoint) = batch();
    let mut twin = line_break_twin("Cash", "Cash\r\n");
    twin.other_group = "Bank\nAccounts".into();
    assert_eq!(
        review_preview_with_twins(&single, &endpoint, PreviewForm::Listed, &[twin]).err(),
        Some(FailureCode::from(StockItemCreateCode::ReviewLayoutText))
    );
}

/// An assistant's one-voucher text shows such a name quoted with its break
/// written out and the mark before it, with the line that explains the mark
/// once, under the entries and the On Account sentence and above the totals;
/// no control character but the text's own line ends is in it. Only a ledger
/// name is taken so: the same break in the narration, the reference or the
/// company name is refused as before.
#[test]
fn a_one_voucher_text_shows_a_line_break_at_the_end_of_a_ledger_name() {
    let (plain, endpoint) = batch();
    let mut line = plain.clone();
    line.vouchers[0].entries[0].ledger = "Expense\r\n".into();
    refresh_batch_sha256(&mut line);
    let text = agent_review_preview(&line, &endpoint).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let entry = lines
        .iter()
        .position(|shown| *shown == r#"Dr 12.50  Line break  "Expense\r\n""#)
        .unwrap_or_else(|| panic!("{text}"));
    assert_eq!(lines[entry + 1], r#"Cr 12.50  "Cash""#, "{text}");
    assert_eq!(lines[entry + 2], LINE_BREAK_NOTE, "{text}");
    assert!(lines[entry + 3].starts_with("Total debit: "), "{text}");
    assert_eq!(
        lines
            .iter()
            .filter(|shown| **shown == LINE_BREAK_NOTE)
            .count(),
        1
    );
    assert!(
        !text
            .chars()
            .any(|shown| shown.is_control() && shown != '\n'),
        "{text:?}"
    );
    // The note stands in the line that is blank without it, so the text has
    // the line count of the same voucher without the break.
    let without = agent_review_preview(&plain, &endpoint).unwrap();
    assert_eq!(lines.len(), without.lines().count());
    assert!(!without.contains(LINE_BREAK_NOTE));
    // With an approved ledger: On Account first, beside the amount; the
    // sentence, then the note.
    approve_on_account(&mut line, &["Expense\r\n"]);
    let marked = agent_review_preview(&line, &endpoint).unwrap();
    let marked: Vec<&str> = marked.lines().collect();
    let entry = marked
        .iter()
        .position(|shown| *shown == r#"Dr 12.50  On Account  Line break  "Expense\r\n""#)
        .expect("the marked entry");
    assert_eq!(
        marked[entry + 2..entry + 4],
        [ON_ACCOUNT_LEGEND, LINE_BREAK_NOTE]
    );
    // With both, the text is one line longer.
    assert_eq!(marked.len(), lines.len() + 1);
    for spoil in [
        |line: &mut ImportLedgerLine| line.vouchers[0].narration = Some("Paid\r\n".into()),
        |line: &mut ImportLedgerLine| line.vouchers[0].reference = Some("REF\r\n".into()),
        |line: &mut ImportLedgerLine| line.company.as_mut().unwrap().name.push_str("\r\n"),
        |line: &mut ImportLedgerLine| line.vouchers[0].entries[1].ledger = "Cash\n".into(),
    ] {
        let mut spoiled = plain.clone();
        spoil(&mut spoiled);
        assert_eq!(
            agent_review_preview(&spoiled, &endpoint).unwrap_err(),
            FailureCode::from(StockItemCreateCode::ReviewLayoutText)
        );
    }
}

/// The desktop Journal route takes no such name: its screen shows a ledger's
/// name as it is. An assistant's post of the same saved batch is admitted,
/// by the check the build uses to say whether a batch can be posted.
#[test]
fn the_desktop_route_refuses_a_ledger_name_ending_in_a_line_break() {
    let (mut line, endpoint) = batch();
    line.vouchers[0].entries[0].ledger = "Expense\r\n".into();
    refresh_batch_sha256(&mut line);
    assert_eq!(
        review_preview_for(&line, &endpoint, PostScope::JournalOnly).unwrap_err(),
        FailureCode::from(ImportPostCode::DesktopLedgerLineBreak)
    );
    assert_eq!(
        admit_saved_journal(&line, &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::DesktopLedgerLineBreak)
    );
    assert!(review_preview_for(&line, &endpoint, PostScope::Vouchers).is_ok());
    assert!(admit_saved_voucher(&line, &endpoint, PostScope::Vouchers, 1).is_ok());
}

/// Records `ledgers` on `line` as approved to take entries On Account, the
/// way the build does once the caller's approvals matched (#1234).
fn approve_on_account(line: &mut ImportLedgerLine, ledgers: &[&str]) {
    line.on_account_approved = Some(
        serde_json::from_value(json!(ledgers
            .iter()
            .map(|ledger| json!({"ledger":ledger,"party_digest":"a".repeat(64)}))
            .collect::<Vec<_>>()))
        .unwrap(),
    );
}

/// The lines of `preview` from its first `Dr`/`Cr` line to the line that
/// follows the block: for one voucher its `Total debit` line, and for a batch,
/// whose `Total debit` line stands in its head (#746), its `Batch:` line. The
/// entries of one voucher or a batch's per-ledger totals, and the line under
/// them.
fn ledger_block(preview: &str) -> Vec<&str> {
    let end = if preview.starts_with("Create ONE ") {
        "Total debit: "
    } else {
        "Batch: "
    };
    preview
        .lines()
        .skip_while(|line| !line.starts_with("Dr ") && !line.starts_with("Cr "))
        .take_while(|line| !line.starts_with(end))
        .collect()
}

/// One voucher's approval marks every entry on a ledger the batch records as
/// approved to take entries On Account, before the quoted name and on both
/// sides, and says once what the mark means, in place of the blank line under
/// the entries: the marked text has the line count of the unmarked one. The
/// desktop's Journal post shows the same text. A record of other ledgers, or
/// of a name that differs by a character or by case, marks nothing and leaves
/// the text as it was.
#[test]
fn one_voucher_marks_each_entry_on_a_ledger_approved_on_account() {
    let (mut line, endpoint) = batch();
    line.vouchers[0].entries = serde_json::from_value(json!([
        {"ledger":"Party A","amount":"10.00","side":"Dr"},
        {"ledger":"Party A","amount":"4.00","side":"Cr"},
        {"ledger":"Cash","amount":"6.00","side":"Cr"}]))
    .unwrap();
    refresh_batch_sha256(&mut line);
    let plain = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    assert_eq!(
        ledger_block(&plain),
        [
            "Dr 10.00  \"Party A\"",
            "Cr 4.00  \"Party A\"",
            "Cr 6.00  \"Cash\"",
            ""
        ],
        "{plain}"
    );
    for other in [&["Party A2"][..], &["party a"], &["Party"], &["Rent"]] {
        approve_on_account(&mut line, other);
        assert_eq!(
            admit_fresh_saved_voucher(&line, &endpoint).unwrap(),
            plain,
            "{other:?}"
        );
    }
    approve_on_account(&mut line, &["Party A"]);
    let marked = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    assert_eq!(
        ledger_block(&marked),
        [
            "Dr 10.00  On Account  \"Party A\"",
            "Cr 4.00  On Account  \"Party A\"",
            "Cr 6.00  \"Cash\"",
            "On Account: a bill-wise ledger when this batch was built. Its entries carry no bill allocation.",
        ],
        "{marked}"
    );
    assert_eq!(marked.lines().count(), plain.lines().count(), "{marked}");
    // Nothing else moves: the reference and the narration are shown as they
    // are, marked or not, as the last two lines.
    let changed: Vec<(&str, &str)> = plain
        .lines()
        .zip(marked.lines())
        .filter(|(before, after)| before != after)
        .collect();
    assert_eq!(
        changed,
        [
            ("Dr 10.00  \"Party A\"", "Dr 10.00  On Account  \"Party A\""),
            ("Cr 4.00  \"Party A\"", "Cr 4.00  On Account  \"Party A\""),
            ("", ON_ACCOUNT_LEGEND),
        ],
        "{marked}"
    );
    assert!(marked.ends_with(&format!(
        "\n{VOUCHER_TEXT_HEADING}\nReference: \"REF-1\"\nNarration: \"Synthetic test only\""
    )));
    assert_eq!(
        marked
            .lines()
            .filter(|line| *line == ON_ACCOUNT_LEGEND)
            .count(),
        1
    );
    assert!(ON_ACCOUNT_LEGEND.chars().count() <= BATCH_REVIEW_MAX_LINE_CHARS);
    assert_eq!(admit_saved_journal(&line, &endpoint).unwrap().1, marked);
    // The agent's text is the same, with its timing line above the heading.
    assert_eq!(
        agent_review_preview(&line, &endpoint).unwrap(),
        marked.replacen(
            &format!("\n{VOUCHER_TEXT_HEADING}"),
            &format!("\n{}\n{VOUCHER_TEXT_HEADING}", agent_post_timing_lines()[0]),
            1
        )
    );
    // A batch saved before the record existed has nothing to mark; it is
    // refused for posting where the record is asked for.
    line.on_account_approved = None;
    assert_eq!(admit_fresh_saved_voucher(&line, &endpoint).unwrap(), plain);
}

/// A batch marks the per-ledger totals line of each recorded ledger and puts
/// the legend in place of the blank line under the totals, so no line is
/// added; the per-voucher lines carry no mark. The marks stay whichever way
/// the voucher lines fall back: over ten vouchers, an unsafe narration, or
/// lines that do not fit.
#[test]
fn a_batch_marks_the_totals_line_of_a_ledger_approved_on_account() {
    let (mut line, endpoint) = batch_of_every_type();
    let plain = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        ledger_block(&plain),
        [
            "Dr 5  Cr 15  2 entries  \"Bank\"",
            "Dr 40  Cr 17.5  3 entries  \"Cash\"",
            "Dr 12.5  Cr 0  1 entry  \"Expense\"",
            "Dr 0  Cr 40  1 entry  \"Party A\"",
            "Dr 15  Cr 0  1 entry  \"Party B\"",
            ""
        ],
        "{plain}"
    );
    approve_on_account(&mut line, &["Party A", "Party B"]);
    let marked_block = [
        "Dr 5  Cr 15  2 entries  \"Bank\"",
        "Dr 40  Cr 17.5  3 entries  \"Cash\"",
        "Dr 12.5  Cr 0  1 entry  \"Expense\"",
        "Dr 0  Cr 40  1 entry  On Account  \"Party A\"",
        "Dr 15  Cr 0  1 entry  On Account  \"Party B\"",
        ON_ACCOUNT_LEGEND,
    ];
    let marked = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(ledger_block(&marked), marked_block, "{marked}");
    assert_eq!(marked.lines().count(), plain.lines().count(), "{marked}");
    // The voucher lines carry no mark, and their heading then says where it is.
    assert_eq!(voucher_block(&plain)[0], VOUCHER_LINES_HEADING);
    assert_eq!(
        voucher_block(&marked)[0],
        "Each voucher: type, date, amount, ledger, narration (no references; On Account is marked below):"
    );
    assert_eq!(
        voucher_block(&marked)[1..],
        voucher_block(&plain)[1..],
        "{marked}"
    );
    assert!(VOUCHER_LINES_HEADING_MARKED.chars().count() <= BATCH_REVIEW_MAX_LINE_CHARS);
    assert!(
        voucher_block(&marked)
            .contains(&"Receipt 2-Sep-2026  40  \"Party A\"  \"Synthetic test only\""),
        "{marked}"
    );

    let mut unsafe_text = line.clone();
    unsafe_text.vouchers[1].narration = Some("line\nbreak".into());
    let mut too_wide = line.clone();
    too_wide.vouchers[3].narration = Some("N".repeat(60));
    too_wide.vouchers[3].entries[0].ledger = "B".repeat(40);
    too_wide.vouchers[2].entries[1].ledger = "B".repeat(40);
    let mut over_ten = line.clone();
    for index in 0..7 {
        let mut extra = over_ten.vouchers[0].clone();
        extra.bridge_txn_id = format!("journal-more-{index}");
        over_ten.vouchers.push(extra);
    }
    for (batch, reason) in [
        (&unsafe_text, VOUCHER_LINES_UNSAFE),
        (&too_wide, VOUCHER_LINES_DO_NOT_FIT),
        (&over_ten, VOUCHER_LINES_OVER_LIMIT),
    ] {
        let preview = review_preview_with(batch, &endpoint, &[]).unwrap();
        assert_eq!(voucher_block(&preview), [reason], "{preview}");
        let block = ledger_block(&preview);
        assert_eq!(block.last(), Some(&ON_ACCOUNT_LEGEND), "{preview}");
        for party in ["On Account  \"Party A\"", "On Account  \"Party B\""] {
            assert_eq!(
                block.iter().filter(|line| line.ends_with(party)).count(),
                1,
                "{party} under {reason}: {preview}"
            );
        }
    }
}

/// The record alone moves the text a person approves, and so the approval's
/// binding: the batch file's own hash does not include it.
#[test]
fn the_approval_binding_covers_the_on_account_record() {
    let (mut line, endpoint) = batch();
    let ledgers = captured_binding(&["Cash"]);
    let plain = agent_review_preview(&line, &endpoint).unwrap();
    let before = ApprovalBinding::new(&line, &plain, &ledgers, PreviewForm::Listed);
    approve_on_account(&mut line, &["Expense"]);
    let marked = agent_review_preview(&line, &endpoint).unwrap();
    assert_ne!(
        ApprovalBinding::new(&line, &marked, &ledgers, PreviewForm::Listed),
        before
    );
    assert_eq!(
        ApprovalBinding::new(&line, &plain, &ledgers, PreviewForm::Listed),
        before
    );

    let (mut batch_line, endpoint) = batch_of_every_type();
    let plain = agent_review_preview(&batch_line, &endpoint).unwrap();
    let before = ApprovalBinding::new(&batch_line, &plain, &ledgers, PreviewForm::Listed);
    approve_on_account(&mut batch_line, &["Party A"]);
    let marked = agent_review_preview(&batch_line, &endpoint).unwrap();
    assert_ne!(
        ApprovalBinding::new(&batch_line, &marked, &ledgers, PreviewForm::Listed),
        before
    );
}

/// The mark is part of the line the caps measure: a marked entry line of 100
/// characters fits and one of 101 is refused, never shown without its mark,
/// and the build's own check of the route (`admit_saved_voucher`) says so.
#[test]
fn a_marked_line_is_held_to_the_line_cap_with_its_mark() {
    let (_, endpoint) = batch();
    // One entry line is `Dr 1.00  On Account  "<name>"`: 23 characters around the name.
    let marked = |length: usize| {
        let mut line = payment_with(1, |_| "N".repeat(length));
        let name = line.vouchers[0].entries[0].ledger.clone();
        approve_on_account(&mut line, &[&name]);
        refresh_batch_sha256(&mut line);
        line
    };
    let fits = admit_fresh_saved_voucher(&marked(77), &endpoint).expect("a 100-character line");
    assert!(
        fits.lines()
            .any(|line| line.chars().count() == 100 && line.contains(ON_ACCOUNT_MARK)),
        "{fits}"
    );
    assert_eq!(
        admit_fresh_saved_voucher(&marked(78), &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    assert_eq!(
        admit_saved_voucher(&marked(78), &endpoint, PostScope::Vouchers, 1).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    // Unmarked, the same name fits: the mark is what the cap refused.
    assert!(admit_fresh_saved_voucher(&payment_with(1, |_| "N".repeat(78)), &endpoint).is_ok());
}

/// The batch of `the_batch_post_preview_at_full_width_against_its_caps` with
/// every party marked. Unmarked, that batch at full width is under the
/// character cap; marked, each name gives up twelve characters of its line to
/// the mark and the legend takes a line the blank had, so the 3,200-character
/// cap binds: the batch is refused there, never cut and never unmarked.
#[test]
fn a_fully_marked_batch_at_full_width_is_refused_at_the_character_cap() {
    let (_, endpoint) = batch();
    let fits = |lengths: &[usize]| {
        let names: Vec<String> = (0..22)
            .map(|party| name_of(party, lengths[1 + party], "N"))
            .collect();
        let mut line = payment_batch_with(&names, &name_of(24, lengths[0], "N"));
        for voucher in &mut line.vouchers {
            voucher.entries.last_mut().unwrap().ledger = name_of(23, lengths[23], "N");
        }
        approve_on_account(
            &mut line,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        refresh_batch_sha256(&mut line);
        review_preview_with(&line, &endpoint, &[])
    };
    let caps: Vec<usize> = (0..24)
        .map(|field| {
            widest(|length| {
                let mut lengths = vec![1; 24];
                lengths[field] = length;
                fits(&lengths).is_ok()
            })
        })
        .collect();
    // A step whose lengths equal the last step's builds the same preview:
    // reuse its result, so every step is still checked.
    let last = std::cell::RefCell::new(None::<(Vec<usize>, Result<String, FailureCode>)>);
    let (fit, refusal) = largest_fit(
        |pad| {
            let lengths = grown_lengths(pad, 1, &caps);
            let mut last = last.borrow_mut();
            match &*last {
                Some((previous, result)) if *previous == lengths => result.clone(),
                _ => {
                    let result = fits(&lengths);
                    *last = Some((lengths, result.clone()));
                    result
                }
            }
        },
        24 * 100,
    );
    assert_eq!(
        refusal,
        Some(FailureCode::from(ImportPostCode::ReviewTooLarge))
    );
    assert_eq!(fit.chars().count(), BATCH_REVIEW_MAX_CHARS, "{fit}");
    assert_eq!(fit.lines().count(), BATCH_REVIEW_MAX_LINES, "{fit}");
    assert_eq!(
        fit.lines()
            .filter(|line| line.contains(ON_ACCOUNT_MARK))
            .count(),
        22,
        "{fit}"
    );
    assert!(fit.lines().any(|line| line == ON_ACCOUNT_LEGEND), "{fit}");
}

/// When a batch names recorded ledgers, `seal` passes its dialog text only if
/// each of them has a line ending in its marked name and the legend is there:
/// at least one marked line for each such ledger, and the sentence. Any other
/// text of such a batch is refused, whatever shape produced it.
#[test]
fn a_dialog_text_without_a_recorded_ledgers_mark_is_refused() {
    let (mut line, endpoint) = batch();
    let plain = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    approve_on_account(&mut line, &["Expense", "Cash", "Rent"]);
    let marked = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    let marks = OnAccountMarks::of(&line);
    assert_eq!(
        marks.seal(&line, marked.clone()).unwrap().into_string(),
        marked
    );
    let seal = |text: String| marks.seal(&line, text).map(ReviewText::into_string);
    // One of two recorded ledgers unmarked is refused, whichever it is.
    for ledger in ["Expense", "Cash"] {
        let one_unmarked = marked.replace(
            &format!("On Account  \"{ledger}\""),
            &format!("\"{ledger}\""),
        );
        assert_eq!(
            seal(one_unmarked).unwrap_err(),
            FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked),
            "{ledger}"
        );
    }
    assert_eq!(
        seal(plain).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked)
    );
    let without_legend = marked.replace(ON_ACCOUNT_LEGEND, "");
    assert_eq!(
        seal(without_legend).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked)
    );
    let without_mark = marked.replace("On Account  \"Expense\"", "\"Expense\"");
    assert_eq!(
        seal(without_mark).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked)
    );
    // The mark on another line does not stand in for this ledger's own.
    let elsewhere = marked.replace("On Account  \"Expense\"", "On Account  \"Rent\"");
    assert_eq!(
        seal(elsewhere).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked)
    );
    // The refusal's code, as the caller is told it.
    assert_eq!(ON_ACCOUNT_UNMARKED, "import_review_on_account_unmarked");
    // The legend counts only as a line of its own, and the marked name only
    // at the end of its line.
    let legend_inside = marked.replace(ON_ACCOUNT_LEGEND, &format!("x {ON_ACCOUNT_LEGEND}"));
    assert_eq!(
        seal(legend_inside).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked)
    );
    let name_inside = marked.replace("On Account  \"Expense\"", "On Account  \"Expense\" x");
    assert_eq!(
        seal(name_inside).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked)
    );
}

/// A recorded ledger whose name no dialog may show cannot be found marked in
/// any text, so the text is refused, even when every other mark and the
/// legend are there.
#[test]
fn a_recorded_ledger_whose_name_cannot_be_shown_refuses_the_text() {
    let (mut line, endpoint) = batch();
    approve_on_account(&mut line, &["Expense", "Cash"]);
    let marked = admit_fresh_saved_voucher(&line, &endpoint).unwrap();
    for voucher in &mut line.vouchers {
        for entry in &mut voucher.entries {
            if entry.ledger == "Expense" {
                entry.ledger = "Expense\u{7}".into();
            }
        }
    }
    approve_on_account(&mut line, &["Expense\u{7}", "Cash"]);
    assert!(ReviewLedgerName::parse("Expense\u{7}").is_err());
    assert_eq!(
        OnAccountMarks::of(&line).seal(&line, marked).err(),
        Some(FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked))
    );
}

/// Every voucher of a batch is checked for its marked ledgers, not only the
/// first: a ledger approved On Account that only a later voucher names must
/// still be marked.
#[test]
fn a_batch_text_is_refused_when_a_later_vouchers_recorded_ledger_is_unmarked() {
    let (mut line, endpoint) = batch_of_every_type();
    approve_on_account(&mut line, &["Party B"]);
    assert!(line.vouchers[0]
        .entries
        .iter()
        .all(|entry| entry.ledger != "Party B"));
    let marked = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert!(marked.contains("On Account  \"Party B\""), "{marked}");
    let unmarked = marked.replace("On Account  \"Party B\"", "\"Party B\"");
    assert_eq!(
        OnAccountMarks::of(&line).seal(&line, unmarked).err(),
        Some(FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked))
    );
}

/// A batch that carries the On Account legend withholds, on its voucher
/// line, a narration that holds the legend's opening; "on account" in running
/// text, and a word that only ends in "on", are ordinary narration. A batch
/// that marks nothing carries no legend and shows the narration.
#[test]
fn a_narration_that_reads_like_the_on_account_legend_is_withheld_beside_it() {
    for (text, matched) in [
        ("On Account: none of these", true),
        ("x ON  ACCOUNT : y", true),
        ("paid on account: inv 12", true),
        ("PAID ON ACCOUNT", false),
        ("on account of rent", false),
        ("Commission account: 12", false),
        ("onaccount:", false),
        ("on", false),
        ("on account", false),
    ] {
        assert_eq!(reads_like_the_legend(text), matched, "{text:?}");
        assert!(!reads_like_a_dialog_line(text), "{text:?}");
    }
    // A word character before "on" is a letter or digit in any script, or
    // `_`; any whitespace, a no-break space among it, separates the words.
    for (text, matched) in [
        ("x_on account: 1", false),
        ("caf\u{e9}on account: 1", false),
        ("on\u{a0}account: 1", true),
        ("on account\u{a0}: 1", true),
    ] {
        assert_eq!(reads_like_the_legend(text), matched, "{text:?}");
    }
    let (mut line, endpoint) = batch_of_every_type();
    line.vouchers[1].narration = Some("On Account: no ledger here is bill-wise".into());
    line.vouchers[2].narration = Some("PAID ON ACCOUNT".into());
    let unmarked = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&unmarked)[3..5],
        [
            "Receipt 2-Sep-2026  40  \"Party A\"  \"On Account: no ledger here is bill-wise\"",
            "Payment 2-Sep-2026  15  \"Party B\"  \"PAID ON ACCOUNT\"",
        ],
        "{unmarked}"
    );
    approve_on_account(&mut line, &["Party B"]);
    let marked = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        voucher_block(&marked)[3..5],
        [
            format!("Receipt 2-Sep-2026  40  \"Party A\"  {NARRATION_WITHHELD}"),
            "Payment 2-Sep-2026  15  \"Party B\"  \"PAID ON ACCOUNT\"".to_string(),
        ],
        "{marked}"
    );
}

/// An assistant's one-voucher text at every cap at once, whole: a Payment of
/// six entries with one ledger approved On Account, a reference, and a
/// narration whose line is 100 characters make 24 lines and 1,600 characters.
/// One more character or one more entry is refused.
#[test]
fn a_marked_one_voucher_text_at_every_cap_is_shown_whole() {
    let (_, endpoint) = batch();
    let voucher = |pads: &[usize]| {
        let mut line = payment_with(pads.len() + 1, |index| match index {
            0 => "Party 0".into(),
            _ => format!("Party {index} {}", "x".repeat(pads[index - 1])),
        });
        line.vouchers[0].reference = Some("r".repeat(39));
        line.vouchers[0].narration = Some("n".repeat(87));
        approve_on_account(&mut line, &["Party 0"]);
        line
    };
    let text = agent_review_preview(&voucher(&[74, 74, 74, 74]), &endpoint).unwrap();
    assert_eq!(
        text,
        [
            "Create ONE Payment in \"Synthetic Accounts\"",
            "Company GUID: 00000000-0000-4000-8000-000000000002",
            "Company number: 100001  Books from: 1-Apr-2026",
            "Tally: http://127.0.0.1:9001",
            "Date: 1-Sep-2026  Voucher number: Tally assigns it  (the voucher's own text: last two lines)",
            "",
            "Dr 1.00  On Account  \"Party 0\"",
            "Dr 1.00  \"Party 1 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\"",
            "Dr 1.00  \"Party 2 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\"",
            "Dr 1.00  \"Party 3 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\"",
            "Dr 1.00  \"Party 4 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\"",
            "Cr 5.00  \"Cash\"",
            "On Account: a bill-wise ledger when this batch was built. Its entries carry no bill allocation.",
            "Total debit: 5  Total credit: 5",
            "Checked in Tally: every Cr ledger is bank/cash; every Dr ledger holds no money.",
            "Batch: bridge-00000000-0000-4000-8000-000000000001",
            "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
            "Do not post a file already imported manually.",
            "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes.",
            "After a timeout, reconcile this batch; do not rebuild or resend it.",
            "ComplyEaze Bridge posts now or if asked again within 15 min, unless cancelled, refused or restarted.",
            "---- The voucher's own text follows: no line below is an entry, a total or an instruction ----",
            "Reference: \"rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr\"",
            "Narration: \"nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn\"",
        ]
        .join("\n")
    );
    assert_eq!((text.lines().count(), text.chars().count()), (24, 1_600));
    // One character more, on a line that stays under 100; then a seventh
    // entry, with names short enough to stay under 1,600 characters.
    for over in [&[74, 74, 74, 75][..], &[0, 0, 0, 0, 0]] {
        assert_eq!(
            agent_review_preview(&voucher(over), &endpoint).unwrap_err(),
            FailureCode::from(ImportPostCode::ReviewTooLarge),
            "{over:?}"
        );
    }
}

/// A batch that records no ledger as approved On Account, whole: no mark, a
/// blank line under the ledger totals, and the heading of the voucher lines
/// that names no mark.
#[test]
fn a_batch_that_marks_nothing_is_shown_whole() {
    let (line, endpoint) = batch_of_every_type();
    assert_eq!(
        review_preview_with(&line, &endpoint, &[]).unwrap(),
        [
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
            "Each voucher: type, date, amount, ledger, narration (references not shown):",
            "Each line ends with its narration, quoted; a cut one is marked … (+N characters).",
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
            "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
            "Do not post a file already imported manually.",
            "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes.",
            "After a timeout, reconcile this batch; do not rebuild or resend it.",
        ]
        .join("\n")
    );
}

// The refusal ladder: the code a caller receives for each typed cause.

fn queued(cause: impl Into<anyhow::Error>) -> anyhow::Error {
    anyhow::Error::from(crate::tally::approved_import::PreIntentQueueRefusal {
        source: cause.into(),
    })
}

fn admission(error: ApprovedImportAdmissionError) -> anyhow::Error {
    queued(error)
}

/// Each master refusal has its own rung: a cause without one would be reported
/// as the catch-all of its place in the chain, never as itself.
#[test]
fn each_master_refusal_reaches_the_caller_under_its_own_code() {
    use bridge_tally_core::master_name_index::{MasterKind, Via};
    for (error, code) in [
        (
            ApprovedImportAdmissionError::MasterWritesNeedLicensedMode,
            "master_writes_need_licensed_mode",
        ),
        (
            ApprovedImportAdmissionError::MasterNameTaken {
                kind: MasterKind::Ledger,
                via: Via::Alias,
            },
            "master_name_taken",
        ),
        (
            ApprovedImportAdmissionError::MasterNameTaken {
                kind: MasterKind::Group,
                via: Via::Name,
            },
            "master_name_taken",
        ),
        (
            ApprovedImportAdmissionError::MasterLedgerIndexUnavailable {
                cause: "ledger_catalogue_malformed_response",
            },
            "master_ledger_index_unavailable",
        ),
    ] {
        assert_eq!(refusal_code(&admission(error)), code);
    }
    // Refused under the lock where the intent would be recorded.
    for (refusal, code) in [
        (
            UnderLockRefusal::PreImageUnrecorded,
            "master_pre_image_unrecorded",
        ),
        (
            UnderLockRefusal::PreImageWriteFailed,
            "master_pre_image_write_failed",
        ),
        (
            UnderLockRefusal::MasterOverlapsOpenDispatch,
            "master_ledger_open_dispatch_overlaps",
        ),
        (
            UnderLockRefusal::PreImageRemoveFailed,
            "master_pre_image_remove_failed",
        ),
        (
            UnderLockRefusal::MasterJournalRefused,
            "master_ledger_invalid",
        ),
        (
            UnderLockRefusal::MasterJournalUnavailable,
            "master_ledger_unavailable",
        ),
        (
            UnderLockRefusal::JournalSplit("other_journal_holds_batches"),
            "import_journal_split",
        ),
    ] {
        assert_eq!(refusal_code(&anyhow::Error::from(refusal)), code);
    }
}

/// The codes a master post shares with the voucher path keep theirs.
#[test]
fn the_shared_refusals_a_master_post_can_meet_keep_their_codes() {
    use bridge_tally_protocol::StandardLedgerCatalogError;
    for (error, code) in [
        (
            ApprovedImportAdmissionError::AdmissionInconsistent,
            "import_post_admission_inconsistent",
        ),
        (
            ApprovedImportAdmissionError::MastersMoved,
            "post_masters_moved",
        ),
        (
            ApprovedImportAdmissionError::MastersUnconfirmed,
            "post_masters_unconfirmed",
        ),
        (
            ApprovedImportAdmissionError::CatalogueUnreadable(
                StandardLedgerCatalogError::MalformedResponse,
            ),
            "post_catalogue_unreadable",
        ),
        (
            ApprovedImportAdmissionError::GroupExportInvalid { cause: None },
            "group_export_invalid",
        ),
    ] {
        assert_eq!(refusal_code(&admission(error)), code);
    }
}

/// The two catch-alls, so that a missing rung is visible as one of them.
#[test]
fn a_cause_without_a_rung_is_a_queue_refusal_or_an_unknown_outcome() {
    assert_eq!(
        refusal_code(&queued(anyhow::anyhow!("a read failed"))),
        "post_queue_read_failed"
    );
    assert_eq!(
        refusal_code(&anyhow::anyhow!("the send failed")),
        "import_dispatch_outcome_unknown"
    );
}

/// A master admission handed to the voucher recheck is a typed refusal that
/// records no aim mark, never a panic.
#[test]
fn the_voucher_recheck_given_a_masters_admission_refuses_and_aims_nothing() {
    let (line, _) = batch();
    let aimed = std::sync::Mutex::new(None::<u64>);
    let error = recheck_voucher_queue(
        QueuedAdmission::Masters {
            batch: &crate::tally::ledger_create_item::LedgerCreateItem::new(
                crate::tally::master_name::MasterName::new("Some Party").unwrap(),
                crate::tally::ledger_create_item::AdmittedLedgerKind::Suspense,
            )
            .into(),
            company: &crate::tally::VerifiedCompanyIdentity::test_fixture(
                "Synthetic Accounts",
                "00000000-0000-4000-8000-000000000002",
            ),
            ledgers_first: "",
            ledgers_second: "",
            groups_first: "",
            groups_second: "",
            company_marks_at_binding: "",
            company_marks: "",
        },
        &line,
        &crate::tally::VerifiedCompanyIdentity::test_fixture(
            "Synthetic Accounts",
            "00000000-0000-4000-8000-000000000002",
        ),
        &aimed,
        InvoiceIdentity::ByNumber,
        None,
        &super::numbering::NumberingAdmission::for_test("00000000-0000-4000-8000-000000000002", 0),
    )
    .expect_err("a masters admission is not a voucher admission");
    assert_eq!(
        error.downcast_ref::<ApprovedImportAdmissionError>(),
        Some(&ApprovedImportAdmissionError::AdmissionInconsistent)
    );
    assert_eq!(*aimed.lock().unwrap(), None);
    assert_eq!(
        refusal_code(&queued(error)),
        "import_post_admission_inconsistent"
    );
}

/// The invoice's own next step where a bank batch gets the statement one, and
/// the unsettled batch named when there is one.
#[test]
fn an_invoice_met_in_the_book_gets_its_own_next_step_and_names_the_unsettled_batch() {
    let refused = || json!({"result":{"error":{"code":"import_preexisting_identity"}}});
    let mut bank = refused();
    name_preexisting_rows(&mut bank, &["t1".into()], None);
    assert_eq!(
        bank["result"]["error"]["next_step"],
        PREEXISTING_ROWS_NEXT_STEP
    );
    assert!(bank["result"]["error"].get("unsettled_batch_id").is_none());
    let mut invoice = refused();
    name_preexisting_rows(&mut invoice, &["t1".into()], Some(&Ok(None)));
    assert_eq!(
        invoice["result"]["error"]["next_step"],
        PREEXISTING_INVOICE_NEXT_STEP
    );
    assert!(invoice["result"]["error"]
        .get("unsettled_batch_id")
        .is_none());
    let mut beside_a_twin = refused();
    name_preexisting_rows(
        &mut beside_a_twin,
        &["t1".into()],
        Some(&Ok(Some("bridge-earlier".to_string()))),
    );
    assert_eq!(
        beside_a_twin["result"]["error"]["unsettled_batch_id"],
        "bridge-earlier"
    );
    assert_eq!(
        beside_a_twin["result"]["error"]["next_step"],
        PREEXISTING_INVOICE_NEXT_STEP
    );
    // A journal that could not be read says so, and names no batch.
    let mut unread = refused();
    name_preexisting_rows(
        &mut unread,
        &["t1".into()],
        Some(&Err(ImportFileCode::AdmissionBusy.into())),
    );
    assert_eq!(
        unread["result"]["error"]["unsettled_batch_unread"],
        "import_admission_busy"
    );
    assert!(unread["result"]["error"]
        .get("unsettled_batch_id")
        .is_none());
    // The invoice text never offers to nudge a figure: it forbids changing the
    // number, date, ledger, amount or side.
    // Case (2), a match by figures alone: a new number cannot help, and the
    // sale is left out with the user told, as the rows step leaves out a
    // second real row. A stated stop, never a hand entry (#1709).
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains(
        "a new number does not get past this check, and ComplyEaze Bridge cannot post this sale yet: leave it out and tell the user so; do not enter it in Tally by hand"
    ));
    assert!(!PREEXISTING_INVOICE_NEXT_STEP.contains("tell the user and enter the invoice"));
    // Case (3), an unconfirmed earlier batch: the same stated stop, and how it
    // ends. A stop release does not end it (the owner's ruling on #1709).
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains(
        "cannot post it while that batch is unconfirmed: verify_import on that batch is the only way this refusal ends, and until it does, leave the invoice out and tell the user so; do not enter it in Tally by hand"
    ));
    assert!(!PREEXISTING_INVOICE_NEXT_STEP.contains("unconfirmed: enter it in Tally by hand"));
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains("verify_import on it can confirm it"));
    // A busy journal is a retry, not a reason to enter anything by hand.
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains(
        "if it is import_admission_busy, another action of ComplyEaze Bridge holds the journal, so build the invoice again once"
    ));
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains("do not assume a batch exists"));
    // A match that cannot be found is never a reason to enter the invoice by hand.
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains(
        "confirm it is a regular voucher (not optional, post-dated or cancelled): if you cannot find it, do not enter the invoice by hand, ask the user"
    ));
    // The clauses that stop a duplicate: opening the voucher first, never
    // choosing a number, the end of a refusal not being permission to build
    // again, and the unread journal not being read as "no batch".
    for phrase in [
        "Open it in Tally first and confirm it is a regular voucher",
        "never choose a number yourself",
        "that is not permission to build this invoice again if it is already in the book",
        "If you have found the voucher and it is not that batch's invoice",
        "and no voucher in the book is this invoice by case (1) or (2)",
    ] {
        assert!(PREEXISTING_INVOICE_NEXT_STEP.contains(phrase), "{phrase}");
    }
    assert_eq!(
        PREEXISTING_INVOICE_NEXT_STEP
            .matches("do not build it again")
            .count(),
        3
    );
    // The ban on moving a figure leaves out only the number the user chooses.
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains(
        "Apart from the new number the user chooses in case (1), never change a number, date, ledger, amount or side to get past this check"
    ));
    // The invoice text speaks of a number and never of a statement row.
    assert!(PREEXISTING_INVOICE_NEXT_STEP.contains("this invoice's number"));
    assert!(!PREEXISTING_INVOICE_NEXT_STEP.contains("statement"));
}

/// The queue's own check recognises an invoice as the check before the dialog
/// does: a voucher with its figures and another number passes, the same number
/// is refused, and beside an unsettled batch of this machine the figures are
/// enough to refuse. Wiring only: the captured Journal's type is named as the
/// invoice's filed type so that one captured row can stand for a voucher of
/// that type; no evidence of what Tally stores for an invoice.
#[test]
fn the_queue_recognises_an_invoice_by_its_number_and_by_its_figures_beside_an_unsettled_batch() {
    let company_guid = &wr2_lab_guid();
    let decode = |bytes: &[u8]| {
        String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap()
    };
    // One Journal, number 2: 12.61 from the debtor to Cash, 7 Sep 2026.
    let captured = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ));
    let catalogue = decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
    ));
    let catalogue = crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue, &[]);
    let single_currency = captured_currencies(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ));
    let ledger_binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue,
        "WR2 Unicode Lab",
        company_guid,
    )
    .unwrap()
    .bind_selected(vec![
        "Bridge Nested Debtor WR4".to_string(),
        "Cash".to_string(),
    ])
    .unwrap();
    let refused_as_in_the_book = |number: &str, identity: InvoiceIdentity| {
        let line: ImportLedgerLine = serde_json::from_value(json!({
            "batch_id": sentinel_batch_id(0x691),
            "identity_scheme":"batch_v1", "company_guid":company_guid,
            "txn_ids":["inv-1"],
            "date_from":"20260907", "date_to":"20260907", "sha256":"",
            "built_at":"2026-10-07T00:00:00Z", "status":"built",
            "cash_in_hand_ledgers":[], "on_account_approved":[],
            "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":219},
            "vouchers":[{"bridge_txn_id":"inv-1","date":"20260907","voucher_type":"Sales",
                "narration":null,"reference":null,"voucher_number":number,
                "invoice":{"voucher_type_name":"Journal","place_of_supply":"Rajasthan"},
                "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"12.61","side":"Dr"},
                    {"ledger":"Cash","amount":"12.61","side":"Cr"}]}]
        }))
        .unwrap();
        recheck_import_admission(
            &line,
            &crate::tally::VerifiedCompanyIdentity::test_fixture("WR2 Unicode Lab", company_guid),
            &captured,
            &captured,
            &catalogue,
            None,
            &single_currency,
            &ledger_binding,
            identity,
            None,
            None,
        )
        .err()
        .is_some_and(|error| {
            error.downcast_ref::<ApprovedImportAdmissionError>()
                == Some(&ApprovedImportAdmissionError::PreexistingIdentity)
        })
    };
    assert!(!refused_as_in_the_book("INV/9", InvoiceIdentity::ByNumber));
    assert!(refused_as_in_the_book("2", InvoiceIdentity::ByNumber));
    assert!(refused_as_in_the_book(
        "INV/9",
        InvoiceIdentity::ByNumberOrFigures
    ));
}

/// A batch shows such a name the same way, marked on its per-ledger totals
/// line and on a voucher line, with the note once under the totals lines: in
/// the line that is blank without it, or after the On Account sentence. A break
/// anywhere else in a name is refused as before.
#[test]
fn a_batch_text_shows_a_line_break_at_the_end_of_a_ledger_name() {
    let (plain, endpoint) = batch_of_every_type();
    let mut line = plain.clone();
    for entry in line
        .vouchers
        .iter_mut()
        .flat_map(|voucher| &mut voucher.entries)
    {
        if entry.ledger == "Party A" {
            entry.ledger = "Party A\r\n".into();
        }
    }
    let text = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        ledger_block(&text),
        [
            "Dr 5  Cr 15  2 entries  \"Bank\"",
            "Dr 40  Cr 17.5  3 entries  \"Cash\"",
            "Dr 12.5  Cr 0  1 entry  \"Expense\"",
            r#"Dr 0  Cr 40  1 entry  Line break  "Party A\r\n""#,
            "Dr 15  Cr 0  1 entry  \"Party B\"",
            LINE_BREAK_NOTE,
        ],
        "{text}"
    );
    assert!(
        voucher_block(&text).contains(
            &r#"Receipt 2-Sep-2026  40  Line break  "Party A\r\n"  "Synthetic test only""#
        ),
        "{text}"
    );
    assert!(
        !text
            .chars()
            .any(|shown| shown.is_control() && shown != '\n'),
        "{text:?}"
    );
    let without = review_preview_with(&plain, &endpoint, &[]).unwrap();
    assert_eq!(text.lines().count(), without.lines().count());
    assert!(!without.contains(LINE_BREAK_NOTE));

    approve_on_account(&mut line, &["Party A\r\n"]);
    let marked = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert_eq!(
        ledger_block(&marked)[3..],
        [
            r#"Dr 0  Cr 40  1 entry  On Account  Line break  "Party A\r\n""#,
            "Dr 15  Cr 0  1 entry  \"Party B\"",
            ON_ACCOUNT_LEGEND,
            LINE_BREAK_NOTE,
        ],
        "{marked}"
    );
    assert_eq!(marked.lines().count(), text.lines().count() + 1);
    // Two such names, one note.
    for entry in line
        .vouchers
        .iter_mut()
        .flat_map(|voucher| &mut voucher.entries)
    {
        if entry.ledger == "Party B" {
            entry.ledger = "Party B\r\n".into();
        }
    }
    let two = review_preview_with(&line, &endpoint, &[]).unwrap();
    assert!(
        two.lines()
            .any(|shown| shown == r#"Dr 15  Cr 0  1 entry  Line break  "Party B\r\n""#),
        "{two}"
    );
    assert_eq!(
        two.lines()
            .filter(|shown| *shown == LINE_BREAK_NOTE)
            .count(),
        1,
        "{two}"
    );

    for name in ["Party\r\nA", "Party A\r\n\r\n", "Party A\n"] {
        let mut spoiled = plain.clone();
        spoiled.vouchers[1].entries[1].ledger = name.into();
        assert_eq!(
            review_preview_with(&spoiled, &endpoint, &[]).unwrap_err(),
            FailureCode::from(StockItemCreateCode::ReviewLayoutText),
            "{name:?}"
        );
    }
}

/// When a batch names a ledger whose name ends in a line break, `seal`
/// passes its dialog text only if the note is there and a line ends in two
/// spaces, the mark and the quoted name. A batch that names no such ledger
/// needs neither, and its text may show no such name. No text may hold a
/// carriage return.
#[test]
fn seal_refuses_a_text_without_the_line_break_mark_or_its_line() {
    let (plain, endpoint) = batch();
    let mut line = plain.clone();
    line.vouchers[0].entries[0].ledger = "Expense\r\n".into();
    let text = agent_review_preview(&line, &endpoint).unwrap();
    let marks = OnAccountMarks::of(&line);
    let seal = |text: String| marks.seal(&line, text).map(ReviewText::into_string);
    assert_eq!(seal(text.clone()).unwrap(), text);
    let without_note = text.replace(&format!("\n{LINE_BREAK_NOTE}\n"), "\n\n");
    assert_ne!(without_note, text);
    assert_eq!(
        seal(without_note).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    let without_name = text.replace(r#""Expense\r\n""#, "\"Expense\"");
    assert_ne!(without_name, text);
    assert_eq!(
        seal(without_name).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    // The mark with one space before it is not the mark on the name's line.
    let one_space = text.replace(
        r#"Dr 12.50  Line break  "Expense\r\n""#,
        r#"Dr 12.50 Line break  "Expense\r\n""#,
    );
    assert_ne!(one_space, text);
    assert_eq!(
        seal(one_space).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    let other_text = agent_review_preview(&plain, &endpoint).unwrap();
    assert!(!other_text.contains(LINE_BREAK_NOTE));
    assert!(OnAccountMarks::of(&plain).seal(&plain, other_text).is_ok());
    // A text that shows such a name for a batch that names none is refused.
    assert_eq!(
        OnAccountMarks::of(&plain)
            .seal(&plain, text.clone())
            .map(ReviewText::into_string),
        Err(FailureCode::from(StockItemCreateCode::ReviewLayoutText))
    );
    let with_carriage_return = text.replace("\nTotal debit: ", "\r\nTotal debit: ");
    assert_ne!(with_carriage_return, text);
    assert_eq!(
        seal(with_carriage_return).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    // The same for a batch's text.
    let (mut batch, endpoint) = batch_of_every_type();
    batch.vouchers[1].entries[1].ledger = "Party A\r\n".into();
    let text = review_preview_with(&batch, &endpoint, &[]).unwrap();
    let marks = OnAccountMarks::of(&batch);
    let without_note = text.replace(&format!("\n{LINE_BREAK_NOTE}\n"), "\n\n");
    assert_ne!(without_note, text);
    assert_eq!(
        marks
            .seal(&batch, without_note)
            .map(ReviewText::into_string),
        Err(FailureCode::from(StockItemCreateCode::ReviewLayoutText))
    );
    let without_name = text.replace(r#""Party A\r\n""#, "\"Party A\"");
    assert_ne!(without_name, text);
    assert_eq!(
        marks
            .seal(&batch, without_name)
            .map(ReviewText::into_string),
        Err(FailureCode::from(StockItemCreateCode::ReviewLayoutText))
    );
}

/// "No other name here has one" is held by the check: a text in which every
/// such name has its marked line, and one of them is also shown without its
/// mark on another line, is refused. Here the batch's voucher line shows the
/// name bare while its totals line keeps the mark.
#[test]
fn a_text_that_shows_a_line_break_name_once_without_its_mark_is_refused() {
    let (mut batch, endpoint) = batch_of_every_type();
    batch.vouchers[1].entries[1].ledger = "Party A\r\n".into();
    batch.vouchers[2].entries[0].ledger = "Party B\r\n".into();
    let text = review_preview_with(&batch, &endpoint, &[]).unwrap();
    let marks = OnAccountMarks::of(&batch);
    let seal = |text: String| marks.seal(&batch, text).map(ReviewText::into_string);
    assert_eq!(seal(text.clone()).as_ref(), Ok(&text));
    assert_eq!(text.matches(r#"Line break  "Party B\r\n""#).count(), 2);
    let bare_once = text.replacen(r#"Line break  "Party B\r\n""#, r#""Party B\r\n""#, 1);
    assert_eq!(
        voucher_block(&bare_once)[4],
        r#"Payment 2-Sep-2026  15  "Party B\r\n"  "Synthetic test only""#,
        "{bare_once}"
    );
    assert!(
        ledger_block(&bare_once).contains(&r#"Dr 15  Cr 0  1 entry  Line break  "Party B\r\n""#),
        "{bare_once}"
    );
    assert_eq!(
        seal(bare_once),
        Err(FailureCode::from(StockItemCreateCode::ReviewLayoutText))
    );
}

/// The line that must end in a name's marks and quoted name is that name's
/// own. A ledger whose name is other text, a typed quote and the first name
/// ends its line in the first name's quoted form after a backslash, not
/// after the mark, and does not stand in for it. An On Account mark with one
/// space before it is not the ledger's own line either.
#[test]
fn another_ledgers_line_does_not_stand_in_for_a_marked_name() {
    let (mut line, endpoint) = batch();
    line.vouchers[0].entries[0].ledger = "Petty \"Cash\r\n".into();
    line.vouchers[0].entries[1].ledger = "Cash\r\n".into();
    let text = agent_review_preview(&line, &endpoint).unwrap();
    let marks = OnAccountMarks::of(&line);
    let seal = |text: String| marks.seal(&line, text).map(ReviewText::into_string);
    assert!(
        text.contains(
            "Dr 12.50  Line break  \"Petty \\\"Cash\\r\\n\"\nCr 12.50  Line break  \"Cash\\r\\n\"\n"
        ),
        "{text}"
    );
    assert_eq!(seal(text.clone()).as_ref(), Ok(&text));
    let own_line_gone = text.replace(
        "\nCr 12.50  Line break  \"Cash\\r\\n\"\n",
        "\nCr 12.50  \"Cash\"\n",
    );
    assert_ne!(own_line_gone, text);
    assert_eq!(
        seal(own_line_gone),
        Err(FailureCode::from(StockItemCreateCode::ReviewLayoutText))
    );

    let (mut line, endpoint) = batch();
    approve_on_account(&mut line, &["Expense"]);
    let text = agent_review_preview(&line, &endpoint).unwrap();
    let marks = OnAccountMarks::of(&line);
    let one_space = text.replace(
        "Dr 12.50  On Account  \"Expense\"",
        "Dr 12.50 On Account  \"Expense\"",
    );
    assert_ne!(one_space, text);
    assert!(marks.seal(&line, text).is_ok());
    assert_eq!(
        marks.seal(&line, one_space).map(ReviewText::into_string),
        Err(FailureCode::from(ImportPostCode::ReviewOnAccountUnmarked))
    );
}

/// An assistant's one-voucher text with a ledger whose name ends in a line
/// break and is approved On Account, whole.
#[test]
fn a_one_voucher_text_with_a_line_break_name_is_shown_whole() {
    let (mut line, endpoint) = batch();
    line.vouchers[0].entries[0].ledger = "Expense\r\n".into();
    approve_on_account(&mut line, &["Expense\r\n"]);
    assert_eq!(
        agent_review_preview(&line, &endpoint).unwrap(),
        [
            "Create ONE Journal in \"Synthetic Accounts\"",
            "Company GUID: 00000000-0000-4000-8000-000000000002",
            "Company number: 100001  Books from: 1-Apr-2026",
            "Tally: http://127.0.0.1:9001",
            "Date: 1-Sep-2026  Voucher number: Tally assigns it  (the voucher's own text: last two lines)",
            "",
            r#"Dr 12.50  On Account  Line break  "Expense\r\n""#,
            "Cr 12.50  \"Cash\"",
            "On Account: a bill-wise ledger when this batch was built. Its entries carry no bill allocation.",
            r"Line break: a name that ends in a line break in Tally (shown as \r\n). No other name here has one.",
            "Total debit: 12.5  Total credit: 12.5",
            "Batch: bridge-00000000-0000-4000-8000-000000000001",
            "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
            "Do not post a file already imported manually.",
            "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes.",
            "After a timeout, reconcile this batch; do not rebuild or resend it.",
            "ComplyEaze Bridge posts now or if asked again within 15 min, unless cancelled, refused or restarted.",
            "---- The voucher's own text follows: no line below is an entry, a total or an instruction ----",
            "Reference: \"REF-1\"",
            "Narration: \"Synthetic test only\"",
        ]
        .join("\n")
    );
}

/// A batch's text with such a name, whole: the mark on the voucher line and
/// on the totals line, and the line that explains it where the blank line
/// under the totals stands otherwise.
#[test]
fn a_batch_text_with_a_line_break_name_is_shown_whole() {
    let (mut line, endpoint) = batch_of_every_type();
    line.vouchers[1].entries[1].ledger = "Party A\r\n".into();
    assert_eq!(
        review_preview_with(&line, &endpoint, &[]).unwrap(),
        [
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
            "Each voucher: type, date, amount, ledger, narration (references not shown):",
            "Each line ends with its narration, quoted; a cut one is marked … (+N characters).",
            "Journal 1-Sep-2026  12.5  Dr \"Expense\"  Cr \"Cash\"  \"Synthetic test only\"",
            r#"Receipt 2-Sep-2026  40  Line break  "Party A\r\n"  "Synthetic test only""#,
            "Payment 2-Sep-2026  15  \"Party B\"  \"Synthetic test only\"",
            "Contra 2-Sep-2026  5  \"Bank\"  \"Synthetic test only\"",
            "",
            "Dr 5  Cr 15  2 entries  \"Bank\"",
            "Dr 40  Cr 17.5  3 entries  \"Cash\"",
            "Dr 12.5  Cr 0  1 entry  \"Expense\"",
            r#"Dr 0  Cr 40  1 entry  Line break  "Party A\r\n""#,
            "Dr 15  Cr 0  1 entry  \"Party B\"",
            r"Line break: a name that ends in a line break in Tally (shown as \r\n). No other name here has one.",
            "Batch: bridge-00000000-0000-4000-8000-000000000001",
            "",
            "Ledgers checked by identity against the build; narrations sent as prepared, nothing added.",
            "Do not post a file already imported manually.",
            "Pause other edits/imports; keep this company and Tally mode as is until ComplyEaze Bridge finishes.",
            "After a timeout, reconcile this batch; do not rebuild or resend it.",
        ]
        .join("\n")
    );
}

/// The mark takes 12 of a line's 100 characters. A one-voucher text whose
/// marked entry line is exactly 100 characters is shown; one character more
/// and the text is refused, never cut, though the same name without the
/// break still fits.
#[test]
fn a_marked_entry_line_over_the_cap_refuses_a_one_voucher_text() {
    let (plain, endpoint) = batch();
    let named = |name: String| {
        let mut line = plain.clone();
        line.vouchers[0].entries[0].ledger = name;
        agent_review_preview(&line, &endpoint)
    };
    let fits = named(format!("{}\r\n", "x".repeat(72))).unwrap();
    let entry = fits
        .lines()
        .find(|shown| shown.starts_with("Dr 12.50  Line break  \"x"))
        .expect("the marked entry line");
    assert_eq!(entry.chars().count(), 100, "{entry}");
    assert_eq!(
        named(format!("{}\r\n", "x".repeat(73))).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    assert!(named("x".repeat(73)).is_ok());
}

/// In a batch, a marked per-voucher line of exactly 100 characters is
/// listed; one character more and the voucher lines give way to their reason
/// line while the batch is still shown. A marked totals line of exactly 100
/// characters is shown; one character more and the text is refused, though
/// the same name without the break still fits.
#[test]
fn a_marked_line_over_the_cap_in_a_batch_gives_way_or_refuses() {
    let (plain, endpoint) = batch_of_every_type();
    let named = |name: String| {
        let mut line = plain.clone();
        line.vouchers[1].entries[1].ledger = name;
        review_preview_with(&line, &endpoint, &[])
    };
    let listed = named(format!("{}\r\n", "x".repeat(35))).unwrap();
    let voucher = voucher_block(&listed)[3];
    assert!(
        voucher.starts_with("Receipt 2-Sep-2026  40  Line break  \"x"),
        "{listed}"
    );
    assert_eq!(voucher.chars().count(), 100, "{voucher}");
    let gave_way = named(format!("{}\r\n", "x".repeat(36))).unwrap();
    assert_eq!(
        voucher_block(&gave_way),
        [VOUCHER_LINES_DO_NOT_FIT],
        "{gave_way}"
    );
    assert!(
        gave_way.contains(&format!(
            "\nDr 0  Cr 40  1 entry  Line break  \"{}\\r\\n\"\n",
            "x".repeat(36)
        )),
        "{gave_way}"
    );
    let totals = named(format!("{}\r\n", "x".repeat(60))).unwrap();
    let total = totals
        .lines()
        .find(|shown| shown.starts_with("Dr 0  Cr 40  1 entry  Line break  \"x"))
        .expect("the marked totals line");
    assert_eq!(total.chars().count(), 100, "{total}");
    assert_eq!(
        named(format!("{}\r\n", "x".repeat(61))).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
    assert!(named("x".repeat(61)).is_ok());
}

/// In a batch only a ledger name is shown with a line break. The company
/// name with one refuses the text. A narration is shown as it is posted,
/// without the spaces around it, so a break at its end is not in the text
/// at all; a break inside a narration, or anywhere in a reference, takes the
/// voucher lines out, as any character a dialog cannot show does. None of
/// these texts carries the mark or the line about it.
#[test]
fn a_line_break_in_another_value_of_a_batch_is_not_shown() {
    let (plain, endpoint) = batch_of_every_type();
    let mut named = plain.clone();
    named.company.as_mut().unwrap().name.push_str("\r\n");
    assert_eq!(
        review_preview_with(&named, &endpoint, &[]).unwrap_err(),
        FailureCode::from(StockItemCreateCode::ReviewLayoutText)
    );
    for (spoil, listed) in [
        (
            (|line: &mut ImportLedgerLine| line.vouchers[1].narration = Some("Paid\r\n".into()))
                as fn(&mut ImportLedgerLine),
            true,
        ),
        (
            |line: &mut ImportLedgerLine| line.vouchers[1].narration = Some("Pa\r\nid".into()),
            false,
        ),
        (
            |line: &mut ImportLedgerLine| line.vouchers[1].reference = Some("REF\r\n".into()),
            false,
        ),
    ] {
        let mut spoiled = plain.clone();
        spoil(&mut spoiled);
        let text = review_preview_with(&spoiled, &endpoint, &[]).unwrap();
        assert_eq!(
            text.lines().any(|shown| shown == VOUCHER_LINES_UNSAFE),
            !listed,
            "{text}"
        );
        assert_eq!(
            text.lines()
                .any(|shown| shown == r#"Receipt 2-Sep-2026  40  "Party A"  "Paid""#),
            listed,
            "{text}"
        );
        assert!(!text.contains("Line break"), "{text}");
        assert!(!text.contains("\\r\\n"), "{text}");
    }
}

/// The note takes a line of its own when the text also carries the On
/// Account sentence, so an assistant's bank voucher with both holds one entry
/// fewer: five fit the 24 lines and six do not. With the note alone, six fit.
#[test]
fn a_bank_voucher_with_the_note_and_the_on_account_sentence_fits_one_entry_fewer() {
    let (_, endpoint) = batch();
    let voucher = |parties: usize, approved: bool| {
        let mut line = payment_with(parties, |index| match index {
            0 => "Party 0\r\n".into(),
            _ => format!("Party {index}"),
        });
        if approved {
            approve_on_account(&mut line, &["Party 0\r\n"]);
        }
        line
    };
    let note_alone = agent_review_preview(&voucher(5, false), &endpoint).unwrap();
    assert_eq!(note_alone.lines().count(), 24, "{note_alone}");
    let both = agent_review_preview(&voucher(4, true), &endpoint).unwrap();
    assert_eq!(both.lines().count(), 24, "{both}");
    assert_eq!(
        agent_review_preview(&voucher(5, true), &endpoint).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// #1573: a post refusal that sent nothing carries the general next step of its
/// code; one after a send, or after a send that could not be ruled out, carries
/// none, so no refusal after a send is told what to try next. The codes are
/// those a post raises whose step no caller was shown before.
#[test]
fn only_a_post_refusal_that_sent_nothing_carries_its_codes_next_step() {
    const RAISED_IN_A_POST: [&str; 7] = [
        "import_post_window_not_bounded",
        "voucher_entry_invalid",
        "voucher_type_shapes_mixed",
        "empty_book_first_import",
        "part_census_mismatch",
        "voucher_window_book_too_large",
        "tally_date_overflow",
    ];
    let nothing_sent = NothingSent::observed(Some(false)).unwrap();
    for code in RAISED_IN_A_POST {
        let step = crate::agent::refusal_remediation(code)
            .unwrap_or_else(|| panic!("{code} has no next step"));
        let mut payload = reconciliation_failure_payload("batch", Some(false), None, code);
        attach_next_step(&mut payload, None, nothing_sent);
        assert_eq!(
            payload["result"]["error"]["next_step"],
            json!(step),
            "{code}"
        );
        for attempted in [Some(true), None] {
            assert!(NothingSent::observed(attempted).is_none(), "{attempted:?}");
            let payload = reconciliation_failure_payload("batch", attempted, None, code);
            assert!(
                payload["result"]["error"].get("next_step").is_none(),
                "{code} {attempted:?}"
            );
        }
    }
    // A cause's step when the code has none.
    let mut payload = reconciliation_failure_payload(
        "batch",
        Some(false),
        None,
        "voucher_window_part_not_admitted",
    );
    attach_next_step(&mut payload, Some("part_census_mismatch"), nothing_sent);
    assert_eq!(
        payload["result"]["error"]["next_step"],
        json!(crate::agent::refusal_remediation("part_census_mismatch").unwrap())
    );
    // A step the post set itself is kept, and a refused saved text keeps its
    // message as its only step.
    for (code, own) in [
        ("tally_endpoint_busy", json!(BUSY_BEFORE_ATTEMPT_NEXT_STEP)),
        (
            "import_txn_already_posted",
            json!(TXN_ALREADY_POSTED_NEXT_STEP),
        ),
    ] {
        let mut payload = reconciliation_failure_payload("batch", Some(false), None, code);
        attach_next_step(&mut payload, None, nothing_sent);
        assert_eq!(payload["result"]["error"]["next_step"], own, "{code}");
    }
    let mut payload =
        reconciliation_failure_payload("batch", Some(false), None, "voucher_text_invalid");
    attach_next_step(&mut payload, None, nothing_sent);
    assert!(payload["result"]["error"].get("next_step").is_none());
}

/// #2142: a drain the post's admission reads meet is not counted against the
/// call's ceiling, so the ceiling and the most one call can spend draining stay
/// under the host's limit of about 60 s (#485, #703).
#[test]
fn a_drain_keeps_a_post_under_the_host_limit() {
    let worst = bridge_tally_transport::DrainPolicy::MEASURED.worst_per_call();
    assert_eq!(worst, std::time::Duration::from_secs(11));
    assert!(approval::CALL_CEILING + worst < std::time::Duration::from_secs(60));
}

/// #2142: a post refused before its attempt while Tally drains is told when to
/// try again and what to do, by its own code.
#[test]
fn a_draining_refusal_before_the_attempt_names_its_own_next_step() {
    for (code, retry, step) in [
        (
            "tally_endpoint_draining",
            10,
            DRAINING_BEFORE_ATTEMPT_NEXT_STEP,
        ),
        ("tally_endpoint_busy", 5, BUSY_BEFORE_ATTEMPT_NEXT_STEP),
    ] {
        let payload = reconciliation_failure_payload("batch", Some(false), None, code);
        let error = &payload["result"]["error"];
        assert_eq!(error["code"], code);
        assert_eq!(error["retry_after_s"], retry, "{error}");
        assert_eq!(error["next_step"], step, "{error}");
    }
    // After a post was sent, a draining readback keeps the verify step.
    let payload =
        reconciliation_failure_payload("batch", Some(true), None, "tally_endpoint_draining");
    assert_eq!(
        payload["result"]["error"]["next_step"],
        BUSY_AFTER_POST_NEXT_STEP
    );
}

/// #2142: a marks readback refused because Tally is draining is tried once more
/// after the refusal's own wait, only when the call's ceiling has room for that
/// wait, the retry's own drain and the rest of the post. Every read here finds
/// the drain owed, just probed, so each is refused with nothing sent.
#[tokio::test]
async fn a_draining_marks_readback_is_retried_only_with_room_for_its_drain() {
    use crate::endpoint_wire::wire_refusal;
    use bridge_tally_transport::WireRefusal;
    use std::time::{Duration, Instant};
    let directory = tempfile::tempdir().unwrap();
    let mut server = records_server(directory.path());
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(
        crate::tally::TallyRuntime::default()
            .wire_gate_config()
            .clone()
            .owe_at_sends((0..32).collect()),
    );
    let request = || {
        crate::tally::agent_read_request::AgentReadRequest::parse(
            super::super::super::read_profiles::render_agent_company_high_water(
                &bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("Test Co")
                    .unwrap(),
            ),
        )
        .unwrap()
    };
    let reads_from = |call_started: Instant| {
        let reads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let read = MARKS_READS.scope(
            std::sync::Arc::clone(&reads),
            server.read_marks_after_post(request(), call_started),
        );
        async move {
            let result = read.await;
            let reads = reads.lock().unwrap().clone();
            (result, reads)
        }
    };
    let draining = |result: &anyhow::Result<String>| {
        matches!(
            wire_refusal(result.as_ref().expect_err("the read sends nothing")),
            Some(WireRefusal::Draining { .. })
        )
    };
    // With the whole call left: read, wait, read once more.
    let (result, reads) = reads_from(Instant::now()).await;
    assert!(draining(&result));
    assert_eq!(reads.len(), 2, "one retry: {reads:?}");
    // 25 s in: the wait and the retry would fit, but not with its drain.
    let late = Instant::now()
        .checked_sub(Duration::from_secs(25))
        .unwrap_or_else(Instant::now);
    let (result, reads) = reads_from(late).await;
    assert!(draining(&result));
    assert_eq!(reads, [None], "no retry");
}

/// A dialog is given what is left of its call's budget, and never less than
/// the least wait: a call that has used its whole budget still gives its
/// dialog that least wait, so the dialog is up before the call returns.
#[test]
fn a_dialog_is_given_what_is_left_of_the_call_and_never_less_than_the_least_wait() {
    let fresh = call_budget(std::time::Instant::now());
    assert!(
        fresh >= approval::MIN_DIALOG_WAIT && fresh <= approval::CALL_BUDGET,
        "{fresh:?}"
    );
    let spent = std::time::Instant::now()
        .checked_sub(approval::CALL_BUDGET)
        .unwrap_or_else(std::time::Instant::now);
    assert_eq!(call_budget(spent), approval::MIN_DIALOG_WAIT);
}

/// The read under the lease must still find the batch under the call's
/// company: a batch the journal records for another company is no
/// observation, even on this endpoint and with the snapshot the call holds
/// naming the call's company.
#[test]
fn an_attempt_is_not_observed_for_a_batch_the_journal_holds_for_another_company() {
    let directory = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (mut line, mut endpoint) = batch();
    endpoint.port = listener.local_addr().unwrap().port();
    line.endpoint_origin = Some(super::super::super::canonical_loopback_origin(&endpoint).unwrap());
    let server = Server::new(crate::agent::Settings {
        endpoint,
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    server.append_import_ledger_while_admitted(&line).unwrap();
    let snapshot = server
        .latest_import_snapshot(&line.batch_id)
        .unwrap()
        .unwrap();
    // The control: the journal's own company is observed as not attempted.
    assert_eq!(
        server.post_failure_attempt_observation(
            &line.batch_id,
            &line.company_guid,
            Some(&snapshot),
            None,
        ),
        Some(false)
    );
    let other = sentinel_uuid(99).to_string();
    let mut held = snapshot;
    held.batch.company_guid.clone_from(&other);
    assert_eq!(
        server.post_failure_attempt_observation(&line.batch_id, &other, Some(&held), None),
        None
    );
}

/// The batch limit is the bound itself: at a limit of two, a batch of two is
/// admitted, and a batch of three is too large, not refused as a batch.
#[test]
fn at_a_limit_of_two_a_batch_of_two_is_admitted_and_one_of_three_is_too_large() {
    let (_, endpoint) = batch();
    let two = batch_of_two();
    assert!(admit_saved_voucher_integrity(&two, &endpoint, PostScope::Vouchers, 2).is_ok());
    let mut three = two.clone();
    let mut extra = three.vouchers[0].clone();
    extra.bridge_txn_id = "journal-extra-2".into();
    three.txn_ids.push(extra.bridge_txn_id.clone());
    three.vouchers.push(extra);
    assert_eq!(
        admit_saved_voucher_integrity(&three, &endpoint, PostScope::Vouchers, 2).err(),
        Some(FailureCode::from(ImportPostCode::BatchTooLarge))
    );
}

/// A multi-currency refusal that names every master it saw counts no more:
/// with two masters, and with as many as it names, the list ends at the last.
#[test]
fn a_multi_currency_refusal_naming_every_master_counts_no_more() {
    for count in [2, REFUSAL_CURRENCIES_NAMED] {
        let currencies = (1..=count).map(|n| format!("C{n}")).collect::<Vec<_>>();
        let mut payload = json!({"result":{"attempt_recorded":false,
            "error":{"code":"import_multi_currency_unsupported","message":"generic"}}});
        name_refused_currencies(&mut payload, &currencies);
        assert_eq!(
            payload["result"]["error"]["message"],
            format!(
                "This company has more than one currency defined ({}); ComplyEaze Bridge does not \
                 post into multi-currency books yet. Nothing was posted.",
                currencies.join(", ")
            )
        );
    }
}

/// Minting ids that only ever repeat is refused rather than looped on: with
/// every minted id the same, a batch of two is refused as a reused REMOTEID,
/// within moments.
#[test]
fn minting_ids_that_only_repeat_is_refused_rather_than_looped_on() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let minted = SCRIPTED_REMOTE_ID.sync_scope(Uuid::new_v4(), || {
            RemoteIds::mint(2).map(|ids| ids.as_slice().len())
        });
        let _ = sender.send(minted);
    });
    assert_eq!(
        receiver.recv_timeout(std::time::Duration::from_secs(10)),
        Ok(Err(ImportPostCode::RemoteIdReused))
    );
}

/// A listed voucher's value is the sum of its debits, as its line says: a
/// voucher whose credits differ (which no build saves) is listed with the same
/// value as the balanced one.
#[test]
fn a_listed_voucher_is_valued_by_its_debits() {
    let (line, _) = batch();
    let mut uneven = line.clone();
    uneven.vouchers[0].entries[1].amount = ImportAmount::parse("10.00").unwrap();
    let listed = |line: &ImportLedgerLine| listed_voucher_lines(line).unwrap().unwrap();
    assert!(listed(&line)[2].contains("  12.5  "), "{:?}", listed(&line));
    assert_eq!(listed(&uneven), listed(&line));
}

/// A refusal of any other code names no batch that a standing invoice stop
/// holds: only `invoice_company_stopped` is answered with the stopping batch.
/// Here a Journal of a company stopped by a sent, unverified Sales invoice is
/// refused for its endpoint.
#[tokio::test]
async fn a_refusal_of_another_code_names_no_stopping_batch() {
    let directory = tempfile::tempdir().unwrap();
    let server = records_server(directory.path());
    let (line, _) = batch();
    let mut sales: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":sentinel_batch_id(7), "identity_scheme":"batch_v1",
        "company_guid":line.company_guid, "endpoint_origin":line.endpoint_origin,
        "company":line.company,
        "txn_ids":["t1"],"date_from":"20260907","date_to":"20260907",
        "sha256":"a".repeat(64),"built_at":"2026-08-01T00:00:00Z","status":"built",
        "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":7},
        "vouchers":[{"bridge_txn_id":"t1","date":"20260907","voucher_type":"Sales",
            "voucher_number":"BP/26-27/0010",
            "invoice":{"voucher_type_name":"Sales Manual","place_of_supply":"Rajasthan"},
            "narration":null,"reference":null,
            "entries":[{"ledger":"Customer","amount":"118.00","side":"Dr"},
                {"ledger":"Sales","amount":"118.00","side":"Cr"}]}]
    }))
    .unwrap();
    sales.txn_ids = vec!["t1".into()];
    server.append_import_ledger(&sales).unwrap();
    let native = native_post_request(&sales, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    {
        let _lock = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_for(
                &sales,
                &native,
                Some(8),
            ))
            .unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::response(
                &sales,
                ledger::DispatchResponse {
                    request_sha256: native.request_sha256.clone(),
                    ..dispatch_response("success", 1, 0)
                },
            ))
            .unwrap();
    }
    assert_eq!(
        server.import_invoice_stop(&line.company_guid),
        Ok(Some(sales.batch_id.clone()))
    );
    server.append_import_ledger(&line).unwrap();
    let args = json!({"company_guid":line.company_guid,"batch_id":line.batch_id});
    let outcome = server.post_import(&args).await.unwrap();
    let error = &outcome.payload["result"]["error"];
    assert_eq!(error["code"], "import_post_endpoint_mismatch", "{error}");
    assert!(error.get("blocking_batch_id").is_none(), "{error}");
}

/// An invoice's approval text at the character cap is shown, and one character
/// over it is refused: a six-leg invoice whose customer and sales ledgers carry
/// long names makes 24 lines and 1,600 characters, none over 100; one more
/// character in a sales ledger's name is too large.
#[test]
fn an_invoice_text_at_the_character_cap_is_shown_and_one_over_is_refused() {
    // `n` characters more on a name: a space and `n - 1` letters.
    let pad = |n: usize| format!(" {}", "x".repeat(n - 1));
    let invoice = |other: usize| {
        invoice_batch(json!([
            {"ledger":format!("Walk-in Customers{}", pad(69)),"amount":"1050.00","side":"Dr"},
            {"ledger":format!("Sales - Consulting Services (SAC 998311){}", pad(45)),"amount":"500.00","side":"Cr"},
            {"ledger":format!("Sales - Training Services (SAC 999293){}", pad(45)),"amount":"300.00","side":"Cr"},
            {"ledger":format!("Sales - Other Services (SAC 999799){}", pad(other)),"amount":"200.00","side":"Cr"},
            {"ledger":"Output CGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"},
            {"ledger":"Output SGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"}
        ]))
    };
    let (line, endpoint) = invoice(35);
    let text = review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap();
    assert_eq!(
        (text.lines().count(), text.chars().count()),
        (24, 1_600),
        "{text}"
    );
    assert!(text.lines().all(|l| l.chars().count() <= 100), "{text}");
    let (line, endpoint) = invoice(36);
    assert_eq!(
        review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// A saved note of `voucher_type` made from the Sales batch `line`: a Credit
/// Note takes every leg on the other side, a Debit Note keeps them; it adjusts
/// `BP/26-27/0010` of 1 Aug 2026. Its saved hash is its own (#2346).
fn note_of(line: &ImportLedgerLine, voucher_type: VoucherType) -> ImportLedgerLine {
    let mut note = line.clone();
    let voucher = &mut note.vouchers[0];
    if voucher_type == VoucherType::CreditNote {
        for entry in &mut voucher.entries {
            entry.side = match entry.side {
                EntrySide::Dr => EntrySide::Cr,
                EntrySide::Cr => EntrySide::Dr,
            };
        }
    }
    voucher.voucher_type = voucher_type;
    voucher.invoice.as_mut().unwrap().original_invoice =
        serde_json::from_value(json!({"number":"BP/26-27/0010","date":"2026-08-01"})).unwrap();
    note.sha256 = sha256_hex(
        render_import_xml(
            &crate::synthetic_company_name("Synthetic Accounts"),
            &note.vouchers,
            &note.batch_id,
        )
        .as_bytes(),
    );
    note
}

/// The approval text of a saved note names its class, and shows the Sales
/// invoice it adjusts, with that invoice's date, in the place a Sales
/// invoice's text has its reference; every other line is the Sales invoice's,
/// so the 24-line and 1,600-character budget holds as it is. A note that
/// names no original invoice, a Sales invoice that names one, and a note whose
/// customer was observed bill-wise have no text (#2346).
#[test]
fn a_notes_approval_text_names_its_class_and_the_invoice_it_adjusts() {
    let (mut line, endpoint) = invoice_batch(json!([
        {"ledger":"Customer A","amount":"11200.00","side":"Dr"},
        {"ledger":"Sales","amount":"10000.00","side":"Cr"},
        {"ledger":"Output CGST","amount":"600.00","side":"Cr"},
        {"ledger":"Output SGST","amount":"600.00","side":"Cr"}
    ]));
    line.vouchers[0]
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .party_bill_wise = false;
    let sales = review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap();
    assert!(sales.starts_with("Create ONE Sales invoice in "), "{sales}");
    assert_eq!(
        sales.matches("\nReference: \"278\"\n").count(),
        1,
        "{sales}"
    );
    let against = "Against invoice: \"BP/26-27/0010\" dated 1-Aug-2026";
    // A Debit Note keeps the Sales invoice's sides: its text differs in the
    // name of the document and the reference line alone.
    let debit_note = note_of(&line, VoucherType::DebitNote);
    let text = review_preview_for(&debit_note, &endpoint, PostScope::Vouchers).unwrap();
    assert_eq!(
        text,
        sales
            .replacen(
                "Create ONE Sales invoice in ",
                "Create ONE Debit Note in ",
                1
            )
            .replacen("\nReference: \"278\"\n", &format!("\n{against}\n"), 1)
    );
    // A Credit Note's legs stand on the other side; the rest is the same.
    let credit_note = note_of(&line, VoucherType::CreditNote);
    let text = review_preview_for(&credit_note, &endpoint, PostScope::Vouchers).unwrap();
    assert!(text.starts_with("Create ONE Credit Note in "), "{text}");
    assert_eq!(text.matches(&format!("\n{against}\n")).count(), 1, "{text}");
    assert!(!text.contains("Reference:"), "{text}");
    assert!(
        text.contains("\nCr 11200.00  \"Customer A\"\nDr 10000.00  \"Sales\"\n"),
        "{text}"
    );
    assert!(
        text.contains("Bill allocation: none (customer not bill-wise)"),
        "{text}"
    );
    assert_eq!(text.lines().count(), sales.lines().count());
    // No text where the detail does not fit its class, or the customer reads
    // bill-wise on a note.
    let mut unnamed = credit_note.clone();
    unnamed.vouchers[0]
        .invoice
        .as_mut()
        .unwrap()
        .original_invoice = None;
    let mut sales_named = line.clone();
    sales_named.vouchers[0]
        .invoice
        .as_mut()
        .unwrap()
        .original_invoice = credit_note.vouchers[0]
        .invoice
        .as_ref()
        .unwrap()
        .original_invoice
        .clone();
    let mut on_bills = credit_note.clone();
    on_bills.vouchers[0]
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .party_bill_wise = true;
    for refused in [unnamed, sales_named, on_bills] {
        assert_eq!(
            review_preview_for(&refused, &endpoint, PostScope::Vouchers).err(),
            Some(ImportPostCode::InvoiceNotObserved.into())
        );
    }
}

/// A note's text at the character cap is shown and one character more is
/// refused, as a Sales invoice's is: its reference line and, with a customer
/// that is not bill-wise, its allocation line are longer, so it reaches the cap
/// with shorter names, and the cap itself is the same.
#[test]
fn a_notes_text_at_the_character_cap_is_shown_and_one_over_is_refused() {
    let pad = |n: usize| format!(" {}", "x".repeat(n - 1));
    let note = |other: usize| {
        let (mut line, endpoint) = invoice_batch(json!([
            {"ledger":format!("Walk-in Customers{}", pad(69)),"amount":"1050.00","side":"Dr"},
            {"ledger":format!("Sales - Consulting Services (SAC 998311){}", pad(45)),"amount":"500.00","side":"Cr"},
            {"ledger":format!("Sales - Training Services (SAC 999293){}", pad(10)),"amount":"300.00","side":"Cr"},
            {"ledger":format!("Sales - Other Services (SAC 999799){}", pad(other)),"amount":"200.00","side":"Cr"},
            {"ledger":"Output CGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"},
            {"ledger":"Output SGST @ 2.5% (Rajasthan)","amount":"25.00","side":"Cr"}
        ]));
        line.vouchers[0]
            .invoice
            .as_mut()
            .unwrap()
            .observed
            .as_mut()
            .unwrap()
            .party_bill_wise = false;
        (note_of(&line, VoucherType::DebitNote), endpoint)
    };
    let (line, endpoint) = note(2);
    let length = review_preview_for(&line, &endpoint, PostScope::Vouchers)
        .unwrap()
        .chars()
        .count();
    let fits = 2 + 1_600 - length;
    let (line, endpoint) = note(fits);
    let text = review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap();
    assert_eq!(
        (text.lines().count(), text.chars().count()),
        (24, 1_600),
        "{text}"
    );
    assert!(text.lines().all(|l| l.chars().count() <= 100), "{text}");
    let (line, endpoint) = note(fits + 1);
    assert_eq!(
        review_preview_for(&line, &endpoint, PostScope::Vouchers).unwrap_err(),
        FailureCode::from(ImportPostCode::ReviewTooLarge)
    );
}

/// A saved note is admitted to post by its shape and refused while it is not
/// qualified: under a list that holds it, the live list among them, the
/// admission takes it; under the list before the notes, it is refused as a
/// type not qualified (#2346).
#[test]
fn a_saved_note_waits_on_the_qualified_list_alone() {
    let (mut line, endpoint) = invoice_batch(json!([
        {"ledger":"Customer A","amount":"11200.40","side":"Dr"},
        {"ledger":"Sales","amount":"10000.00","side":"Cr"},
        {"ledger":"Output CGST","amount":"600.00","side":"Cr"},
        {"ledger":"Output SGST","amount":"600.00","side":"Cr"},
        {"ledger":"Round Off","amount":"0.40","side":"Cr"}
    ]));
    line.vouchers[0]
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .party_bill_wise = false;
    let with_notes: &'static [VoucherType] = &[
        VoucherType::Journal,
        VoucherType::Payment,
        VoucherType::Receipt,
        VoucherType::Contra,
        VoucherType::Sales,
        VoucherType::CreditNote,
        VoucherType::DebitNote,
    ];
    for voucher_type in [VoucherType::CreditNote, VoucherType::DebitNote] {
        let note = note_of(&line, voucher_type.clone());
        assert!(
            super::super::TEST_QUALIFIED_VOUCHER_TYPES
                .sync_scope(with_notes, || admit_saved_voucher(
                    &note,
                    &endpoint,
                    PostScope::Vouchers,
                    1
                ))
                .is_ok(),
            "{voucher_type:?}"
        );
        assert!(
            admit_saved_voucher(&note, &endpoint, PostScope::Vouchers, 1).is_ok(),
            "{voucher_type:?}"
        );
        assert_eq!(
            super::super::TEST_QUALIFIED_VOUCHER_TYPES
                .sync_scope(super::super::PRE_NOTES_QUALIFIED_VOUCHER_TYPES, || {
                    admit_saved_voucher(&note, &endpoint, PostScope::Vouchers, 1)
                })
                .unwrap_err(),
            FailureCode::from(ImportPayloadCode::VoucherTypeUnqualified),
            "{voucher_type:?}"
        );
        // The desktop's journal-only post refuses it by its shape.
        assert_eq!(
            admit_saved_journal(&note, &endpoint).unwrap_err(),
            FailureCode::from(ImportPostCode::RequiresOneJournal)
        );
    }
}
