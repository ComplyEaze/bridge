//! bridge#583: the native post driven end to end through the `post_import`
//! tool call against the protocol simulator, the approval answered by the
//! test-only seam (`approved_import::test_seam`). No real Tally is involved.
use super::*;
use super::{SCRIPTED_REMOTE_ID, SCRIPTED_REMOTE_IDS};
use crate::agent::agent_import::cash_projection::tests::{cash_book_plans, unmoved_book_record};
use crate::agent::agent_import::cash_projection::CashProjectionRecord;
use crate::agent::agent_import::tests::sentinel_batch_id;
use crate::tally::approved_import::test_seam::{ScriptedApproval, SCRIPTED_APPROVAL};
use bridge_tally_transport::TallyEndpointConfig;
use std::time::Duration;
use tally_protocol_simulator::{
    Delivery, Fixture, ProductStatus, ResponseFraming, ScenarioPlan, SequenceSimulator,
    WireEncoding,
};

const GUID: &str = "61c6de69-1748-461c-ad3f-162cb949df9f";

fn captured(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn companies() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
    ))
}

fn catalogue() -> String {
    crate::agent::agent_import::tests::with_bill_wise_flags(
        &captured(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/native-ledger-catalogue-v2.utf16le.xml"
        )),
        &[],
    )
}

/// The captured Currency masters of a book with exactly one (`I₹`).
fn single_currency() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
    ))
}

/// The captured Currency masters of a book with two (`$` and the base).
fn two_currencies() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_multi_live.utf16le.xml"
    ))
}

fn empty_collection() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    ))
}

fn marks() -> String {
    marks_at(10)
}

/// The target's own marks with `vouchers` as its voucher mark: what a
/// verification reads once after a native post, to tell a book that kept the
/// post from one rolled back below it.
fn marks_at(vouchers: u64) -> String {
    format!(
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY>\\
         <GUID>{GUID}</GUID><ALTVCHID>{vouchers}</ALTVCHID><ALTMSTID>7</ALTMSTID>\\
         </COMPANY></COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

/// Every loaded company's change marks, shaped as the high-water collection
/// returns them (a `NAME` attribute per row; measured 2026-09-21). The target
/// is the captured laboratory company; the other two are invented.
fn company_marks(target_vouchers: u64, other_vouchers: u64, target_name: &str) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
         <COMPANY NAME=\"{target_name}\" RESERVEDNAME=\"\"><GUID>{GUID}</GUID><ALTVCHID>{target_vouchers}</ALTVCHID><ALTMSTID>7</ALTMSTID></COMPANY>\
         <COMPANY NAME=\"Synthetic Other Lab\" RESERVEDNAME=\"\"><GUID>22222222-2222-4222-8222-222222222222</GUID><ALTVCHID>{other_vouchers}</ALTVCHID><ALTMSTID>3</ALTMSTID></COMPANY>\
         <COMPANY NAME=\"Synthetic Empty Lab\" RESERVEDNAME=\"\"><GUID>33333333-3333-4333-8333-333333333333</GUID><ALTMSTID>1</ALTMSTID></COMPANY>\
         </COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

fn marks_before() -> ScenarioPlan {
    xml(company_marks(10, 50, "WR2 Unicode Lab"))
}

/// The same marks, read as the queue's binding reads begin (#239): the aim
/// snapshot must show the target's master mark unchanged since.
fn marks_at_binding() -> ScenarioPlan {
    marks_before()
}

fn xml(body: String) -> ScenarioPlan {
    ScenarioPlan::new(Fixture::SyntheticXml(body))
        .with_encoding(WireEncoding::Utf16Le)
        .with_framing(ResponseFraming::ContentLength)
}

fn status() -> ScenarioPlan {
    ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime))
        .with_framing(ResponseFraming::ContentLength)
}

/// One identity-bracketed paired read of `body`.
fn paired(body: String) -> Vec<ScenarioPlan> {
    vec![
        xml(companies()),
        xml(body.clone()),
        status(),
        xml(body),
        status(),
        xml(companies()),
    ]
}

/// A product and mode probe: status, then the company list.
fn probe() -> Vec<ScenarioPlan> {
    vec![status(), xml(companies())]
}

/// The company's verified identity.
fn verified_company() -> Vec<ScenarioPlan> {
    vec![xml(companies()), status(), xml(companies()), status()]
}

/// Every read `post_import` makes before it asks for approval, on a book where
/// the batch's vouchers are absent.
fn before_approval() -> Vec<ScenarioPlan> {
    before_approval_with_currencies(single_currency())
}

fn before_approval_with_currencies(currencies: String) -> Vec<ScenarioPlan> {
    let mut plans = Vec::new();
    // verify_import_for_post: opening mode, identity, the window's mark, the
    // window, its replay, and the closing mode an absence needs.
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    // The post's own identity, ledger catalogue, Currency masters and
    // qualified mode.
    plans.extend(verified_company());
    plans.extend(paired(catalogue()));
    plans.extend(paired(currencies));
    plans.extend(probe());
    plans.extend(numbering_read(&[]));
    plans
}

/// The voucher numbering read before the approval (bridge#724): the company's
/// marks, then the mode probe and identity, the voucher-type masters pair, the
/// numbering pair, and identity and mode again. The types in `manual` read
/// Manual, the rest Automatic.
fn numbering_read(manual: &[&str]) -> Vec<ScenarioPlan> {
    numbering_read_of(
        marks(),
        crate::agent::agent_import::numbering_fixtures::numbering_answers(GUID, manual),
    )
}

/// The master mark read `mark` and the numbering read of `(masters, numbering)`.
fn numbering_read_of(mark: String, (masters, numbering): (String, String)) -> Vec<ScenarioPlan> {
    let mut plans = paired(mark);
    plans.extend([status(), xml(companies()), xml(companies())]);
    for body in [masters, numbering] {
        plans.extend([xml(body.clone()), status(), xml(body), status()]);
    }
    plans.extend([xml(companies()), status(), xml(companies())]);
    plans
}

/// Tally's answer to one created voucher.
/// Tally's answer to one created voucher: a captured live response
/// (licensed-lab import, sanitized), not a hand-written shape. The earlier
/// hand-written ENVELOPE did not parse as an import outcome at all.
fn created_one() -> String {
    include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/live_education_w4_voucher_sanitized.xml"
    )
    .to_string()
}

/// What the dispatch sends after approval, up to and including the import:
/// the opening mode and company admission, the marks at binding, the ledger
/// catalogue, the Currency
/// masters, the closing mode and admission, the absence read twice, the aim
/// snapshot, then the one POST. The index of the POST is
/// `before_approval().len() + after_approval(..).len() - 1`.
fn after_approval(post: ScenarioPlan) -> Vec<ScenarioPlan> {
    after_approval_with_currencies(single_currency(), post)
}

fn after_approval_with_currencies(currencies: String, post: ScenarioPlan) -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.push(xml(companies()));
    plans.push(marks_at_binding());
    plans.extend(paired(catalogue()));
    plans.extend(paired(currencies));
    plans.extend(probe());
    plans.push(xml(companies()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.push(marks_before());
    plans.push(post);
    plans
}

/// The one dispatch record a run journaled.
fn dispatch_intent(directory: &std::path::Path) -> Value {
    let intents = String::from_utf8(journal(directory))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|record| record["record_type"] == "dispatch_intent")
        .collect::<Vec<_>>();
    assert_eq!(intents.len(), 1, "{intents:?}");
    intents[0].clone()
}

/// The one dispatch response a run journaled, with Tally's answer parsed.
/// A POST answered with `created_one()` must journal a parsed, clean single
/// create; `None` here means the post ran without a parsed outcome.
fn journaled_outcome(
    directory: &std::path::Path,
) -> Option<bridge_tally_protocol::TallyImportOutcome> {
    let responses = String::from_utf8(journal(directory))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|record| record["record_type"] == "dispatch_response")
        .collect::<Vec<_>>();
    assert_eq!(responses.len(), 1, "{responses:?}");
    serde_json::from_value::<ledger::DispatchResponse>(responses[0]["response"].clone())
        .unwrap()
        .outcome
}

fn assert_journaled_clean_create(directory: &std::path::Path) {
    let outcome = journaled_outcome(directory).expect("the POST answer was parsed and journaled");
    assert_eq!(outcome.counters().created, 1);
    assert!(import_outcome_is_clean(Some(&outcome), 1));
}

fn server_at(address: std::net::SocketAddr, directory: &std::path::Path) -> Server {
    server_redacting(address, directory, crate::agent::Redaction::None)
}

fn server_redacting(
    address: std::net::SocketAddr,
    directory: &std::path::Path,
    redaction: crate::agent::Redaction,
) -> Server {
    Server::new(crate::agent::Settings {
        endpoint: TallyEndpointConfig {
            host: address.ip().to_string(),
            port: address.port(),
        },
        data_dir: directory.to_path_buf(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

/// Record the build's ledger binding as `build_import_xml` does (#239): each
/// named ledger with the GUID the captured catalogue gives it. These batches
/// answer no bank cash line, so their cash-in-hand ledgers are none (#815).
fn bind_to_captured_catalogue(line: &mut ImportLedgerLine) {
    line.cash_in_hand_ledgers = Some(Vec::new());
    line.on_account_approved = Some(Vec::new());
    let payload = ImportPayload {
        company_guid: line.company_guid.clone(),
        vouchers: line.vouchers.clone(),
        amends_batch_id: None,
    };
    let binding = crate::tally::standard_ledger_catalog::parse_import_catalog_as_v1(
        &catalogue(),
        "WR2 Unicode Lab",
        GUID,
    )
    .unwrap()
    .bind_selected(requested_ledger_names(&payload))
    .unwrap();
    line.binding = LedgerBinding::bound(Some(
        binding
            .pairs()
            .map(|(name, guid)| BoundLedger {
                name: name.to_string(),
                guid: guid.to_string(),
            })
            .collect(),
    ));
}

/// A built, never-dispatched batch for the captured laboratory company, with
/// its XML file, exactly as `build_import_xml` leaves one.
fn saved_batch(server: &Server) -> (ImportLedgerLine, Value) {
    saved_batch_with_narration(server, "Synthetic test only")
}

/// The saved Journal of `saved_batch`, as any build may have saved it, with
/// `narration`.
fn saved_batch_with_narration(server: &Server, narration: &str) -> (ImportLedgerLine, Value) {
    saved_batch_of_row(server, "journal-583", narration)
}

/// The same batch holding one voucher under the transaction id `txn`.
fn saved_batch_of_row(server: &Server, txn: &str, narration: &str) -> (ImportLedgerLine, Value) {
    let origin = super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let mut line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-00000000-0000-4000-8000-000000000583", "identity_scheme":"batch_v1",
        "company_guid":GUID,
        "endpoint_origin":origin,
        "company":{"name":"WR2 Unicode Lab","guid":GUID,"company_number":"100004","books_from":"20260401"},
        "txn_ids":[txn],"date_from":"20260901","date_to":"20260901",
        "sha256":"", "built_at":"2026-09-22T00:00:00Z", "status":"built", "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":10,"master_value":7},
        "vouchers":[{"bridge_txn_id":txn,"date":"20260901","voucher_type":"Journal",
            "narration":narration,"entries":[
                {"ledger":"WR2 Sales","amount":"12.50","side":"Dr"},
                {"ledger":"Cash","amount":"12.50","side":"Cr"}]}]
    }))
    .unwrap();
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    bind_to_captured_catalogue(&mut line);
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    let args = json!({"company_guid":GUID,"batch_id":line.batch_id});
    (line, args)
}

/// A saved batch, never sent, whose voucher type is declared and not qualified
/// is refused by verification before any request, with the code the build and
/// the post use. (A batch that was sent is still verified: the stop tests
/// release one by it.)
#[tokio::test]
async fn verification_refuses_a_voucher_type_that_is_not_qualified_before_any_request() {
    let directory = tempfile::tempdir().unwrap();
    // Port 9 answers nothing: a verification that sent a request would fail on
    // the connection instead of with this refusal.
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let (journal_line, _) = saved_batch(&server);
    let mut line = journal_line.clone();
    line.batch_id = sentinel_batch_id(0x584);
    line.vouchers[0].voucher_type = VoucherType::Sales;
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    let before = journal(directory.path());
    // Against the list before Sales qualified, Sales is declared and not on it.
    let response = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            super::super::PRE_SALES_QUALIFIED_VOUCHER_TYPES,
            server.call_tool(
                "verify_import",
                json!({"company_guid":GUID,"batch_id":line.batch_id}),
            ),
        )
        .await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_voucher_type_unqualified",
        "{response}"
    );
    assert_eq!(journal(directory.path()), before, "nothing was recorded");
}

fn journal(directory: &std::path::Path) -> Vec<u8> {
    fs::read(directory.join("agent-import-ledger.jsonl")).unwrap()
}

/// The `record_type` of every record appended to the journal since `before`.
/// The pre-post absence check writes one `verification_status` record; only a
/// dispatch writes `dispatch_intent` or `dispatch_response`.
fn appended_kinds(before: &[u8], after: &[u8]) -> Vec<String> {
    assert!(after.starts_with(before), "the journal is append-only");
    String::from_utf8(after[before.len()..].to_vec())
        .unwrap()
        .lines()
        .map(|line| {
            serde_json::from_str::<Value>(line).unwrap()["record_type"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

/// `plans` and one more, so a request past the last expected one is served
/// and observed rather than refused by a simulator that has stopped listening.
fn with_sentinel(mut plans: Vec<ScenarioPlan>) -> Vec<ScenarioPlan> {
    plans.push(status());
    plans
}

/// Data requests a run actually made (a cancel's wake-up connection has no method).
fn sent(simulator: SequenceSimulator) -> Vec<tally_protocol_simulator::ObservedRequest> {
    sent_after(simulator, &"not given")
}

/// `sent`, for a test that already has its own outcome: a simulator that fails
/// to finish names that outcome as well as its own error (#2551), so a missing
/// plan is never the only thing the failure shows.
fn sent_after(
    simulator: SequenceSimulator,
    outcome: &dyn std::fmt::Display,
) -> Vec<tally_protocol_simulator::ObservedRequest> {
    simulator.cancel();
    match simulator.finish() {
        Ok(observed) => observed
            .into_iter()
            .filter(|request| !request.method.is_empty())
            .collect(),
        Err(error) => {
            panic!("the simulator did not finish ({error}); the test's outcome: {outcome}")
        }
    }
}

/// With no scripted decision in scope the test build's approval declines at
/// once and starts no process: no request follows the pre-approval reads, no
/// intent is journaled, and the journal is byte-identical.
#[tokio::test]
async fn an_unscripted_approval_declines_and_nothing_is_sent_or_journaled() {
    let expected = before_approval().len();
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let response = server.call_tool("post_import", args).await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_approval_declined",
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected);
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

/// Another batch, already dispatched with `remote_id`, in the journal.
fn journal_an_earlier_intent(server: &Server, line: &ImportLedgerLine, remote_id: Uuid) {
    let mut earlier = line.clone();
    earlier.batch_id = "bridge-00000000-0000-4000-8000-000000000584".into();
    server.append_import_ledger(&earlier).unwrap();
    let _lock = server.lock_import_admission().unwrap();
    server
        .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_native(
            &earlier,
            "c".repeat(64),
            remote_id,
        ))
        .unwrap();
}

/// A REMOTEID the journal already records is never sent again, since a resend
/// undoes a person's cancel or delete (protocol reference §9.3). The post is
/// refused from the journal alone: no Tally request, nothing appended.
#[tokio::test]
async fn a_remoteid_the_journal_records_is_refused_before_any_tally_request() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let reused = Uuid::new_v4();
    journal_an_earlier_intent(&server, &line, reused);
    let before = journal(directory.path());
    let response = SCRIPTED_REMOTE_ID
        .scope(
            reused,
            SCRIPTED_APPROVAL.scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            ),
        )
        .await;
    let observed = sent(simulator);
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_remote_id_reused",
        "{response}"
    );
    assert_eq!(observed.len(), 0);
    assert_eq!(journal(directory.path()), before);
}

/// #876: a row another batch of the company already sent to Tally is refused
/// from the journal alone, before any Tally request and before the person is
/// asked; nothing is appended.
#[tokio::test]
async fn a_row_another_batch_already_sent_is_refused_before_any_tally_request() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    journal_an_earlier_intent(&server, &line, Uuid::new_v4());
    let before = journal(directory.path());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_txn_already_posted",
        "{response}"
    );
    let next_step = response["structuredContent"]["result"]["error"]["next_step"]
        .as_str()
        .unwrap_or_default();
    assert!(next_step.contains("verify_import"), "{response}");
    assert!(next_step.contains("Never rebuild"), "{response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["blocking_batch_id"],
        "bridge-00000000-0000-4000-8000-000000000584",
        "{response}"
    );
    assert!(
        next_step.contains("bridge-00000000-0000-4000-8000-000000000584"),
        "{response}"
    );
    assert_eq!(observed.len(), 0);
    assert_eq!(journal(directory.path()), before);
}

/// #876: the same row sent by another batch while the dialog is open is
/// refused under the admission lock, before this post's intent, and nothing is
/// sent.
#[tokio::test]
async fn a_row_another_batch_sends_while_approval_is_pending_is_never_sent() {
    let result = refused_under_the_admission_lock(
        |path, line| {
            let mut earlier = line.clone();
            earlier.batch_id = "bridge-00000000-0000-4000-8000-000000000586".into();
            append_record(path, &earlier);
            append_record(
                path,
                &ledger::StatusRecord::dispatch_native(&earlier, "c".repeat(64), Uuid::new_v4()),
            );
        },
        "import_txn_already_posted",
        json!(false),
        0,
    )
    .await;
    assert_eq!(
        result["error"]["blocking_batch_id"], "bridge-00000000-0000-4000-8000-000000000586",
        "{result}"
    );
}

/// While the dialog is open, another process journals an intent carrying
/// `injected`; this post mints `minted`. Returns the response, the requests
/// Tally received, where the POST would be, and the batches with an intent.
async fn race_an_intent_during_approval(
    injected: Uuid,
    minted: Uuid,
) -> (Value, usize, usize, Vec<String>) {
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let mut earlier = line.clone();
    earlier.batch_id = "bridge-00000000-0000-4000-8000-000000000585".into();
    // Another transaction, so only the REMOTEID can make this a refusal (#876).
    earlier.txn_ids = vec!["journal-585".into()];
    earlier.vouchers[0].bridge_txn_id = "journal-585".into();
    let mut appended = serde_json::to_vec(&earlier).unwrap();
    appended.push(b'\n');
    appended.extend(
        serde_json::to_vec(&ledger::StatusRecord::dispatch_native(
            &earlier,
            "c".repeat(64),
            injected,
        ))
        .unwrap(),
    );
    appended.push(b'\n');
    let path = directory.path().join("agent-import-ledger.jsonl");
    let scripted = ScriptedApproval::approving_after(move || {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&appended)
            .unwrap();
    });
    let response = SCRIPTED_REMOTE_ID
        .scope(
            minted,
            SCRIPTED_APPROVAL.scope(scripted, server.call_tool("post_import", args)),
        )
        .await;
    let observed = sent(simulator).len();
    let intents = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .map(|record| serde_json::from_str::<Value>(record).unwrap())
        .filter(|record| record["record_type"] == "dispatch_intent")
        .map(|record| record["batch_id"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    (response, observed, post_at, intents)
}

/// #711: while the dialog is open, `change` rewrites this batch's journal;
/// the check under the admission lock then refuses with `code`, before this
/// post's intent is appended, and the POST is never sent. `attempt_recorded`
/// stays what the journal shows (`attempted`), and the batch carries exactly
/// `intents` dispatch intents: only any `change` wrote, none from this post.
async fn refused_under_the_admission_lock(
    change: impl Fn(&std::path::Path, &ImportLedgerLine) + Send + Sync + 'static,
    code: &str,
    attempted: Value,
    intents: usize,
) -> Value {
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let batch_id = line.batch_id.clone();
    let path = directory.path().join("agent-import-ledger.jsonl");
    let scripted = ScriptedApproval::approving_after(move || change(&path, &line));
    let response = SCRIPTED_APPROVAL
        .scope(scripted, server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["error"]["code"], code, "{response}");
    assert_eq!(result["attempt_recorded"], attempted, "{response}");
    assert_eq!(observed, post_at, "the POST is never sent: {response}");
    let recorded = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .map(|record| serde_json::from_str::<Value>(record).unwrap())
        .filter(|record| {
            record["record_type"] == "dispatch_intent" && record["batch_id"] == batch_id.as_str()
        })
        .count();
    assert_eq!(recorded, intents, "no intent from this post: {response}");
    result.clone()
}

fn append_record(path: &std::path::Path, record: &impl serde::Serialize) {
    use std::io::Write;
    let mut bytes = serde_json::to_vec(record).unwrap();
    bytes.push(b'\n');
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}

#[tokio::test]
async fn a_batch_gone_from_the_journal_under_the_lock_is_refused_by_name() {
    refused_under_the_admission_lock(
        |path, _| std::fs::write(path, b"").unwrap(),
        "import_batch_not_found",
        json!(null),
        0,
    )
    .await;
}

#[tokio::test]
async fn a_batch_attempted_while_approval_is_pending_is_refused_by_name() {
    refused_under_the_admission_lock(
        |path, line| {
            append_record(
                path,
                &ledger::StatusRecord::dispatch_native(line, "c".repeat(64), Uuid::new_v4()),
            );
        },
        "import_already_attempted",
        json!(true),
        1,
    )
    .await;
}

#[tokio::test]
async fn a_batch_changed_while_approval_is_pending_is_refused_by_name() {
    refused_under_the_admission_lock(
        |path, line| {
            let mut changed = line.clone();
            changed.sha256 = "d".repeat(64);
            append_record(path, &changed);
        },
        "import_batch_changed",
        json!(false),
        0,
    )
    .await;
}

/// `saved_batch`, with a second Journal on the same ledgers and day.
fn saved_batch_of_two(server: &Server) -> (ImportLedgerLine, Value) {
    saved_batch_with_second(server, |second| {
        second
            .entries
            .iter_mut()
            .for_each(|entry| entry.amount = ImportAmount::parse("7.25").unwrap());
    })
}

/// `saved_batch`, with a second Journal: a copy of the first, changed by
/// `change`.
fn saved_batch_with_second(
    server: &Server,
    change: impl FnOnce(&mut ImportVoucher),
) -> (ImportLedgerLine, Value) {
    let (mut line, args) = saved_batch(server);
    let mut second = line.vouchers[0].clone();
    second.bridge_txn_id = "journal-583-2".into();
    change(&mut second);
    line.vouchers.push(second);
    line.txn_ids.push("journal-583-2".into());
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    bind_to_captured_catalogue(&mut line);
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    (line, args)
}

/// A batch of two, while another process records `injected` in an intent
/// during approval; the post mints `minted`.
async fn race_a_batch_id_during_approval(
    injected: Uuid,
    minted: [Uuid; 2],
) -> (Value, usize, usize) {
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_two(&server);
    let mut earlier = line.clone();
    earlier.batch_id = "bridge-00000000-0000-4000-8000-000000000585".into();
    earlier.vouchers.truncate(1);
    earlier.txn_ids.truncate(1);
    // Another transaction, so only the REMOTEID can make this a refusal (#876).
    earlier.txn_ids = vec!["journal-585".into()];
    earlier.vouchers[0].bridge_txn_id = "journal-585".into();
    let mut appended = serde_json::to_vec(&earlier).unwrap();
    appended.push(b'\n');
    appended.extend(
        serde_json::to_vec(&ledger::StatusRecord::dispatch_native(
            &earlier,
            "c".repeat(64),
            injected,
        ))
        .unwrap(),
    );
    appended.push(b'\n');
    let path = directory.path().join("agent-import-ledger.jsonl");
    let scripted = ScriptedApproval::approving_after(move || {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(&appended)
            .unwrap();
    });
    let response = SCRIPTED_REMOTE_IDS
        .scope(
            minted.to_vec(),
            SCRIPTED_APPROVAL.scope(scripted, server.call_tool("post_import", args)),
        )
        .await;
    (response, sent(simulator).len(), post_at)
}

/// A batch's SECOND REMOTEID, recorded by another process while the dialog
/// is open, is caught inside the queue: no POST. The control, with an
/// unrelated id recorded instead, posts. So every id is checked, not only
/// the first.
#[tokio::test]
async fn a_batch_whose_second_remote_id_is_recorded_during_approval_is_never_sent() {
    let minted = [Uuid::new_v4(), Uuid::new_v4()];
    let (response, observed, post_at) = race_a_batch_id_during_approval(minted[1], minted).await;
    assert_eq!(observed, post_at, "{response}");
    let (response, observed, post_at) =
        race_a_batch_id_during_approval(Uuid::new_v4(), minted).await;
    assert!(
        observed > post_at,
        "the control's POST was sent: {response}"
    );
}

/// A live batch post records its step verdict durably, before the readback. Tally's captured answer reports one create for this batch of
/// two, and the target's mark moves by two: the step doubt is recorded, and
/// the batch is not verified.
#[tokio::test]
async fn a_batch_post_records_its_step_verdict_before_the_readback() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(company_marks(12, 50, "WR2 Unicode Lab")));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_two(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let _ = sent(simulator);
    // The dialog was asked about both vouchers, the count that its title
    // names (and on macOS its button, #746); the approval's unit tests check
    // those words.
    assert_eq!(scripted.counts(), [2]);
    let imports = server.imports_dir().unwrap();
    let doubt: Value = serde_json::from_slice(
        &fs::read(imports.join(format!("{}.batch_step_doubt.json", line.batch_id))).unwrap(),
    )
    .unwrap();
    assert_eq!(doubt["state"], "unmatched", "{response}");
    assert_eq!(doubt["target_voucher_step"]["step"], 2, "{doubt}");
    assert_eq!(
        doubt["target_voucher_step"]["reported_created"], 1,
        "{doubt}"
    );
    assert_eq!(
        super::super::read_masters_check(&imports, &line.batch_id).unwrap()["batch_step"]["state"],
        "unmatched"
    );
    assert_ne!(
        response["structuredContent"]["result"]["dispatch"]["state"], "posted_verified",
        "{response}"
    );
}

/// A batch post whose marks readback fails records the cause with the step
/// doubt (#884), in the result and in the durable file; the verdict stays a
/// doubt either way.
#[tokio::test]
async fn a_batch_post_whose_readback_failed_names_the_cause_in_its_step_doubt() {
    for (readback, cause) in [
        (None, "response_encoding_invalid"),
        (Some(xml(created_one())), "marks_readback_unparsed"),
    ] {
        let mut plans = before_approval();
        plans.extend(after_approval(xml(created_one())));
        plans.extend(readback);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (line, args) = saved_batch_of_two(&server);
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let _ = sent(simulator);
        let result = &response["structuredContent"]["result"];
        assert_eq!(
            result["post_location"]["after_read_failure"], cause,
            "{response}"
        );
        assert_eq!(
            result["post_location"]["state"], "after_snapshot_unavailable",
            "{response}"
        );
        let imports = server.imports_dir().unwrap();
        let doubt: Value = serde_json::from_slice(
            &fs::read(imports.join(format!("{}.batch_step_doubt.json", line.batch_id))).unwrap(),
        )
        .unwrap();
        assert_eq!(doubt["state"], "unmatched", "{doubt}");
        assert_eq!(doubt["cause"], cause, "{doubt}");
        assert_ne!(result["dispatch"]["state"], "posted_verified", "{response}");
    }
}

/// With posting on and the retired batch setting still in the environment
/// (#1090), a saved batch is refused in band, by name, before any request.
#[tokio::test]
async fn a_batch_is_refused_while_the_retired_batch_setting_is_present() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.settings.posting = crate::agent::Posting::RetiredSettingPresent;
    let (_, args) = saved_batch_of_two(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "setting_retired",
        "{response}"
    );
    assert!(sent(simulator).is_empty());
    assert_no_batch_headline(&response);
}

/// The retired setting refuses a one-voucher post too, not only a batch, and
/// leaves `acknowledge_post_review` to its own checks (#1090).
#[tokio::test]
async fn the_retired_batch_setting_refuses_one_voucher_but_not_a_review() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.settings.posting = crate::agent::Posting::RetiredSettingPresent;
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "setting_retired",
        "{response}"
    );
    assert!(sent(simulator).is_empty());
    let review = server.call_tool("acknowledge_post_review", args).await;
    // Its own first refusal for a batch never posted: the call reached the
    // review's handler rather than a gate in front of it.
    assert_eq!(
        review["structuredContent"]["result"]["error"]["code"], "ack_batch_not_posted",
        "{review}"
    );
}

/// The same REMOTEID recorded by another process while the dialog is open is
/// caught as the intent is written: no intent for this batch, and no POST. The
/// control, an injected intent with another REMOTEID, posts: so the match is
/// what stopped the first.
#[tokio::test]
async fn a_remoteid_recorded_while_approval_is_pending_is_never_sent() {
    let raced = Uuid::new_v4();
    let (response, observed, post_at, intents) = race_an_intent_during_approval(raced, raced).await;
    // Refused under the admission lock before the intent (#711): it keeps
    // its own code, and nothing was recorded or sent.
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_remote_id_reused",
        "{response}"
    );
    assert_eq!(
        response["structuredContent"]["result"]["attempt_recorded"],
        json!(false),
        "{response}"
    );
    assert_eq!(observed, post_at, "{response}");
    assert_eq!(intents, ["bridge-00000000-0000-4000-8000-000000000585"]);

    let (response, observed, post_at, intents) =
        race_an_intent_during_approval(Uuid::new_v4(), raced).await;
    assert!(
        observed > post_at,
        "the control's POST was sent: {response}"
    );
    assert_eq!(
        intents,
        [
            "bridge-00000000-0000-4000-8000-000000000585",
            "bridge-00000000-0000-4000-8000-000000000583"
        ]
    );
}

/// Approved, the post sends exactly the request its dispatch intent recorded:
/// the POST's body hashes to the journal's `native_request_sha256`, and the
/// code's own renderer, given the journal's `native_remote_id`, produces those
/// same bytes. The approval was asked about the preview the real dialog shows.
#[tokio::test]
async fn an_approved_post_sends_exactly_the_request_its_intent_recorded() {
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let company_guid = args["company_guid"].as_str().unwrap().to_string();
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert!(observed.len() > post_at, "{response}");
    // The post drops every ledger listing snapshot of its company (#630).
    let dropped = server.listings.lock().unwrap().dropped_companies().to_vec();
    assert_eq!(dropped.len(), 1, "{dropped:?}");
    assert!(
        dropped[0].eq_ignore_ascii_case(&company_guid),
        "{dropped:?}"
    );

    let intent = dispatch_intent(directory.path());
    assert_journaled_clean_create(directory.path());
    let recorded_sha = intent["native_request_sha256"].as_str().unwrap();
    let recorded_id = intent["native_remote_id"].as_str().unwrap();
    assert_eq!(observed[post_at].request_body_sha256, recorded_sha);
    let remote_id = Uuid::parse_str(recorded_id).unwrap();
    let rendered = native_post_request(&line, RemoteIds::from_ids(vec![remote_id])).unwrap();
    assert_eq!(rendered.request_sha256, recorded_sha);
    assert!(rendered
        .xml
        .contains(&format!("<VOUCHER REMOTEID=\"{recorded_id}\"")));
    // The renderer is a function of the batch and the REMOTEID alone: the same
    // REMOTEID renders the same bytes, and another REMOTEID different ones, so
    // the match above could not come from anything else in the request.
    assert_eq!(
        native_post_request(&line, RemoteIds::from_ids(vec![remote_id]))
            .unwrap()
            .xml,
        rendered.xml
    );
    assert_ne!(
        native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()]))
            .unwrap()
            .request_sha256,
        recorded_sha
    );
    assert_eq!(
        scripted.previews(),
        [agent_review_preview(&line, &server.settings.endpoint).unwrap()]
    );
}

/// #632: an amendment is never posted natively, and this refusal is what
/// keeps the amendment compare-and-swap a build-time check. That check admits
/// a voucher whose ALTERID equals the verified baseline of *any* build in its
/// lineage, which is sound only against the read it has just made. If this
/// test ever has to change because amendments are posted, the post-time check
/// must bind the exact (GUID, MASTERID, ALTERID) the approval showed, never
/// reuse that match (see #632 for the design). Refused through the tool, under
/// an approving script: no Tally request, no approval asked, no attempt.
#[tokio::test]
async fn post_import_refuses_an_amendment_before_any_read_or_approval() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (original, _) = saved_batch(&server);
    let mut amendment = original.clone();
    amendment.batch_id = "bridge-00000000-0000-4000-8000-000000000632".into();
    amendment.amends_batch_id = Some(original.batch_id.clone());
    amendment.vouchers[0].entries[0].amount = ImportAmount::parse("13.50").unwrap();
    amendment.vouchers[0].entries[1].amount = ImportAmount::parse("13.50").unwrap();
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &amendment.vouchers,
        amendment.identity_batch_id(),
    );
    amendment.sha256 = sha256_hex(rendered.as_bytes());
    server.append_import_ledger(&amendment).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", amendment.batch_id)),
        rendered,
    )
    .unwrap();
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(
            scripted.clone(),
            server.call_tool(
                "post_import",
                json!({"company_guid":GUID,"batch_id":amendment.batch_id}),
            ),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_post_amendment_requires_file_import",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert!(observed.is_empty(), "no Tally request: {response}");
    assert!(scripted.previews().is_empty(), "no approval asked");
}

/// bridge#626: before approval, the post reads the catalogue again and refuses
/// a named ledger that now folds equal to another live ledger, which Tally's
/// import lookup could take for it. Refused through the tool, under an
/// approving script: no approval asked, no request after that catalogue read,
/// no intent journaled. The twin is a test-local rewrite of the capture (an
/// unrelated ledger renamed `CASH` plus CR LF), no evidence of Tally behaviour.
#[tokio::test]
async fn a_folded_twin_refuses_the_post_before_any_approval() {
    let captured = catalogue();
    assert_eq!(
        captured.matches("Bridge Nested Debtor WR4").count(),
        2,
        "name and NAME.LIST"
    );
    let twinned = captured.replace("Bridge Nested Debtor WR4", "CASH&#13;&#10;");
    let mut plans = Vec::new();
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(twinned));
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "ledger_has_folded_twin",
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the catalogue read");
    assert!(scripted.previews().is_empty(), "no approval asked");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// #626: a pair that differs only by a line break reaches the person, on the
/// shape it was measured on, and the text they are asked about names both
/// ledgers. Declined here, so nothing is sent. The twin is the same kind of
/// rewrite, no evidence of Tally behaviour.
#[tokio::test]
async fn a_line_break_pair_reaches_the_dialog_with_both_ledgers_named() {
    let twinned = catalogue().replace("WR2 Sales", "Bridge Nested Debtor WR4&#13;&#10;");
    let plans = bank_before_approval(twinned, groups());
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch(&server, payment());
    let scripted = ScriptedApproval::declining();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_approval_declined",
        "{response}"
    );
    assert_eq!(observed.len(), expected);
    let previews = scripted.previews();
    assert_eq!(previews.len(), 1, "asked once");
    let lines = previews[0].lines().collect::<Vec<_>>();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("Used: \"Bridge Nested Debtor WR4\", no line break"))
            && lines
                .iter()
                .any(|line| line.starts_with("Not used: \"Bridge Nested Debtor WR4\", line break")),
        "{}",
        previews[0]
    );
}

/// #626: the same pair on a Receipt, where it is the party: unmeasured, so the
/// post refuses it as it refuses any twin, before any approval. A batch saved
/// by an earlier build reaches this check.
#[tokio::test]
async fn a_line_break_pair_as_the_party_of_a_receipt_refuses_the_post() {
    let twinned = catalogue().replace("WR2 Sales", "Bridge Nested Debtor WR4&#13;&#10;");
    let plans = bank_before_approval(twinned, groups());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch(&server, receipt());
    let scripted = ScriptedApproval::declining();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "ledger_has_folded_twin",
        "{response}"
    );
    assert!(scripted.previews().is_empty(), "never asked");
}

/// The same refusal for a twin reached through an alias: an unrelated ledger
/// that now carries the alias `CASH` folds equal to the named `Cash`. The
/// pre-approval check reads the catalogue's aliases, so the person is never
/// asked to approve a batch the queue would then refuse. The alias is a
/// test-local rewrite of the capture, no evidence of Tally behaviour.
#[tokio::test]
async fn an_alias_twin_refuses_the_post_before_any_approval() {
    let aliased = replaced_once(
        &catalogue(),
        "<NAME>Bridge Nested Debtor WR4</NAME>",
        "<NAME>Bridge Nested Debtor WR4</NAME><NAME>CASH</NAME>",
    );
    let mut plans = Vec::new();
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(aliased));
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "ledger_has_folded_twin",
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the catalogue read");
    assert!(scripted.previews().is_empty(), "no approval asked");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// Declined, the post sends nothing past the pre-approval reads and journals
/// no intent; the approval was asked once.
#[tokio::test]
async fn a_declined_post_sends_nothing_and_journals_no_intent() {
    let expected = before_approval().len();
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let before = journal(directory.path());
    let scripted = ScriptedApproval::declining();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_approval_declined",
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected);
    // Nothing was dispatched, so the readback before the send is no outcome.
    assert_no_batch_headline(&response);
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
    // The readback before the post left a proof of a batch never sent: it says
    // the batch is not verified, and must not forbid sending it (bridge#804).
    let markdown = fs::read_to_string(&server.current_proof_paths(&line.batch_id)[1]).unwrap();
    assert!(
        markdown.contains("**Not verified — this report does not confirm posting.**"),
        "{markdown}"
    );
    assert!(
        markdown.contains("- Verification status: `verification_incomplete`"),
        "{markdown}"
    );
    assert!(!markdown.contains("resend"), "{markdown}");
    assert_eq!(
        scripted.previews(),
        [agent_review_preview(&line, &server.settings.endpoint).unwrap()]
    );
    assert_eq!(
        scripted.counts(),
        [1],
        "the dialog is asked about one voucher"
    );
}

/// The dispatch intent is in the journal before the POST is received. The
/// simulator holds the POST's response for three seconds; while it is held,
/// with the POST read and nothing answered, the journal already carries the
/// intent. This proves an append-before-send order, not the fsync itself.
#[tokio::test]
async fn the_dispatch_intent_is_journaled_before_the_post_is_received() {
    let held = xml(created_one()).with_delivery(Delivery::SlowHeaders(Duration::from_secs(3)));
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(held.clone()).len() - 1;
    plans.extend(after_approval(held));
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let post = SCRIPTED_APPROVAL.scope(
        ScriptedApproval::approving(),
        server.call_tool("post_import", args),
    );
    let watch = async {
        let started = std::time::Instant::now();
        while simulator.received() <= post_at {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the POST never arrived"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        appended_kinds(&before, &journal(directory.path()))
    };
    let (response, while_held) = tokio::join!(post, watch);
    assert_eq!(
        while_held.last().map(String::as_str),
        Some("dispatch_intent"),
        "{response}"
    );
    assert!(!while_held.iter().any(|kind| kind == "dispatch_response"));
    let observed = sent(simulator);
    assert!(observed.len() > post_at);
    assert_journaled_clean_create(directory.path());
}

/// A dispatch admission that fails stops the send. While the approval is
/// pending the batch's record changes, so the admission that journals the
/// intent refuses it: no intent is written and nothing follows the absence
/// reads. The POST's plan, and one after it, stay in the sequence, so a post
/// that sent anyway would be served and observed here, not refused unseen.
#[tokio::test]
async fn a_dispatch_admission_that_fails_sends_nothing() {
    let mut plans = before_approval();
    let expected = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let mut changed = line.clone();
    changed.sha256 = "0".repeat(64);
    let data_dir = directory.path().to_path_buf();
    let endpoint = server.settings.endpoint.clone();
    let scripted = ScriptedApproval::approving_after(move || {
        let other = Server::new(crate::agent::Settings {
            endpoint: endpoint.clone(),
            data_dir: data_dir.clone(),
            max_rows: 10,
            max_bytes: 200_000,
            redaction: crate::agent::Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::On,
            master_writes_enabled: false,
            audit_enabled: false,
        });
        other.append_import_ledger(&changed).unwrap();
    });
    let response = SCRIPTED_APPROVAL
        .scope(scripted, server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(observed.len(), expected, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
    assert_ne!(
        response["structuredContent"]["result"]["attempt_recorded"],
        json!(true),
        "{response}"
    );
}

// ADR 0004 as amended 2026-09-22: one Payment, Receipt or Contra posts under
// every Journal safeguard, and its legs are classified again from the ledgers'
// parents and the group tree before approval and inside the queue.

const BANK_BATCH: &str = "bridge-00000000-0000-4000-8000-000000000466";

fn groups() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-party-groups.utf16le.xml"
    ))
}

/// `body` with the one occurrence of `from` replaced by `to`.
fn replaced_once(body: &str, from: &str, to: &str) -> String {
    assert_eq!(body.matches(from).count(), 1, "{from} must occur once");
    body.replace(from, to)
}

/// The counterparty ledger moved directly under a cash group.
fn catalogue_with_debtor_under_cash() -> String {
    replaced_once(
        &catalogue(),
        ">Bridge Nested Debtors WR4</PARENT>",
        ">Cash-in-Hand</PARENT>",
    )
}

/// The counterparty ledger's own group moved under Bank Accounts; the ledger
/// row itself is byte-identical.
fn groups_with_debtor_group_under_bank() -> String {
    replaced_once(
        &groups(),
        ">Sundry Debtors</PARENT>",
        ">Bank Accounts</PARENT>",
    )
}

/// A second money ledger, for a Contra: `WR2 Sales` read as a bank account in
/// every read of the run.
fn catalogue_with_sales_as_bank() -> String {
    replaced_once(
        &catalogue(),
        ">Sales Accounts</PARENT>",
        ">Bank Accounts</PARENT>",
    )
}

/// `before_approval`, for a bank voucher: the post's classification reads the
/// group collection after the catalogue, before the qualified mode.
fn bank_before_approval(catalogue: String, groups: String) -> Vec<ScenarioPlan> {
    bank_before_approval_with_currencies(catalogue, groups, single_currency())
}

fn bank_before_approval_with_currencies(
    catalogue: String,
    groups: String,
    currencies: String,
) -> Vec<ScenarioPlan> {
    let mut plans = Vec::new();
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(catalogue));
    plans.extend(paired(groups));
    plans.extend(paired(currencies));
    plans.extend(probe());
    plans.extend(numbering_read(&[]));
    plans
}

/// `after_approval`, for a bank voucher: the queue re-reads the group
/// collection right after the catalogue, inside the same admission brackets.
fn bank_after_approval(catalogue: String, groups: String, post: ScenarioPlan) -> Vec<ScenarioPlan> {
    bank_after_approval_with_currencies(catalogue, groups, single_currency(), post)
}

fn bank_after_approval_with_currencies(
    catalogue: String,
    groups: String,
    currencies: String,
    post: ScenarioPlan,
) -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.push(xml(companies()));
    plans.push(marks_at_binding());
    plans.extend(paired(catalogue));
    plans.extend(paired(groups));
    plans.extend(paired(currencies));
    plans.extend(probe());
    plans.push(xml(companies()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.push(marks_before());
    plans.push(post);
    plans
}

/// A built, never-dispatched single-voucher bank batch, as `build_import_xml`
/// leaves one.
fn saved_bank_batch(server: &Server, voucher: Value) -> (ImportLedgerLine, Value) {
    saved_bank_batch_recording(server, voucher, json!([]))
}

/// `saved_bank_batch`, with `cash_in_hand` as the cash-in-hand ledgers its
/// build recorded (#815); `null` for a record written before the field.
fn saved_bank_batch_recording(
    server: &Server,
    voucher: Value,
    cash_in_hand: Value,
) -> (ImportLedgerLine, Value) {
    saved_bank_batch_recording_all(server, voucher, cash_in_hand, json!([]))
}

/// As `saved_bank_batch_recording`, with `on_account` as the bill-wise
/// approvals its build recorded (#1234); `null` for a record written before.
fn saved_bank_batch_recording_all(
    server: &Server,
    voucher: Value,
    cash_in_hand: Value,
    on_account: Value,
) -> (ImportLedgerLine, Value) {
    saved_bank_vouchers_recording(server, vec![voucher], cash_in_hand, on_account)
}

/// A built, never-dispatched bank batch of `vouchers`, in their order.
fn saved_bank_vouchers(server: &Server, vouchers: Vec<Value>) -> (ImportLedgerLine, Value) {
    saved_bank_vouchers_recording(server, vouchers, json!([]), json!([]))
}

fn saved_bank_vouchers_recording(
    server: &Server,
    vouchers: Vec<Value>,
    cash_in_hand: Value,
    on_account: Value,
) -> (ImportLedgerLine, Value) {
    saved_bank_line(server, vouchers, cash_in_hand, on_account, None)
}

fn saved_bank_line(
    server: &Server,
    vouchers: Vec<Value>,
    cash_in_hand: Value,
    on_account: Value,
    cash_projection: Option<CashProjectionRecord>,
) -> (ImportLedgerLine, Value) {
    let origin = super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let txn_ids = vouchers
        .iter()
        .map(|voucher| voucher["bridge_txn_id"].clone())
        .collect::<Vec<_>>();
    let mut line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":BANK_BATCH, "identity_scheme":"batch_v1",
        "company_guid":GUID,
        "endpoint_origin":origin,
        "company":{"name":"WR2 Unicode Lab","guid":GUID,"company_number":"100004","books_from":"20260401"},
        "txn_ids":txn_ids,"date_from":"20260901","date_to":"20260901",
        "sha256":"", "built_at":"2026-09-22T00:00:00Z", "status":"built", "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":10,"master_value":7},
        "vouchers":vouchers
    }))
    .unwrap();
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    bind_to_captured_catalogue(&mut line);
    line.cash_in_hand_ledgers = serde_json::from_value(cash_in_hand).unwrap();
    line.on_account_approved = serde_json::from_value(on_account).unwrap();
    if let Some(projection) = cash_projection {
        let ledgers = line.binding.ledgers().expect("bound above").to_vec();
        line.binding = LedgerBinding::CashBox {
            ledgers,
            projection,
        };
    }
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    let args = json!({"company_guid":GUID,"batch_id":line.batch_id});
    (line, args)
}

fn payment() -> Value {
    json!({"bridge_txn_id":"payment-466","date":"20260901","voucher_type":"Payment",
        "narration":"Synthetic test only","entries":[
            {"ledger":"Bridge Nested Debtor WR4","amount":"12.50","side":"Dr"},
            {"ledger":"Cash","amount":"12.50","side":"Cr"}]})
}

fn receipt() -> Value {
    json!({"bridge_txn_id":"receipt-466","date":"20260901","voucher_type":"Receipt",
        "narration":"Synthetic test only","entries":[
            {"ledger":"Cash","amount":"7.50","side":"Dr"},
            {"ledger":"Bridge Nested Debtor WR4","amount":"7.50","side":"Cr"}]})
}

fn contra() -> Value {
    json!({"bridge_txn_id":"contra-466","date":"20260901","voucher_type":"Contra",
        "narration":"Synthetic test only","entries":[
            {"ledger":"WR2 Sales","amount":"5.00","side":"Dr"},
            {"ledger":"Cash","amount":"5.00","side":"Cr"}]})
}

/// Each bank type posts through the tool call exactly as a Journal does: the
/// POST is the request its intent recorded, rendered by the code's own
/// renderer from the recorded REMOTEID, and the approval was asked about a
/// preview that names the type and the classification it relies on.
#[tokio::test]
async fn each_bank_type_posts_the_request_its_intent_recorded() {
    for (voucher, catalogue, type_name, rule) in [
        (
            payment(),
            catalogue(),
            "Payment",
            "every Cr ledger is bank/cash; every Dr ledger holds no money",
        ),
        (
            receipt(),
            catalogue(),
            "Receipt",
            "every Dr ledger is bank/cash; every Cr ledger holds no money",
        ),
        (
            contra(),
            catalogue_with_sales_as_bank(),
            "Contra",
            "every ledger is bank/cash",
        ),
    ] {
        let mut plans = bank_before_approval(catalogue.clone(), groups());
        let after = bank_after_approval(catalogue.clone(), groups(), xml(created_one()));
        let post_at = plans.len() + after.len() - 1;
        plans.extend(after);
        let simulator = SequenceSimulator::spawn(plans).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (line, args) = saved_bank_batch(&server, voucher);
        let scripted = ScriptedApproval::approving();
        let response = SCRIPTED_APPROVAL
            .scope(scripted.clone(), server.call_tool("post_import", args))
            .await;
        let observed = sent(simulator);
        assert_eq!(observed.len(), post_at + 1, "{type_name}: {response}");

        let intent = dispatch_intent(directory.path());
        assert_journaled_clean_create(directory.path());
        let recorded_sha = intent["native_request_sha256"].as_str().unwrap();
        let remote_id = Uuid::parse_str(intent["native_remote_id"].as_str().unwrap()).unwrap();
        assert_eq!(
            observed[post_at].request_body_sha256, recorded_sha,
            "{type_name}"
        );
        let rendered = native_post_request(&line, RemoteIds::from_ids(vec![remote_id])).unwrap();
        assert_eq!(rendered.request_sha256, recorded_sha, "{type_name}");
        assert!(
            rendered.xml.contains(&format!("VCHTYPE=\"{type_name}\"")),
            "{type_name}: {}",
            rendered.xml
        );
        let previews = scripted.previews();
        assert_eq!(
            previews,
            [agent_review_preview(&line, &server.settings.endpoint).unwrap()]
        );
        assert!(
            previews[0].starts_with(&format!("Create ONE {type_name} in ")),
            "{}",
            previews[0]
        );
        assert!(
            previews[0].contains(&format!("Checked in Tally: {rule}.")),
            "{}",
            previews[0]
        );
    }
}

fn three_entry_receipt() -> Value {
    json!({"bridge_txn_id":"receipt-3-466","date":"20260901","voucher_type":"Receipt",
        "narration":"Synthetic test only","entries":[
            {"ledger":"Cash","amount":"3.00","side":"Dr"},
            {"ledger":"Bridge Nested Debtor WR4","amount":"1.00","side":"Cr"},
            {"ledger":"Café Naïve Traders","amount":"2.00","side":"Cr"}]})
}

/// The SECOND counterparty of the three-entry Receipt moved under a cash group;
/// the first counterparty's row is byte-identical.
fn catalogue_with_second_counterparty_under_cash() -> String {
    let body = catalogue();
    let start = body
        .find("<LEDGER NAME=\"Café Naïve Traders\"")
        .expect("ledger row");
    let end = start + body[start..].find("</LEDGER>").expect("row end");
    let row = &body[start..end];
    let moved = replaced_once(row, ">Sundry Debtors</PARENT>", ">Cash-in-Hand</PARENT>");
    format!("{}{}{}", &body[..start], moved, &body[end..])
}

/// A multi-entry bank voucher (bridge#466, #585) posts like any other: the
/// preview lists every entry, and the POST is the recorded request.
#[tokio::test]
async fn a_three_entry_receipt_posts_the_request_its_intent_recorded() {
    let mut plans = bank_before_approval(catalogue(), groups());
    let after = bank_after_approval(catalogue(), groups(), xml(created_one()));
    let post_at = plans.len() + after.len() - 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_bank_batch(&server, three_entry_receipt());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_eq!(observed.len(), post_at + 1, "{response}");
    let intent = dispatch_intent(directory.path());
    assert_journaled_clean_create(directory.path());
    let recorded_sha = intent["native_request_sha256"].as_str().unwrap();
    assert_eq!(observed[post_at].request_body_sha256, recorded_sha);
    let remote_id = Uuid::parse_str(intent["native_remote_id"].as_str().unwrap()).unwrap();
    assert_eq!(
        native_post_request(&line, RemoteIds::from_ids(vec![remote_id]))
            .unwrap()
            .request_sha256,
        recorded_sha
    );
    let previews = scripted.previews();
    assert_eq!(previews.len(), 1);
    for entry in [
        "Dr 3.00  \"Cash\"",
        "Cr 1.00  \"Bridge Nested Debtor WR4\"",
        "Cr 2.00  \"Café Naïve Traders\"",
    ] {
        assert!(previews[0].contains(entry), "{entry}: {}", previews[0]);
    }
}

/// Every leg is classified again in the queue, not only the first on each
/// side: the second counterparty turning into money refuses the post.
#[tokio::test]
async fn a_second_counterparty_moved_under_cash_after_approval_is_refused() {
    let mut plans = bank_before_approval(catalogue(), groups());
    let after = bank_after_approval(
        catalogue_with_second_counterparty_under_cash(),
        groups(),
        xml(created_one()),
    );
    let expected = plans.len() + after.len() - 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch(&server, three_entry_receipt());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        "import_bank_classification_changed",
        "{response}"
    );
    assert_eq!(observed.len(), expected, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// Refused inside the queue, after approval: no intent, and nothing past the
/// queued reads. The POST's plan and one after it stay in the sequence, so a
/// post that went ahead would be served and observed here.
async fn refused_in_the_queue(queued_catalogue: String, queued_groups: String) {
    let mut plans = bank_before_approval(catalogue(), groups());
    let after = bank_after_approval(queued_catalogue, queued_groups, xml(created_one()));
    let expected = plans.len() + after.len() - 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch(&server, payment());
    let before = journal(directory.path());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_bank_classification_changed",
        "{response}"
    );
    assert_eq!(scripted.previews().len(), 1, "approval was asked once");
    assert_eq!(observed.len(), expected, "{response}");
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

/// A ledger re-parented after approval keeps its name and GUID, so the
/// catalogue binding still matches; only the classification sees it.
#[tokio::test]
async fn a_counterparty_moved_under_cash_after_approval_is_refused_before_the_post() {
    refused_in_the_queue(catalogue_with_debtor_under_cash(), groups()).await;
}

/// A group re-parented after approval changes no ledger row at all.
#[tokio::test]
async fn a_counterparty_group_moved_under_bank_after_approval_is_refused_before_the_post() {
    refused_in_the_queue(catalogue(), groups_with_debtor_group_under_bank()).await;
}

/// A business-cash Contra as its build leaves it (#815): the bank cash line
/// answered "business cash" debits the cash-in-hand ledger `Cash`, which the
/// build recorded, and credits the bank.
fn saved_business_cash_contra(server: &Server) -> Value {
    let contra = json!({"bridge_txn_id":"contra-815","date":"20260901","voucher_type":"Contra",
        "narration":"Synthetic test only","entries":[
            {"ledger":"Cash","amount":"5.00","side":"Dr"},
            {"ledger":"WR2 Sales","amount":"5.00","side":"Cr"}]});
    let recorded = json!([{"bridge_txn_id":"contra-815","ledger":"Cash"}]);
    saved_bank_batch_recording(server, contra, recorded).1
}

/// A deposit from the cash box as its build leaves it: the book it was built on
/// is recorded with the voucher.
fn saved_cash_box_deposit(server: &Server, built_on: CashProjectionRecord) -> Value {
    let deposit = json!({"bridge_txn_id":"deposit-1761","date":"20260901","voucher_type":"Contra",
        "narration":"Synthetic test only","entries":[
            {"ledger":"WR2 Sales","amount":"5.00","side":"Dr"},
            {"ledger":"Cash","amount":"5.00","side":"Cr"}]});
    let recorded = json!([{"bridge_txn_id":"deposit-1761","ledger":"Cash"}]);
    saved_bank_line(server, vec![deposit], recorded, json!([]), Some(built_on)).1
}

/// A deposit whose book reads `balance` now, up to the approval when `reached`.
fn cash_box_reads(balance: &str, reached: bool) -> Vec<ScenarioPlan> {
    let mut plans = bank_before_approval(catalogue_with_sales_as_bank(), groups());
    let rest = plans.split_off(
        plans.len() - paired(single_currency()).len() - probe().len() - numbering_read(&[]).len(),
    );
    plans.extend(cash_book_plans(GUID, "100004", &companies(), balance));
    if reached {
        plans.extend(rest);
    }
    plans
}

/// A cash book that reads differently from the one the deposit was built on is
/// refused with nothing asked of the user.
#[tokio::test]
async fn a_cash_book_changed_since_the_build_is_refused_before_approval() {
    let plans = cash_box_reads("-20.00", false);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_cash_box_deposit(&server, unmoved_book_record("-30.00"));
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "cash_projection_stale", "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert_eq!(observed.len(), expected, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// A book that moves while the dialog is open stops the deposit after the answer,
/// with nothing sent: the read before the dialog is as old as the dialog.
#[tokio::test]
async fn a_cash_book_changed_while_the_dialog_is_open_is_refused_after_the_answer() {
    let mut plans = cash_box_reads("-20.00", true);
    plans.extend(cash_book_plans(GUID, "100004", &companies(), "-30.00"));
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_cash_box_deposit(&server, unmoved_book_record("-20.00"));
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "cash_projection_stale", "{response}");
    assert_eq!(scripted.previews().len(), 1, "{response}");
    assert_eq!(observed.len(), expected, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// The same book as the build's goes on to the approval.
#[tokio::test]
async fn a_cash_book_unchanged_since_the_build_reaches_approval() {
    let plans = cash_box_reads("-20.00", true);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_cash_box_deposit(&server, unmoved_book_record("-20.00"));
    let scripted = ScriptedApproval::declining();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "import_approval_declined", "{response}");
    assert_eq!(scripted.previews().len(), 1, "{response}");
    assert_eq!(observed.len(), expected, "{response}");
}

/// `Cash` re-parented under Bank Accounts beside `WR2 Sales` as a bank: both
/// legs are still money, so the bank/cash gate admits the Contra, which now
/// moves money bank to bank (#815).
fn catalogue_with_cash_under_bank() -> String {
    replaced_once(
        &catalogue_with_sales_as_bank(),
        ">Cash-in-Hand</PARENT>",
        ">Bank Accounts</PARENT>",
    )
}

const CASH_MOVED_MESSAGE: &str =
    "A ledger named as cash in hand when this batch was built (listed in \
     error.refused_ledgers) is no longer under Cash-in-Hand: its group now reaches the reserved \
     group shown. Nothing was posted. Put the ledger back under Cash-in-Hand, or build the batch \
     again with the cash-in-hand ledger.";

/// The refusal row for `Cash` under Bank Accounts, as the build reports it.
fn cash_under_bank_row() -> Value {
    json!([{"ledger":"Cash","requires":"cash_in_hand","state":"cash_bank",
        "reserved_group":"Bank Accounts","first_bridge_txn_id":"contra-815"}])
}

/// #815: a ledger the build recorded as cash in hand, re-parented under Bank
/// Accounts since, is refused before approval with the build's own code and
/// row. Nothing after the group read is sent, and no approval is asked.
#[tokio::test]
async fn a_cash_in_hand_ledger_moved_under_bank_since_the_build_is_refused_before_approval() {
    let mut plans = bank_before_approval(catalogue_with_cash_under_bank(), groups());
    plans.truncate(
        plans.len() - paired(single_currency()).len() - probe().len() - numbering_read(&[]).len(),
    );
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_business_cash_contra(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "cash_ledger_not_cash_in_hand", "{response}");
    assert_eq!(
        error["refused_ledgers"],
        cash_under_bank_row(),
        "{response}"
    );
    assert_eq!(error["refused_ledgers_omitted"], 0, "{response}");
    assert_eq!(error["message"], CASH_MOVED_MESSAGE, "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert_eq!(observed.len(), expected, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// #815: the same move made after approval is refused in the queue, before
/// the POST, with the same code and row. The approval was asked once, on a
/// book where `Cash` was still under Cash-in-Hand.
#[tokio::test]
async fn a_cash_in_hand_ledger_moved_under_bank_after_approval_is_refused_in_the_queue() {
    let mut plans = bank_before_approval(catalogue_with_sales_as_bank(), groups());
    let after = bank_after_approval(
        catalogue_with_cash_under_bank(),
        groups(),
        xml(created_one()),
    );
    let expected = plans.len() + after.len() - 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_business_cash_contra(&server);
    let before = journal(directory.path());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "cash_ledger_not_cash_in_hand", "{response}");
    assert_eq!(
        error["refused_ledgers"],
        cash_under_bank_row(),
        "{response}"
    );
    assert_eq!(error["refused_ledgers_omitted"], 0, "{response}");
    assert_eq!(error["message"], CASH_MOVED_MESSAGE, "{response}");
    assert_eq!(scripted.previews().len(), 1, "approval was asked once");
    assert_eq!(observed.len(), expected, "{response}");
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

/// #815: a batch recorded before its cash-in-hand ledgers were has nothing to
/// check again, so it is refused before any Tally request and must be rebuilt,
/// as a batch built before ledger binding is (#239).
#[tokio::test]
async fn a_batch_recorded_before_its_cash_in_hand_ledgers_is_refused_before_any_request() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch_recording(&server, contra(), Value::Null);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_batch_predates_cash_ledger_record",
        "{response}"
    );
    assert_eq!(
        result["error"]["message"],
        "This batch was built before ComplyEaze Bridge recorded which of its ledgers must stay \
         under Cash-in-Hand, so it cannot be checked. Nothing was posted. Build the batch again, \
         then post the new batch.",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert!(observed.is_empty(), "{response}");
}

/// #2233: beside a Store package's copy of the data folder whose journal holds
/// a batch, a post is refused before any dialog or Tally request, and nothing
/// is recorded.
#[tokio::test]
async fn a_post_beside_a_second_journal_is_refused_before_any_request() {
    use crate::agent::agent_import::split_journal::{
        tests::layout, SplitJournal, IMPORT_JOURNAL_SPLIT, LOCAL_APP_DATA,
    };
    let at = layout();
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let server = server_at(simulator.address(), &at.data);
    let (_, args) = saved_bank_batch(&server, contra());
    std::fs::write(
        at.copy.join("agent-import-ledger.jsonl"),
        crate::agent::agent_import::local_data::tests::journal(true),
    )
    .unwrap();
    let before = journal(&at.data);
    let scripted = ScriptedApproval::approving();
    let response = LOCAL_APP_DATA
        .scope(
            at.local.clone(),
            SCRIPTED_APPROVAL.scope(scripted.clone(), server.call_tool("post_import", args)),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["error"]["code"], IMPORT_JOURNAL_SPLIT, "{response}");
    assert_eq!(
        result["error"]["cause"],
        SplitJournal::OtherHoldsBatches.cause(),
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert!(observed.is_empty(), "{response}");
    assert_eq!(journal(&at.data), before);
}

/// #2233: a second journal made in a Store package's copy of the data folder
/// while the dialog stands open is found again under the admission lock: the
/// post is refused by its own under-lock variant before its intent, and the
/// POST is never sent.
#[tokio::test]
async fn a_second_journal_made_while_the_dialog_is_open_is_refused_under_the_lock() {
    use crate::agent::agent_import::split_journal::{
        tests::layout, SplitJournal, IMPORT_JOURNAL_SPLIT, LOCAL_APP_DATA,
    };
    let at = layout();
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let server = server_at(simulator.address(), &at.data);
    let (line, args) = saved_batch(&server);
    let other = at.copy.join("agent-import-ledger.jsonl");
    let scripted = ScriptedApproval::approving_after(move || {
        std::fs::write(
            &other,
            crate::agent::agent_import::local_data::tests::journal(true),
        )
        .unwrap();
    });
    let response = LOCAL_APP_DATA
        .scope(
            at.local.clone(),
            SCRIPTED_APPROVAL.scope(scripted.clone(), server.call_tool("post_import", args)),
        )
        .await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    let refusal = UnderLockRefusal::JournalSplit(SplitJournal::OtherHoldsBatches.cause());
    assert_eq!(
        scripted.previews().len(),
        1,
        "the dialog was shown: {response}"
    );
    assert_eq!(result["error"]["code"], refusal.code(), "{response}");
    assert_eq!(refusal.code(), IMPORT_JOURNAL_SPLIT);
    assert_eq!(
        result["error"]["cause"],
        SplitJournal::OtherHoldsBatches.cause(),
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert_eq!(observed, post_at, "the POST is never sent: {response}");
    let intents = String::from_utf8(journal(&at.data))
        .unwrap()
        .lines()
        .map(|record| serde_json::from_str::<Value>(record).unwrap())
        .filter(|record| {
            record["record_type"] == "dispatch_intent"
                && record["batch_id"] == line.batch_id.as_str()
        })
        .count();
    assert_eq!(intents, 0, "no intent from this post: {response}");
}

/// #2233: a batch already dispatched still reconciles beside a second journal:
/// `post_import` on it goes to the readback before the split-journal check,
/// since a sent batch is reconciled, never refused into a rebuild.
#[tokio::test]
async fn a_dispatched_batch_beside_a_second_journal_still_reconciles() {
    use crate::agent::agent_import::split_journal::{
        tests::layout, IMPORT_JOURNAL_SPLIT, LOCAL_APP_DATA,
    };
    let at = layout();
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let server = server_at(simulator.address(), &at.data);
    let (line, args) = saved_batch(&server);
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    {
        let _lock = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_for(
                &line, &native, None,
            ))
            .unwrap();
    }
    std::fs::write(
        at.copy.join("agent-import-ledger.jsonl"),
        crate::agent::agent_import::local_data::tests::journal(true),
    )
    .unwrap();
    let response = LOCAL_APP_DATA
        .scope(at.local.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_ne!(result["error"]["code"], IMPORT_JOURNAL_SPLIT, "{response}");
    assert_ne!(result["attempt_recorded"], json!(false), "{response}");
    assert!(observed > 0, "the readback reads Tally: {response}");
}

/// #1234: a batch saved before the build recorded its bill-wise approvals is
/// refused before any Tally request and must be rebuilt, as above.
#[tokio::test]
async fn a_batch_recorded_before_its_bill_wise_approvals_is_refused_before_any_request() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch_recording_all(&server, contra(), json!([]), Value::Null);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_batch_predates_bill_wise_record",
        "{response}"
    );
    assert_eq!(
        result["error"]["message"],
        "This batch was built before ComplyEaze Bridge began checking ledgers that keep \
         bills in Tally, so it cannot be checked. Nothing was posted. First check in Tally \
         whether its file was already imported by hand, since posting the rebuilt batch would import it a second time. \
         Then build the batch again and post the new batch.",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert!(observed.is_empty(), "{response}");
}

/// A recorded cash ledger moved under a group that holds no money meets the
/// bank/cash gate first: a Contra's every leg must be money, so it is refused
/// as `import_bank_classification_changed` and never reaches the cash-in-hand
/// recheck, whose rows therefore always name a money group (#815, review P3).
#[tokio::test]
async fn a_cash_in_hand_ledger_moved_out_of_money_is_refused_by_the_bank_gate_first() {
    let moved = replaced_once(
        &catalogue_with_sales_as_bank(),
        ">Cash-in-Hand</PARENT>",
        ">Sundry Debtors</PARENT>",
    );
    let mut plans = bank_before_approval(moved, groups());
    plans.truncate(
        plans.len() - paired(single_currency()).len() - probe().len() - numbering_read(&[]).len(),
    );
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_business_cash_contra(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let _ = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(
        error["code"], "import_bank_classification_changed",
        "{response}"
    );
    assert!(error.get("refused_ledgers").is_none(), "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
}

/// A cash-in-hand ledger rides only on a business-cash Contra. A Journal
/// whose record names one would skip the recheck, which runs only beside the
/// bank/cash gate, so it is refused before approval as inconsistent, after the
/// catalogue and before the Currency read (#815, review P3).
#[tokio::test]
async fn a_journal_recording_a_cash_in_hand_ledger_is_refused_before_approval() {
    let mut plans = before_approval();
    plans.truncate(
        plans.len() - paired(single_currency()).len() - probe().len() - numbering_read(&[]).len(),
    );
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let journal_voucher = json!({"bridge_txn_id":"journal-815","date":"20260901",
        "voucher_type":"Journal","narration":"Synthetic test only","entries":[
            {"ledger":"Bridge Nested Debtor WR4","amount":"5.00","side":"Dr"},
            {"ledger":"Cash","amount":"5.00","side":"Cr"}]});
    let (_, args) = saved_bank_batch_recording(
        &server,
        journal_voucher,
        json!([{"bridge_txn_id":"journal-815","ledger":"Cash"}]),
    );
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_post_admission_inconsistent",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert_eq!(observed.len(), expected, "{response}");
}

/// Before approval the rows are bounded as the queue bounds them
/// (`RECHECK_REFUSAL_BUDGET`), so both answers list the same rows for one
/// regroup (#815, review P3). The record is built here with twelve ledgers
/// the book does not hold, more than that budget lists; a build never records
/// those, which is the only way to reach the bound with this capture.
#[tokio::test]
async fn the_recheck_before_approval_bounds_its_rows_as_the_queue_does() {
    let mut plans = bank_before_approval(catalogue_with_sales_as_bank(), groups());
    plans.truncate(
        plans.len() - paired(single_currency()).len() - probe().len() - numbering_read(&[]).len(),
    );
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let contra = json!({"bridge_txn_id":"contra-815","date":"20260901","voucher_type":"Contra",
        "narration":"Synthetic test only","entries":[
            {"ledger":"Cash","amount":"5.00","side":"Dr"},
            {"ledger":"WR2 Sales","amount":"5.00","side":"Cr"}]});
    let recorded = (0..12)
        .map(|index| json!({"bridge_txn_id":"contra-815","ledger":format!("Synthetic absent cash ledger {index:02}")}))
        .collect::<Vec<_>>();
    let (_, args) = saved_bank_batch_recording(&server, contra, Value::Array(recorded));
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "cash_ledger_not_cash_in_hand", "{response}");
    let listed = error["refused_ledgers"].as_array().unwrap().len();
    let omitted = error["refused_ledgers_omitted"].as_u64().unwrap() as usize;
    assert_eq!(listed + omitted, 12, "{response}");
    // The server's own budget (200,000 bytes) would list all twelve.
    assert!(omitted > 0, "{response}");
}

/// #869: a queue read before the intent that meets a busy wire lock refuses
/// the post as `tally_endpoint_busy`, with when to try again and what to do:
/// nothing is recorded or sent, and the approval lapses. `lease_send` is the
/// read's place in the lease (`after_approval`); the wire gate refuses every
/// try of that send, as another process holding the lock for it would.
async fn refused_busy_at_lease_send(lease_send: usize) {
    let mut plans = before_approval();
    let busy_send = plans.len() + lease_send;
    plans.extend(after_approval(xml(created_one())));
    plans.truncate(busy_send);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(
        crate::tally::TallyRuntime::default()
            .wire_gate_config()
            .clone()
            .busy_at_send(busy_send, std::time::Duration::from_millis(50)),
    );
    let (line, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"],
        json!({
            "code": "tally_endpoint_busy",
            "message": "No posting attempt was recorded. Review the error before requesting approval again.",
            "retry_after_s": bridge_tally_transport::WIRE_BUSY_RETRY_AFTER.as_secs(),
            "next_step": "Nothing was posted: Tally's port was busy. Call post_import with this same batch again after retry_after_s seconds, once Tally is free. Any approval already given has lapsed, so the person is asked to approve it again. Do not rebuild the batch.",
        }),
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert_eq!(scripted.previews().len(), 1, "approval was asked once");
    // Every send before the busy one, and nothing after it: no POST.
    assert_eq!(observed.len(), busy_send, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
}

/// #2142: a post whose own lock finds Tally still draining after a cut request
/// is refused before its intent, like a busy lock: nothing recorded or sent,
/// the approval lapsed, and the next step names the drain.
#[tokio::test]
async fn a_draining_endpoint_at_the_posts_own_lock_refuses_before_the_intent() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    // The POST is the last of the plans: its lock is the one found owed.
    let post_send = plans.len() - 1;
    plans.truncate(post_send);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(
        crate::tally::TallyRuntime::default()
            .wire_gate_config()
            .clone()
            .owe_at_sends(vec![post_send]),
    );
    let (line, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "tally_endpoint_draining",
        "{response}"
    );
    assert_eq!(result["error"]["retry_after_s"], 10, "{response}");
    assert_eq!(
        result["error"]["next_step"],
        super::DRAINING_BEFORE_ATTEMPT_NEXT_STEP,
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    // A refusal before the intent carries no dispatch: nothing was sent.
    assert!(result["dispatch_response"].is_null(), "{response}");
    assert!(result.get("dispatch").is_none(), "{response}");
    assert_eq!(observed.len(), post_send, "no POST was sent: {response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
    assert_eq!(
        server.post_approvals.lapse_note(&line.batch_id).unwrap()["reason"],
        "post_refused_before_intent"
    );
}

/// #2142: a batch post whose marks readback finds Tally draining, and again on
/// its one retry, records the drain as the readback's cause; the verdict stays
/// a doubt.
#[tokio::test]
async fn a_batch_post_whose_readback_found_tally_draining_names_it_in_its_doubt() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    let readback = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.runtime = crate::tally::TallyRuntime::default().with_wire_gate_config(
        crate::tally::TallyRuntime::default()
            .wire_gate_config()
            .clone()
            .owe_at_sends(vec![readback, readback + 1]),
    );
    let (line, args) = saved_batch_of_two(&server);
    let reads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let response = super::MARKS_READS
        .scope(
            std::sync::Arc::clone(&reads),
            SCRIPTED_APPROVAL.scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            ),
        )
        .await;
    // Read once, then once more after the refusal's own wait.
    assert_eq!(reads.lock().unwrap().len(), 2, "{response}");
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["post_location"]["after_read_failure"], "tally_endpoint_draining",
        "{response}"
    );
    // The readback, refused twice, sent no marks read; the post's one later
    // read still went.
    assert_eq!(observed.len(), readback + 1, "{response}");
    let imports = server.imports_dir().unwrap();
    let doubt: Value = serde_json::from_slice(
        &fs::read(imports.join(format!("{}.batch_step_doubt.json", line.batch_id))).unwrap(),
    )
    .unwrap();
    assert_eq!(doubt["cause"], "tally_endpoint_draining", "{doubt}");
    assert_ne!(result["dispatch"]["state"], "posted_verified", "{response}");
}

#[tokio::test]
async fn a_busy_wire_lock_at_the_queues_binding_marks_read_refuses_before_the_intent() {
    refused_busy_at_lease_send(3).await;
}

#[tokio::test]
async fn a_busy_wire_lock_at_the_queues_aim_marks_read_refuses_before_the_intent() {
    refused_busy_at_lease_send(after_approval(xml(created_one())).len() - 2).await;
}

/// bridge#676: a group collection the classification cannot parse is refused
/// before approval as `group_export_invalid`, and its `cause` is the group
/// parser's own data-free code, not dropped. Nothing is read after it.
async fn refused_on_the_group_read(groups: String, cause: &str) {
    let mut plans = probe();
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(catalogue()));
    plans.extend(paired(groups));
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch(&server, payment());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "group_export_invalid", "{response}");
    assert_eq!(error["cause"], cause, "{response}");
    assert!(scripted.previews().is_empty(), "no approval asked");
    assert_eq!(observed.len(), expected, "{response}");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

#[tokio::test]
async fn a_group_collection_of_another_company_is_refused_with_its_cause() {
    let groups = groups();
    let other = groups.replacen(
        ">61c6de69-1748-461c-ad3f-162cb949df9f</BRIDGECOMPANYGUID>",
        ">00000000-0000-4000-8000-000000000676</BRIDGECOMPANYGUID>",
        1,
    );
    assert_ne!(other, groups, "one row's company GUID changed");
    refused_on_the_group_read(other, "group_response_company_guid_mismatch").await;
}

#[tokio::test]
async fn a_group_collection_that_reports_failure_is_refused_with_its_cause() {
    let failed = replaced_once(&groups(), "<STATUS>1</STATUS>", "<STATUS>0</STATUS>");
    refused_on_the_group_read(failed, "group_status_not_success").await;
}

/// bridge#717: a group collection with no STATUS answer names its own cause,
/// not Tally's failure answer.
#[tokio::test]
async fn a_group_collection_without_a_status_answer_is_refused_as_status_absent() {
    let silent = replaced_once(&groups(), "<STATUS>1</STATUS>", "<STATUS/>");
    refused_on_the_group_read(silent, "group_status_absent").await;
}

/// bridge#717: the group collection the queue re-reads after approval is
/// refused as `group_export_invalid` with the same data-free `cause` the read
/// before approval carries, not as a causeless queue failure. Nothing is sent
/// and no intent is written.
async fn refused_on_the_queued_group_read(queued_groups: String, cause: &str) {
    let mut plans = bank_before_approval(catalogue(), groups());
    let after = bank_after_approval(catalogue(), queued_groups, xml(created_one()));
    let expected = plans.len() + after.len() - 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_bank_batch(&server, payment());
    let before = journal(directory.path());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "group_export_invalid",
        "{response}"
    );
    assert_eq!(result["error"]["cause"], cause, "{response}");
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert_eq!(scripted.previews().len(), 1, "approval was asked once");
    assert_eq!(
        observed.len(),
        expected,
        "the post is never sent: {response}"
    );
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

#[tokio::test]
async fn a_queued_group_collection_of_another_company_is_refused_with_its_cause() {
    let groups = groups();
    let other = groups.replacen(
        ">61c6de69-1748-461c-ad3f-162cb949df9f</BRIDGECOMPANYGUID>",
        ">00000000-0000-4000-8000-000000000717</BRIDGECOMPANYGUID>",
        1,
    );
    assert_ne!(other, groups, "one row's company GUID changed");
    refused_on_the_queued_group_read(other, "group_response_company_guid_mismatch").await;
}

#[tokio::test]
async fn a_queued_group_collection_that_reports_failure_is_refused_with_its_cause() {
    let failed = replaced_once(&groups(), "<STATUS>1</STATUS>", "<STATUS>0</STATUS>");
    refused_on_the_queued_group_read(failed, "group_status_not_success").await;
}

#[tokio::test]
async fn a_queued_group_collection_without_a_status_answer_is_refused_as_status_absent() {
    let silent = replaced_once(&groups(), "<STATUS>1</STATUS>", "");
    refused_on_the_queued_group_read(silent, "group_status_absent").await;
}

/// Already changed since the build: refused before approval is asked, and no
/// request follows the classification reads.
#[tokio::test]
async fn a_classification_changed_since_the_build_is_refused_before_approval() {
    for (catalogue, groups) in [
        (catalogue_with_debtor_under_cash(), groups()),
        (catalogue(), groups_with_debtor_group_under_bank()),
    ] {
        let mut plans = bank_before_approval(catalogue, groups);
        // The Currency masters and the qualified mode probe after the group
        // read are never sent.
        plans.truncate(
            plans.len()
                - paired(single_currency()).len()
                - probe().len()
                - numbering_read(&[]).len(),
        );
        let expected = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (_, args) = saved_bank_batch(&server, payment());
        let scripted = ScriptedApproval::approving();
        let response = SCRIPTED_APPROVAL
            .scope(scripted.clone(), server.call_tool("post_import", args))
            .await;
        let observed = sent(simulator);
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"],
            "import_bank_classification_changed",
            "{response}"
        );
        assert!(scripted.previews().is_empty(), "approval must not be asked");
        assert_eq!(observed.len(), expected, "{response}");
        assert!(!String::from_utf8(journal(directory.path()))
            .unwrap()
            .contains("\"dispatch_intent\""));
    }
}

/// The desktop's post stays Journal-only: the same saved Payment the agent can
/// post is refused before any request.
#[tokio::test]
async fn the_desktop_scope_refuses_a_bank_voucher_before_any_request() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_bank_batch(&server, payment());
    let refused = server
        .post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly)
        .await
        .expect("a refusal is reported as the post's outcome");
    assert_eq!(
        refused.payload["result"]["error"]["code"], "import_post_requires_one_journal",
        "{}",
        refused.payload
    );
    assert!(sent(simulator).is_empty());
}

// bridge#574: the aim is confirmed on the snapshot sent last before the POST,
// and where the voucher went is read straight after it.

/// The approved Journal post, with `marks` in place of the snapshot sent last
/// before the POST. Returns the response, the requests observed, and the
/// number of requests up to and including that snapshot.
async fn post_with_marks_before(marks: String) -> (Value, usize, usize, Vec<u8>, Vec<u8>) {
    let mut plans = before_approval();
    let mut after = after_approval(xml(created_one()));
    let marks_at = after.len() - 2;
    after[marks_at] = xml(marks);
    let through_marks = plans.len() + marks_at + 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator).len();
    (
        response,
        observed,
        through_marks,
        before,
        journal(directory.path()),
    )
}

#[tokio::test]
async fn another_company_renamed_to_the_target_refuses_before_the_post() {
    // The residual #574 case: another loaded company now carries the target's
    // name, so a post named by SVCURRENTCOMPANY could land in it.
    let namesake =
        company_marks(10, 50, "WR2 Unicode Lab").replace("Synthetic Other Lab", "WR2 UNICODE LAB");
    let (response, observed, through_marks, before, after) = post_with_marks_before(namesake).await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "post_company_scope_changed",
        "{response}"
    );
    assert_eq!(
        observed, through_marks,
        "nothing after the snapshot: {response}"
    );
    assert_eq!(appended_kinds(&before, &after), ["verification_status"]);
}

#[tokio::test]
async fn the_target_renamed_since_admission_refuses_before_the_post() {
    let renamed = company_marks(10, 50, "WR2 Unicode Lab Renamed");
    let (response, observed, through_marks, before, after) = post_with_marks_before(renamed).await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "post_company_scope_changed",
        "{response}"
    );
    assert_eq!(observed, through_marks, "{response}");
    assert_eq!(appended_kinds(&before, &after), ["verification_status"]);
}

#[tokio::test]
async fn an_unreadable_snapshot_refuses_before_the_post() {
    // T2's live answer to an unmatched SVCURRENTCOMPANY.
    let refused = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA>\
                   <LINEERROR>Could not set 'SVCurrentCompany' to 'WR2 Unicode Lab'</LINEERROR>\
                   </DATA></BODY></ENVELOPE>"
        .to_string();
    let (response, observed, through_marks, before, after) = post_with_marks_before(refused).await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "post_company_scope_unconfirmed",
        "{response}"
    );
    assert_eq!(observed, through_marks, "{response}");
    assert_eq!(appended_kinds(&before, &after), ["verification_status"]);
}

/// After the POST, the snapshot says which companies' voucher marks moved,
/// and the result carries it even when the readback that follows fails.
async fn located_after(marks_after: String) -> Value {
    located_after_response(created_one(), marks_after).await
}

async fn located_after_response(post_response: String, marks_after: String) -> Value {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(post_response.clone())));
    plans.push(xml(marks_after));
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent(simulator);
    assert_eq!(
        dispatch_intent(directory.path())["record_type"],
        "dispatch_intent"
    );
    let created = parse_import_outcome(&post_response)
        .expect("the POST answer parses")
        .counters()
        .created;
    assert_eq!(
        journaled_outcome(directory.path()).map(|outcome| outcome.counters().created),
        Some(created),
        "the journaled outcome is the parsed POST answer"
    );
    response["structuredContent"]["result"]["post_location"].clone()
}

#[tokio::test]
async fn only_the_target_moving_is_reported_as_the_landing() {
    let located = located_after(company_marks(11, 50, "WR2 Unicode Lab")).await;
    assert_eq!(located["state"], "target_only", "{located}");
    // The captured answer reports one create, and the target's mark moved by one.
    assert_eq!(
        located["target_voucher_step"],
        json!({"before": 10, "after": 11, "step": 1, "reported_created": 1, "matches_created": true}),
        "{located}"
    );
}

/// A snapshot after the post whose target row omits its voucher mark says nothing about where
/// the post went: it is unavailable, with its cause, never a step to a mark of zero (#1945).
#[tokio::test]
async fn an_omitted_voucher_mark_after_the_post_is_an_unavailable_snapshot_not_zero() {
    let omitted =
        company_marks(11, 50, "WR2 Unicode Lab").replacen("<ALTVCHID>11</ALTVCHID>", "", 1);
    assert_ne!(omitted, company_marks(11, 50, "WR2 Unicode Lab"));
    let located = located_after(omitted).await;
    assert_eq!(
        located,
        json!({
            "state": "after_snapshot_unavailable",
            "after_read_failure": "marks_readback_voucher_mark_omitted",
        }),
        "{located}"
    );
}

/// A step larger than Tally's CREATED means the post altered or cancelled
/// vouchers itself, or another voucher in the target changed around it
/// (protocol reference §11c.5). It is reported in `post_location`.
#[tokio::test]
async fn a_target_step_beyond_the_create_is_reported() {
    let located = located_after(company_marks(12, 50, "WR2 Unicode Lab")).await;
    assert_eq!(located["state"], "target_only", "{located}");
    assert_eq!(located["target_voucher_step"]["step"], 2, "{located}");
    assert_eq!(
        located["target_voucher_step"]["matches_created"], false,
        "{located}"
    );
}

#[tokio::test]
async fn another_company_moving_instead_is_named_in_the_result() {
    let located = located_after(company_marks(10, 51, "WR2 Unicode Lab")).await;
    assert_eq!(located["state"], "suspected_other_company", "{located}");
    assert_eq!(
        located["other_companies_moved"][0]["name"],
        "Synthetic Other Lab"
    );
}

#[tokio::test]
async fn a_snapshot_lost_in_transport_refuses_as_unconfirmed_not_as_an_unknown_outcome() {
    // The read that aims the post fails before any body arrives: nothing was
    // sent, so the code must say so rather than "outcome unknown".
    let mut plans = before_approval();
    let mut after = after_approval(xml(created_one()));
    let marks_at = after.len() - 2;
    after[marks_at] = marks_before().with_delivery(Delivery::ResetBeforeBody);
    let through_marks = plans.len() + marks_at + 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "post_company_scope_unconfirmed",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed, through_marks, "{response}");
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

#[tokio::test]
async fn the_response_is_journaled_before_the_location_snapshot_is_answered() {
    // The snapshot after the POST is held for three seconds. While it is held
    // the journal already carries the dispatch response, so a slow or lost
    // location read cannot cost the record of the post.
    let mut plans = before_approval();
    let after = after_approval(xml(created_one()));
    let post_at = plans.len() + after.len() - 1;
    plans.extend(after);
    plans.push(
        xml(company_marks(11, 50, "WR2 Unicode Lab"))
            .with_delivery(Delivery::SlowHeaders(Duration::from_secs(3))),
    );
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let post = SCRIPTED_APPROVAL.scope(
        ScriptedApproval::approving(),
        server.call_tool("post_import", args),
    );
    let watch = async {
        let started = std::time::Instant::now();
        while simulator.received() <= post_at + 1 {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the location snapshot never arrived"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        appended_kinds(&before, &journal(directory.path()))
    };
    let (response, while_held) = tokio::join!(post, watch);
    assert!(
        while_held.iter().any(|kind| kind == "dispatch_response"),
        "{while_held:?} {response}"
    );
    let _ = sent(simulator);
    assert_journaled_clean_create(directory.path());
    assert_eq!(
        response["structuredContent"]["result"]["post_location"]["state"], "target_only",
        "{response}"
    );
}

#[tokio::test]
async fn another_company_moving_while_tally_created_nothing_is_not_blamed() {
    // Tally rejected the post while a colleague's voucher moved another
    // company's mark: that company must not be named as where this post went.
    // The rejection is a captured live response (CREATED 0, EXCEPTIONS 1, one
    // LINEERROR), the shape T7 measured for a post into a company lacking a
    // ledger.
    let rejected = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/live_education_w7_baddate_sanitized.xml"
    )
    .to_string();
    assert!(parse_import_outcome(&rejected).is_ok_and(|outcome| outcome.counters().created == 0));
    let located = located_after_response(rejected, company_marks(10, 51, "WR2 Unicode Lab")).await;
    assert_eq!(located["state"], "no_creation_reported", "{located}");
}

#[tokio::test]
async fn a_post_whose_response_cannot_be_journaled_still_reports_where_it_landed() {
    // The POST is sent and answered, but another process holds the admission
    // lock when the response is journaled, so that local write fails. The
    // location of a post that was sent must survive that failure.
    let held = xml(created_one()).with_delivery(Delivery::SlowHeaders(Duration::from_secs(2)));
    let mut plans = before_approval();
    let after = after_approval(held);
    let post_at = plans.len() + after.len() - 1;
    plans.extend(after);
    plans.push(xml(company_marks(11, 50, "WR2 Unicode Lab")));
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let other = server_at(simulator.address(), directory.path());
    let post = SCRIPTED_APPROVAL.scope(
        ScriptedApproval::approving(),
        server.call_tool("post_import", args),
    );
    let hold_lock = async {
        let started = std::time::Instant::now();
        // Wait until the POST has been received, so the intent's own use of
        // the lock is over, then hold the lock while the response is written.
        while simulator.received() <= post_at {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the POST never arrived"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let lock = other
            .lock_import_admission()
            .expect("lock is free while the POST is held");
        tokio::time::sleep(Duration::from_secs(4)).await;
        drop(lock);
    };
    let (response, ()) = tokio::join!(post, hold_lock);
    let _ = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_admission_busy",
        "the journal write must have failed: {response}"
    );
    assert_eq!(
        result["post_location"]["state"], "target_only",
        "{response}"
    );
    // Sent: the busy refusal's step to post the same batch again is never
    // offered after a send.
    assert_eq!(result["attempt_recorded"], json!(true), "{response}");
    assert!(result["error"].get("next_step").is_none(), "{response}");
}

/// The parsed `ENVELOPE/HEADER/TALLYREQUEST` of one request body, in either
/// encoding the gateway sends; `None` for a body with no such header.
fn tally_request_kind(body: &[u8]) -> Option<String> {
    let text = if body.contains(&0) {
        captured(body)
    } else {
        String::from_utf8(body.to_vec()).expect("a UTF-8 request body")
    };
    let mut reader = quick_xml::Reader::from_str(text.trim_start_matches('\u{feff}'));
    let mut path = Vec::<Vec<u8>>::new();
    loop {
        match reader.read_event().expect("the request is well-formed XML") {
            quick_xml::events::Event::Start(event) => {
                let name = event.name().as_ref().as_bytes().to_vec();
                if path == [b"ENVELOPE".to_vec(), b"HEADER".to_vec()] && name == b"TALLYREQUEST" {
                    return Some(reader.read_text(event.name()).unwrap().trim().to_string());
                }
                path.push(name);
            }
            quick_xml::events::Event::End(_) => {
                path.pop();
            }
            quick_xml::events::Event::Eof => return None,
            _ => {}
        }
    }
}

/// What a post did when something happened to its data folder at the moment
/// its queue was about to take the admission lock.
struct AtTheLock {
    response: Value,
    /// Requests that reached Tally's import endpoint, by parsed header.
    imports: usize,
    /// Dispatch intents the journal holds for the batch.
    intents: usize,
    /// The `record_type` of each record the post appended.
    appended: Vec<String>,
    /// Whether the post's approval lapsed unspent (a note of it was written).
    lapsed: bool,
}

/// A post whose queue reaches the admission lock just after `at_the_lock` ran
/// on a second server of the same data folder: it may hold the lock, as a read
/// tool or a writer would, until the post has answered, or change the folder
/// and hold nothing. The aim snapshot, the last queue read before the send, is
/// held back so `at_the_lock` runs before the queue's closure takes the lock.
async fn post_with_this_at_the_lock(
    at_the_lock: impl FnOnce(&Server, &std::path::Path) -> Option<std::fs::File>,
) -> AtTheLock {
    let mut plans = before_approval();
    let mut after = after_approval(xml(created_one()));
    let post_at = plans.len() + after.len() - 1;
    let aim_at = post_at - 1;
    let aim = after.len() - 2;
    after[aim] = marks_before().with_delivery(Delivery::SlowHeaders(Duration::from_secs(2)));
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let before = journal(directory.path());
    let other = server_at(simulator.address(), directory.path());
    let post = SCRIPTED_APPROVAL.scope(
        ScriptedApproval::approving(),
        server.call_tool("post_import", args),
    );
    let at_aim = async {
        let started = std::time::Instant::now();
        // The aim snapshot has been received and its answer is held back:
        // the queue is past every read and has not yet tried the lock.
        while simulator.received() <= aim_at {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the aim snapshot never arrived"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let lock = at_the_lock(&other, directory.path());
        tokio::time::sleep(Duration::from_secs(4)).await;
        drop(lock);
    };
    let (response, ()) = tokio::join!(post, at_aim);
    let imports = sent(simulator)
        .iter()
        .filter(|request| {
            tally_request_kind(&request.request_body)
                .is_some_and(|kind| kind.eq_ignore_ascii_case("Import Data"))
        })
        .count();
    let after = journal(directory.path());
    let intents = String::from_utf8(after.clone())
        .unwrap()
        .lines()
        .map(|record| serde_json::from_str::<Value>(record).unwrap())
        .filter(|record| {
            record["record_type"] == "dispatch_intent"
                && record["batch_id"] == line.batch_id.as_str()
        })
        .count();
    AtTheLock {
        response,
        imports,
        intents,
        appended: appended_kinds(&before, &after),
        lapsed: server.post_approvals.lapse_note(&line.batch_id).is_some(),
    }
}

/// Nothing was recorded or sent, and the answer names `code`, the lock's own.
fn assert_refused_at_the_lock(run: &AtTheLock, code: &str) {
    let response = &run.response;
    assert_eq!(
        run.imports, 0,
        "nothing reached the import endpoint: {response}"
    );
    assert_eq!(
        run.intents, 0,
        "no dispatch intent was recorded: {response}"
    );
    assert!(
        !run.appended.iter().any(|kind| kind == "dispatch_intent"),
        "{:?}",
        run.appended
    );
    assert!(run.lapsed, "the approval lapsed unspent: {response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], code,
        "{response}"
    );
}

/// A read tool holds the admission lock shared at the moment the queue's
/// closure tries it exclusively: the post is refused before its intent, so
/// nothing was recorded and nothing reached the import endpoint, and the answer
/// says so and that the same batch is posted again.
#[tokio::test]
async fn a_post_whose_admission_lock_is_held_shared_answers_what_the_journal_shows() {
    let run = post_with_this_at_the_lock(|other, _| {
        Some(
            other
                .lock_import_admission_shared()
                .expect("no one holds the lock while the aim is held back"),
        )
    })
    .await;
    assert_refused_at_the_lock(&run, "import_admission_busy");
    let result = &run.response["structuredContent"]["result"];
    assert_eq!(result["attempt_recorded"], json!(false), "{}", run.response);
    assert_eq!(
        result["error"]["next_step"], ADMISSION_BUSY_BEFORE_ATTEMPT_NEXT_STEP,
        "{}",
        run.response
    );
}

/// A writer holds it exclusively, through the post's answer: the refusal is
/// the same, but the journal cannot be read back for the answer either, so
/// whether an attempt was recorded is not stated and no step is offered.
#[tokio::test]
async fn a_post_whose_admission_lock_is_held_exclusively_answers_busy_without_a_step() {
    let run = post_with_this_at_the_lock(|other, _| {
        Some(
            other
                .lock_import_admission()
                .expect("no one holds the lock while the aim is held back"),
        )
    })
    .await;
    assert_refused_at_the_lock(&run, "import_admission_busy");
    let result = &run.response["structuredContent"]["result"];
    assert_eq!(result["attempt_recorded"], Value::Null, "{}", run.response);
    assert!(
        result["error"].get("next_step").is_none(),
        "{}",
        run.response
    );
}

/// A publication left unsettled when the lock is taken refuses it with that
/// publication's own code, before anything is recorded.
#[tokio::test]
async fn a_publication_unsettled_at_the_lock_is_refused_by_its_own_code() {
    let run = post_with_this_at_the_lock(|_, directory| {
        let marker = directory.join("imports").join(".proof-publication");
        fs::create_dir(&marker).unwrap();
        fs::write(marker.join("update.json"), b"{}").unwrap();
        None
    })
    .await;
    assert_refused_at_the_lock(&run, "proof_publication_recovery_required");
    // The marker still stands when the answer reads the journal back, so that
    // read is refused too: no attempt is stated and no step is offered.
    let result = &run.response["structuredContent"]["result"];
    assert_eq!(result["attempt_recorded"], Value::Null, "{}", run.response);
    assert!(
        result["error"].get("next_step").is_none(),
        "{}",
        run.response
    );
}

/// A lock file that cannot be opened refuses the lock as unavailable, before
/// anything is recorded.
#[tokio::test]
async fn a_lock_file_that_cannot_be_opened_at_the_lock_is_refused_as_unavailable() {
    let run = post_with_this_at_the_lock(|_, directory| {
        let lock = directory.join("agent-import-admission.lock");
        fs::remove_file(&lock).unwrap();
        fs::create_dir(&lock).unwrap();
        None
    })
    .await;
    assert_refused_at_the_lock(&run, "import_admission_lock_unavailable");
    // The lock file still cannot be opened when the answer reads the journal
    // back, so no attempt is stated and no step is offered.
    let result = &run.response["structuredContent"]["result"];
    assert_eq!(result["attempt_recorded"], Value::Null, "{}", run.response);
    assert!(
        result["error"].get("next_step").is_none(),
        "{}",
        run.response
    );
}

/// The intent's append itself keeps the catch-all (#711): the journal is made
/// read-only once the queue is past every read, so the reads under the lock
/// pass and the append, after the approval is spent, fails. A failed append may
/// have written part of the record, so the answer never says nothing was sent.
#[cfg(unix)]
#[tokio::test]
async fn an_intent_append_that_fails_keeps_the_unknown_outcome() {
    use std::os::unix::fs::PermissionsExt;
    let run = post_with_this_at_the_lock(|_, directory| {
        fs::set_permissions(
            directory.join("agent-import-ledger.jsonl"),
            fs::Permissions::from_mode(0o400),
        )
        .unwrap();
        None
    })
    .await;
    let response = &run.response;
    assert_eq!(run.imports, 0, "{response}");
    assert_eq!(run.intents, 0, "{response}");
    // The absence check's record before the approval, and nothing after it.
    assert_eq!(run.appended, ["verification_status"], "{response}");
    // Spent at the lock, so the failure came after every check: at the append.
    assert!(!run.lapsed, "the approval was spent: {response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_dispatch_outcome_unknown",
        "{response}"
    );
}

/// The same run with nothing done at the lock posts once: the counts above see
/// an import and an intent when there is one.
#[tokio::test]
async fn the_held_admission_harness_counts_a_post_that_was_sent() {
    let run = post_with_this_at_the_lock(|_, _| None).await;
    assert_eq!(run.imports, 1, "{}", run.response);
    assert_eq!(run.intents, 1, "{}", run.response);
    assert!(!run.lapsed, "{}", run.response);
    assert_eq!(
        run.response["structuredContent"]["result"]["attempt_recorded"],
        json!(true),
        "{}",
        run.response
    );
}

/// The simulated POST answer every test above posts against must be one Tally
/// actually sends, and must parse as exactly one clean create. When it did not
/// parse, every test here ran the post with no parsed outcome, so none of them
/// exercised the clean-success path.
#[test]
fn the_simulated_post_answer_parses_as_one_clean_create() {
    let outcome = parse_import_outcome(&created_one()).expect("the POST answer parses");
    assert_eq!(outcome.counters().created, 1);
    assert!(import_outcome_is_clean(Some(&outcome), 1));
}

/// A Journal Bridge posted live (bridge#582's lab qualification), as its
/// export was captured: `native-namespaced-journal`. The batch below is the
/// one that produced it, so a readback serving this capture is the post's own
/// voucher, attributed by its `[BRIDGE:…]` marker.
fn captured_posted_journal() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-namespaced-journal.utf16le.xml"
    ))
}

fn saved_captured_batch(server: &Server) -> Value {
    let line = saved_captured_line(server);
    json!({"company_guid":GUID,"batch_id":line.batch_id})
}

fn saved_captured_line(server: &Server) -> ImportLedgerLine {
    saved_captured_line_edited(server, |_| {})
}

/// The captured batch saved under `batch_id`, its one voucher's transaction id
/// `txn_id`: the same voucher content, another row.
fn saved_line_as(server: &Server, batch_id: &str, txn_id: &str) -> ImportLedgerLine {
    saved_captured_line_edited(server, |line| {
        line.batch_id = batch_id.to_string();
        line.txn_ids = vec![txn_id.to_string()];
        line.vouchers[0].bridge_txn_id = txn_id.to_string();
    })
}

/// The captured batch, with `edit` applied before it is rendered and saved.
fn saved_captured_line_edited(
    server: &Server,
    edit: impl FnOnce(&mut ImportLedgerLine),
) -> ImportLedgerLine {
    let origin = super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let mut line: ImportLedgerLine = serde_json::from_value(json!({
        "batch_id":"bridge-6c79872c-aab6-4be5-a181-18182c8148be", "identity_scheme":"batch_v1",
        "company_guid":GUID,
        "endpoint_origin":origin,
        "company":{"name":"WR2 Unicode Lab","guid":GUID,"company_number":"100004","books_from":"20260401"},
        "txn_ids":["BRIDGE_MCP_LIVE_20260906_A1"],"date_from":"20260907","date_to":"20260907",
        "sha256":"", "built_at":"2026-09-06T21:40:26.641Z", "status":"built", "on_account_approved":[],
        "pre_import_mark":{"kind":"company_high_water","value":8,"master_value":7},
        "vouchers":[{"bridge_txn_id":"BRIDGE_MCP_LIVE_20260906_A1","date":"20260907",
            "voucher_type":"Journal","narration":"Bridge MCP batch namespace qualification",
            "reference":null,"voucher_number":null,
            "entries":[{"ledger":"Bridge Nested Debtor WR4","amount":"12.61","side":"Dr"},
                {"ledger":"Cash","amount":"12.61","side":"Cr"}]}]
    }))
    .unwrap();
    edit(&mut line);
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    bind_to_captured_catalogue(&mut line);
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    line
}

/// The whole native post, end to end: absent before, one clean create, the
/// location snapshot, then the readback binds the untagged voucher the post
/// created and finds it, `posted_verified`.
#[tokio::test]
async fn a_native_post_reads_back_as_posted_verified() {
    native_post_read_back(11, 1, true).await;
}

/// The same post with the target's mark stepping by two for its one create:
/// the location reports the step, which refuses the post's binding for good,
/// so the post is never verified.
#[tokio::test]
async fn a_mark_step_other_than_the_create_is_reported_and_never_verified() {
    native_post_read_back(12, 2, false).await;
}

async fn native_post_read_back(mark_after: u64, step: u64, matches_created: bool) {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(company_marks(mark_after, 50, "WR2 Unicode Lab")));
    // The readback: the same verification read the pre-post check made, now
    // serving the voucher the post created, untagged.
    plans.extend(span_readback(untagged_posted_journal(), mark_after));
    plans.extend(probe());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(response["isError"], json!(!matches_created), "{response}");
    if matches_created {
        assert_eq!(result["dispatch"]["state"], "posted_verified", "{response}");
        assert_eq!(result["counts"]["posted_verified"], 1, "{response}");
        assert_eq!(result["post_span_binding"]["state"], "bound", "{response}");
        assert!(result.get("error").is_none(), "{response}");
        assert_batch_counts(&response, 1, 1, &[]);
        assert_eq!(
            batch_headline(&response)["lead"],
            "The voucher of this batch is confirmed in Tally.",
            "{response}"
        );
    } else {
        assert_eq!(
            result["error"]["code"], "import_reconciliation_required",
            "{response}"
        );
        assert_eq!(result["counts"]["posted_verified"], 0, "{response}");
        assert_eq!(
            result["post_span_binding"]["code"], "span_step_not_created",
            "{response}"
        );
    }
    assert_eq!(
        result["post_location"]["state"], "target_only",
        "{response}"
    );
    assert_eq!(
        result["post_location"]["target_voucher_step"]["step"], step,
        "{response}"
    );
    assert_eq!(
        result["post_location"]["target_voucher_step"]["matches_created"], matches_created,
        "{response}"
    );
    assert_journaled_clean_create(directory.path());
}

/// #985: the readback after a sent post is admitted against the census that
/// sized it, so a book that changed between the count and the read refuses the
/// readback. The post was sent and stays sent: the refusal names its cause and
/// sends the caller to verify_import with this batch, never to post again, and
/// carries none of the read-only "call the same tool again" remediation.
#[tokio::test]
async fn a_readback_refused_by_its_census_after_a_post_sends_the_caller_to_verify_import() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(company_marks(11, 50, "WR2 Unicode Lab")));
    // The readback on a book whose voucher mark needs a census: the census
    // counts the posted voucher, and the read that follows returns none.
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(
        marks().replace("<ALTVCHID>10</ALTVCHID>", "<ALTVCHID>1000</ALTVCHID>"),
    ));
    plans.extend(paired(captured_posted_journal()));
    plans.extend(paired(empty_collection()));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "voucher_window_part_not_admitted",
        "{response}"
    );
    assert_eq!(
        result["error"]["cause"], "part_census_mismatch",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(
        result["error"]["message"],
        "The saved batch requires reconciliation. Use verify_import with this original batch; never rebuild it to retry."
    );
    assert!(result["error"].get("remediation").is_none(), "{response}");
    // Nor a next step: one is given only when nothing was sent (#1573).
    assert!(result["error"].get("next_step").is_none(), "{response}");
    assert_ne!(result["dispatch"]["state"], "posted_verified", "{response}");
    assert_journaled_clean_create(directory.path());
}

/// #1573: a post refused before anything was sent carries the next step every
/// other tool gives for its refusal. Here the window read before the approval
/// is refused by its census, so the step is the census's, which may say to call
/// again: nothing was sent, and the person is asked to approve again.
/// Under the response budget `cause` needs, the step is left out with it.
#[tokio::test]
async fn a_post_refused_before_anything_was_sent_carries_its_next_step() {
    let step = json!(crate::agent::refusal_remediation("part_census_mismatch").unwrap());
    for (max_bytes, expected) in [
        (200_000, Some(step)),
        (crate::agent::REMEDIATION_MIN_RESPONSE_BUDGET - 1, None),
    ] {
        let mut plans = Vec::new();
        plans.extend(probe());
        plans.extend(verified_company());
        plans.extend(paired(
            marks().replace("<ALTVCHID>10</ALTVCHID>", "<ALTVCHID>1000</ALTVCHID>"),
        ));
        plans.extend(paired(captured_posted_journal()));
        plans.extend(paired(empty_collection()));
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut server = server_at(simulator.address(), directory.path());
        let args = saved_captured_batch(&server);
        server.settings.max_bytes = max_bytes;
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let _ = sent(simulator);
        let result = &response["structuredContent"]["result"];
        assert_eq!(result["attempt_recorded"], json!(false), "{response}");
        assert_eq!(
            result["error"]["code"], "voucher_window_part_not_admitted",
            "{response}"
        );
        assert_eq!(
            result["error"].get("next_step").cloned(),
            expected,
            "{max_bytes}: {response}"
        );
    }
}

// bridge#551: a post goes only into a book with exactly one Currency master,
// checked before approval and again inside the queue.

/// The refusal both surfaces report for the captured two-master book: the
/// plain reason, naming both masters, with no attempt recorded.
fn assert_refused_as_multi_currency(result: &Value) {
    assert_eq!(
        result["error"]["code"], "import_multi_currency_unsupported",
        "{result}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{result}");
    let message = result["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("This company has more than one currency defined ("),
        "{message}"
    );
    assert!(
        message.contains("Bridge does not post into multi-currency books yet"),
        "{message}"
    );
    let names =
        bridge_tally_protocol::native_outstandings::parse_company_currency(&two_currencies())
            .unwrap()
            .names;
    assert_eq!(names.len(), 2);
    for name in &names {
        assert!(message.contains(name.as_str()), "{name} in {message}");
    }
}

#[tokio::test]
async fn a_book_with_two_currency_masters_is_refused_before_approval_on_both_surfaces() {
    for desktop in [false, true] {
        let mut plans = before_approval_with_currencies(two_currencies());
        // The qualified mode probe after the Currency read is never sent.
        plans.truncate(plans.len() - probe().len() - numbering_read(&[]).len());
        let expected = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (line, args) = saved_batch(&server);
        let scripted = ScriptedApproval::approving();
        let result = if desktop {
            let outcome = SCRIPTED_APPROVAL
                .scope(
                    scripted.clone(),
                    server.post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly),
                )
                .await
                .expect("a refusal is reported as the post's outcome");
            // What the desktop's webview receives.
            super::super::desktop_journal::DesktopJournalOperation::from_outcome(outcome).result
                ["result"]
                .clone()
        } else {
            let response = SCRIPTED_APPROVAL
                .scope(scripted.clone(), server.call_tool("post_import", args))
                .await;
            let result = response["structuredContent"]["result"].clone();
            assert_eq!(
                result["error"]["currencies_seen"].as_array().map(Vec::len),
                Some(2),
                "{response}"
            );
            result
        };
        let observed = sent(simulator);
        assert_refused_as_multi_currency(&result);
        assert!(scripted.previews().is_empty(), "approval must not be asked");
        assert_eq!(observed.len(), expected, "{result}");
        assert!(!String::from_utf8(journal(directory.path()))
            .unwrap()
            .contains("\"dispatch_intent\""));
    }
}

/// A master added while approval waits: the queue's own Currency read refuses,
/// after the aim snapshot and before the intent, so the POST is never sent.
#[tokio::test]
async fn a_currency_master_added_after_approval_is_refused_in_the_queue() {
    let mut plans = before_approval();
    let mut after = after_approval_with_currencies(two_currencies(), xml(created_one()));
    after.pop();
    let expected = plans.len() + after.len();
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    assert_refused_as_multi_currency(&response["structuredContent"]["result"]);
    assert_eq!(scripted.previews().len(), 1, "approval was asked once");
    assert_eq!(
        observed.len(),
        expected,
        "the POST is never sent: {response}"
    );
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

/// A Payment is held to the same gate as a Journal: refused before approval on
/// a two-master book, and in the queue when the master arrives after approval.
#[tokio::test]
async fn a_payment_into_a_book_with_two_currency_masters_is_refused_before_and_after_approval() {
    for in_queue in [false, true] {
        let plans = if in_queue {
            let mut plans = bank_before_approval(catalogue(), groups());
            let mut after = bank_after_approval_with_currencies(
                catalogue(),
                groups(),
                two_currencies(),
                xml(created_one()),
            );
            after.pop();
            plans.extend(after);
            plans
        } else {
            let mut plans =
                bank_before_approval_with_currencies(catalogue(), groups(), two_currencies());
            plans.truncate(plans.len() - probe().len() - numbering_read(&[]).len());
            plans
        };
        let expected = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (_, args) = saved_bank_batch(&server, payment());
        let scripted = ScriptedApproval::approving();
        let response = SCRIPTED_APPROVAL
            .scope(scripted.clone(), server.call_tool("post_import", args))
            .await;
        let observed = sent(simulator);
        assert_refused_as_multi_currency(&response["structuredContent"]["result"]);
        assert_eq!(
            scripted.previews().len(),
            usize::from(in_queue),
            "{response}"
        );
        assert_eq!(observed.len(), expected, "{response}");
        assert!(!String::from_utf8(journal(directory.path()))
            .unwrap()
            .contains("\"dispatch_intent\""));
    }
}

/// Currency masters the queue cannot name a base from (none, here: an explicit
/// edit of the one-master capture) refuse with their own code, and nothing is
/// posted.
#[tokio::test]
async fn currency_masters_without_a_base_are_refused_in_the_queue_with_their_own_code() {
    let single = single_currency();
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
    let mut plans = before_approval();
    let mut after = after_approval_with_currencies(no_master, xml(created_one()));
    after.pop();
    let expected = plans.len() + after.len();
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_base_currency_undetermined",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert!(
        result["error"].get("currencies_seen").is_none(),
        "{response}"
    );
    assert_eq!(
        observed.len(),
        expected,
        "the POST is never sent: {response}"
    );
}

// bridge#239: a master changed after the queue's catalogue re-read is refused
// before the POST, from the target's ALTMSTID in the aim snapshot compared
// with the one read as the binding reads began.

/// The approved Journal, with the queue's binding-time snapshot answered by
/// `at_binding` and its aim snapshot by `at_aim`. Returns the response, the
/// requests observed, and the number up to and including the aim snapshot.
async fn post_with_master_marks(at_binding: String, at_aim: String) -> (Value, usize, usize) {
    let mut plans = before_approval();
    let mut after = after_approval(xml(created_one()));
    // The binding snapshot follows the opening mode probe and company read.
    let binding_at = probe().len() + 1;
    after[binding_at] = xml(at_binding);
    let aim_at = after.len() - 2;
    after[aim_at] = xml(at_aim);
    let through_aim = plans.len() + aim_at + 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator).len();
    (response, observed, through_aim)
}

fn marks_with_target_masters(masters: u64) -> String {
    replaced_once(
        &company_marks(10, 50, "WR2 Unicode Lab"),
        "<ALTMSTID>7</ALTMSTID>",
        &format!("<ALTMSTID>{masters}</ALTMSTID>"),
    )
}

#[tokio::test]
async fn a_master_changed_after_the_catalogue_re_read_is_refused_before_the_post() {
    let (response, observed, through_aim) =
        post_with_master_marks(marks_with_target_masters(7), marks_with_target_masters(8)).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["error"]["code"], "post_masters_moved", "{response}");
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed, through_aim, "the POST is never sent: {response}");
}

/// The control: another company's masters moving is not the target's, so the
/// post goes ahead.
#[tokio::test]
async fn another_companys_master_change_does_not_refuse_the_post() {
    let at_aim = replaced_once(
        &company_marks(10, 50, "WR2 Unicode Lab"),
        "<ALTMSTID>3</ALTMSTID>",
        "<ALTMSTID>4</ALTMSTID>",
    );
    let (response, observed, through_aim) =
        post_with_master_marks(marks_with_target_masters(7), at_aim).await;
    assert!(observed > through_aim, "the POST is sent: {response}");
}

/// A binding-time snapshot without the target cannot be compared, so the post
/// is refused as unconfirmed.
#[tokio::test]
async fn a_binding_snapshot_without_the_target_is_refused_as_unconfirmed() {
    let (response, observed, through_aim) = post_with_master_marks(
        company_marks(10, 50, "Synthetic Renamed Lab"),
        marks_with_target_masters(7),
    )
    .await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "post_masters_unconfirmed",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed, through_aim, "{response}");
}

/// During the approval wait, a ledger renamed and a new one created under its
/// old name is caught by identity: the queue's catalogue holds the approved
/// name with a different GUID, and the post is refused before the intent.
#[tokio::test]
async fn a_new_ledger_under_an_approved_name_during_approval_is_refused_by_identity() {
    let replaced = replaced_once(
        &catalogue(),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
    );
    let mut plans = before_approval();
    let mut after = after_approval(xml(created_one()));
    // The queue's catalogue: its first report and its replay.
    let catalogue_at = probe().len() + 2;
    after[catalogue_at + 1] = xml(replaced.clone());
    after[catalogue_at + 3] = xml(replaced);
    // The binding is compared once every queue read is in, after the aim
    // snapshot; only the POST is never sent.
    after.pop();
    let expected = plans.len() + after.len();
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_masters_changed",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed.len(), expected, "{response}");
}

/// #1234: the queue re-reads the catalogue after approval, inside
/// its identity brackets, and its rows carry the flag. A ledger switched to
/// bill-wise while the approval waits, with no approval recorded for it, is
/// refused before the intent and the POST under its own code.
#[tokio::test]
async fn a_named_ledger_switched_to_bill_wise_during_approval_is_refused_in_the_queue() {
    let switched =
        crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue(), &["WR2 Sales"]);
    let mut plans = before_approval();
    let mut after = after_approval(xml(created_one()));
    // The queue's catalogue: its first report and its replay.
    let catalogue_at = probe().len() + 2;
    after[catalogue_at + 1] = xml(switched.clone());
    after[catalogue_at + 3] = xml(switched);
    // The recheck runs once every queue read is in; only the POST is never sent.
    after.pop();
    let expected = plans.len() + after.len();
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_bill_wise_changed",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed.len(), expected, "{response}");
}

/// #1234: the approval the build recorded is what lets a bill-wise ledger
/// through. The same ledger, bill-wise at the post and again in the queue, is
/// posted when the saved batch records its approval, and the POST is the
/// request the intent recorded; with no approval recorded it is the refusal
/// above. A post that read the approved list as empty would fail here.
#[tokio::test]
async fn a_ledger_that_is_bill_wise_and_was_approved_at_the_build_still_posts() {
    let bill_wise =
        crate::agent::agent_import::tests::with_bill_wise_flags(&catalogue(), &["WR2 Sales"]);
    let mut plans = before_approval();
    for plan in &mut plans {
        let body = plan.fixture.body().into_owned();
        if body.contains("<LEDGER NAME=\"") && body.contains("<ISBILLWISEON") {
            plan.fixture = Fixture::SyntheticXml(
                crate::agent::agent_import::tests::with_bill_wise_flags(&body, &["WR2 Sales"]),
            );
        }
    }
    let mut after = after_approval(xml(created_one()));
    let catalogue_at = probe().len() + 2;
    after[catalogue_at + 1] = xml(bill_wise.clone());
    after[catalogue_at + 3] = xml(bill_wise);
    let post_at = plans.len() + after.len() - 1;
    plans.extend(after);
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (mut line, args) = saved_batch(&server);
    line.on_account_approved = Some(vec![super::super::bill_wise::OnAccountApproved {
        ledger: "WR2 Sales".into(),
        party_digest: "0".repeat(64),
    }]);
    server.append_import_ledger(&line).unwrap();
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    assert_eq!(observed.len(), post_at + 1, "{response}");
    let intent = dispatch_intent(directory.path());
    assert_eq!(
        observed[post_at].request_body_sha256,
        intent["native_request_sha256"].as_str().unwrap()
    );
}

/// bridge#634, #641: the queue's catalogue re-read at post time holds a
/// repeated ledger. The admission recheck refuses before the intent and the
/// POST under its own code, not the catch-all that says the outcome is
/// unknown, nor #656's `post_queue_read_failed` (the named refusal wins), and
/// carries the catalogue's typed cause. Below the response budget the cause
/// is left out, as on the generic refusal, and the fields a caller acts on
/// survive. The name is never in the response.
#[tokio::test]
async fn a_post_time_catalogue_refusal_names_its_cause_and_no_ledger() {
    let repeated = crate::tally::standard_ledger_catalog::tests::catalogue_with_extra_ledgers(
        &catalogue(),
        [
            ("Twice Named".to_string(), "c0000001".to_string()),
            ("Twice Named".to_string(), "c0000002".to_string()),
        ],
    );
    for (max_bytes, cause) in [
        (200_000, json!("ledger_catalogue_duplicate_identity")),
        (
            crate::agent::REMEDIATION_MIN_RESPONSE_BUDGET - 1,
            Value::Null,
        ),
    ] {
        let mut plans = before_approval();
        let mut after = after_approval(xml(created_one()));
        let catalogue_at = probe().len() + 2;
        after[catalogue_at + 1] = xml(repeated.clone());
        after[catalogue_at + 3] = xml(repeated.clone());
        after.pop();
        let expected = plans.len() + after.len();
        plans.extend(after);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let mut server = server_at(simulator.address(), directory.path());
        server.settings.max_bytes = max_bytes;
        let (_, args) = saved_batch(&server);
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let observed = sent(simulator);
        let result = &response["structuredContent"]["result"];
        assert_eq!(result["error"]["cause"], cause, "{response}");
        assert_eq!(
            result["error"]["code"], "post_catalogue_unreadable",
            "{response}"
        );
        assert_eq!(result["attempt_recorded"], json!(false), "{response}");
        assert_eq!(
            observed.len(),
            expected,
            "the POST is never sent: {response}"
        );
        assert!(!response.to_string().contains("Twice"), "{response}");
    }
}

/// The binding-time snapshot lost in transport, or answered with T2's live
/// refusal: the masters cannot be compared, so the post is refused as
/// `post_masters_unconfirmed`, never as an unknown outcome. A lost read stops
/// the queue at once; an unreadable one is refused once the queue's reads are
/// in, after the aim snapshot. Neither sends the POST or records an intent.
#[tokio::test]
async fn an_unreadable_binding_snapshot_refuses_as_unconfirmed() {
    let refused = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA>\
                   <LINEERROR>Could not set 'SVCurrentCompany' to 'WR2 Unicode Lab'</LINEERROR>\
                   </DATA></BODY></ENVELOPE>"
        .to_string();
    let binding_at = probe().len() + 1;
    for lost in [true, false] {
        let mut plans = before_approval();
        let mut after = after_approval(xml(created_one()));
        after[binding_at] = if lost {
            marks_at_binding().with_delivery(Delivery::ResetBeforeBody)
        } else {
            xml(refused.clone())
        };
        let expected = plans.len()
            + if lost {
                binding_at + 1
            } else {
                after.len() - 1
            };
        plans.extend(after);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (_, args) = saved_batch(&server);
        let before = journal(directory.path());
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let observed = sent(simulator).len();
        let result = &response["structuredContent"]["result"];
        assert_eq!(
            result["error"]["code"], "post_masters_unconfirmed",
            "{response}"
        );
        assert_eq!(result["attempt_recorded"], json!(false), "{response}");
        assert_eq!(observed, expected, "{response}");
        assert_eq!(
            appended_kinds(&before, &journal(directory.path())),
            ["verification_status"]
        );
    }
}

/// #656: a queue read that fails before the intent is refused under its own
/// code, not the catch-all that says the outcome is unknown. The queue's
/// catalogue legs are lost in transport (the queue stops at once), or disagree
/// (a pair drift); either way no intent is journaled, no POST is sent, and the
/// cause names the failure.
#[tokio::test]
async fn a_queue_read_failing_before_the_intent_is_refused_as_such() {
    let catalogue_at = probe().len() + 2;
    let drifted = replaced_once(
        &catalogue(),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
    );
    for (lost, cause) in [
        (true, "response_truncated"),
        (false, "native_report_pair_changed"),
    ] {
        let mut plans = before_approval();
        let mut after = after_approval(xml(created_one()));
        let expected = if lost {
            after[catalogue_at + 1] = xml(catalogue()).with_delivery(Delivery::ResetBeforeBody);
            plans.len() + catalogue_at + 2
        } else {
            after[catalogue_at + 3] = xml(drifted.clone());
            // Each leg of the paired read is followed by a health check, and
            // the legs are compared only after the second one.
            plans.len() + catalogue_at + 5
        };
        plans.extend(after);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (_, args) = saved_batch(&server);
        let before = journal(directory.path());
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let observed = sent(simulator).len();
        let error = &response["structuredContent"]["result"]["error"];
        assert_eq!(error["code"], "post_queue_read_failed", "{response}");
        assert_eq!(error["cause"], cause, "{response}");
        assert_eq!(
            response["structuredContent"]["result"]["attempt_recorded"],
            json!(false),
            "{response}"
        );
        assert_eq!(observed, expected, "{response}");
        assert_eq!(
            appended_kinds(&before, &journal(directory.path())),
            ["verification_status"]
        );
    }
}

/// #656, the other direction: the pre-intent code must never reach a post
/// whose bytes were sent. The POST's response is lost in transport, after the
/// intent was journaled, so the outcome is unknown and the attempt recorded.
#[tokio::test]
async fn a_post_lost_after_the_intent_is_still_an_unknown_outcome() {
    let mut plans = before_approval();
    plans.extend(after_approval(
        xml(created_one()).with_delivery(Delivery::ResetBeforeBody),
    ));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_dispatch_outcome_unknown",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(true), "{response}");
}

// bridge#239: the ledgers a batch names must still carry the GUIDs its build
// bound them to; a name alone cannot tell a ledger renamed and replaced.

/// A saved Journal refused before approval by its build-time binding, on the
/// MCP tool or on the desktop's post. A changed GUID is found on the post's
/// catalogue read, the last one sent; a record without identities is refused
/// before any request. No intent is recorded either way.
async fn refused_by_build_binding(
    identities: Option<Vec<BoundLedger>>,
    desktop: bool,
) -> (Value, usize, usize, bool) {
    refused_by_build_binding_under(identities, desktop, crate::agent::Redaction::None).await
}

async fn refused_by_build_binding_under(
    identities: Option<Vec<BoundLedger>>,
    desktop: bool,
    redaction: crate::agent::Redaction,
) -> (Value, usize, usize, bool) {
    let mut plans = before_approval();
    let expected = if identities.is_some() {
        // The Currency read and mode probe after the catalogue are never sent.
        plans.truncate(
            plans.len()
                - paired(single_currency()).len()
                - probe().len()
                - numbering_read(&[]).len(),
        );
        plans.len()
    } else {
        plans.clear();
        0
    };
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_redacting(simulator.address(), directory.path(), redaction);
    let (mut line, args) = saved_batch(&server);
    line.binding = LedgerBinding::bound(identities);
    server.append_import_ledger(&line).unwrap();
    let scripted = ScriptedApproval::approving();
    let result = if desktop {
        let outcome = SCRIPTED_APPROVAL
            .scope(
                scripted.clone(),
                server.post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly),
            )
            .await
            .expect("a refusal is reported as the post's outcome");
        // What the desktop's webview receives.
        super::super::desktop_journal::DesktopJournalOperation::from_outcome(outcome).result
            ["result"]
            .clone()
    } else {
        SCRIPTED_APPROVAL
            .scope(scripted.clone(), server.call_tool("post_import", args))
            .await["structuredContent"]["result"]
            .clone()
    };
    let observed = sent(simulator).len();
    let intent = String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\"");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    (result, observed, expected, intent)
}

#[tokio::test]
async fn a_ledger_replaced_under_its_name_since_the_build_is_refused_before_approval() {
    for desktop in [false, true] {
        let identities = vec![
            BoundLedger {
                name: "Cash".into(),
                guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000ff".into(),
            },
            BoundLedger {
                name: "WR2 Sales".into(),
                guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000d0".into(),
            },
        ];
        let (result, observed, expected, intent) =
            refused_by_build_binding(Some(identities), desktop).await;
        assert_eq!(
            result["error"]["code"], "import_masters_changed_since_build",
            "{result}"
        );
        assert_eq!(result["attempt_recorded"], json!(false), "{result}");
        if !desktop {
            assert_eq!(
                result["error"]["ledgers_changed"],
                json!(["Cash"]),
                "{result}"
            );
        }
        // The desktop names the ledger; the MCP message leaves it to the list.
        assert_eq!(
            result["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Cash"),
            desktop,
            "{result}"
        );
        assert_eq!(observed, expected, "{result}");
        assert!(!intent);
    }
}

/// The changed ledgers go out in the order the batch names them and never by
/// name, with or without masking. The saved Journal names `WR2 Sales` before
/// `Cash`.
#[tokio::test]
async fn the_changed_ledgers_of_a_refused_post_are_listed_in_the_order_the_batch_names_them() {
    for redaction in [
        crate::agent::Redaction::None,
        crate::agent::Redaction::MaskParties,
    ] {
        let replaced = |name: &str| BoundLedger {
            name: name.into(),
            guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000ff".into(),
        };
        let (result, ..) = refused_by_build_binding_under(
            Some(vec![replaced("Cash"), replaced("WR2 Sales")]),
            false,
            redaction,
        )
        .await;
        let sent = |name: &str| match redaction {
            crate::agent::Redaction::MaskParties => crate::agent::mask(name),
            _ => name.to_string(),
        };
        assert_eq!(
            result["error"]["code"], "import_masters_changed_since_build",
            "{result}"
        );
        assert_eq!(
            result["error"]["ledgers_changed"],
            json!([sent("WR2 Sales"), sent("Cash")]),
            "{result}"
        );
        assert_eq!(result["error"]["ledgers_changed_total"], 2, "{result}");
    }
}

/// #1234: when a ledger was replaced under its old name AND a named ledger is
/// bill-wise now, the post reports the replacement (which names the ledger and
/// says to confirm the intended one), not the flag, so a rebuild is not
/// advised before the person knows the name now means another ledger.
#[tokio::test]
async fn a_replaced_ledger_is_reported_before_a_flag_that_changed() {
    let mut plans = before_approval();
    for plan in &mut plans {
        let body = plan.fixture.body().into_owned();
        if body.contains("<LEDGER NAME=\"") && body.contains("<ISBILLWISEON") {
            plan.fixture = Fixture::SyntheticXml(
                crate::agent::agent_import::tests::with_bill_wise_flags(&body, &["WR2 Sales"]),
            );
        }
    }
    plans.truncate(
        plans.len() - paired(single_currency()).len() - probe().len() - numbering_read(&[]).len(),
    );
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (mut line, args) = saved_batch(&server);
    line.binding = LedgerBinding::bound(Some(vec![
        BoundLedger {
            name: "Cash".into(),
            guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000ff".into(),
        },
        BoundLedger {
            name: "WR2 Sales".into(),
            guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000d0".into(),
        },
    ]));
    server.append_import_ledger(&line).unwrap();
    let result = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await["structuredContent"]["result"]
        .clone();
    assert_eq!(
        result["error"]["code"], "import_masters_changed_since_build",
        "{result}"
    );
    assert_eq!(sent(simulator).len(), expected, "{result}");
}

/// #1234: the post's own catalogue read, made before approval,
/// carries each ledger's flag. A saved batch whose named ledger reads
/// bill-wise now, with no approval recorded for it, is refused before any
/// approval is asked and before a dispatch intent, on both surfaces.
#[tokio::test]
async fn a_named_ledger_that_became_bill_wise_since_the_build_is_refused_before_approval() {
    for desktop in [false, true] {
        let mut plans = before_approval();
        for plan in &mut plans {
            let body = plan.fixture.body().into_owned();
            if body.contains("<LEDGER NAME=\"") && body.contains("<ISBILLWISEON") {
                plan.fixture = Fixture::SyntheticXml(
                    crate::agent::agent_import::tests::with_bill_wise_flags(&body, &["WR2 Sales"]),
                );
            }
        }
        // The Currency read and mode probe after the catalogue are never sent.
        plans.truncate(
            plans.len()
                - paired(single_currency()).len()
                - probe().len()
                - numbering_read(&[]).len(),
        );
        let expected = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (line, args) = saved_batch(&server);
        let scripted = ScriptedApproval::approving();
        let result = if desktop {
            let outcome = SCRIPTED_APPROVAL
                .scope(
                    scripted.clone(),
                    server.post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly),
                )
                .await
                .expect("a refusal is reported as the post's outcome");
            super::super::desktop_journal::DesktopJournalOperation::from_outcome(outcome).result
                ["result"]
                .clone()
        } else {
            SCRIPTED_APPROVAL
                .scope(scripted.clone(), server.call_tool("post_import", args))
                .await["structuredContent"]["result"]
                .clone()
        };
        let observed = sent(simulator).len();
        let intent = String::from_utf8(journal(directory.path()))
            .unwrap()
            .contains("\"dispatch_intent\"");
        assert_eq!(
            result["error"]["code"], "import_bill_wise_changed",
            "{result}"
        );
        assert_eq!(result["attempt_recorded"], json!(false), "{result}");
        assert!(result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Build the batch again"));
        assert_eq!(observed, expected, "{result}");
        assert!(!intent);
        assert!(scripted.previews().is_empty(), "approval must not be asked");
    }
}

#[tokio::test]
async fn a_batch_built_before_ledger_binding_is_refused_before_any_request() {
    for desktop in [false, true] {
        let (result, observed, expected, intent) = refused_by_build_binding(None, desktop).await;
        assert_eq!(
            result["error"]["code"], "import_batch_predates_ledger_binding",
            "{result}"
        );
        assert_eq!(result["attempt_recorded"], json!(false), "{result}");
        assert!(result["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Build the batch again"));
        assert_eq!(observed, expected, "{result}");
        assert!(!intent);
    }
}

/// The approval preview says the ledgers were checked by identity.
#[tokio::test]
async fn the_preview_says_the_ledgers_were_checked_by_identity() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::declining();
    let _ = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let previews = scripted.previews();
    assert_eq!(previews.len(), 1);
    assert!(previews[0].contains("Ledgers checked by identity against the build"));
}

/// A batch dispatched before Bridge recorded ledger identities still
/// reconciles: `post_import` on it goes to the readback, never to the
/// "build it again" refusal, since a dispatched batch must not be rebuilt.
#[tokio::test]
async fn a_dispatched_batch_without_identities_still_reconciles() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (mut line, args) = saved_batch(&server);
    line.binding = LedgerBinding::bound(None);
    server.append_import_ledger(&line).unwrap();
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    {
        let _lock = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_for(
                &line, &native, None,
            ))
            .unwrap();
    }
    let response = server.call_tool("post_import", args).await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_ne!(
        result["error"]["code"], "import_batch_predates_ledger_binding",
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(false), "{response}");
    assert!(observed > 0, "the readback reads Tally: {response}");
}

/// A batch already sent with a narration the agent readers would rewrite still
/// reconciles: the refusal below applies only before a POST, never to a batch
/// that must be reconciled rather than sent again.
#[tokio::test]
async fn a_dispatched_batch_with_a_rewritten_narration_still_reconciles() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_with_narration(&server, "Synthetic \u{fffd}#4; test only");
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    {
        let _lock = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_for(
                &line, &native, None,
            ))
            .unwrap();
    }
    let response = server.call_tool("post_import", args).await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_ne!(
        result["error"]["code"], "voucher_text_invalid",
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(false), "{response}");
    assert!(observed > 0, "the readback reads Tally: {response}");
}

/// A batch saved before the build refused a narration the agent readers would
/// rewrite: its untagged post could never be bound, so `post_import` refuses
/// it before approval and before any request, and records no intent.
#[tokio::test]
async fn a_saved_narration_that_would_read_back_rewritten_is_never_sent() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch_with_narration(&server, "Synthetic \u{fffd}#4; test only");
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "voucher_text_invalid",
        "{response}"
    );
    assert_eq!(observed, 0, "{response}");
    assert!(scripted.previews().is_empty(), "approval must not be asked");
    assert!(!String::from_utf8(journal(directory.path()))
        .unwrap()
        .contains("\"dispatch_intent\""));
}

// bridge#239: the company's masters across the post. Only when the target's
// master mark moved between the aim snapshot and the snapshot after the POST
// is the catalogue read again, and the approved ledgers resolved by name.

/// The captured post read back, with `marks_after` answering the snapshot
/// after the POST and `catalogue` the extra read (if any) before the readback.
/// Returns the response, the requests observed and the requests scripted.
async fn post_with_masters_after(
    marks_after: String,
    catalogue: Vec<ScenarioPlan>,
) -> (Value, usize, usize) {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(marks_after));
    plans.extend(catalogue);
    plans.extend(posted_readback());
    let scripted = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    let observed = sent(simulator).len();
    // Every post leaves a record: the verdict it reports, or, when the check
    // could not run, the pending mark a later readback finishes.
    let recorded = masters_check_of(&server, args["batch_id"].as_str().unwrap());
    let reported = &response["structuredContent"]["result"]["masters_after_post"];
    if reported["state"] == "check_unavailable" {
        assert_eq!(recorded, json!({"state": "check_pending"}), "{response}");
    } else {
        assert_eq!(&recorded, reported, "{response}");
    }
    // A verified post is an amendment's baseline; a doubted one never is.
    let baseline = read_verified_baseline(
        &server.imports_dir().unwrap(),
        args["batch_id"].as_str().unwrap(),
    )
    .is_some();
    let result = &response["structuredContent"]["result"];
    if result["dispatch"]["state"] == "posted_verified" {
        assert!(baseline, "{response}");
    }
    if masters_doubt(Some(reported)).is_some() {
        assert!(!baseline, "{response}");
    }
    (response, observed, scripted)
}

/// What the batch's masters records say, as every reader reads them.
fn masters_check_of(server: &Server, batch_id: &str) -> Value {
    read_masters_check(&server.imports_dir().unwrap(), batch_id).unwrap()
}

/// A write to `path` fails: a directory with an entry is in its place.
fn block(path: std::path::PathBuf) {
    fs::create_dir_all(path.join("entry")).unwrap();
}

/// The readback after a post, and in a later reconcile of the posted batch,
/// for a batch whose dispatch intent records no pre-POST mark (written as an
/// older build wrote it): the window read twice.
fn reconcile_readback() -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(captured_posted_journal()));
    plans.extend(paired(captured_posted_journal()));
    plans
}

/// The same readback for a native post this build made: after the window, the
/// target's marks, which still show the post (a book below them was rolled
/// back).
fn posted_readback() -> Vec<ScenarioPlan> {
    span_readback(untagged_posted_journal(), 11)
}

/// The snapshot after the POST with the target's master mark at `masters`
/// (the aim snapshot has it at 7).
fn masters_moved_to(masters: u64) -> String {
    replaced_once(
        &company_marks(11, 50, "WR2 Unicode Lab"),
        "<ALTMSTID>7</ALTMSTID>",
        &format!("<ALTMSTID>{masters}</ALTMSTID>"),
    )
}

#[tokio::test]
async fn unmoved_masters_are_not_checked_and_cost_no_request() {
    let (response, observed, scripted) =
        post_with_masters_after(company_marks(11, 50, "WR2 Unicode Lab"), Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["masters_after_post"]["state"], "not_checked",
        "{response}"
    );
    assert_eq!(result["masters_after_post"]["reason"], "masters_unmoved");
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{response}");
    assert_eq!(observed, scripted, "no extra read: {response}");
}

#[tokio::test]
async fn moved_masters_with_every_approved_ledger_unchanged_stay_verified() {
    let (response, observed, scripted) =
        post_with_masters_after(masters_moved_to(8), paired(catalogue())).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["masters_after_post"]["state"], "unchanged",
        "{response}"
    );
    assert_eq!(result["masters_after_post"]["trigger"], "masters_moved");
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{response}");
    assert_eq!(observed, scripted, "{response}");
}

/// A snapshot after the POST that cannot be read proves nothing unmoved, so
/// the approved ledgers are still read again, never skipped.
#[tokio::test]
async fn an_unreadable_snapshot_after_the_post_still_checks_the_ledgers() {
    let unreadable = "<ENVELOPE><BODY><DATA></DATA></BODY></ENVELOPE>".to_string();
    let (response, observed, scripted) =
        post_with_masters_after(unreadable, paired(catalogue())).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["masters_after_post"],
        json!({"state":"unchanged","trigger":"masters_unconfirmed"}),
        "{response}"
    );
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{response}");
    assert_eq!(observed, scripted, "{response}");
}

#[tokio::test]
async fn a_ledger_now_on_another_guid_after_the_post_is_flagged_not_verified() {
    let replaced = replaced_once(
        &catalogue(),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
    );
    let (response, observed, scripted) =
        post_with_masters_after(masters_moved_to(8), paired(replaced)).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["masters_after_post"]["state"], "posted_under_changed_masters",
        "{response}"
    );
    assert_eq!(result["masters_after_post"]["ledgers"], json!(["Cash"]));
    // Bound: the masters check alone keeps it from posted_verified.
    assert_eq!(result["post_span_binding"]["state"], "bound", "{response}");
    assert_eq!(result["dispatch"]["state"], "reconciliation_required");
    assert_eq!(result["error"]["code"], "posted_under_changed_masters");
    let message = result["error"]["message"].as_str().unwrap();
    assert!(message.starts_with("Posted to Tally"), "{message}");
    assert!(message.contains("do not rebuild this event"), "{message}");
    assert_eq!(observed, scripted, "{response}");
}

#[tokio::test]
async fn moved_masters_that_cannot_be_re_read_are_not_verified() {
    // T2's live answer: the catalogue read is refused, so nothing confirms
    // the approved ledgers.
    let refused = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA>\
                   <LINEERROR>Could not set 'SVCurrentCompany' to 'WR2 Unicode Lab'</LINEERROR>\
                   </DATA></BODY></ENVELOPE>"
        .to_string();
    let (response, _, _) = post_with_masters_after(masters_moved_to(8), paired(refused)).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["masters_after_post"]["state"], "check_unavailable",
        "{response}"
    );
    // Bound: the masters check alone keeps it from posted_verified.
    assert_eq!(result["post_span_binding"]["state"], "bound", "{response}");
    assert_eq!(result["dispatch"]["state"], "reconciliation_required");
    assert_eq!(result["error"]["code"], "masters_after_post_unconfirmed");
}

/// A later `post_import` of a dispatched batch only reconciles: it reads the
/// voucher back by name, and the masters check recorded at the post decides
/// whether that is enough. `after` is scripted after the readback.
async fn reconcile_with_masters_check(
    record: Option<&[u8]>,
    after: Vec<ScenarioPlan>,
) -> (Value, usize, usize, Server, tempfile::TempDir) {
    let mut plans = reconcile_readback();
    plans.extend(after);
    reconcile_scripted(record, plans).await
}

async fn reconcile_with_masters_check_and_doubt(
    record: &[u8],
    doubt: &Value,
    after: Vec<ScenarioPlan>,
) -> (Value, usize, usize, Server, tempfile::TempDir) {
    let mut plans = reconcile_readback();
    plans.extend(after);
    reconcile_seeded(Some(record), Some(doubt), plans).await
}

async fn reconcile_scripted(
    record: Option<&[u8]>,
    plans: Vec<ScenarioPlan>,
) -> (Value, usize, usize, Server, tempfile::TempDir) {
    reconcile_seeded(record, None, plans).await
}

async fn reconcile_seeded(
    record: Option<&[u8]>,
    doubt: Option<&Value>,
    plans: Vec<ScenarioPlan>,
) -> (Value, usize, usize, Server, tempfile::TempDir) {
    let scripted = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let line = saved_captured_line(&server);
    let native = native_post_request(&line, RemoteIds::from_ids(vec![Uuid::new_v4()])).unwrap();
    {
        let _lock = server.lock_import_admission().unwrap();
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::dispatch_for(
                &line, &native, None,
            ))
            .unwrap();
        // A clean response was saved, so only the readback and the check decide.
        server
            .append_import_record_while_admitted(&ledger::StatusRecord::response(
                &line,
                ledger::DispatchResponse {
                    request_sha256: native.request_sha256.clone(),
                    ..super::tests::dispatch_response("success", 1, 0)
                },
            ))
            .unwrap();
    }
    if let Some(record) = record {
        fs::write(
            server
                .imports_dir()
                .unwrap()
                .join(format!("{}.masters_check.json", line.batch_id)),
            record,
        )
        .unwrap();
    }
    if let Some(doubt) = doubt {
        fs::write(
            server
                .imports_dir()
                .unwrap()
                .join(format!("{}.masters_doubt.json", line.batch_id)),
            serde_json::to_vec(doubt).unwrap(),
        )
        .unwrap();
    }
    let args = json!({"company_guid":GUID,"batch_id":line.batch_id});
    let response = server.call_tool("post_import", args).await;
    let observed = sent(simulator).len();
    (response, observed, scripted, server, directory)
}

const BATCH: &str = "bridge-6c79872c-aab6-4be5-a181-18182c8148be";

fn replaced_cash() -> String {
    replaced_once(
        &catalogue(),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
    )
}

#[tokio::test]
async fn a_doubted_post_stays_doubted_when_reconciled_later() {
    // The control: a batch dispatched before the record existed reconciles.
    let (response, observed, scripted, ..) = reconcile_with_masters_check(None, Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["state"], "previous_attempt_reconciled",
        "{response}"
    );
    assert_eq!(observed, scripted, "{response}");
    let doubt = json!({"state":"posted_under_changed_masters","trigger":"masters_moved","ledgers":["Cash"]});
    let (response, observed, scripted, server, _directory) =
        reconcile_with_masters_check(Some(&serde_json::to_vec(&doubt).unwrap()), Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{response}"
    );
    assert_eq!(result["error"]["code"], "posted_under_changed_masters");
    assert_eq!(result["masters_after_post"], doubt);
    assert_eq!(observed, scripted, "no second check: {response}");
    assert_eq!(masters_check_of(&server, BATCH), doubt);
}

/// A recorded verdict's ledgers are answered in the order the batch names them,
/// never in the order they were recorded (which is by name). The captured
/// batch names its two ledgers in name order too, so this record is written in
/// the opposite order to tell the two apart; the record itself is left as it
/// was saved.
#[tokio::test]
async fn a_recorded_verdict_lists_its_ledgers_in_the_order_the_batch_names_them() {
    let recorded = serde_json::to_vec(&json!({"state":"posted_under_changed_masters",
        "trigger":"masters_moved","ledgers":["Cash","Bridge Nested Debtor WR4"]}))
    .unwrap();
    let (response, _, _, server, _directory) =
        reconcile_with_masters_check(Some(&recorded), Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["masters_after_post"]["ledgers"],
        json!(["Bridge Nested Debtor WR4", "Cash"]),
        "{response}"
    );
    assert_eq!(
        result["masters_after_post"]["state"], "posted_under_changed_masters",
        "{response}"
    );
    // The record's own bytes, not a reading of them.
    let record = server
        .imports_dir()
        .unwrap()
        .join(format!("{BATCH}.masters_check.json"));
    assert_eq!(fs::read(record).unwrap(), recorded);
}

/// A check the post could not finish (a crash, a lost read) is finished by the
/// next readback that finds the voucher, against the ledgers bound at build.
#[tokio::test]
async fn a_pending_check_is_finished_by_the_next_readback() {
    let pending = br#"{"state":"check_pending"}"#;
    let (response, observed, scripted, server, _directory) =
        reconcile_with_masters_check(Some(pending), paired(catalogue())).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["state"], "previous_attempt_reconciled",
        "{response}"
    );
    assert_eq!(
        result["masters_after_post"],
        json!({"state":"unchanged","trigger":"check_pending"})
    );
    assert_eq!(observed, scripted, "{response}");
    assert_eq!(masters_check_of(&server, BATCH)["state"], "unchanged");

    let (response, _, _, server, _directory) =
        reconcile_with_masters_check(Some(pending), paired(replaced_cash())).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "posted_under_changed_masters",
        "{response}"
    );
    assert_eq!(result["masters_after_post"]["ledgers"], json!(["Cash"]));
    assert_eq!(
        masters_check_of(&server, BATCH)["state"],
        "posted_under_changed_masters"
    );

    // A readback that does not find the voucher finishes nothing: before
    // the POST lands, a verdict would vouch for a post not yet made. The
    // catalogue is scripted, so a check that ran anyway would be served.
    let mut plans = probe();
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend(paired(catalogue()));
    let (response, _, _, server, _directory) = reconcile_scripted(Some(pending), plans).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["counts"]["not_found"], 1, "{response}");
    assert_eq!(
        masters_check_of(&server, BATCH),
        json!({"state":"check_pending"})
    );

    // A check that still cannot run leaves the record pending for next time.
    let (response, _, _, server, _directory) =
        reconcile_with_masters_check(Some(pending), Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "masters_after_post_unconfirmed",
        "{response}"
    );
    assert_eq!(
        masters_check_of(&server, BATCH),
        json!({"state":"check_pending"})
    );
}

/// A record that exists but cannot be opened or parsed is a pending check,
/// never an absent one.
#[tokio::test]
async fn an_unreadable_masters_record_is_still_a_doubt() {
    let (response, ..) = reconcile_with_masters_check(Some(b"{not json"), Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{response}"
    );
    assert_eq!(result["error"]["code"], "masters_after_post_unconfirmed");
}

#[test]
fn an_unopenable_masters_record_reads_as_pending() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let imports = server.imports_dir().unwrap();
    fs::create_dir(imports.join("batch-a.masters_check.json")).unwrap();
    fs::create_dir(imports.join("batch-c.masters_doubt.json")).unwrap();
    for batch in ["batch-a", "batch-c"] {
        assert_eq!(
            read_masters_check(&imports, batch),
            Some(json!({"state":"check_pending"})),
            "{batch}"
        );
    }
    assert_eq!(read_masters_check(&imports, "batch-b"), None);
}

/// A readback that fails after a doubted post still reports and records it.
#[tokio::test]
async fn a_failed_readback_after_a_doubted_post_still_carries_the_doubt() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(masters_moved_to(8)));
    plans.extend(paired(replaced_cash()));
    // No readback is scripted: the sentinel answers it, so it fails.
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    drop(sent(simulator));
    let result = &response["structuredContent"]["result"];
    assert_ne!(result["dispatch"]["state"], "posted_verified", "{response}");
    assert_eq!(
        result["masters_after_post"]["state"], "posted_under_changed_masters",
        "{response}"
    );
    assert_eq!(
        masters_check_of(&server, BATCH),
        result["masters_after_post"]
    );
}

/// Only a busy wire lock earns the marks readback its retry (#884): a read
/// that failed on the wire is asked once, so the retry never doubles a send
/// Tally already answered badly.
#[tokio::test]
async fn a_marks_readback_that_failed_for_another_reason_is_sent_once() {
    // No readback is scripted: a status answers it, so it fails. A second
    // one is there to be consumed by a retry that must not happen.
    let simulator = SequenceSimulator::spawn(with_sentinel(vec![status()])).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let request = crate::tally::agent_read_request::AgentReadRequest::parse(
        super::super::super::read_profiles::render_agent_company_high_water(
            &bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("Test Co")
                .unwrap(),
        ),
    )
    .unwrap();
    let result = server
        .read_marks_after_post(request, std::time::Instant::now())
        .await;
    assert!(
        result.is_err(),
        "the sentinel must fail the read: {result:?}"
    );
    assert_eq!(sent(simulator).len(), 1);
}

/// A verdict replaces a pending check; an observed doubt outranks any later
/// verdict; a check that could not run is not recorded; a verdict that cannot
/// be written leaves the check, and the result, pending.
#[test]
fn a_masters_verdict_never_clears_an_observed_doubt() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let imports = server.imports_dir().unwrap();
    let pending = json!({"state":"check_pending"});
    let unchanged = json!({"state":"unchanged","trigger":"masters_moved"});
    let doubt = json!({"state":"posted_under_changed_masters","ledgers":["Cash"]});
    let unavailable = json!({"state":"check_unavailable","trigger":"masters_moved"});
    server.record_masters_check_pending("batch-a").unwrap();
    assert_eq!(
        server.record_masters_verdict("batch-a", unavailable.clone()),
        unavailable
    );
    assert_eq!(
        read_masters_check(&imports, "batch-a"),
        Some(pending.clone())
    );
    assert_eq!(
        server.record_masters_verdict("batch-a", unchanged.clone()),
        unchanged
    );
    assert_eq!(
        server.record_masters_verdict("batch-a", doubt.clone()),
        doubt
    );
    assert_eq!(
        server.record_masters_verdict("batch-a", unchanged.clone()),
        doubt
    );
    // A later doubt naming another ledger does not replace the first (#911).
    assert_eq!(
        server.record_masters_verdict(
            "batch-a",
            json!({"state":"posted_under_changed_masters","ledgers":["Bank"]})
        ),
        doubt
    );
    assert_eq!(read_masters_check(&imports, "batch-a"), Some(doubt.clone()));
    // Each verdict went to a file of its own; the pending mark is as written.
    assert_eq!(
        read_masters_record(&imports.join("batch-a.masters_check.json")),
        Some(pending.clone())
    );

    // The verdict record cannot be written: a clear verdict stays pending, and
    // an observed doubt is still kept by its own file.
    block(imports.join("batch-b.masters_verdict.json"));
    assert_eq!(server.record_masters_verdict("batch-b", unchanged), pending);
    assert_eq!(
        server.record_masters_verdict("batch-b", doubt.clone()),
        doubt
    );
    assert!(imports.join("batch-b.masters_doubt.json").is_file());
}

/// Reviewers' A1: the post's own check observes a changed ledger, but its
/// check record is left pending; the ledger is later renamed back. The next
/// readback finds the voucher and would find a clean catalogue, yet the
/// observed doubt stands, and no second check is made.
#[tokio::test]
async fn an_observed_doubt_outlives_a_later_clean_check() {
    let doubt = json!({"state":"posted_under_changed_masters","trigger":"masters_moved","ledgers":["Cash"]});
    let pending = br#"{"state":"check_pending"}"#;
    let (response, observed, scripted, server, _directory) =
        reconcile_with_masters_check_and_doubt(pending, &doubt, paired(catalogue())).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{response}"
    );
    assert_eq!(result["error"]["code"], "posted_under_changed_masters");
    assert_eq!(
        observed,
        scripted - paired(catalogue()).len(),
        "no second check: {response}"
    );
    assert_eq!(masters_check_of(&server, BATCH), doubt);
    assert!(read_verified_baseline(&server.imports_dir().unwrap(), BATCH).is_none());
}

/// A post whose pending masters record cannot be written is refused before
/// its dispatch intent, so nothing is sent.
#[tokio::test]
async fn a_post_whose_masters_record_cannot_be_written_is_not_sent() {
    // The queue's plans stay in the sequence, so a post that went ahead would
    // be served and observed here.
    let mut plans = before_approval();
    let expected = plans.len();
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let imports = server.imports_dir().unwrap();
    block(imports.join(format!("{BATCH}.masters_check.json")));
    let before = journal(directory.path());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "post_masters_record_unavailable",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], false, "{response}");
    assert_eq!(
        observed.len(),
        expected,
        "nothing past approval: {response}"
    );
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

/// A pending mark never erases an observed doubt: a process that lost the
/// dispatch race cannot erase the winner's.
#[test]
fn a_pending_mark_never_erases_a_doubt() {
    let directory = tempfile::tempdir().unwrap();
    let server = server_at("127.0.0.1:9".parse().unwrap(), directory.path());
    let imports = server.imports_dir().unwrap();
    let doubt = json!({"state":"posted_under_changed_masters","ledgers":["Cash"]});
    server.record_masters_check_pending("batch-a").unwrap();
    server.record_masters_verdict("batch-a", doubt.clone());
    server.record_masters_check_pending("batch-a").unwrap();
    assert_eq!(read_masters_check(&imports, "batch-a"), Some(doubt));
}

#[path = "agent_import_ack_tests.rs"]
mod ack_tests;
#[path = "agent_import_approval_tests.rs"]
mod approval_tests;
#[path = "agent_import_release_tests.rs"]
mod release_tests;
#[path = "agent_import_settle_tests.rs"]
mod settle_tests;
#[path = "agent_import_stop_tests.rs"]
mod stop_tests;
#[path = "agent_import_w18_replay_tests.rs"]
mod w18_replay_tests;

/// A post whose ledger no longer resolves to the master approved names the
/// ledger only in the masters list, where the configured redaction applies:
/// under none it is there, and under mask_parties it is nowhere in the
/// response; the message names none.
#[tokio::test]
async fn a_changed_masters_post_names_no_ledger_under_mask_parties() {
    let replaced = replaced_once(
        &catalogue(),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
    );
    for redaction in [
        crate::agent::Redaction::None,
        crate::agent::Redaction::MaskParties,
    ] {
        let mut plans = before_approval();
        plans.extend(after_approval(xml(created_one())));
        plans.push(xml(masters_moved_to(8)));
        plans.extend(paired(replaced.clone()));
        plans.extend(posted_readback());
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_redacting(simulator.address(), directory.path(), redaction);
        let args = saved_captured_batch(&server);
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let _ = sent(simulator);
        let result = &response["structuredContent"]["result"];
        assert_eq!(
            result["error"]["code"], "posted_under_changed_masters",
            "{response}"
        );
        assert_eq!(result["error"]["message"], super::CHANGED_MASTERS_MESSAGE);
        // The whole response: the ledger is there under none, and nowhere
        // under mask_parties.
        assert_eq!(
            response.to_string().contains("Cash"),
            redaction == crate::agent::Redaction::None,
            "{response}"
        );
    }
}

/// A post refused because a ledger changed since the build names the ledger
/// only in its list, where the configured redaction applies: under none it is
/// there, and under mask_parties it is nowhere in the result.
#[tokio::test]
async fn a_changed_ledger_refusal_names_no_ledger_under_mask_parties() {
    let identities = vec![
        BoundLedger {
            name: "Cash".into(),
            guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000ff".into(),
        },
        BoundLedger {
            name: "WR2 Sales".into(),
            guid: "61c6de69-1748-461c-ad3f-162cb949df9f-000000d0".into(),
        },
    ];
    for redaction in [
        crate::agent::Redaction::None,
        crate::agent::Redaction::MaskParties,
    ] {
        let (result, _, _, _) =
            refused_by_build_binding_under(Some(identities.clone()), false, redaction).await;
        assert_eq!(
            result["error"]["code"], "import_masters_changed_since_build",
            "{result}"
        );
        // The whole result: the ledger is listed under none, and appears
        // nowhere under mask_parties.
        assert_eq!(
            result.to_string().contains("Cash"),
            redaction == crate::agent::Redaction::None,
            "{result}"
        );
    }
}

/// A post whose readback fails after its masters check found a changed ledger
/// reports that check with the ledger marked: named under none, masked under
/// mask_parties.
#[tokio::test]
async fn a_failed_readback_reports_changed_masters_with_the_ledger_marked() {
    let replaced = replaced_once(
        &catalogue(),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
    );
    for redaction in [
        crate::agent::Redaction::None,
        crate::agent::Redaction::MaskParties,
    ] {
        // No readback is scripted, so the read after the post fails.
        let mut plans = before_approval();
        plans.extend(after_approval(xml(created_one())));
        plans.push(xml(masters_moved_to(8)));
        plans.extend(paired(replaced.clone()));
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_redacting(simulator.address(), directory.path(), redaction);
        let args = saved_captured_batch(&server);
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let _ = sent(simulator);
        let result = &response["structuredContent"]["result"];
        // The failure path: no dispatch verdict, and the failure's own error.
        assert!(result.get("dispatch").is_none(), "{response}");
        assert_ne!(
            result["error"]["code"], "posted_under_changed_masters",
            "{response}"
        );
        assert!(result["error"]["code"].is_string(), "{response}");
        assert_eq!(
            result["masters_after_post"]["state"], "posted_under_changed_masters",
            "{response}"
        );
        let ledgers = result["masters_after_post"]["ledgers"].as_array().unwrap();
        assert_eq!(ledgers.len(), 1, "{response}");
        assert_eq!(
            ledgers[0] == "Cash",
            redaction == crate::agent::Redaction::None,
            "{response}"
        );
    }
}

/// The answer of a post whose readback fails lists the changed ledgers in the
/// order the batch names them too. The saved Journal names `WR2 Sales` before
/// `Cash`, so the two orders differ; the record keeps the order it was written
/// in.
#[tokio::test]
async fn a_failed_readback_lists_the_changed_ledgers_in_the_order_the_batch_names_them() {
    let replaced = replaced_once(
        &replaced_once(
            &catalogue(),
            ">61c6de69-1748-461c-ad3f-162cb949df9f-0000001f</GUID>",
            ">61c6de69-1748-461c-ad3f-162cb949df9f-000000ff</GUID>",
        ),
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000d0</GUID>",
        ">61c6de69-1748-461c-ad3f-162cb949df9f-000000fe</GUID>",
    );
    // No readback is scripted, so the read after the post fails.
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(masters_moved_to(8)));
    plans.extend(paired(replaced));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert!(result.get("dispatch").is_none(), "{response}");
    assert_eq!(
        result["masters_after_post"]["ledgers"],
        json!(["WR2 Sales", "Cash"]),
        "{response}"
    );
    assert_eq!(
        masters_check_of(&server, &line.batch_id)["ledgers"],
        json!(["Cash", "WR2 Sales"]),
        "{response}"
    );
}

/// A voucher the book already holds that matches the saved batch's row by
/// accounting fingerprint (date, type, ledgers, amounts, sides) but was posted by
/// no batch of this journal: entered by hand, before the batch's pre-import mark.
fn a_hand_entered_twin_of_the_saved_row() -> String {
    format!(
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
         <VOUCHER REMOTEID=\"{GUID}-00000005\"><DATE>20260901</DATE><VOUCHERNUMBER>5</VOUCHERNUMBER>\
         <VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><GUID>{GUID}-00000005</GUID><MASTERID>5</MASTERID>\
         <ALTERID>5</ALTERID><NARRATION>Entered by hand</NARRATION>\
         <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>12.50</AMOUNT></ALLLEDGERENTRIES.LIST>\
         <ALLLEDGERENTRIES.LIST><LEDGERNAME>WR2 Sales</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-12.50</AMOUNT></ALLLEDGERENTRIES.LIST>\
         </VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

/// The reads up to the absence check, on a book that already holds the twin.
fn before_approval_on_a_book_holding_a_twin() -> Vec<ScenarioPlan> {
    let mut plans = Vec::new();
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(a_hand_entered_twin_of_the_saved_row()));
    plans.extend(paired(a_hand_entered_twin_of_the_saved_row()));
    plans.extend(probe());
    plans
}

/// The reads up to the absence check, on the captured book: it holds the
/// captured Journal, which a batch of the same row under another batch id
/// matches by content.
fn before_approval_on_the_captured_book() -> Vec<ScenarioPlan> {
    let mut plans = Vec::new();
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(captured_posted_journal()));
    plans.extend(paired(captured_posted_journal()));
    plans.extend(probe());
    plans
}

/// #2152: the post of the captured row under a batch id of its own names the
/// transaction id that the build's test pins (`rebuild_warning_tests::TXN`, the
/// one constant both read), on the same captured window. One server cannot build
/// and then post here: the build harness and this one serve different company
/// listings, and the post of a built batch is refused as
/// `company_identity_mismatch` before it reads the book.
#[tokio::test]
async fn the_post_of_a_rebuilt_row_names_the_id_the_build_test_pins() {
    let simulator =
        SequenceSimulator::spawn(with_sentinel(before_approval_on_the_captured_book())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let rebuilt = "bridge-00000000-0000-4000-8000-000000002152";
    saved_captured_line_edited(&server, |line| line.batch_id = rebuilt.into());
    let refused = server
        .call_tool(
            "post_import",
            json!({"company_guid":GUID,"batch_id":rebuilt}),
        )
        .await;
    let _ = sent(simulator);
    let error = &refused["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "import_preexisting_identity", "{refused}");
    assert_eq!(
        error["preexisting_txn_ids"],
        json!([crate::agent::agent_import::tests::rebuild_warning_tests::TXN]),
        "{refused}"
    );
}

/// A batch one of whose rows the book already holds is refused before the dialog
/// and names that row, with the way on (#901). Before, the answer was a bare
/// code an agent could not act on.
#[tokio::test]
async fn a_refusal_for_a_row_already_in_the_book_names_the_row() {
    let simulator =
        SequenceSimulator::spawn(with_sentinel(before_approval_on_a_book_holding_a_twin()))
            .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch(&server);
    let refused = server.call_tool("post_import", args).await;
    let _ = sent(simulator);
    let error = &refused["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "import_preexisting_identity", "{refused}");
    assert_eq!(
        error["preexisting_txn_ids"],
        json!(["journal-583"]),
        "{refused}"
    );
    let step = error["next_step"].as_str().unwrap();
    assert!(step.contains("preexisting_txn_ids"), "{step}");
    assert!(step.contains("on whole days"), "{step}");
    assert!(step.contains("do not enter the row by hand"), "{step}");
    assert!(
        step.contains("build the batch again and ComplyEaze Bridge checks the book again"),
        "{step}"
    );
    assert!(step.contains("never change a row"), "{step}");
    assert_eq!(
        refused["structuredContent"]["result"]["attempt_recorded"], false,
        "{refused}"
    );
    assert!(String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .all(|record| !record.contains("dispatch_intent")));
}

/// The whole-day guidance of `build_import_xml` and `parse_bank_statement`
/// (#865): two same-day twins (same date, type, ledgers, amounts and sides;
/// only the narration differs) in ONE batch pass the check before the dialog,
/// on a book whose window holds neither, and the dialog is asked about both.
/// Split across two batches, the later one is refused as
/// `import_preexisting_identity` once the book holds the other twin: that is
/// `a_refusal_for_a_row_already_in_the_book_names_the_row` above.
#[tokio::test]
async fn same_day_twins_in_one_batch_pass_the_check_before_the_dialog() {
    let simulator = SequenceSimulator::spawn(with_sentinel(before_approval())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_with_second(&server, |second| {
        second.narration = Some("Second payee, same amount".into());
    });
    // Everything but the id and the narration is equal: one fingerprint.
    let fingerprint = |index: usize| {
        let mut voucher = serde_json::to_value(&line.vouchers[index]).unwrap();
        let fields = voucher.as_object_mut().unwrap();
        fields.retain(|field, _| field != "bridge_txn_id" && field != "narration");
        voucher
    };
    assert_eq!(fingerprint(0), fingerprint(1));
    assert_ne!(line.vouchers[0].narration, line.vouchers[1].narration);
    let before = journal(directory.path());
    let scripted = ScriptedApproval::declining();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let _ = sent(simulator);
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "import_approval_declined",
        "{response}"
    );
    assert_eq!(scripted.counts(), [2], "{response}");
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

/// On a response budget too small for remediation the rows and the next step are
/// withheld, as `cause` is, and the refusal keeps its code (#901): the added
/// fields cannot turn it into the oversize answer.
#[tokio::test]
async fn a_tiny_response_budget_keeps_the_code_and_withholds_the_row_list() {
    let simulator =
        SequenceSimulator::spawn(with_sentinel(before_approval_on_a_book_holding_a_twin()))
            .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(crate::agent::Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 10,
        max_bytes: crate::agent::REMEDIATION_MIN_RESPONSE_BUDGET - 1,
        redaction: crate::agent::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::On,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let (_line, args) = saved_batch(&server);
    let refused = server.call_tool("post_import", args).await;
    let _ = sent(simulator);
    let error = &refused["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "import_preexisting_identity", "{refused}");
    assert!(error.get("preexisting_txn_ids").is_none(), "{refused}");
    assert!(error.get("next_step").is_none(), "{refused}");
}

// Binding a native post by its own AlterID span (agent_import_span_identity.rs).
// The post sends an untagged narration; the readback below is the captured
// posted Journal (`native-namespaced-journal`) with four changes, each named:
// its `[BRIDGE:…]` tag removed (the post no longer writes one), ALTERID 10 →
// 11 (inside the span (10, 11] the scripted marks give), and MASTERID 5 → 295
// with the GUID suffix to match (`created_one()`'s captured LASTVCHID is 295).
fn untagged_posted_journal() -> String {
    let body = captured_posted_journal();
    let body = replaced_once(&body, " [BRIDGE:9c8d8de4-c06c-847b-8309-60ba702bf663]", "");
    let body = replaced_once(
        &body,
        "<ALTERID TYPE=\"Number\"> 10</ALTERID>",
        "<ALTERID TYPE=\"Number\"> 11</ALTERID>",
    );
    let body = replaced_once(
        &body,
        "<MASTERID TYPE=\"Number\"> 5</MASTERID>",
        "<MASTERID TYPE=\"Number\"> 295</MASTERID>",
    );
    body.replace(&format!("{GUID}-00000005"), &format!("{GUID}-00000127"))
}

/// A verification of the posted batch: the window twice serving `window`,
/// then the target's marks at `mark`.
fn span_readback(window: String, mark: u64) -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(window.clone()));
    plans.extend(paired(window));
    plans.extend(paired(marks_at(mark)));
    plans
}

/// Posts the captured batch with `marks_after` answering the snapshot after the
/// POST and `readback` the verification after it, then runs one later
/// `verify_import` per entry of `later`, each against its own simulator (the
/// journal's origin moved to it, since a dispatched batch verifies only on the
/// origin it recorded, and one sequence is capped at 128 requests). Returns the
/// post's response, each later verification's response, and the journal's
/// post-span verdict records.
async fn post_and_verify(
    marks_after: String,
    readback: Vec<ScenarioPlan>,
    later: Vec<Vec<ScenarioPlan>>,
) -> (Value, Vec<Value>, Vec<Value>) {
    post_and_verify_with_journal(marks_after, readback, later, |text| text).await
}

/// [`post_and_verify`], with `edit` applied to the journal's text before each
/// later verification.
async fn post_and_verify_with_journal(
    marks_after: String,
    readback: Vec<ScenarioPlan>,
    later: Vec<Vec<ScenarioPlan>>,
    edit: impl Fn(String) -> String,
) -> (Value, Vec<Value>, Vec<Value>) {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(marks_after));
    plans.extend(readback);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    let _ = sent(simulator);
    let mut origin =
        super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let mut verified = Vec::new();
    for plans in later {
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let later_server = server_at(simulator.address(), directory.path());
        let later_origin =
            super::super::super::canonical_loopback_origin(&later_server.settings.endpoint)
                .unwrap();
        let text = String::from_utf8(journal(directory.path())).unwrap();
        fs::write(
            directory.path().join("agent-import-ledger.jsonl"),
            edit(text.replace(&origin, &later_origin)),
        )
        .unwrap();
        origin = later_origin;
        let found = every_file(directory.path());
        verified.push(later_server.call_tool("verify_import", args.clone()).await);
        assert_nothing_replaced(&found, directory.path());
        let _ = sent(simulator);
    }
    let verdicts = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|record| record["record_type"] == "post_span_verdict")
        .collect::<Vec<_>>();
    (posted, verified, verdicts)
}

/// Every file under `root`, by path: its bytes and its identity on the volume,
/// so a file replaced by one with the same bytes still reads as changed.
fn every_file(root: &Path) -> std::collections::BTreeMap<PathBuf, (Vec<u8>, u64)> {
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                folders.push(entry.path());
            } else if kind.is_file() {
                let identity = crate::local_files::file::file_identity(&entry.path());
                found.insert(entry.path(), (fs::read(entry.path()).unwrap(), identity));
            }
        }
    }
    found
}

/// A call that is not destructive replaces and removes nothing it found under
/// `root` (#911): each file is the same file with the same bytes, except that
/// a journal or log (`.jsonl`) may have grown, its earlier bytes kept.
fn assert_nothing_replaced(
    before: &std::collections::BTreeMap<PathBuf, (Vec<u8>, u64)>,
    root: &Path,
) {
    let after = every_file(root);
    for (path, (bytes, identity)) in before {
        let (now, now_identity) = after
            .get(path)
            .unwrap_or_else(|| panic!("{} was removed", path.display()));
        assert_eq!(now_identity, identity, "{} was replaced", path.display());
        if path
            .extension()
            .is_some_and(|extension| extension == "jsonl")
        {
            assert!(now.starts_with(bytes), "{} lost bytes", path.display());
        } else {
            assert_eq!(now, bytes, "{} was rewritten", path.display());
        }
    }
}

fn bound_journal_identity() -> Value {
    json!([{"bridge_txn_id":"BRIDGE_MCP_LIVE_20260906_A1","guid":format!("{GUID}-00000127"),"master_id":295}])
}

/// The untagged post binds to the voucher its own POST created and reads back
/// `posted_verified` by that binding; the binding is journaled once.
#[tokio::test]
async fn an_untagged_native_post_binds_to_its_own_span_and_verifies() {
    let (posted, _, verdicts) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        Vec::new(),
    )
    .await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(posted["isError"], json!(false), "{posted}");
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{posted}");
    assert_eq!(result["post_span_binding"]["state"], "bound", "{posted}");
    assert_eq!(
        result["vouchers"][0]["marker"], "post_span_binding",
        "{posted}"
    );
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    assert_eq!(verdicts[0]["bindings"], bound_journal_identity());
    assert!(verdicts[0].get("binding_refusal").is_none());
}

/// The proof's `alter_id_delta` measures a native post from the mark read just
/// before its POST, not from the mark recorded when the batch was built
/// (#1087). This batch was built at 8 and the aim snapshot before the POST read
/// 10, so measuring from the build mark would report a delta of 3 beside one
/// voucher created; the build mark stays in `pre_import_mark`.
#[tokio::test]
async fn a_native_posts_alter_id_delta_is_measured_from_the_mark_before_its_post() {
    let (posted, _, _) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        Vec::new(),
    )
    .await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{posted}");
    assert_eq!(
        result["alter_id_delta"],
        json!({"before": 10, "after_seen": 11, "delta": 1, "from": "pre_post_mark"}),
        "{posted}"
    );
    assert_eq!(result["post_location"]["target_voucher_step"]["before"], 10);
    assert_eq!(result["pre_import_mark"]["value"], 8, "{posted}");
}

/// A bound voucher a later window does not hold is `bound_not_in_window`,
/// never `not_found`, and the batch is not verified.
#[tokio::test]
async fn a_bound_voucher_missing_from_a_later_window_is_never_read_as_absent() {
    let (_, verified, verdicts) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![span_readback(empty_collection(), 11)],
    )
    .await;
    let result = &verified[0]["structuredContent"]["result"];
    assert_eq!(result["counts"]["bound_not_in_window"], 1, "{result}");
    assert_eq!(result["counts"]["not_found"], 0, "{result}");
    assert_eq!(
        result["unverified_vouchers"][0]["status"], "bound_not_in_window",
        "{result}"
    );
    assert_eq!(
        result["unverified_vouchers"][0]["next_step"],
        json!(
            super::super::verification::plain_next_step("bound_not_in_window")
                .expect("a plain line for bound_not_in_window")
        ),
        "{result}"
    );
    assert_eq!(
        result["verification_status"], "verification_incomplete",
        "{result}"
    );
    assert_eq!(
        result["error"]["code"], "import_reconciliation_required",
        "{result}"
    );
    assert_eq!(
        verdicts.len(),
        1,
        "the later verify journals no second verdict"
    );
    assert_batch_counts(&verified[0], 1, 0, &[("bound_not_in_window", 1)]);
}

/// A book that reads below the mark the post left was rolled back (a backup
/// restored over it): its vouchers are `book_rolled_back`, never `not_found`.
#[tokio::test]
async fn a_book_rolled_back_below_the_post_reads_as_rolled_back_never_absent() {
    let (_, verified, _) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![span_readback(empty_collection(), 10)],
    )
    .await;
    let result = &verified[0]["structuredContent"]["result"];
    assert_eq!(
        result["post_span_binding"]["state"], "book_rolled_back",
        "{result}"
    );
    assert_eq!(result["post_span_binding"]["current_mark"], 10, "{result}");
    assert_eq!(
        result["post_span_binding"]["expected_at_least"], 11,
        "{result}"
    );
    assert_eq!(result["counts"]["not_found"], 0, "{result}");
    assert_eq!(result["counts"]["book_rolled_back"], 1, "{result}");
    assert_eq!(
        result["unverified_vouchers"][0]["status"], "book_rolled_back",
        "{result}"
    );
    assert_eq!(
        result["unverified_vouchers"][0]["next_step"],
        json!(
            super::super::verification::plain_next_step("book_rolled_back")
                .expect("a plain line for book_rolled_back")
        ),
        "{result}"
    );
    assert_eq!(
        result["verification_status"], "verification_incomplete",
        "{result}"
    );
    assert_eq!(
        result["error"]["code"], "import_reconciliation_required",
        "{result}"
    );
}

/// When the mark after the POST could not be read, the post is bound on the
/// span its clean response implies, in the same call: the measurement is
/// missing, not failed.
#[tokio::test]
async fn an_unread_after_mark_binds_on_the_span_the_clean_response_implies() {
    let unreadable = "<ENVELOPE><BODY><DATA></DATA></BODY></ENVELOPE>".to_string();
    // An unreadable snapshot proves no master unmoved, so the approved ledgers
    // are read again before the readback.
    let mut readback = paired(catalogue());
    readback.extend(span_readback(untagged_posted_journal(), 11));
    let (posted, _, verdicts) = post_and_verify(unreadable, readback, Vec::new()).await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(result["post_span_binding"]["state"], "bound", "{posted}");
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{posted}");
    assert_eq!(verdicts.len(), 1);
    assert_eq!(verdicts[0]["bindings"], bound_journal_identity());
}

/// A mark after the POST that stepped by more than Tally created means
/// something else changed the book during the post: the binding is refused,
/// journaled, and never retried by a later verification.
#[tokio::test]
async fn a_step_other_than_created_refuses_the_binding_for_good() {
    let (posted, verified, verdicts) = post_and_verify(
        company_marks(12, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 12),
        vec![span_readback(untagged_posted_journal(), 12)],
    )
    .await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(result["post_span_binding"]["state"], "refused", "{posted}");
    assert_eq!(
        result["post_span_binding"]["code"], "span_step_not_created",
        "{posted}"
    );
    assert_ne!(result["dispatch"]["state"], "posted_verified", "{posted}");
    let later = &verified[0]["structuredContent"]["result"];
    assert_eq!(later["post_span_binding"]["state"], "refused", "{later}");
    assert_eq!(
        later["post_span_binding"]["code"], "span_step_not_created",
        "{later}"
    );
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    assert_eq!(verdicts[0]["binding_refusal"], "span_step_not_created");
}

/// The tagged capture, renumbered into the span an untagged post of it left.
fn tagged_capture_in_span() -> String {
    let mut tagged_in_span = captured_posted_journal();
    tagged_in_span = replaced_once(
        &tagged_in_span,
        "<ALTERID TYPE=\"Number\"> 10</ALTERID>",
        "<ALTERID TYPE=\"Number\"> 11</ALTERID>",
    );
    tagged_in_span = replaced_once(
        &tagged_in_span,
        "<MASTERID TYPE=\"Number\"> 5</MASTERID>",
        "<MASTERID TYPE=\"Number\"> 295</MASTERID>",
    );
    tagged_in_span.replace(&format!("{GUID}-00000005"), &format!("{GUID}-00000127"))
}

/// The tagged capture is not what the untagged post sent: its narration
/// carries the tag, so the binding refuses on content, for good.
#[tokio::test]
async fn a_readback_whose_narration_differs_refuses_the_binding() {
    let (posted, _, verdicts) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(tagged_capture_in_span(), 11),
        Vec::new(),
    )
    .await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(result["post_span_binding"]["state"], "refused", "{posted}");
    assert_eq!(
        result["post_span_binding"]["code"], "span_content_mismatch",
        "{posted}"
    );
    assert_eq!(verdicts[0]["binding_refusal"], "span_content_mismatch");
    // The readback's tag is not this untagged post's: the voucher is matched
    // by content only and never reads verified through the tag.
    assert_eq!(result["counts"]["posted_verified"], 0, "{posted}");
    assert_eq!(
        result["vouchers"][0]["status"], "matching_content_observed",
        "{posted}"
    );
    assert_eq!(
        result["vouchers"][0]["marker"], "accounting_fingerprint",
        "{posted}"
    );
    // The first line says the book holds a voucher of the same content, and
    // never that it is this post's (#1039).
    assert_eq!(
        result["post_span_binding"]["summary"],
        "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open. For each voucher it sent, the book holds a voucher with the same date, voucher type and ledger entries, but ComplyEaze Bridge cannot tell whether that one is this post's: check each voucher in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.",
        "{posted}"
    );
}

/// A voucher matched by content only that is optional is not in the accounts:
/// the first line never says the book holds it (#1039).
#[tokio::test]
async fn a_refused_binding_matched_only_by_an_optional_voucher_keeps_the_open_line() {
    let optional = replaced_once(
        &tagged_capture_in_span(),
        "<ISOPTIONAL TYPE=\"Logical\">No</ISOPTIONAL>",
        "<ISOPTIONAL TYPE=\"Logical\">Yes</ISOPTIONAL>",
    );
    let (posted, _, _) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(optional, 11),
        Vec::new(),
    )
    .await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(result["post_span_binding"]["state"], "refused", "{posted}");
    assert_eq!(
        result["vouchers"][0]["status"], "matching_content_observed",
        "{posted}"
    );
    assert_eq!(
        result["vouchers"][0]["accounting_effective"], false,
        "{posted}"
    );
    assert_eq!(
        result["post_span_binding"]["summary"],
        "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open: check its vouchers in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.",
        "{posted}"
    );
}

/// #1050: a rollback seen once is recorded, and outlasts the mark rising
/// again. The post binds at mark 11; a verification reads the book at 10
/// (a backup restored) and records it; a later verification reads the mark at
/// 11 again with a voucher of the post's content in the window (keyed again by
/// hand): the batch reads rolled back, never `posted_verified`, and no second
/// record is written.
#[tokio::test]
async fn a_rollback_once_seen_outlasts_the_mark_rising_again() {
    let (posted, verified, verdicts) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![
            span_readback(empty_collection(), 10),
            span_readback(untagged_posted_journal(), 11),
            span_readback(untagged_posted_journal(), 11),
        ],
    )
    .await;
    assert_eq!(
        posted["structuredContent"]["result"]["dispatch"]["state"], "posted_verified",
        "{posted}"
    );
    let first = &verified[0]["structuredContent"]["result"];
    assert_eq!(
        first["post_span_binding"]["state"], "book_rolled_back",
        "{first}"
    );
    assert_eq!(first["post_span_binding"]["current_mark"], 10, "{first}");
    assert_eq!(
        first["post_span_binding"]["rollback_recorded"], true,
        "{first}"
    );
    assert_eq!(
        first["post_span_binding"]["other_batches_covered"],
        json!({"count": 0, "first": []}),
        "{first}"
    );
    for later in &verified[1..] {
        let result = &later["structuredContent"]["result"];
        let binding = &result["post_span_binding"];
        assert_eq!(binding["state"], "book_rolled_back", "{result}");
        assert_eq!(binding["mark_read"], 10, "{result}");
        assert!(
            binding["seen_by"].as_str().is_some_and(|id| !id.is_empty()),
            "{result}"
        );
        // Covered: nothing more is recorded.
        assert!(binding.get("rollback_recorded").is_none(), "{result}");
        assert_ne!(result["verification_status"], "posted_verified", "{result}");
        assert_eq!(result["counts"]["posted_verified"], 0, "{result}");
    }
    assert_eq!(verdicts.len(), 1, "the post's own binding, and no other");
}

/// A second post of the same company and address, recorded after the first: its own batch,
/// dispatch intent (pre-POST mark 11) and Tally's answer, copied from the first post's records
/// with the id `later`, its own digest and REMOTEID. Appended once.
fn append_later_post(text: String, later: &str) -> String {
    if text.contains(later) {
        return text;
    }
    let records: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let batch = records
        .iter()
        .find(|record| record.get("record_type").is_none())
        .unwrap();
    let of = |kind: &str| {
        records
            .iter()
            .find(|record| record["record_type"] == kind)
            .unwrap()
            .clone()
    };
    let sha = "f".repeat(64);
    let mut later_batch = batch.clone();
    later_batch["batch_id"] = json!(later);
    later_batch["sha256"] = json!(sha);
    let mut intent = of("dispatch_intent");
    intent["batch_id"] = json!(later);
    intent["batch_sha256"] = json!(sha);
    intent["pre_post_voucher_mark"] = json!(11);
    intent["native_remote_id"] =
        json!(crate::agent::agent_import::tests::sentinel_uuid(0x10b1).to_string());
    let mut response = of("dispatch_response");
    response["batch_id"] = json!(later);
    response["batch_sha256"] = json!(sha);
    let mut out = text;
    for record in [later_batch, intent, response] {
        out.push_str(&serde_json::to_string(&record).unwrap());
        out.push('\n');
    }
    out
}

/// #1819: a batch an earlier record already covers is refused the same way: a contradicted double
/// omission must not become a mark 0 that is recorded, because that record would cover a second
/// post sent after the first record was written. The retry still reads the first post as rolled back
/// and the second post is not covered.
#[tokio::test]
async fn a_contradicted_omission_for_a_covered_batch_records_nothing_that_covers_a_later_post() {
    let later = crate::agent::agent_import::tests::sentinel_batch_id(0x1052);
    let no_voucher_mark = format!(
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY>\
         <GUID>{GUID}</GUID><ALTMSTID>7</ALTMSTID>\
         </COMPANY></COLLECTION></DATA></BODY></ENVELOPE>"
    );
    let mut contradicted = probe();
    contradicted.extend(verified_company());
    contradicted.extend(paired(marks()));
    contradicted.extend(paired(empty_collection()));
    contradicted.extend(paired(empty_collection()));
    contradicted.extend(paired(no_voucher_mark.clone()));
    contradicted.extend(paired(no_voucher_mark));
    // The second post exists only from the second verification on, so the first record cannot cover it.
    let checks = std::cell::Cell::new(0);
    let (_, verified, _) = post_and_verify_with_journal(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![
            span_readback(empty_collection(), 10),
            contradicted,
            span_readback(untagged_posted_journal(), 12),
        ],
        |text| {
            checks.set(checks.get() + 1);
            if checks.get() > 1 {
                append_later_post(text, &later)
            } else {
                text
            }
        },
    )
    .await;
    let first = &verified[0]["structuredContent"]["result"];
    assert_eq!(
        first["post_span_binding"]["rollback_recorded"], true,
        "{first}"
    );
    let refused = &verified[1];
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert_eq!(
        refused["structuredContent"]["result"]["error"]["code"], "voucher_mark_contradiction",
        "{refused}"
    );
    let retry = &verified[2]["structuredContent"]["result"];
    assert_eq!(
        retry["post_span_binding"]["state"], "book_rolled_back",
        "{retry}"
    );
    assert_eq!(retry["post_span_binding"]["mark_read"], 10, "{retry}");
    assert!(
        retry["post_span_binding"]
            .get("rollback_recorded")
            .is_none(),
        "{retry}"
    );
}

/// #1050: a check of a post that reads intact can still see a restore that
/// reaches another post of the company: here a second post, sent after this
/// one, had proved the mark at 12, and this post's check reads 11. The record
/// is written, the second post is named to verify again, and this post's own
/// summary says so; this post stays verified.
#[tokio::test]
async fn an_intact_posts_check_records_a_restore_that_reaches_a_later_post() {
    let later = crate::agent::agent_import::tests::sentinel_batch_id(0x1051);
    let (_, verified, _) = post_and_verify_with_journal(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![span_readback(untagged_posted_journal(), 11)],
        |text| append_later_post(text, &later),
    )
    .await;
    let result = &verified[0]["structuredContent"]["result"];
    let binding = &result["post_span_binding"];
    assert_eq!(binding["state"], "bound", "{result}");
    assert_eq!(binding["rollback_recorded"], true, "{result}");
    assert_eq!(
        binding["other_batches_covered"],
        json!({"count": 1, "first": [later]}),
        "{result}"
    );
    assert!(
        binding["summary"]
            .as_str()
            .is_some_and(|summary| summary.contains("restored from a backup")
                && summary.contains("the other post named in other_batches_covered")),
        "{result}"
    );
    assert_eq!(result["verification_status"], "posted_verified", "{result}");
}

/// A copy that holds no voucher at all (one never used, put in place of the
/// book) omits its voucher mark: that reads as 0, so the post's vouchers are
/// `book_rolled_back`, never a failed verification and never `not_found`.
#[tokio::test]
async fn a_copy_with_no_vouchers_in_place_of_the_book_reads_as_rolled_back() {
    let no_voucher_mark = format!(
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY>\
         <GUID>{GUID}</GUID><ALTMSTID>7</ALTMSTID>\
         </COMPANY></COLLECTION></DATA></BODY></ENVELOPE>"
    );
    // The window's own marks omit the voucher mark too: the company really holds no voucher (#1819).
    let mut later = probe();
    later.extend(verified_company());
    later.extend(paired(no_voucher_mark.clone()));
    later.extend(paired(empty_collection()));
    later.extend(paired(empty_collection()));
    later.extend(paired(no_voucher_mark.clone()));
    // Omitted once, the mark is read again (#1050).
    later.extend(paired(no_voucher_mark));
    let (_, verified, _) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![later],
    )
    .await;
    let result = &verified[0]["structuredContent"]["result"];
    // Omitted twice, the company holds no voucher: below the post's floor,
    // so it is recorded (#1050), failing closed.
    assert_eq!(
        result["post_span_binding"]["rollback_recorded"], true,
        "{result}"
    );
    assert_eq!(
        result["post_span_binding"]["state"], "book_rolled_back",
        "{result}"
    );
    assert_eq!(result["post_span_binding"]["current_mark"], 0, "{result}");
    assert_eq!(result["counts"]["not_found"], 0, "{result}");
    assert_eq!(
        result["unverified_vouchers"][0]["status"], "book_rolled_back",
        "{result}"
    );
    assert_eq!(
        result["unverified_vouchers"][0]["next_step"],
        json!(
            super::super::verification::plain_next_step("book_rolled_back")
                .expect("a plain line for book_rolled_back")
        ),
        "{result}"
    );
}

/// The verification's own window read saw a voucher mark and the two later reads omit it: the answers
/// contradict each other, so it is refused retryably and nothing is recorded (#1819). A retry that
/// reads the mark again verifies the post, which it could not if a rollback had been recorded.
#[tokio::test]
async fn a_voucher_mark_seen_by_the_window_and_omitted_twice_is_refused_not_recorded() {
    let no_voucher_mark = format!(
        "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION><COMPANY>\
         <GUID>{GUID}</GUID><ALTMSTID>7</ALTMSTID>\
         </COMPANY></COLLECTION></DATA></BODY></ENVELOPE>"
    );
    let mut contradicted = probe();
    contradicted.extend(verified_company());
    contradicted.extend(paired(marks()));
    contradicted.extend(paired(empty_collection()));
    contradicted.extend(paired(empty_collection()));
    contradicted.extend(paired(no_voucher_mark.clone()));
    contradicted.extend(paired(no_voucher_mark));
    let (_, verified, _) = post_and_verify(
        company_marks(11, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 11),
        vec![contradicted, span_readback(untagged_posted_journal(), 11)],
    )
    .await;
    let refused = &verified[0];
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert_eq!(
        refused["structuredContent"]["result"]["error"]["code"], "voucher_mark_contradiction",
        "{refused}"
    );
    assert!(
        refused["structuredContent"]["result"]["error"]["remediation"]
            .as_str()
            .is_some_and(|step| step.contains("Run the same call again once")),
        "{refused}"
    );
    // Nothing was recorded: the retry is not covered by a rollback, and verifies the post.
    assert_eq!(verified[1]["isError"], json!(false), "{}", verified[1]);
    let retry = &verified[1]["structuredContent"]["result"];
    assert_eq!(retry["post_span_binding"]["state"], "bound", "{retry}");
    assert_eq!(retry["verification_status"], "posted_verified", "{retry}");
    assert_ne!(
        retry["post_span_binding"]["rollback_recorded"], true,
        "{retry}"
    );
}

/// The mark recorded when Tally omits the voucher mark twice (#1819): 0 when the window read saw none
/// (or saw 0), a contradiction when it saw one.
#[test]
fn an_omitted_voucher_mark_is_a_contradiction_only_when_the_window_saw_one() {
    let omitted_twice = super::super::mark_omitted_twice;
    assert_eq!(omitted_twice(None), Ok(0));
    assert_eq!(omitted_twice(Some(0)), Ok(0));
    assert_eq!(omitted_twice(Some(1)), Err("voucher_mark_contradiction"));
    assert_eq!(omitted_twice(Some(10)), Err("voucher_mark_contradiction"));
}

/// An untagged post whose binding was refused cannot be found by a tag, so a
/// later window its content does not match (an edit in Tally) reads it as
/// `sent_not_attributed`, never `not_found`.
#[tokio::test]
async fn an_unbound_untagged_voucher_the_window_lacks_is_never_read_as_absent() {
    let (_, verified, verdicts) = post_and_verify(
        company_marks(12, 50, "WR2 Unicode Lab"),
        span_readback(untagged_posted_journal(), 12),
        vec![span_readback(empty_collection(), 12)],
    )
    .await;
    assert_eq!(verdicts[0]["binding_refusal"], "span_step_not_created");
    let result = &verified[0]["structuredContent"]["result"];
    assert_eq!(result["counts"]["not_found"], 0, "{result}");
    assert_eq!(result["counts"]["sent_not_attributed"], 1, "{result}");
    assert_eq!(
        result["unverified_vouchers"][0]["status"], "sent_not_attributed",
        "{result}"
    );
    assert_eq!(
        result["unverified_vouchers"][0]["next_step"],
        json!(
            super::super::verification::plain_next_step("sent_not_attributed")
                .expect("a plain line for sent_not_attributed")
        ),
        "{result}"
    );
    assert_eq!(
        result["verification_status"], "verification_incomplete",
        "{result}"
    );
}

// bridge#1108: a single voucher Tally rejects. Its post's own answer says Tally
// created none of the one sent and raised an exception, so the voucher is
// reported as not created by Tally, never as possibly edited in Tally.

/// The Education-mode answer to a rejected single voucher (CREATED 0,
/// EXCEPTIONS 1), derived from a live capture with its LINEERROR text redacted:
/// counter shape only, see EDUCATION_IMPORT_COUNTERS_PROVENANCE.md.
fn rejected_one_education() -> String {
    include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/live_education_w7_baddate_sanitized.xml"
    )
    .to_string()
}

/// The licensed 7.1 Silver answer to a rejected single voucher, committed byte
/// for byte (`single-import-missing-ledger`, 2026-10-02): CREATED 0,
/// EXCEPTIONS 1, one LINEERROR naming a ledger the book did not hold. Only the
/// answer is borrowed; the voucher posted here is this suite's own.
fn rejected_one_silver() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/single-import-missing-ledger.utf16le.xml"
    ))
}

/// Posts the captured single-voucher batch with `answer` as Tally's answer to
/// the POST, the marks after it unmoved and an empty window: Tally created
/// nothing.
async fn post_single_rejected(answer: String) -> Value {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(answer)));
    plans.push(xml(company_marks(10, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(empty_collection(), 10));
    let expected_requests = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    assert_eq!(sent(simulator).len(), expected_requests, "{posted}");
    posted
}

fn assert_reported_not_created(posted: &Value) {
    let result = &posted["structuredContent"]["result"];
    assert_eq!(posted["isError"], json!(true), "{posted}");
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{posted}"
    );
    assert_eq!(result["counts"]["posted_verified"], 0, "{posted}");
    assert_eq!(result["counts"]["not_found"], 0, "{posted}");
    // Only the status a voucher moved to is counted: none moved to
    // sent_not_attributed.
    assert_eq!(
        result["counts"].get("sent_not_attributed"),
        None,
        "{posted}"
    );
    assert_eq!(
        result["counts"]["tally_reported_not_created"], 1,
        "{posted}"
    );
    // Tally created nothing, so the post is not bound to its span, and its
    // first line names Tally's answer as the cause (#1108).
    assert_eq!(result["post_span_binding"]["state"], "refused", "{posted}");
    assert_eq!(
        result["post_span_binding"]["summary"],
        "Tally reported that this post created none of its vouchers: follow each voucher's next step.",
        "{posted}"
    );
    let voucher = &result["vouchers"][0];
    assert_eq!(voucher["status"], "tally_reported_not_created", "{posted}");
    let next_step = voucher["next_step"].as_str().expect("a next step");
    assert_eq!(
        Some(next_step),
        super::super::verification::plain_next_step("tally_reported_not_created"),
        "{posted}"
    );
    // Safety phrases, pinned before any shortening.
    for phrase in [
        "Tally reported this voucher as not created",
        "will not send this saved voucher again",
        "do not import it again through Tally's Import menu",
        // The person settles the batch; it is never sent again (#1709).
        "call acknowledge_post_review with doubt not_created",
        "a dialog you cannot answer",
    ] {
        assert!(next_step.contains(phrase), "{phrase}: {next_step}");
    }
    // It sends no one to key the voucher into Tally (#1709).
    assert!(!next_step.contains("voucher entry screen"), "{next_step}");
}

/// A single voucher Tally rejected (Education answer) reads as not created by
/// Tally, with the next step that says so.
#[tokio::test]
async fn a_rejected_single_voucher_reads_as_not_created_on_the_education_answer_shape() {
    let posted = post_single_rejected(rejected_one_education()).await;
    assert_eq!(
        posted["structuredContent"]["result"]["dispatch"]["counters"]["created"],
        0
    );
    assert_reported_not_created(&posted);
}

/// The same on licensed 7.1 Silver's own answer.
#[tokio::test]
async fn a_rejected_single_voucher_reads_as_not_created_on_the_silver_answer() {
    let posted = post_single_rejected(rejected_one_silver()).await;
    assert_eq!(
        posted["structuredContent"]["result"]["dispatch"]["counters"]["created"],
        0
    );
    assert_reported_not_created(&posted);
}

/// A later `verify_import` never reads a voucher as not created: by then
/// someone may have entered it by hand and edited it, so a voucher it cannot
/// find is `sent_not_attributed`. Its next step says what the post's saved
/// answer reported when the voucher was sent, and to look for it in Tally
/// before entering it by hand. The summary line is the one for a post that
/// could not be confirmed.
#[tokio::test]
async fn a_rejected_single_voucher_verified_later_keeps_its_status_and_says_what_tally_reported() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(rejected_one_silver())));
    plans.push(xml(company_marks(10, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(empty_collection(), 10));
    let post_requests = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(sent(simulator).len(), post_requests, "{posted}");
    assert_reported_not_created(&posted);
    // The later check runs against its own simulator; a dispatched batch
    // verifies only on the origin it recorded, so the journal moves with it.
    let later_plans = span_readback(empty_collection(), 10);
    let expected_requests = later_plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(later_plans)).unwrap();
    let later_server = server_at(simulator.address(), directory.path());
    let origin = super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let later_origin =
        super::super::super::canonical_loopback_origin(&later_server.settings.endpoint).unwrap();
    let text = String::from_utf8(journal(directory.path())).unwrap();
    fs::write(
        directory.path().join("agent-import-ledger.jsonl"),
        text.replace(&origin, &later_origin),
    )
    .unwrap();
    let later = later_server.call_tool("verify_import", args).await;
    assert_eq!(sent(simulator).len(), expected_requests, "{later}");
    let result = &later["structuredContent"]["result"];
    assert_eq!(later["isError"], json!(true), "{later}");
    assert_eq!(result["counts"]["sent_not_attributed"], 1, "{later}");
    assert_eq!(
        result["counts"].get("tally_reported_not_created"),
        None,
        "{later}"
    );
    let voucher = &result["unverified_vouchers"][0];
    assert_eq!(voucher["status"], "sent_not_attributed", "{later}");
    assert_eq!(
        voucher["next_step"],
        super::super::verification::REPORTED_NOT_CREATED_WHEN_SENT_NEXT_STEP,
        "{later}"
    );
    assert_eq!(result["post_span_binding"]["state"], "refused", "{later}");
    assert_eq!(
        result["post_span_binding"]["summary"],
        "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open: check its vouchers in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.",
        "{later}"
    );
}

// A batch that lands partly (the batch-conditions lab plan, condition 2c).
// The POST is answered by the live response to a three-voucher import whose
// second voucher Tally rejected (`partial-import-missing-ledger`, captured
// 2026-10-02): CREATED 2, ERRORS 0, EXCEPTIONS 1, one LINEERROR. Bridge's own
// path refuses a missing ledger at build, so the batch here names ledgers the
// catalogue holds; the rejection stands for one Tally makes after approval (a
// ledger removed in Tally's screens meanwhile). The LINEERROR names the
// captured run's ledger, which this batch does not carry: §9.2 says its text
// is not a reliable cause, and no verdict reads it. The capture was three
// Payments in another synthetic lab company; this batch is three Journals in
// the harness's captured company, and the window reuses the capture's
// MasterIDs (LASTVCHID 1746). The counter check refuses the binding before
// anything that depends on the voucher type or the company.

/// The captured live answer to an import that created two of three vouchers.
fn created_two_of_three() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/partial-import-missing-ledger.utf16le.xml"
    ))
}

const PARTIAL_AMOUNTS: [&str; 3] = ["12.61", "13.61", "14.61"];

/// `saved_captured_line`'s Journal three times, each with its own amount, as
/// one batch: the second (13.61) is the one Tally rejects.
fn saved_partial_batch(server: &Server) -> (ImportLedgerLine, Value) {
    saved_journal_batch(server, &PARTIAL_AMOUNTS)
}

/// `saved_captured_line`'s Journal once for each of `amounts`, as one batch.
fn saved_journal_batch(server: &Server, amounts: &[&str]) -> (ImportLedgerLine, Value) {
    let mut line = saved_captured_line(server);
    let template = line.vouchers[0].clone();
    line.vouchers = amounts
        .iter()
        .enumerate()
        .map(|(index, amount)| {
            let mut voucher = template.clone();
            voucher.bridge_txn_id = format!("partial-{}", index + 1);
            voucher
                .entries
                .iter_mut()
                .for_each(|entry| entry.amount = ImportAmount::parse(amount).unwrap());
            voucher
        })
        .collect();
    line.txn_ids = line
        .vouchers
        .iter()
        .map(|voucher| voucher.bridge_txn_id.clone())
        .collect();
    let rendered = render_import_xml(
        &crate::synthetic_company_name("WR2 Unicode Lab"),
        &line.vouchers,
        &line.batch_id,
    );
    line.sha256 = sha256_hex(rendered.as_bytes());
    bind_to_captured_catalogue(&mut line);
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
    let args = json!({"company_guid":GUID,"batch_id":line.batch_id});
    (line, args)
}

/// The window after a post of `saved_partial_batch`: the captured posted
/// Journal, untagged, once for each of `copies` (amount, ALTERID, MASTERID).
/// Each copy's named changes: the amount (both entries), ALTERID, and MASTERID
/// with the GUID and REMOTEID suffixes to match: the window's MasterIDs are
/// derived by named edits from the Payment capture. Each copy's VCHKEY suffix
/// is set to its MasterID only to keep the keys distinct: it is a synthetic
/// value, not derived from the capture.
fn window_of(copies: &[(&str, u64, u64)]) -> String {
    let body = untagged_posted_journal();
    let start = body.find("<VOUCHER ").expect("the capture holds a voucher");
    // Searched from the voucher on: CMPINFO's `<VOUCHER>12</VOUCHER>` count
    // closes first.
    let end = start
        + body[start..]
            .find("</VOUCHER>")
            .expect("the voucher closes")
        + "</VOUCHER>".len();
    let voucher = &body[start..end];
    let copy = |amount: &str, alter_id: u64, master_id: u64| {
        let copy = replaced_once(voucher, ">-12.61<", &format!(">-{amount}<"));
        let copy = replaced_once(&copy, ">12.61<", &format!(">{amount}<"));
        let copy = replaced_once(
            &copy,
            "<ALTERID TYPE=\"Number\"> 11</ALTERID>",
            &format!("<ALTERID TYPE=\"Number\"> {alter_id}</ALTERID>"),
        );
        let copy = replaced_once(
            &copy,
            "<MASTERID TYPE=\"Number\"> 295</MASTERID>",
            &format!("<MASTERID TYPE=\"Number\"> {master_id}</MASTERID>"),
        );
        let copy = copy.replace(
            &format!("{GUID}-00000127"),
            &format!("{GUID}-{master_id:08x}"),
        );
        replaced_once(
            &copy,
            &format!("{GUID}-0000b4bf:00000008"),
            &format!("{GUID}-0000b4bf:{master_id:08x}"),
        )
    };
    let all = copies
        .iter()
        .map(|(amount, alter_id, master_id)| copy(amount, *alter_id, *master_id))
        .collect::<Vec<_>>()
        .join("\n    ");
    format!("{}{}{}", &body[..start], all, &body[end..])
}

/// The window after the partial post: the first and third vouchers, as
/// ALTERIDs 11 and 12, inside the span (10, 12] the marks give, and MasterIDs
/// 1745 and 1746, the captured response's LASTVCHID being 1746.
fn partial_window() -> String {
    window_of(&[
        (PARTIAL_AMOUNTS[0], 11, 1745),
        (PARTIAL_AMOUNTS[2], 12, 1746),
    ])
}

/// The captured answer is what the test says it is.
#[test]
fn the_partial_post_answer_parses_as_two_created_and_one_exception() {
    let outcome = parse_import_outcome(&created_two_of_three()).expect("the answer parses");
    assert_eq!(outcome.counters().created, 2);
    assert_eq!(outcome.counters().errors, 0);
    assert_eq!(outcome.counters().exceptions, 1);
    assert_eq!(outcome.counters().line_error_count, 1);
    assert_eq!(outcome.last_vch_id(), Some(1746));
    assert!(!import_outcome_is_clean(Some(&outcome), 3));
    // Not clean even against the number it did create: the exception decides.
    assert!(!import_outcome_is_clean(Some(&outcome), 2));
}

/// A batch that lands partly is loud and never verified: the binding is
/// refused on the counters and journaled once; the two vouchers that landed
/// are matched by content only; the one that did not is never read as absent.
/// Every guard of the one refused voucher's name holds (one exception, the mark
/// stepped by the two created, the master mark unmoved, the other two found
/// once each, and it equals neither in content), so the post's own readback
/// names it as not created (bridge#1108).
#[tokio::test]
async fn a_batch_that_lands_partly_is_never_verified_and_shows_which_rows_landed() {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_two_of_three())));
    // The POST is the last request of the dispatch (see `after_approval`).
    let post_at = plans.len() - 1;
    plans.push(xml(company_marks(12, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(partial_window(), 12));
    let expected_requests = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_partial_batch(&server);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    // Every scripted answer was asked for, and nothing more.
    let observed = sent(simulator);
    assert_eq!(observed.len(), expected_requests, "{posted}");
    // The POST carried exactly the saved batch, rendered with the REMOTEIDs
    // its dispatch intent journaled before the send.
    let intent = dispatch_intent(directory.path());
    let recorded_sha = intent["native_request_sha256"].as_str().unwrap();
    assert_eq!(observed[post_at].request_body_sha256, recorded_sha);
    let remote_ids = intent["native_remote_ids"]
        .as_array()
        .expect("a batch intent journals one REMOTEID per voucher")
        .iter()
        .map(|id| Uuid::parse_str(id.as_str().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(remote_ids.len(), 3);
    let rendered = native_post_request(&line, RemoteIds::from_ids(remote_ids)).unwrap();
    assert_eq!(rendered.request_sha256, recorded_sha);
    assert_eq!(posted["isError"], json!(true), "{posted}");
    let result = &posted["structuredContent"]["result"];
    assert_eq!(result["post_span_binding"]["state"], "refused", "{posted}");
    assert_eq!(
        result["post_span_binding"]["code"], "span_counters_not_clean",
        "{posted}"
    );
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{posted}"
    );
    assert_eq!(
        result["dispatch"]["response_state"], "response_not_clean",
        "{posted}"
    );
    assert_eq!(result["dispatch"]["counters"]["created"], 2, "{posted}");
    assert_eq!(result["dispatch"]["counters"]["exceptions"], 1, "{posted}");
    assert_eq!(
        result["error"]["code"], "import_reconciliation_required",
        "{posted}"
    );
    assert_eq!(result["counts"]["posted_verified"], 0, "{posted}");
    assert_eq!(result["counts"]["matching_content_observed"], 2, "{posted}");
    assert_eq!(
        result["counts"]["tally_reported_not_created"], 1,
        "{posted}"
    );
    // Two of three are matched by content: the first line says so, and never
    // that they are this post's (#1039).
    assert_eq!(
        result["post_span_binding"]["summary"],
        "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open. For some vouchers it sent, the book holds a voucher with the same date, voucher type and ledger entries, but ComplyEaze Bridge cannot tell whether that one is this post's: check each voucher in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.",
        "{posted}"
    );
    assert_eq!(result["counts"]["not_found"], 0, "{posted}");
    // Which rows landed, by transaction id: each matched by the content it
    // carries (its amount), never by position.
    let voucher = |id: &str| {
        result["vouchers"]
            .as_array()
            .expect("the result lists its vouchers")
            .iter()
            .find(|voucher| voucher["bridge_txn_id"] == id)
            .unwrap_or_else(|| panic!("{id} is listed: {posted}"))
            .clone()
    };
    for (id, alter_id, master_id) in [("partial-1", 11, "1745"), ("partial-3", 12, "1746")] {
        let landed = voucher(id);
        assert_eq!(
            landed["status"], "matching_content_observed",
            "{id}: {landed}"
        );
        assert_eq!(landed["alter_id"], alter_id, "{id}: {landed}");
        assert_eq!(landed["master_id"], master_id, "{id}: {landed}");
        assert_eq!(landed["diffs"], json!([]), "{id}: {landed}");
        // A row matched by content has no next step, and the lead does not
        // promise one for it.
        assert!(landed.get("next_step").is_none(), "{id}: {landed}");
    }
    assert_eq!(
        voucher("partial-2")["status"],
        "tally_reported_not_created",
        "{posted}"
    );
    assert_eq!(
        voucher("partial-2")["next_step"],
        super::super::verification::REFUSED_IN_PART_NEXT_STEP,
        "{posted}"
    );
    assert_eq!(
        result["counts"]
            .get("sent_not_attributed")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        0,
        "{posted}"
    );
    // The headline counts them voucher by voucher: matching content is not
    // confirmation, so none of the three is confirmed.
    assert_batch_counts(
        &posted,
        3,
        0,
        &[
            ("matching_content_observed", 2),
            ("tally_reported_not_created", 1),
        ],
    );
    assert_eq!(
        batch_headline(&posted)["lead"],
        "0 of 3 vouchers of this batch are confirmed in Tally. 3 are not: check each in Tally before doing anything else with it; each row says what was found, and gives a next step where there is one. ComplyEaze Bridge will not send this saved batch again.",
        "{posted}"
    );
    let verdicts = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|record| record["record_type"] == "post_span_verdict")
        .collect::<Vec<_>>();
    assert_eq!(verdicts.len(), 1, "{verdicts:?}");
    assert_eq!(verdicts[0]["binding_refusal"], "span_counters_not_clean");
}

// bridge#1108, the batch case: a batch Tally rejected whole. Its post's own
// answer says Tally created none of the vouchers sent, each an exception, and
// the company's voucher mark measurably did not move, so every voucher is
// reported as not created by Tally.

/// The captured live answer to an import of three vouchers, each naming a
/// different missing ledger (`batch-import-all-missing-ledgers`, 2026-10-03):
/// CREATED 0, EXCEPTIONS 3, one LINEERROR. Only the answer is borrowed; the
/// batch posted here is this suite's own three Journals.
fn rejected_all_three() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/batch-import-all-missing-ledgers.utf16le.xml"
    ))
}

/// Posts the three-Journal batch with `answer` as Tally's answer to the POST,
/// the voucher mark read after it at `after_mark` (10 before) and an empty
/// window, and asserts that every scripted answer was asked for.
async fn post_batch_rejected(answer: String, after_mark: u64) -> Value {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(answer)));
    plans.push(xml(company_marks(after_mark, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(empty_collection(), after_mark));
    let expected_requests = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_partial_batch(&server);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    assert_eq!(sent(simulator).len(), expected_requests, "{posted}");
    posted
}

/// A post whose answer from Tally does not parse is not clean, as the post
/// reads it: its vouchers' line drops the edit example too (bridge#1108).
#[tokio::test]
async fn a_post_whose_answer_does_not_parse_drops_the_edit_example() {
    let posted = post_batch_rejected("not an import answer".to_string(), 10).await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["response_state"], "response_not_clean",
        "{posted}"
    );
    assert_eq!(result["counts"]["sent_not_attributed"], 3, "{posted}");
    let steps = result["vouchers"]
        .as_array()
        .expect("the result lists its vouchers")
        .iter()
        .map(|voucher| voucher["next_step"].as_str().unwrap_or_default())
        .collect::<Vec<_>>();
    let unclean = super::super::verification::SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP;
    assert_eq!(steps, [unclean; 3], "{posted}");
}

#[tokio::test]
async fn a_batch_tally_rejected_whole_reads_as_not_created_by_tally() {
    let posted = post_batch_rejected(rejected_all_three(), 10).await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(posted["isError"], json!(true), "{posted}");
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{posted}"
    );
    assert_eq!(result["dispatch"]["counters"]["created"], 0, "{posted}");
    assert_eq!(result["dispatch"]["counters"]["exceptions"], 3, "{posted}");
    assert_eq!(result["counts"]["posted_verified"], 0, "{posted}");
    assert_eq!(result["counts"]["not_found"], 0, "{posted}");
    assert_eq!(
        result["counts"].get("sent_not_attributed"),
        None,
        "{posted}"
    );
    assert_eq!(
        result["counts"]["tally_reported_not_created"], 3,
        "{posted}"
    );
    assert_eq!(
        result["post_span_binding"]["summary"],
        "Tally reported that this post created none of its vouchers: follow each voucher's next step.",
        "{posted}"
    );
    let vouchers = result["vouchers"].as_array().expect("the vouchers");
    assert_eq!(vouchers.len(), 3, "{posted}");
    for voucher in vouchers {
        assert_eq!(voucher["status"], "tally_reported_not_created", "{posted}");
        assert_eq!(
            voucher["next_step"].as_str(),
            super::super::verification::plain_next_step("tally_reported_not_created"),
            "{posted}"
        );
    }
    assert_batch_counts(&posted, 3, 0, &[("tally_reported_not_created", 3)]);
}

/// Posts the three-Journal batch with `answer` as Tally's answer to the POST,
/// the voucher mark read after it at `after_mark` (10 before) and `window` as
/// the book for its dates, then checks it again with `verify_import` against
/// a simulator of its own, the book unchanged (the journal's origin moved to
/// it, since a dispatched batch verifies only on the origin it recorded).
/// Returns the later check's answer.
async fn batch_posted_then_verified_later(
    answer: String,
    after_mark: u64,
    window: String,
) -> Value {
    batch_posted_then_verified_later_with(answer, after_mark, window, true).await
}

/// As `batch_posted_then_verified_later`; with `keep_step_record` false, the
/// record of the post's durable checks is removed before the later check, as
/// for a batch posted before such records existed.
async fn batch_posted_then_verified_later_with(
    answer: String,
    after_mark: u64,
    window: String,
    keep_step_record: bool,
) -> Value {
    let mut plans = before_approval();
    plans.extend(after_approval(xml(answer)));
    plans.push(xml(company_marks(after_mark, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(window.clone(), after_mark));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_partial_batch(&server);
    let _ = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    let _ = sent(simulator);
    if !keep_step_record {
        // The step verdict is kept in the check and copied into the verdict
        // written once beside it (#911): both go, or the step still reads.
        let imports = server.imports_dir().unwrap();
        for record in ["masters_check", "masters_verdict"] {
            fs::remove_file(imports.join(format!("{}.{record}.json", line.batch_id)))
                .expect("the post recorded its checks and their verdict");
        }
    }
    let later_plans = span_readback(window, after_mark);
    let expected_requests = later_plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(later_plans)).unwrap();
    let later_server = server_at(simulator.address(), directory.path());
    let origin = super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let later_origin =
        super::super::super::canonical_loopback_origin(&later_server.settings.endpoint).unwrap();
    let text = String::from_utf8(journal(directory.path())).unwrap();
    fs::write(
        directory.path().join("agent-import-ledger.jsonl"),
        text.replace(&origin, &later_origin),
    )
    .unwrap();
    let later = later_server.call_tool("verify_import", args).await;
    assert_eq!(sent(simulator).len(), expected_requests, "{later}");
    later
}

/// The next step of each voucher a later check does not find, and the
/// summary line of that check.
fn later_next_steps(later: &Value) -> (Vec<String>, String) {
    let result = &later["structuredContent"]["result"];
    let steps = result["unverified_vouchers"]
        .as_array()
        .expect("the unverified vouchers")
        .iter()
        .filter(|voucher| voucher["status"] == "sent_not_attributed")
        .map(|voucher| {
            voucher["next_step"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    let summary = result["post_span_binding"]["summary"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    (steps, summary)
}

const LATER_SUMMARY: &str = "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open: check its vouchers in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.";

/// A batch Tally rejected whole, checked again later with the book unchanged:
/// no voucher is read as not created, each keeps `sent_not_attributed`, and
/// each next step says what Tally reported when the voucher was sent. The
/// summary line is the one for a post that could not be confirmed.
#[tokio::test]
async fn a_batch_rejected_whole_verified_later_says_what_tally_reported_of_each_voucher() {
    let later =
        batch_posted_then_verified_later(rejected_all_three(), 10, empty_collection()).await;
    let result = &later["structuredContent"]["result"];
    assert_eq!(later["isError"], json!(true), "{later}");
    assert_eq!(result["counts"]["sent_not_attributed"], 3, "{later}");
    assert_eq!(
        result["counts"].get("tally_reported_not_created"),
        None,
        "{later}"
    );
    let (steps, summary) = later_next_steps(&later);
    assert_eq!(
        steps,
        [super::super::verification::REPORTED_NOT_CREATED_WHEN_SENT_NEXT_STEP; 3],
        "{later}"
    );
    assert_eq!(summary, LATER_SUMMARY, "{later}");
}

/// The same batch when the voucher mark moved by one across the post (the
/// later check reads the mark where the post left it): the post claimed
/// nothing about any voucher, and a later check claims nothing either. Each
/// voucher keeps the line that says to check in Tally, without the edit
/// example, because the saved answer was not clean.
#[tokio::test]
async fn a_batch_rejected_whole_whose_mark_moved_is_not_described_by_a_later_check() {
    let later =
        batch_posted_then_verified_later(rejected_all_three(), 11, empty_collection()).await;
    let result = &later["structuredContent"]["result"];
    assert_eq!(result["counts"]["sent_not_attributed"], 3, "{later}");
    let (steps, summary) = later_next_steps(&later);
    // The saved answer was not clean, so the line drops the edit example.
    let unclean = super::super::verification::SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP;
    assert_eq!(steps, [unclean; 3], "{later}");
    assert_eq!(summary, LATER_SUMMARY, "{later}");
}

/// A batch rejected whole whose post left no record of its checks: a later
/// check has no verdict on the voucher step to read, so it claims nothing.
#[tokio::test]
async fn a_batch_rejected_whole_with_no_step_record_is_not_described_by_a_later_check() {
    let later =
        batch_posted_then_verified_later_with(rejected_all_three(), 10, empty_collection(), false)
            .await;
    let result = &later["structuredContent"]["result"];
    assert_eq!(result["counts"]["sent_not_attributed"], 3, "{later}");
    let (steps, _) = later_next_steps(&later);
    // The saved answer was not clean, so the line drops the edit example.
    let unclean = super::super::verification::SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP;
    assert_eq!(steps, [unclean; 3], "{later}");
}

/// A batch that landed partly, checked again later: the voucher that is not
/// found keeps the line that says to check in Tally, without the edit example
/// (the saved answer was not clean), and adds how many vouchers Tally's answer
/// reported as not created. A count does not say which voucher Tally rejected,
/// so the line says it cannot, and the voucher stays `sent_not_attributed`.
#[tokio::test]
async fn a_partly_created_batch_verified_later_adds_the_count_to_the_earlier_line() {
    let later =
        batch_posted_then_verified_later(created_two_of_three(), 12, partial_window()).await;
    let result = &later["structuredContent"]["result"];
    assert_eq!(result["counts"]["sent_not_attributed"], 1, "{later}");
    assert_eq!(
        result["counts"].get("tally_reported_not_created"),
        None,
        "{later}"
    );
    let (steps, _) = later_next_steps(&later);
    assert_eq!(steps, [partly_created_next_step()], "{later}");
}

/// The next step of the one voucher of the partial batch that is not found: the
/// line after an answer that was not clean, then the count Tally reported
/// (one of three) and that which voucher it was is not known.
fn partly_created_next_step() -> String {
    format!(
        "{} {}",
        super::super::verification::SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP,
        super::super::verification::partly_created_sentence(1, 3)
    )
}

// bridge#1108, the refused voucher named: rows R0, R1 and R2 (captured 12 Nov
// 2026, `agent/partial-landing-rows/PROVENANCE.md`). Each row posted the same
// three Journals in another order; Tally refused the one with a Stock-in-Hand
// ledger and created the other two. The captured bytes are another synthetic
// book's, so they are read through this harness's company: the book's name,
// GUID, voucher date and ledger names are replaced by this harness's, each
// substitution counted (`rows_substituted`). The marks, MasterIDs, AlterIDs,
// voucher numbers, narrations, amounts, sides, the order of the rows and Tally's
// answer are as captured.

/// The lab book of rows R0 to R2, as its captured answers name it.
const ROWS_BOOK_NAME: &str = "BRIDGE STOCK CREATE LAB";
const ROWS_BOOK_GUID: &str = "bac2b5e9-ada9-43c0-b8f8-a2812a813fa1";
/// The rows' voucher date, and the date in this harness's company's books that
/// stands for it (the book of rows R0 to R2 begins before this company's).
const ROWS_DATE: &str = "20250414";
const ROWS_HARNESS_DATE: &str = "20260907";
/// Each ledger of the rows and the ledger of this harness's catalogue that
/// stands for it. The Stock-in-Hand ledger is only ever sent: Tally refused it.
const ROWS_LEDGERS: [(&str, &str); 3] = [
    ("A2 Expense", "WR2 Sales"),
    ("A1 Capital", "Cash"),
    ("A1 Closing Stock", "Bridge Nested Debtor WR4"),
];

/// A captured row of the lab plan.
#[derive(Clone, Copy, Debug)]
enum LabRow {
    /// First, stock leg, third: the refused voucher sent second.
    R0,
    /// Stock leg, first, third: sent first.
    R1,
    /// First, third, stock leg: sent last.
    R2,
}

impl LabRow {
    /// The import request Bridge sent in this row, as captured.
    fn request(self) -> String {
        captured(match self {
            Self::R0 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r0-import.request.utf16le.xml").as_slice(),
            Self::R1 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r1-import.request.utf16le.xml").as_slice(),
            Self::R2 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r2-import.request.utf16le.xml").as_slice(),
        })
    }

    /// The company marks read just before the import, as captured.
    fn marks_before(self) -> String {
        captured(match self {
            Self::R0 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r0-marks-before.utf16le.xml").as_slice(),
            Self::R1 | Self::R2 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r1-r2-marks-before.utf16le.xml").as_slice(),
        })
    }

    /// The company marks read just after the import, as captured.
    fn marks_after(self) -> String {
        captured(match self {
            Self::R0 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r0-marks-after.utf16le.xml").as_slice(),
            Self::R1 | Self::R2 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r1-r2-marks-after.utf16le.xml").as_slice(),
        })
    }

    /// The verification read just after the import, as captured.
    fn window_after(self) -> String {
        captured(match self {
            Self::R0 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r0-verification-after.utf16le.xml").as_slice(),
            Self::R1 | Self::R2 => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/partial-landing-rows/partial-landing-r1-r2-verification-after.utf16le.xml").as_slice(),
        })
    }

    /// The transaction id of the voucher Tally refused in this row.
    fn refused(self) -> &'static str {
        "row-stock-leg"
    }
}

/// Tally's captured answer to each row's import: CREATED 2, EXCEPTIONS 1, every
/// other counter 0, one LINEERROR naming the refused ledger.
fn rows_answer() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/import_post_partial_landing_p2_live.utf16le.xml"
    ))
}

/// `text` with each `(from, to, count)` applied: `from` must occur exactly
/// `count` times, so a substitution never misses or overreaches silently.
fn rows_substituted(mut text: String, swaps: &[(&str, &str, usize)]) -> String {
    for (from, to, count) in swaps {
        assert_eq!(text.matches(from).count(), *count, "{from}");
        text = text.replace(from, to);
    }
    text
}

/// DERIVED, not Tally's bytes: a captured marks answer of the rows with the
/// book's name and GUID replaced by this harness's company's, each once. The
/// voucher and master marks are as captured.
fn rows_marks(captured: String) -> String {
    rows_substituted(
        captured,
        &[
            (
                &format!("COMPANY NAME=\"{ROWS_BOOK_NAME}\""),
                "COMPANY NAME=\"WR2 Unicode Lab\"",
                1,
            ),
            (ROWS_BOOK_GUID, GUID, 1),
        ],
    )
}

/// DERIVED, not Tally's bytes: a captured verification answer of the rows with
/// the book's GUID (in each voucher's GUID, REMOTEID and VCHKEY: 6 places), the
/// voucher date (DATE and EFFECTIVEDATE of each: 4 places) and the two ledgers
/// it names (2 places each) replaced by this harness's.
fn rows_window(captured: String) -> String {
    rows_substituted(
        captured,
        &[
            (ROWS_BOOK_GUID, GUID, 6),
            (ROWS_DATE, ROWS_HARNESS_DATE, 4),
            (ROWS_LEDGERS[0].0, ROWS_LEDGERS[0].1, 2),
            (ROWS_LEDGERS[1].0, ROWS_LEDGERS[1].1, 2),
        ],
    )
}

/// The text between the first `open` and the `close` after it in `text`.
fn rows_between<'a>(text: &'a str, open: &str, close: &str) -> &'a str {
    let start = text.find(open).unwrap_or_else(|| panic!("{open}")) + open.len();
    let end = start
        + text[start..]
            .find(close)
            .unwrap_or_else(|| panic!("{close}"));
    &text[start..end]
}

/// The batch a row sent, read from its captured import request in the order
/// sent: each voucher's narration, and each entry's ledger (as this harness
/// names it), amount and side. The transaction id names the voucher by its
/// narration's last words.
fn rows_batch(request: &str) -> Vec<ImportVoucher> {
    let vouchers = request.split("<VOUCHER ").skip(1).collect::<Vec<_>>();
    assert_eq!(vouchers.len(), 3, "{request}");
    vouchers
        .into_iter()
        .map(|voucher| {
            assert_eq!(rows_between(voucher, "<DATE>", "</DATE>"), ROWS_DATE);
            assert_eq!(
                rows_between(voucher, "<VOUCHERTYPENAME>", "</VOUCHERTYPENAME>"),
                "Journal"
            );
            let narration = rows_between(voucher, "<NARRATION>", "</NARRATION>");
            let id = narration
                .strip_prefix("Row 1108-P2 ")
                .expect("a row narration")
                .replace(' ', "-");
            let entries = voucher
                .split("<ALLLEDGERENTRIES.LIST>")
                .skip(1)
                .map(|entry| {
                    let ledger = rows_between(entry, "<LEDGERNAME>", "</LEDGERNAME>");
                    let ledger = ROWS_LEDGERS
                        .iter()
                        .find(|(row, _)| *row == ledger)
                        .unwrap_or_else(|| panic!("{ledger}"))
                        .1;
                    let amount = rows_between(entry, "<AMOUNT>", "</AMOUNT>");
                    let side = match rows_between(entry, "<ISDEEMEDPOSITIVE>", "</ISDEEMEDPOSITIVE>") {
                        "Yes" => "Dr",
                        "No" => "Cr",
                        other => panic!("{other}"),
                    };
                    json!({"ledger": ledger, "amount": amount.trim_start_matches('-'), "side": side})
                })
                .collect::<Vec<_>>();
            assert_eq!(entries.len(), 2, "{voucher}");
            serde_json::from_value(json!({
                "bridge_txn_id": format!("row-{id}"),
                "date": ROWS_HARNESS_DATE,
                "voucher_type": "Journal",
                "narration": narration,
                "reference": null,
                "voucher_number": null,
                "entries": entries,
            }))
            .unwrap()
        })
        .collect()
}

/// `vouchers` saved as one built batch of this harness's company, built at the
/// marks the rows read before the import (voucher mark 1, master mark 213).
fn saved_rows_batch(server: &Server, vouchers: Vec<ImportVoucher>) -> (ImportLedgerLine, Value) {
    let line = saved_captured_line_edited(server, |line| {
        line.batch_id = "bridge-00000000-0000-4000-8000-000000000002".to_string();
        line.txn_ids = vouchers
            .iter()
            .map(|voucher| voucher.bridge_txn_id.clone())
            .collect();
        line.vouchers = vouchers;
        line.pre_import_mark = serde_json::from_value(
            json!({"kind":"company_high_water","value":1,"master_value":213}),
        )
        .unwrap();
    });
    let args = json!({"company_guid":GUID,"batch_id":line.batch_id});
    (line, args)
}

/// Every read `post_import` makes before it asks for approval, as
/// `before_approval`, with every company marks read answered by `marks`.
fn rows_before_approval(marks: &str) -> Vec<ScenarioPlan> {
    let mut plans = Vec::new();
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(marks.to_string()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    plans.extend(verified_company());
    plans.extend(paired(catalogue()));
    plans.extend(paired(single_currency()));
    plans.extend(probe());
    plans.extend(numbering_read_of(
        marks.to_string(),
        crate::agent::agent_import::numbering_fixtures::numbering_answers(GUID, &[]),
    ));
    plans
}

/// What the dispatch sends after approval, as `after_approval`, with the marks
/// at binding and the aim snapshot answered by `marks`, then Tally's `answer`.
fn rows_after_approval(marks: &str, answer: String) -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.push(xml(companies()));
    plans.push(xml(marks.to_string()));
    plans.extend(paired(catalogue()));
    plans.extend(paired(single_currency()));
    plans.extend(probe());
    plans.push(xml(companies()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.push(xml(marks.to_string()));
    plans.push(xml(answer));
    plans
}

/// A verification of the posted batch, as `span_readback`, with the marks
/// answered by `marks` and the window twice by `window`.
fn rows_readback(window: &str, marks: &str) -> Vec<ScenarioPlan> {
    let mut plans = probe();
    plans.extend(verified_company());
    plans.extend(paired(marks.to_string()));
    plans.extend(paired(window.to_string()));
    plans.extend(paired(window.to_string()));
    plans.extend(paired(marks.to_string()));
    plans
}

/// What one post of a row is given: the batch, Tally's answer, the marks either
/// side of the import, the window after it, and any reads the post makes
/// between the marks after and the readback.
struct RowsPost {
    vouchers: Vec<ImportVoucher>,
    answer: String,
    marks_before: String,
    marks_after: String,
    window: String,
    after_marks: Vec<ScenarioPlan>,
}

impl RowsPost {
    /// The row as captured, read through this harness's company.
    fn of(row: LabRow) -> Self {
        Self {
            vouchers: rows_batch(&row.request()),
            answer: rows_answer(),
            marks_before: rows_marks(row.marks_before()),
            marks_after: rows_marks(row.marks_after()),
            window: rows_window(row.window_after()),
            after_marks: Vec::new(),
        }
    }
}

/// Posts `post` and returns the post's response; then, for each of `later`
/// times, a `verify_import` of the same batch against its own simulator
/// serving the same readback, and returns those responses too.
async fn post_rows(post: RowsPost, later: usize) -> (Value, Vec<Value>) {
    let mut plans = rows_before_approval(&post.marks_before);
    plans.extend(rows_after_approval(&post.marks_before, post.answer));
    plans.push(xml(post.marks_after.clone()));
    plans.extend(post.after_marks);
    plans.extend(rows_readback(&post.window, &post.marks_after));
    let expected_requests = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_rows_batch(&server, post.vouchers);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args.clone()),
        )
        .await;
    assert_eq!(sent(simulator).len(), expected_requests, "{posted}");
    let mut origin =
        super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let mut verified = Vec::new();
    for _ in 0..later {
        let plans = rows_readback(&post.window, &post.marks_after);
        let expected_requests = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let later_server = server_at(simulator.address(), directory.path());
        let later_origin =
            super::super::super::canonical_loopback_origin(&later_server.settings.endpoint)
                .unwrap();
        let text = String::from_utf8(journal(directory.path())).unwrap();
        fs::write(
            directory.path().join("agent-import-ledger.jsonl"),
            text.replace(&origin, &later_origin),
        )
        .unwrap();
        origin = later_origin;
        let checked = later_server.call_tool("verify_import", args.clone()).await;
        assert_eq!(sent(simulator).len(), expected_requests, "{checked}");
        verified.push(checked);
    }
    (posted, verified)
}

/// A voucher's row of a response's result, by transaction id: in `vouchers`
/// for a post, in `unverified_vouchers` for a `verify_import` page.
fn rows_voucher(response: &Value, id: &str) -> Value {
    let result = &response["structuredContent"]["result"];
    result["vouchers"]
        .as_array()
        .or_else(|| result["unverified_vouchers"].as_array())
        .expect("the result lists its vouchers")
        .iter()
        .find(|voucher| voucher["bridge_txn_id"] == id)
        .unwrap_or_else(|| panic!("{id} is listed: {response}"))
        .clone()
}

/// The row a voucher Tally created reads in the post's own readback, as before
/// this rule: matched by content only, at the captured voucher of `id`.
fn rows_found(id: &str, master_id: u64) -> Value {
    json!({
        "bridge_txn_id": id,
        "status": "matching_content_observed",
        "marker": "accounting_fingerprint",
        "attribution": "not_established",
        "accounting_effective": true,
        "diffs": [],
        "voucher_number": master_id.to_string(),
        "guid": format!("{GUID}-{master_id:08x}"),
        "master_id": master_id.to_string(),
        "alter_id": master_id,
    })
}

/// The post's own readback of `row` names the voucher Tally refused, wherever
/// it was sent, and reads the two Tally created exactly as before.
async fn assert_row_names_the_refused_voucher(row: LabRow) {
    let (posted, _) = post_rows(RowsPost::of(row), 0).await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(posted["isError"], json!(true), "{posted}");
    assert_eq!(
        result["dispatch"]["state"], "reconciliation_required",
        "{posted}"
    );
    assert_eq!(result["dispatch"]["counters"]["created"], 2, "{posted}");
    assert_eq!(result["dispatch"]["counters"]["exceptions"], 1, "{posted}");
    assert_eq!(
        result["post_span_binding"]["code"], "span_counters_not_clean",
        "{posted}"
    );
    let refused = rows_voucher(&posted, row.refused());
    assert_eq!(refused["status"], "tally_reported_not_created", "{posted}");
    assert_eq!(
        refused["next_step"],
        super::super::verification::REFUSED_IN_PART_NEXT_STEP,
        "{posted}"
    );
    assert_eq!(
        rows_voucher(&posted, "row-first"),
        rows_found("row-first", 2)
    );
    assert_eq!(
        rows_voucher(&posted, "row-third"),
        rows_found("row-third", 3)
    );
    assert_eq!(
        result["counts"]["tally_reported_not_created"], 1,
        "{posted}"
    );
    assert_eq!(result["counts"]["matching_content_observed"], 2, "{posted}");
    assert_eq!(result["counts"]["not_found"], 0, "{posted}");
    assert_eq!(
        result["counts"]
            .get("sent_not_attributed")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        0,
        "{posted}"
    );
    assert_batch_counts(
        &posted,
        3,
        0,
        &[
            ("matching_content_observed", 2),
            ("tally_reported_not_created", 1),
        ],
    );
    // The binding's first line is the one for a refused binding with some
    // vouchers matched by content; it does not name the refused voucher.
    assert_eq!(
        result["post_span_binding"]["summary"],
        "ComplyEaze Bridge could not confirm which Tally vouchers this post created, so the batch stays open. For some vouchers it sent, the book holds a voucher with the same date, voucher type and ledger entries, but ComplyEaze Bridge cannot tell whether that one is this post's: check each voucher in Tally before posting any of them again. ComplyEaze Bridge cannot close this batch or amend it.",
        "{posted}"
    );
}

/// Row R0, the refused voucher sent second, on its captured bytes.
#[tokio::test]
async fn row_r0_names_the_voucher_tally_refused_second() {
    assert_row_names_the_refused_voucher(LabRow::R0).await;
}

/// Row R1, the refused voucher sent first, on its captured bytes.
#[tokio::test]
async fn row_r1_names_the_voucher_tally_refused_first() {
    assert_row_names_the_refused_voucher(LabRow::R1).await;
}

/// Row R2, the refused voucher sent last, on its captured bytes.
#[tokio::test]
async fn row_r2_names_the_voucher_tally_refused_last() {
    assert_row_names_the_refused_voucher(LabRow::R2).await;
}

/// The batch each row sent is the captured order, so the three rows differ in
/// where the refused voucher stands.
#[test]
fn the_rows_send_the_refused_voucher_second_first_and_last() {
    let order = |row: LabRow| {
        rows_batch(&row.request())
            .into_iter()
            .map(|voucher| voucher.bridge_txn_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        order(LabRow::R0),
        ["row-first", "row-stock-leg", "row-third"]
    );
    assert_eq!(
        order(LabRow::R1),
        ["row-stock-leg", "row-first", "row-third"]
    );
    assert_eq!(
        order(LabRow::R2),
        ["row-first", "row-third", "row-stock-leg"]
    );
}

/// The refused voucher reads as before this rule: `sent_not_attributed`, with
/// `step` as its next step; the two Tally created read as before.
fn assert_row_declines(posted: &Value, step: &str) {
    let result = &posted["structuredContent"]["result"];
    let refused = rows_voucher(posted, "row-stock-leg");
    assert_eq!(refused["status"], "sent_not_attributed", "{posted}");
    assert_eq!(refused["next_step"], step, "{posted}");
    assert_eq!(
        result["counts"].get("tally_reported_not_created"),
        None,
        "{posted}"
    );
}

/// The line after an answer that was not clean, with no count.
fn unclean_step() -> &'static str {
    super::super::verification::SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP
}

/// Guard 2, the answer. DERIVED from row R0: Tally's answer with `ERRORS` 1 in
/// place of 0 (one place). An answer counting anything but CREATED and one
/// exception has no count, and no voucher is named.
#[tokio::test]
async fn row_r0_with_an_error_counted_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R0);
    post.answer = rows_substituted(
        post.answer,
        &[("<ERRORS>0</ERRORS>", "<ERRORS>1</ERRORS>", 1)],
    );
    let (posted, _) = post_rows(post, 0).await;
    assert_row_declines(&posted, unclean_step());
    assert_eq!(
        rows_voucher(&posted, "row-first"),
        rows_found("row-first", 2)
    );
}

/// Guard 3, the voucher step. DERIVED from row R0: the voucher mark after the
/// import 4 in place of 3 (one place), so it stepped by 3 for 2 created. No
/// count is given and no voucher is named.
#[tokio::test]
async fn row_r0_whose_voucher_mark_stepped_past_created_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R0);
    post.marks_after = rows_substituted(
        post.marks_after,
        &[(
            "<ALTVCHID TYPE=\"Number\"> 3</ALTVCHID>",
            "<ALTVCHID TYPE=\"Number\"> 4</ALTVCHID>",
            1,
        )],
    );
    let (posted, _) = post_rows(post, 0).await;
    assert_row_declines(&posted, unclean_step());
}

/// Guard 4, the master mark. DERIVED from row R0: the master mark after the
/// import 214 in place of 213 (one place). The post then reads the ledger
/// catalogue again (`masters_after_post`), and finds it unchanged. The count is
/// given as before, and no voucher is named.
#[tokio::test]
async fn row_r0_whose_master_mark_moved_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R0);
    post.marks_after = rows_substituted(
        post.marks_after,
        &[(
            "<ALTMSTID TYPE=\"Number\"> 213</ALTMSTID>",
            "<ALTMSTID TYPE=\"Number\"> 214</ALTMSTID>",
            1,
        )],
    );
    post.after_marks = paired(catalogue());
    let (posted, _) = post_rows(post, 0).await;
    assert_eq!(
        posted["structuredContent"]["result"]["masters_after_post"]["state"], "unchanged",
        "{posted}"
    );
    assert_row_declines(&posted, &partly_created_next_step());
}

/// Guard 5, the readback. DERIVED from row R0: the window after the import
/// without its second voucher (the third Journal), so two vouchers are not
/// found for one exception. Both read as before, with the count.
#[tokio::test]
async fn row_r0_with_two_vouchers_not_found_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R0);
    let start = post.window.rfind("<VOUCHER ").expect("a second voucher");
    let end = post.window.rfind("</VOUCHER>").expect("it closes") + "</VOUCHER>".len();
    assert!(post.window[start..end].contains("Row 1108-P2 third"));
    post.window.replace_range(start..end, "");
    let (posted, _) = post_rows(post, 0).await;
    assert_row_declines(&posted, &partly_created_next_step());
    let third = rows_voucher(&posted, "row-third");
    assert_eq!(third["status"], "sent_not_attributed", "{posted}");
    assert_eq!(
        third["next_step"],
        partly_created_next_step().as_str(),
        "{posted}"
    );
}

/// Guard 6, a split content class. No row captured it. DERIVED from row R0:
/// the stock leg sent as a copy of the first Journal (its entries, amount and
/// narration), so the batch holds two vouchers equal in content and the
/// readback finds one. Either may be the one Tally created, so none is named;
/// the count is given as before.
#[tokio::test]
async fn row_r0_whose_refused_voucher_has_a_twin_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R0);
    let mut twin = post.vouchers[0].clone();
    twin.bridge_txn_id = "row-stock-leg".to_string();
    post.vouchers[1] = twin;
    let (posted, _) = post_rows(post, 0).await;
    assert_row_declines(&posted, &partly_created_next_step());
    // The first Journal took the one row its content matches; its twin found none.
    let first = rows_voucher(&posted, "row-first");
    assert_eq!(first["status"], "matching_content_observed", "{posted}");
    assert_eq!(first["ambiguous_within_batch"], true, "{posted}");
}

/// Guard 5 with twins, the found row differing from its voucher. No row
/// captured it. DERIVED from row R0: the stock leg sent as a copy of the first
/// Journal, as in the twin case above, and the first window row's narration
/// read with " edited" after it (one place), as if edited in Tally after the
/// post. The first Journal is found with a narration difference and its twin
/// is not found; the twin differs from that row by narration only, but either
/// twin may be the one Tally created, so none is named.
#[tokio::test]
async fn row_r0_whose_twin_was_found_with_a_difference_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R0);
    let mut twin = post.vouchers[0].clone();
    twin.bridge_txn_id = "row-stock-leg".to_string();
    post.vouchers[1] = twin;
    post.window = rows_substituted(
        post.window,
        &[(">Row 1108-P2 first<", ">Row 1108-P2 first edited<", 1)],
    );
    let (posted, _) = post_rows(post, 0).await;
    assert_row_declines(&posted, &partly_created_next_step());
    let first = rows_voucher(&posted, "row-first");
    assert_eq!(first["status"], "matching_content_observed", "{posted}");
    assert_eq!(first["diffs"], json!(["narration"]), "{posted}");
}

/// Guards 5 and 6 when the twins differ only in narration; each alone
/// declines it (guard 6 alone is shown by the twin case above). No row captured it.
/// DERIVED from row R1: the stock leg, sent first, carries the first Journal's
/// entries and amount under its own narration. It takes the first Journal's
/// row (a narration difference), and the first Journal reads not found; but
/// that row equals the first Journal in content, so the first may be the
/// voucher Tally created and the stock leg the one it refused. None is named.
#[tokio::test]
async fn row_r1_whose_unfound_voucher_equals_a_found_row_names_no_voucher() {
    let mut post = RowsPost::of(LabRow::R1);
    assert_eq!(post.vouchers[0].bridge_txn_id, "row-stock-leg");
    assert_eq!(post.vouchers[1].bridge_txn_id, "row-first");
    post.vouchers[0].entries = post.vouchers[1].entries.clone();
    let (posted, _) = post_rows(post, 0).await;
    let result = &posted["structuredContent"]["result"];
    let first = rows_voucher(&posted, "row-first");
    assert_eq!(first["status"], "sent_not_attributed", "{posted}");
    assert_eq!(
        first["next_step"],
        partly_created_next_step().as_str(),
        "{posted}"
    );
    let stock_leg = rows_voucher(&posted, "row-stock-leg");
    assert_eq!(stock_leg["status"], "matching_content_observed", "{posted}");
    assert_eq!(stock_leg["diffs"], json!(["narration"]), "{posted}");
    assert_eq!(
        result["counts"].get("tally_reported_not_created"),
        None,
        "{posted}"
    );
}

/// Guard 1: a later `verify_import` of row R0's post never names the voucher.
/// Nothing the post read is journaled as a verdict on it, so the later check
/// reads it `sent_not_attributed`, with the count from the post's saved answer.
#[tokio::test]
async fn row_r0_verified_later_names_no_voucher() {
    let (posted, later) = post_rows(RowsPost::of(LabRow::R0), 1).await;
    assert_eq!(
        rows_voucher(&posted, "row-stock-leg")["status"],
        "tally_reported_not_created",
        "{posted}"
    );
    let later = &later[0];
    let refused = rows_voucher(later, "row-stock-leg");
    assert_eq!(refused["status"], "sent_not_attributed", "{later}");
    assert_eq!(
        refused["next_step"],
        partly_created_next_step().as_str(),
        "{later}"
    );
    assert_eq!(rows_voucher(later, "row-first"), rows_found("row-first", 2));
    assert_eq!(
        later["structuredContent"]["result"]["counts"].get("tally_reported_not_created"),
        None,
        "{later}"
    );
}

/// The same answer with the voucher mark moved by one across the post: Tally
/// said it created nothing, but something changed the book, so nothing is
/// claimed about any voucher.
#[tokio::test]
async fn a_batch_rejected_whole_whose_mark_moved_is_not_labelled() {
    let posted = post_batch_rejected(rejected_all_three(), 11).await;
    let result = &posted["structuredContent"]["result"];
    assert_eq!(posted["isError"], json!(true), "{posted}");
    assert_eq!(result["counts"]["sent_not_attributed"], 3, "{posted}");
    assert_eq!(
        result["counts"].get("tally_reported_not_created"),
        None,
        "{posted}"
    );
    assert_ne!(
        result["post_span_binding"]["summary"],
        "Tally reported that this post created none of its vouchers: follow each voucher's next step.",
        "{posted}"
    );
    assert_batch_counts(&posted, 3, 0, &[("sent_not_attributed", 3)]);
}

// The headline of a post: how the batch ended, counted voucher by voucher.

/// The headline of a response, from its structured content.
fn batch_headline(response: &Value) -> &Value {
    &response["structuredContent"]["headline"]
}

/// A response that sent nothing says nothing about how a batch ended.
fn assert_no_batch_headline(response: &Value) {
    assert!(
        response["structuredContent"].get("headline").is_none(),
        "{response}"
    );
}

/// The headline's typed counts: the batch's vouchers, those confirmed, and for
/// every other status the number given (zero when it is not listed).
fn assert_batch_counts(
    response: &Value,
    vouchers: u64,
    confirmed: u64,
    not_confirmed: &[(&str, u64)],
) {
    let batch = &batch_headline(response)["batch"];
    assert_eq!(batch["vouchers"], vouchers, "{response}");
    assert_eq!(batch["confirmed"], confirmed, "{response}");
    let counts = batch["not_confirmed"]
        .as_object()
        .unwrap_or_else(|| panic!("the headline counts the rest: {response}"));
    for (status, count) in not_confirmed {
        assert_eq!(
            counts.get(*status),
            Some(&json!(count)),
            "{status}: {response}"
        );
    }
    for (status, count) in counts {
        let wanted = not_confirmed
            .iter()
            .find(|(named, _)| named == status)
            .map_or(0, |(_, count)| *count);
        assert_eq!(count, &json!(wanted), "{status}: {response}");
    }
    let sum = confirmed + counts.values().filter_map(Value::as_u64).sum::<u64>();
    assert_eq!(sum, vouchers, "every voucher is counted once: {response}");
}

/// The captured live answer to an import of five Journals that Tally created
/// whole (`post-span-journal-import-response`): CREATED 5, every other counter
/// 0, LASTVCHID 1738. Only the answer is borrowed; the batch posted here is
/// this suite's own five Journals, so their MasterIDs are 1734 to 1738.
fn created_five() -> String {
    captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/post-span-journal-import-response.utf16le.xml"
    ))
}

/// A batch of five that Tally created whole and that reads back whole says so
/// in one headline.
#[tokio::test]
async fn a_clean_batch_of_five_says_all_five_are_confirmed() {
    let amounts = ["12.61", "13.61", "14.61", "15.61", "16.61"];
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_five())));
    plans.push(xml(company_marks(15, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(
        window_of(&[
            (amounts[0], 11, 1734),
            (amounts[1], 12, 1735),
            (amounts[2], 13, 1736),
            (amounts[3], 14, 1737),
            (amounts[4], 15, 1738),
        ]),
        15,
    ));
    let expected_requests = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_journal_batch(&server, &amounts);
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    assert_eq!(sent(simulator).len(), expected_requests, "{posted}");
    let result = &posted["structuredContent"]["result"];
    assert_eq!(posted["isError"], json!(false), "{posted}");
    assert_eq!(result["dispatch"]["state"], "posted_verified", "{posted}");
    assert_eq!(result["counts"]["posted_verified"], 5, "{posted}");
    assert!(result.get("dispatch_record").is_none(), "{posted}");
    assert_batch_counts(&posted, 5, 5, &[]);
    assert_eq!(
        batch_headline(&posted)["batch"]["verdict"],
        "posted_verified",
        "{posted}"
    );
    assert_eq!(
        batch_headline(&posted)["lead"],
        "All 5 vouchers of this batch are confirmed in Tally.",
        "{posted}"
    );
}

/// `verify_import` of the captured batch, never posted by ComplyEaze Bridge,
/// against a book that serves `plans`.
async fn verify_unposted(plans: Vec<ScenarioPlan>) -> Value {
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let verified = server.call_tool("verify_import", args).await;
    let _ = sent(simulator);
    verified
}

/// A batch that was built and never posted reads every row as not found; that
/// is not an outcome, and it can still be posted, so no headline says
/// otherwise.
#[tokio::test]
async fn a_built_batch_never_posted_carries_no_headline() {
    let mut plans = probe();
    plans.extend(verified_company());
    plans.extend(paired(marks()));
    plans.extend(paired(empty_collection()));
    plans.extend(paired(empty_collection()));
    plans.extend(probe());
    let verified = verify_unposted(plans).await;
    let result = &verified["structuredContent"]["result"];
    assert_eq!(result["counts"]["not_found"], 1, "{verified}");
    assert!(result.get("dispatch").is_none(), "{verified}");
    // Nothing was found, so nothing is said of who sent it.
    assert!(result.get("dispatch_record").is_none(), "{verified}");
    assert_no_batch_headline(&verified);
}

/// A batch imported by hand and then verified was never posted by
/// ComplyEaze Bridge: its rows read back, and it still carries no headline.
#[tokio::test]
async fn a_batch_verified_after_a_hand_import_carries_no_headline() {
    let verified = verify_unposted(reconcile_readback()).await;
    let result = &verified["structuredContent"]["result"];
    assert_eq!(result["counts"]["posted_verified"], 1, "{verified}");
    assert!(result.get("dispatch").is_none(), "{verified}");
    assert_no_batch_headline(&verified);
}

/// #2152: a batch that verifies while the journal holds no dispatch for it says
/// so, on the first page and on a later page served from the saved proof. The
/// verdict is the one it had without the note.
#[tokio::test]
async fn a_verified_batch_with_no_dispatch_on_record_says_it_was_not_sent_by_bridge() {
    let simulator = SequenceSimulator::spawn(with_sentinel(reconcile_readback())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let args = saved_captured_batch(&server);
    let verified = server.call_tool("verify_import", args.clone()).await;
    let _ = sent(simulator);
    let result = &verified["structuredContent"]["result"];
    assert_eq!(
        result["verification_status"], "posted_verified",
        "{verified}"
    );
    assert_eq!(result["counts"]["posted_verified"], 1, "{verified}");
    assert!(result.get("dispatch").is_none(), "{verified}");
    assert_eq!(
        result["dispatch_record"],
        json!({
            "state": "none_on_record",
            "summary": "Found in the book, not sent by ComplyEaze Bridge: this computer's import journal holds no dispatch for this batch. A post made from another computer, or recorded in a journal since replaced by an older copy, would not show here. This does not change the verification status."
        }),
        "{verified}"
    );
    // A later page comes from the saved proof alone and says the same.
    let mut next = args;
    next["proof_sha256"] = result["proof"]["sha256"].clone();
    let later = server.call_tool("verify_import", next).await;
    assert_eq!(
        later["structuredContent"]["result"]["dispatch_record"], result["dispatch_record"],
        "{later}"
    );
}

/// The same batch, read back after the journal recorded its dispatch, carries
/// no such note: Bridge sent it.
#[tokio::test]
async fn a_verified_batch_with_a_dispatch_on_record_carries_no_not_sent_note() {
    let (response, ..) = reconcile_with_masters_check(None, Vec::new()).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["dispatch"]["state"], "previous_attempt_reconciled",
        "{response}"
    );
    assert_eq!(
        result["verification_status"], "posted_verified",
        "{response}"
    );
    assert!(result.get("dispatch_record").is_none(), "{response}");
}

// bridge#724: a voucher goes without a number, so its voucher type must read
// Automatic with existing numbers retained before the approval, and no master
// may move from that read to the POST.

/// Every read before the approval, the numbering read answering `numbering`
/// in place of the default.
fn before_approval_numbering(numbering: Vec<ScenarioPlan>) -> Vec<ScenarioPlan> {
    let mut plans = before_approval();
    plans.truncate(plans.len() - numbering_read(&[]).len());
    plans.extend(numbering);
    plans
}

#[tokio::test]
async fn a_journal_into_a_manual_journal_type_is_refused_before_the_approval() {
    let plans = before_approval_numbering(numbering_read(&["Journal"]));
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_voucher_numbering_not_automatic",
        "{response}"
    );
    assert_eq!(
        result["error"]["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"manual","duplicates":"not_prevented"}}]),
        "{response}"
    );
    assert!(
        result["error"]["next_step"]
            .as_str()
            .is_some_and(|text| text.starts_with("Nothing was sent.")),
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the numbering read");
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

/// Duplicate numbers prevented do not admit a voucher without a number into a
/// Manual type: a native post sends every voucher but an invoice without one, so
/// the Journal is refused as under Manual alone, and nothing is asked or sent.
#[tokio::test]
async fn a_journal_into_a_manual_journal_type_preventing_duplicates_is_refused_before_the_approval()
{
    let plans = before_approval_numbering(numbering_read_of(
        marks(),
        crate::agent::agent_import::numbering_fixtures::manual_answers_preventing_duplicates(
            GUID,
            &["Journal"],
        ),
    ));
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_voucher_numbering_not_automatic",
        "{response}"
    );
    assert_eq!(
        result["error"]["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"manual","duplicates":"prevented"}}]),
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the numbering read");
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
}

/// A voucher-type answer that is cut short fails the numbering read under the
/// masters read's own code, not as a numbering refusal, and the dialog is never
/// asked.
#[tokio::test]
async fn a_numbering_read_whose_answer_is_cut_short_fails_as_a_masters_read() {
    let (masters, numbering) =
        crate::agent::agent_import::numbering_fixtures::numbering_answers(GUID, &[]);
    let cut = masters[..masters.len() / 2].to_string();
    let plans = before_approval_numbering(numbering_read_of(marks(), (cut, numbering)));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let _ = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["error"]["code"], "masters_read_failed", "{response}");
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
}

/// The master mark read before the numbering read is in the refusal's evidence:
/// a voucher mark of 100 for 10 makes each of the paired read's two answers one
/// UTF-16 character, two bytes, longer, and the evidence four bytes larger.
#[tokio::test]
async fn the_master_mark_read_before_the_numbering_is_in_the_refusals_evidence() {
    let mut bytes = Vec::new();
    for mark in [marks_at(10), marks_at(100)] {
        let plans = before_approval_numbering(numbering_read_of(
            mark,
            crate::agent::agent_import::numbering_fixtures::numbering_answers(GUID, &["Journal"]),
        ));
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (_, args) = saved_batch(&server);
        let response = SCRIPTED_APPROVAL
            .scope(
                ScriptedApproval::approving(),
                server.call_tool("post_import", args),
            )
            .await;
        let _ = sent(simulator);
        assert_eq!(
            response["structuredContent"]["result"]["error"]["code"],
            "import_voucher_numbering_not_automatic",
            "{response}"
        );
        bytes.push(
            response["structuredContent"]["evidence"]["bytes"]
                .as_u64()
                .unwrap_or_else(|| panic!("the refusal carries its evidence: {response}")),
        );
    }
    assert_eq!(bytes[1], bytes[0] + 4, "{bytes:?}");
}

/// The Journal type reads Automatic with its series set to renumber: refused
/// under its own code before the approval, with the same next step as the
/// not-Automatic refusal, and nothing is asked, recorded as attempted or sent.
#[tokio::test]
async fn a_journal_into_a_journal_type_set_to_renumber_is_refused_before_the_approval() {
    let numbering = crate::agent::agent_import::numbering_fixtures::with_sub_method(
        numbering_read(&[]),
        "Journal",
        SET_TO_RENUMBER,
    );
    let plans = before_approval_numbering(numbering);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let before = journal(directory.path());
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_voucher_numbering_not_retain",
        "{response}"
    );
    assert_eq!(
        result["error"]["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"automatic","sub_method":"auto_renumber","duplicates":"not_prevented"}}]),
        "{response}"
    );
    assert_eq!(
        result["error"]["next_step"],
        json!(crate::agent::refusal_remediation("import_voucher_numbering_not_automatic").unwrap()),
        "{response}"
    );
    assert_ne!(result["attempt_recorded"], json!(true), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the numbering read");
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
    assert_eq!(
        appended_kinds(&before, &journal(directory.path())),
        ["verification_status"]
    );
}

const SET_TO_RENUMBER: &str = "<NUMBERINGSUBMETHOD>Auto Renumber</NUMBERINGSUBMETHOD>";

/// What the desktop's Journal screen receives for each numbering refusal. It
/// shows the message alone, so the message names the voucher type and what was
/// read of it, and is not the sentence every refusal before an attempt gets.
#[tokio::test]
async fn the_desktop_journal_is_told_which_voucher_type_was_refused_and_what_was_read() {
    use crate::agent::agent_import::numbering_fixtures::with_sub_method;
    for (numbering, code, read) in [
        (
            numbering_read(&["Journal"]),
            "import_voucher_numbering_not_automatic",
            "Journal is numbered Manual",
        ),
        (
            with_sub_method(numbering_read(&[]), "Journal", SET_TO_RENUMBER),
            "import_voucher_numbering_not_retain",
            "Journal is numbered Automatic with Renumber Vouchers",
        ),
    ] {
        let plans = before_approval_numbering(numbering);
        let expected = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (line, args) = saved_batch(&server);
        let scripted = ScriptedApproval::approving();
        let outcome = SCRIPTED_APPROVAL
            .scope(
                scripted.clone(),
                server.post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly),
            )
            .await
            .expect("a refusal is reported as the post's outcome");
        let shown = super::super::desktop_journal::DesktopJournalOperation::from_outcome(outcome)
            .result["result"]
            .clone();
        let observed = sent(simulator);
        assert_eq!(shown["error"]["code"], code, "{shown}");
        assert_eq!(shown["attempt_recorded"], json!(false), "{shown}");
        let message = shown["error"]["message"].as_str().expect("a message");
        assert!(message.contains(read), "{code}: {message}");
        let generic = reconciliation_failure_payload(&line.batch_id, Some(false), None, code);
        assert_ne!(
            json!(message),
            generic["result"]["error"]["message"],
            "{code}"
        );
        assert!(scripted.counts().is_empty(), "the dialog is never asked");
        assert_eq!(observed.len(), expected, "{code}: {shown}");
    }
}

/// The Journal type reads Automatic and its series prints no sub-method: a
/// post is refused before the approval under the sub-method's code, says the
/// sub-method was absent, and nothing is asked or sent.
#[tokio::test]
async fn a_journal_into_a_journal_type_that_prints_no_sub_method_is_refused_before_the_approval() {
    let numbering = crate::agent::agent_import::numbering_fixtures::with_sub_method(
        numbering_read(&[]),
        "Journal",
        "",
    );
    let plans = before_approval_numbering(numbering);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_voucher_numbering_not_retain",
        "{response}"
    );
    assert_eq!(
        result["error"]["refused_types"],
        json!([{"voucher_type":"Journal","observed":{"observation":"observed","method":"automatic","sub_method":"absent","duplicates":"not_prevented"}}]),
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the numbering read");
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
}

/// A batch of two voucher types whose SECOND type is set to renumber: the
/// rule reads every voucher's type, so the whole batch is refused before the
/// approval and that type is the one named.
#[tokio::test]
async fn a_batch_whose_second_voucher_type_is_set_to_renumber_is_refused_before_the_approval() {
    let mut plans = bank_before_approval(catalogue(), groups());
    plans.truncate(plans.len() - numbering_read(&[]).len());
    plans.extend(
        crate::agent::agent_import::numbering_fixtures::with_sub_method(
            numbering_read(&[]),
            "Receipt",
            SET_TO_RENUMBER,
        ),
    );
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_bank_vouchers(&server, vec![payment(), receipt()]);
    assert_eq!(
        line.vouchers
            .iter()
            .map(|voucher| voucher.voucher_type.as_str())
            .collect::<Vec<_>>(),
        ["Payment", "Receipt"]
    );
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "import_voucher_numbering_not_retain",
        "{response}"
    );
    assert_eq!(
        result["error"]["refused_types"],
        json!([{"voucher_type":"Receipt","observed":{"observation":"observed","method":"automatic","sub_method":"auto_renumber","duplicates":"not_prevented"}}]),
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed.len(), expected, "nothing after the numbering read");
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
}

/// A batch of the three bank voucher types, every one set to renumber, posted
/// under a response budget of `max_bytes`: the tool's whole answer.
async fn every_bank_type_refused_under(max_bytes: usize) -> Value {
    use crate::agent::agent_import::numbering_fixtures::with_sub_method;
    let mut numbering = numbering_read(&[]);
    for name in ["Payment", "Receipt", "Contra"] {
        numbering = with_sub_method(numbering, name, SET_TO_RENUMBER);
    }
    let mut plans = bank_before_approval(catalogue_with_sales_as_bank(), groups());
    plans.truncate(plans.len() - numbering_read(&[]).len());
    plans.extend(numbering);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    server.settings.max_bytes = max_bytes;
    let (_, args) = saved_bank_vouchers(&server, vec![payment(), receipt(), contra()]);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent(simulator);
    response
}

/// The byte budget a tool's answer is held to is `max_bytes`: 200,000 unless
/// set. A numbering refusal carries its next step and its message from
/// `GUIDANCE_MIN_RESPONSE_BUDGET` up. At exactly that budget a batch of the
/// three bank voucher types, every one refused, is answered whole through the
/// tool; and so is the same answer naming four voucher types, the most the
/// two voucher shapes can name between them, held to the three caps an answer
/// passes on its way out.
#[tokio::test]
async fn a_post_refusing_every_voucher_type_is_answered_whole_at_the_guidance_budget() {
    const BUDGET: usize = numbering::GUIDANCE_MIN_RESPONSE_BUDGET;
    let response = every_bank_type_refused_under(BUDGET).await;
    let whole = |error: &Value, types: usize| {
        assert_eq!(
            error["code"], "import_voucher_numbering_not_retain",
            "{error}"
        );
        assert_eq!(
            error["refused_types"].as_array().map(Vec::len),
            Some(types),
            "{error}"
        );
        assert_eq!(
            error["next_step"],
            json!(numbering::POST_NEXT_STEP),
            "{error}"
        );
        assert!(error["message"]
            .as_str()
            .is_some_and(|message| message.matches(" is numbered Automatic").count() == types));
    };
    whole(&response["structuredContent"]["result"]["error"], 3);
    let framed = crate::agent::agent_import::numbering_fixtures::four_types_through_the_caps(
        response["structuredContent"].clone(),
        "/result/error",
        BUDGET,
    )
    .expect("an answer naming four voucher types fits the budget");
    whole(&framed["result"]["structuredContent"]["result"]["error"], 4);
}

/// Under that budget, down to the general floor of 4,096, the same refusal
/// is still the numbering refusal: its code, every refused voucher type and
/// that nothing was attempted, without the next step and with the message
/// every refusal before an attempt gets. It is not withheld as too large.
#[tokio::test]
async fn a_post_refused_for_its_numbering_keeps_its_code_and_types_at_the_general_floor() {
    const FLOOR: usize = crate::agent::REMEDIATION_MIN_RESPONSE_BUDGET;
    const { assert!(FLOOR < numbering::GUIDANCE_MIN_RESPONSE_BUDGET) };
    let response = every_bank_type_refused_under(FLOOR).await;
    let result = &response["structuredContent"]["result"];
    let error = &result["error"];
    assert_eq!(
        error["code"], "import_voucher_numbering_not_retain",
        "{response}"
    );
    assert_eq!(
        error["refused_types"].as_array().map(|rows| rows
            .iter()
            .map(|row| &row["voucher_type"])
            .collect::<Vec<_>>()),
        Some(vec![&json!("Payment"), &json!("Receipt"), &json!("Contra")]),
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert!(error.get("next_step").is_none(), "{response}");
    let general = reconciliation_failure_payload("", Some(false), None, "");
    assert_eq!(
        error["message"], general["result"]["error"]["message"],
        "{response}"
    );
    assert!(response.to_string().len() <= FLOOR, "{response}");
}

#[tokio::test]
async fn another_voucher_types_manual_numbering_does_not_refuse_a_journal() {
    let mut plans = before_approval_numbering(numbering_read(&["Payment", "Receipt", "Contra"]));
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let result = &response["structuredContent"]["result"];
    assert_ne!(
        result["error"]["code"], "import_voucher_numbering_not_automatic",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(true), "{response}");
}

/// The numbering read's masters answer with Contra saved after the mark: its
/// AlterID is above the master mark of 7 the read is bounded by.
#[tokio::test]
async fn a_voucher_type_saved_after_the_mark_refuses_the_post_before_the_approval() {
    let mut numbering = numbering_read(&[]);
    let masters_at = paired(marks()).len() + 3;
    for at in [masters_at, masters_at + 2] {
        let Fixture::SyntheticXml(body) = &numbering[at].fixture else {
            panic!("the masters answer")
        };
        numbering[at] = xml(replaced_once(
            body,
            "<ALTERID TYPE=\"Number\"> 4</ALTERID>",
            "<ALTERID TYPE=\"Number\"> 9</ALTERID>",
        ));
    }
    let plans = before_approval_numbering(numbering);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_, args) = saved_batch(&server);
    let scripted = ScriptedApproval::approving();
    let response = SCRIPTED_APPROVAL
        .scope(scripted.clone(), server.call_tool("post_import", args))
        .await;
    let result = &response["structuredContent"]["result"];
    // A failed read keeps its own code: it is not the numbering refusal.
    assert_eq!(
        result["error"]["code"], "masters_bound_premise_violated",
        "{response}"
    );
    assert!(scripted.counts().is_empty(), "the dialog is never asked");
}

/// A master saved after the numbering read and before the queue's binding
/// snapshot: the binding and aim snapshots agree with each other, but not with
/// the mark the numbering was read under, so nothing is sent.
#[tokio::test]
async fn a_master_saved_after_the_numbering_read_is_refused_before_the_post() {
    let (response, observed, through_aim) =
        post_with_master_marks(marks_with_target_masters(8), marks_with_target_masters(8)).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["error"]["code"], "post_masters_moved", "{response}");
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed, through_aim, "the POST is never sent: {response}");
}

/// The number reads of the invoice's financial year (#2162 item 11): one
/// paired read per calendar month, April to March, `1` to `9` then `x`, `y`
/// and `z` (row 2162-M1's answers, `lab_number_months`).
macro_rules! pilot_number_months {
    () => {
        concat!(
            "e1s1se", "e2s2se", "e3s3se", "e4s4se", "e5s5se", "e6s6se", "e7s7se", "e8s8se",
            "e9s9se", "exsxse", "eysyse", "ezszse"
        )
    };
}

/// The number's month reads sent again after a clean read-back (#2162): the
/// same twelve reads, with August answered by the captured month `U`, which
/// holds the posted `BP/26-27/0010` once, on BRIDGE Sales.
macro_rules! pilot_number_months_after_post {
    () => {
        concat!(
            "e1s1se", "e2s2se", "e3s3se", "e4s4se", "eUsUse", "e6s6se", "e7s7se", "e8s8se",
            "e9s9se", "exsxse", "eysyse", "ezszse"
        )
    };
}

/// The invoice's masters, read again in the endpoint queue after the approval
/// (#1337): the build's own reads from its currency read to the tax units, in
/// the same order and without the marks (the queue's binding marks are the
/// marks). It stands between the queue's currency read and its closing profile.
macro_rules! pilot_queue_block {
    () => {
        concat!(
            "ebsbscscsbsbse",
            "see",
            "bsbsLsLsPsPsgsgsbsbs",
            "ese",
            "eQsQse",
            "eTsTse",
            pilot_number_months!(),
            "eCsCse",
            "eOsOse",
            "eGsGse"
        )
    };
}

// ---- BP/26-27/0010 on the pilot lab's own answers (#1342, 9 Oct 2026) ----
//
// Every answer is Tally's own bytes from the synthetic company BRIDGE PILOT LAB
// (fixtures/agent/pilot-lab/PROVENANCE.md), except that the two voucher-numbering
// answers (X and Y) were read on 16 Oct 2026, after the book had moved on, and
// are served DERIVED: their rows above the master mark 223 removed
// (`pilot_types_as_of_the_round`). Two more come from 21 Oct 2026, after the
// book gained ledgers: the ledger catalogue `k`, Tally's own bytes, and the
// rates read `Q`, which is DERIVED: the lab's answer of that minute to the read
// restricted to the parents of the invoice's ledgers (with the HSN/SAC fields,
// #691) cut to the invoice's six ledgers (`lab_invoice_rates_hsn`), because the
// code now names those ledgers by GUID (#1331) and that six-GUID request was
// never sent to the lab. The read-back `R` is also DERIVED: its registration
// name and GSTIN are inserted by `with_registration` and are not part of the
// capture. Those 21 Oct answers are paired here with the earlier answers of the
// same book (the 9 Oct listings,
// groups and tax units; the 12 Oct company object `O` and groups with HSN `G`;
// the 16 Oct numbering answers `X` and `Y`, DERIVED above); the pairing was not
// observed at one time. The order below is the order the
// build and then the post asked in, as observed against a replay of those
// answers; it is not an order read off the code. Legend: s status probe, e
// company list, m/M marks before/after the import, b book extent, c currencies,
// L compliance listing, Q the same listing with each ledger's GST rate and
// rounding and the HSN/SAC rows, restricted to the invoice's ledgers by GUID
// (DERIVED, above), P paired listing, g groups, T
// voucher types, 1 to 9, x, y and z the number's month reads (`pilot_number_months!`;
// 5, August, is DERIVED: `lab_numbers_august_without_0010`), k ledger catalogue, w/W the 1-Aug window
// before/after, C tax units, O the company object (W16, read after the
// classification admits), X the voucher types bounded by the master mark and Y
// their series-level numbering (both read at the build and again before the
// approval, 16 Oct 2026),
// R invoice read-back (the request with the GSTR-1 status fields, answered on
// 10 Oct 2026 for the voucher unchanged since the post: AlterID 17), U the
// captured August, holding the posted number, in the month reads sent again
// after the read-back (`pilot_number_months_after_post!`), Z Tally's
// answer to the import. The queue re-reads the invoice's masters (the block in
// `pilot_queue_block!`) before its closing profile and the aim marks (#1337).
const PILOT_ORDER: &str = concat!(
    "seesesekskseemsmseebsbscscsbsbseseebsbsLsLsPsPsgsgsbsbseseeQsQse",
    "eTsTse",
    pilot_number_months!(),
    "eCsCseeOsOseemsmseseeXsXsYsYseseekskseewswseseseeses",
    "emsmseewswseewswseseesesekskseemsmseebsbscscsbsbseseebsbsLsLsPsP",
    "sgsgsbsbseseeQsQseeTsTse",
    pilot_number_months!(),
    "eCsCseeOsOseecscseseemsmseseeXsXsY",
    "sYseseekskseemsmseebsbscscsbsbseseebsbsLsLsPsPsgsgsbsbseseeQsQse",
    "eTsTse",
    pilot_number_months!(),
    "eCsCseeOsOseseemekskseecscse",
    // The invoice's masters, read again in the queue after the approval (#1337).
    pilot_queue_block!(),
    "seeewswseewswsemZMseeseseMsMseeWsWseeWsWseeMsMseeMsMseeRsRse",
    // The number's month reads sent again after the clean read-back (#2162).
    pilot_number_months_after_post!(),
);

/// The tail of `PILOT_ORDER` that only a clean read-back is followed by: the
/// number's month reads sent again (#2162).
const PILOT_NUMBER_READ_AFTER_POST: &str = pilot_number_months_after_post!();

const PILOT_GUID: &str = "6b43e498-430c-4d5c-bfef-d32e2ab93c85";
/// The request Tally accepted on 9 Oct 2026 (CREATED 1): its SHA-256.
const PILOT_REQUEST_SHA256: &str =
    "b333f0dc819146ae24b2f434a28817e1d142eba0e0386f65bbc5484171b4b21e";
/// The SHA-256 of the request the contributor sent for each kind of read in
/// `PILOT_ORDER` (the contributor's published request list; the write is the file
/// `pilot-lab-invoice-post-request`): the answer at a position is Tally's
/// answer to that request and no other. X and Y are the requests the code
/// renders, sent to the lab in the 16 Oct 2026 sitting (their answers are the
/// numbering fixtures, served derived). Q is the exception to "Tally's answer
/// to that request": it is the code's request, never sent with these GUIDs, and
/// its answer is DERIVED from the answer to the four-parent request.
fn pilot_request_sha256(letter: char) -> &'static str {
    match letter {
        'e' => "9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8", // r01-company-extent.xml
        'm' => "81892a744009b6cf462a6f8d2fd505e650f8ad022e1462b23414cf2b8b3d2d7c", // r02-marks.xml
        'M' => "81892a744009b6cf462a6f8d2fd505e650f8ad022e1462b23414cf2b8b3d2d7c", // r02-marks.xml
        'b' => "eff1280ac2e8244c49855d4b178d3006fc31ad4e517d17941fcc25080a783c49", // r03-book-extent.xml
        'c' => "56e9306e2a5128da625ed35be222f790d69cc30ce34f5d76cb2ffd98c8727661", // r04-currencies.xml
        // The listing by GUID (#1331): the code's requests for this invoice's
        // six ledgers, never sent to the lab with these GUIDs. The lab answered
        // the same two requests naming five other ledgers
        // (`lab/1331-scoped-masters-answers`), and the answers here are cut from
        // its whole-book ones (`lab_invoice_listing`).
        'L' => "5b55872145f7f3fa5504a79780cb3c94dcbb2a556e57e1087d6b94aa7025f671",
        'P' => "6d2afdcba9e33f84a7aa80f90250974a8c0dcc1c416e945ed9ad3137169508d8",
        // The rates read restricted to the invoice's ledgers by GUID (#1331):
        // the code's request, never sent to the lab with these six GUIDs; the
        // lab answered the same request naming five other ledgers on 31 Oct
        // 2026, and a test derives this pin from that request
        // (`LAB_INVOICE_GUID_RATES_SHA256`).
        'Q' => super::super::tests::LAB_INVOICE_GUID_RATES_SHA256,
        'O' => "72d8cd921a2a89aa781cbd768d013e58f167c2dc5072249fa92df5bdad301648", // w14-company-object.xml
        'G' => "237bb6c383bb9c11221a89882d3a5924fc55643e49e6e539beec79ea62338e02", // w16-groups-hsn.xml
        'g' => "20d147b548e716b876a013ec58593327a6b5b52ce20d68747c45d878dc98699f", // r07-groups.xml
        'T' => "c351d6c62a09ce5173355f3998ef12746f01aba253ea8bdc42664b1b9766fb00", // r08-voucher-types.xml
        // The month reads row 2162-M1 sent (`lab_number_months`).
        'U' => super::super::tests::lab_number_months()[4].2,
        month @ ('1'..='9' | 'x' | 'y' | 'z') => {
            super::super::tests::lab_number_months()[pilot_month(month)].2
        }
        'k' => "28a47c26a29fa799856c112b71e19076946d4c0f85a6dcc65f5cdafe0e1e1bd0", // r13-ledger-catalogue-v2.xml
        'w' => "a40f220e631d1c1d0ad0028e1f52f651288af6098f8960bff0aa5e24f3ca02e7", // r15-verification-window.xml
        'W' => "a40f220e631d1c1d0ad0028e1f52f651288af6098f8960bff0aa5e24f3ca02e7", // r15-verification-window.xml
        'C' => "c763f19d79b1e1736ecd17578fe5f353f9b1c4d781382073286484749f181a38", // r16-tax-units.xml
        'R' => "bd9717c7830df5217a21ef3d8f4fb1ffb1bc0bc150a7d66dc5cefe12ebe852b5", // RC-0010.xml of the 2464-GN sheet
        'Z' => "b333f0dc819146ae24b2f434a28817e1d142eba0e0386f65bbc5484171b4b21e", // r14-invoice-post.xml
        'X' => "229f54c9de4cd51c2b76480129a9c6965314cd04b82d3d40d87f462167cce0d5", // r18-numbering-masters.xml
        'Y' => "e83a1df110db00e69509f75d1b39f1ed1a2932a7fc4038cd1d1db731d74e4276", // r19-numbering-series.xml
        other => panic!("no request for kind {other}"),
    }
}

/// The month of the financial year a number read's letter stands for, from 0
/// for April.
fn pilot_month(letter: char) -> usize {
    "123456789xyz".find(letter).expect("a month letter")
}

const PILOT_QUALIFIED: &[VoucherType] = &[
    VoucherType::Journal,
    VoucherType::Payment,
    VoucherType::Receipt,
    VoucherType::Contra,
    VoucherType::Sales,
];

/// The master mark the replay serves: the lab's `ALTMSTID` at the invoice
/// round of 9 Oct 2026 (the marks answers above).
const PILOT_MASTER_MARK: u64 = 223;

/// The three voucher types the lab created after the invoice round (the zero-
/// value types of the W-list, 10 Oct 2026), and so after the master mark 223.
const PILOT_TYPES_AFTER_THE_ROUND: [&str; 3] =
    ["BRIDGE Sales Two", "BRIDGE Sales Z0", "BRIDGE Sales Z1"];

/// Each voucher type row of an answer as `(name, AlterID, GUID)`, in answer
/// order. The text of a tag is what follows its `>` up to the next `<`.
fn pilot_type_rows(answer: &str) -> Vec<(String, u64, String)> {
    const ROW: &str = "<VOUCHERTYPE NAME=\"";
    fn text_of(row: &str, tag: &str) -> String {
        let at = row.find(tag).unwrap_or_else(|| panic!("no {tag}"));
        let from = at + row[at..].find('>').unwrap() + 1;
        row[from..from + row[from..].find('<').unwrap()]
            .trim()
            .to_string()
    }
    let mut rows = Vec::new();
    let mut rest = answer;
    while let Some(start) = rest.find(ROW) {
        let end = start + rest[start..].find("</VOUCHERTYPE>").unwrap() + "</VOUCHERTYPE>".len();
        let row = &rest[start..end];
        let name = &row[ROW.len()..ROW.len() + row[ROW.len()..].find('"').unwrap()];
        rows.push((
            name.to_string(),
            text_of(row, "<ALTERID").parse().unwrap(),
            text_of(row, "<GUID"),
        ));
        rest = &rest[end..];
    }
    rows
}

/// DERIVED, not Tally's bytes: a numbering answer of the pilot lab as of the
/// invoice round. The two numbering answers were read on 16 Oct 2026, when the
/// lab's book had moved on to master mark 245 and held three voucher types
/// that did not exist at mark 223. The code refuses a numbering read with a
/// type newer than the mark it is bounded by, so the replay serves the
/// captured answer with exactly those rows removed: every removed row must
/// carry an `ALTERID` above the mark, and the removed names must be the three
/// above. The fixture files are the answers whole, as received.
///
/// That what is left is what the book held at mark 223 is an inference, checked
/// only as far as the 9 Oct capture goes: the rows left must equal the 9 Oct
/// voucher-types capture (the `T` read) in name, AlterID and GUID. The
/// series-level fields of the rows left have no 9 Oct capture to compare with.
fn pilot_types_as_of_the_round(answer: &str) -> String {
    const ROW: &str = "<VOUCHERTYPE NAME=\"";
    let mut kept = String::new();
    let mut removed = Vec::new();
    let mut rest = answer;
    while let Some(start) = rest.find(ROW) {
        let end = start + rest[start..].find("</VOUCHERTYPE>").unwrap() + "</VOUCHERTYPE>".len();
        let (name, alter, _) = pilot_type_rows(&rest[start..end]).remove(0);
        if alter > PILOT_MASTER_MARK {
            removed.push((name, alter));
            kept.push_str(&rest[..start]);
        } else {
            kept.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    let mut names: Vec<&str> = removed.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, PILOT_TYPES_AFTER_THE_ROUND, "{removed:?}");
    let mut left = pilot_type_rows(&kept);
    let mut round = pilot_type_rows(&captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-voucher-types.utf16le.xml"
    )));
    left.sort();
    round.sort();
    assert_eq!(left, round, "the rows left are not the 9 Oct voucher types");
    kept
}

/// The captured answer to a kind of read; `None` for the status probe.
fn pilot_bytes(letter: char) -> Option<&'static [u8]> {
    Some(match letter {
        's' => return None,
        'X' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-numbering-masters.utf16le.xml"),
        'Y' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-numbering-series.utf16le.xml"),
        'e' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-extent.utf16le.xml"),
        'm' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-before-post.utf16le.xml"),
        'M' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-after-post.utf16le.xml"),
        'b' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-book-extent.utf16le.xml"),
        'c' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-currencies.utf16le.xml"),
        // DERIVED: see `lab_invoice_listing`.
        'L' => super::super::tests::lab_invoice_listing(),
        // DERIVED: see `lab_invoice_rates_hsn`.
        'Q' => super::super::tests::lab_invoice_rates_hsn(),
        'O' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-object.utf16le.xml"),
        'G' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-groups-hsn.utf16le.xml"),
        'P' => super::super::tests::lab_invoice_balances(),
        'g' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-groups.utf16le.xml"),
        'T' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-voucher-types.utf16le.xml"),
        // DERIVED: see `lab_numbers_august_without_0010`.
        '5' => super::super::tests::lab_numbers_august_without_0010(),
        // The captured August, which holds `BP/26-27/0010`.
        'U' => super::super::tests::lab_number_months()[4].3,
        month @ ('1'..='9' | 'x' | 'y' | 'z') => super::super::tests::lab_number_months()[pilot_month(month)].3,
        'k' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-w18/w18-ledger-catalogue-v2.utf16le.xml"),
        'w' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-verification-window-before-post.utf16le.xml"),
        'W' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-verification-window-after-post.utf16le.xml"),
        'C' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-tax-units.utf16le.xml"),
        'R' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-no.utf16le.xml"),
        'Z' => include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-post-answer.utf16le.xml"),
        other => panic!("unknown kind {other}"),
    })
}

fn pilot_plan(letter: char) -> ScenarioPlan {
    match pilot_bytes(letter) {
        // DERIVED: the two numbering answers as of the invoice round.
        Some(bytes) if matches!(letter, 'X' | 'Y') => {
            pilot_answer(pilot_types_as_of_the_round(&captured(bytes)))
        }
        // DERIVED: answered before the request fetched the registration (see
        // `with_registration`).
        Some(bytes) if letter == 'R' => pilot_answer(
            crate::agent::agent_import::invoice::with_registration(&captured(bytes)),
        ),
        Some(bytes) => pilot_answer(captured(bytes)),
        None => status(),
    }
}

/// `body` as Tally's answer on the wire: UTF-16LE with no mark, a length
/// header.
fn pilot_answer(body: String) -> ScenarioPlan {
    ScenarioPlan::new(Fixture::SyntheticXml(body))
        .with_encoding(WireEncoding::Utf16LeNoBom)
        .with_framing(ResponseFraming::ContentLength)
}

/// The outcome of a build, which a refusal is too; a failure to build is not.
fn built_or_panic(outcome: Result<ToolOutcome, ToolFailure>) -> ToolOutcome {
    match outcome {
        Ok(outcome) => outcome,
        Err(failure) => panic!("the build failed: {}", failure.code),
    }
}

/// Each element directly under the root of Tally's answer to an import, with
/// its text, in answer order. A malformed answer panics; an element with no
/// text reads as empty.
fn pilot_answer_elements(xml: &str) -> Vec<(String, String)> {
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut depth = 0usize;
    let mut elements = Vec::new();
    loop {
        match reader.read_event().expect("a well-formed import answer") {
            quick_xml::events::Event::Start(start) => {
                depth += 1;
                if depth == 2 {
                    let name = start.name().as_ref().to_string();
                    elements.push((name, String::new()));
                }
            }
            quick_xml::events::Event::Text(text) if depth == 2 => {
                elements.last_mut().unwrap().1.push_str(&text);
            }
            quick_xml::events::Event::End(_) => depth -= 1,
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(depth, 0, "the answer's elements are all closed");
    elements
}

fn pilot_args(walk_in: &str, cgst: &str, party: &str) -> Value {
    json!({"company_guid":PILOT_GUID, "vouchers":[{
    "bridge_txn_id":"t1", "date":"2026-08-01", "voucher_type":"Sales", "voucher_number":"BP/26-27/0010",
    "invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan","round_off_ledger":"BRIDGE Round Off"},
    "entries":[
        {"ledger":walk_in,"amount":party,"side":"Dr"},
        {"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Cr"},
        {"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Cr"},
        {"ledger":"BRIDGE CGST 2.5%","amount":cgst,"side":"Cr"},
        {"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Cr"},
        {"ledger":"BRIDGE Round Off","amount":"0.16","side":"Cr"}
    ]}]})
}

/// The pilot lab's replay: a server over a simulator that answers
/// `PILOT_ORDER` (and one more, so a request too many is counted).
fn pilot_lab() -> (SequenceSimulator, Server, tempfile::TempDir) {
    let simulator =
        SequenceSimulator::spawn(with_sentinel(PILOT_ORDER.chars().map(pilot_plan).collect()))
            .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    (simulator, server, directory)
}

/// #691: Bridge builds the invoice from the pilot lab's answers and posts it,
/// and Tally's own answers verify it. The request it sends is, byte for byte,
/// the one Tally created `BP/26-27/0010` from; the verification reads the
/// voucher back with no difference; the counters step by one.
#[tokio::test]
async fn an_invoice_built_and_posted_on_the_pilot_labs_answers_is_verified() {
    let (simulator, server, _directory) = pilot_lab();
    let remote_id = Uuid::parse_str("00000000-0000-4000-8000-000000000777").unwrap();
    let response = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(PILOT_QUALIFIED, async {
            let built = built_or_panic(
                server
                    .build_import_xml(&pilot_args("BRIDGE Walk-in", "25.02", "1051.00"))
                    .await,
            );
            let batch_id = built.payload["result"]["batch_id"]
                .as_str()
                .unwrap()
                .to_string();
            // Both codes are six digits on services ledgers: nothing to check.
            assert_eq!(built.payload["result"]["hsn_warnings"], json!([]));
            SCRIPTED_REMOTE_IDS
                .scope(
                    vec![remote_id],
                    SCRIPTED_APPROVAL.scope(
                        ScriptedApproval::approving(),
                        server.call_tool(
                            "post_import",
                            json!({"company_guid":PILOT_GUID,"batch_id":batch_id}),
                        ),
                    ),
                )
                .await
        })
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["verification_status"], "posted_verified",
        "{response}"
    );
    assert_eq!(result["counts"]["posted_verified"], 1);
    assert_eq!(result["alter_id_delta"]["before"], 16);
    assert_eq!(result["alter_id_delta"]["after_seen"], 17);
    assert_eq!(result["vouchers"][0]["status"], "posted_verified");
    assert_eq!(
        result["vouchers"][0]["e_invoice_sent"],
        json!({"details":"none","note":crate::agent::agent_import::verification::NO_E_INVOICE_DETAILS_NOTE})
    );
    assert_eq!(result["vouchers"][0]["alter_id"], 17);
    assert_eq!(result["vouchers"][0]["voucher_number"], "BP/26-27/0010");
    assert_eq!(
        result["vouchers"][0]["invoice_lines"],
        pilot_invoice_lines(),
        "{response}"
    );
    assert!(result.get("hsn_warnings").is_none(), "{response}");
    assert_eq!(
        result["dispatch"]["response"]["request_sha256"],
        PILOT_REQUEST_SHA256
    );
    let counters = &result["dispatch"]["counters"];
    assert_eq!(
        (
            &counters["created"],
            &counters["errors"],
            &counters["exceptions"]
        ),
        (&json!(1), &json!(0), &json!(0))
    );
    // Every counter of Tally's answer to the import, by name: the seven the
    // code parses, from its own parse, and all eight, COMBINED among them, from
    // the committed answer's elements, each present exactly once.
    for (name, value) in [
        ("created", 1),
        ("altered", 0),
        ("deleted", 0),
        ("ignored", 0),
        ("errors", 0),
        ("cancelled", 0),
        ("exceptions", 0),
    ] {
        assert_eq!(counters[name], json!(value), "{name}");
    }
    // The eight below pin the capture's own figures: they are read out of the
    // committed answer and compared with literals, and no code under test
    // produces them. What the code produces is the seven counters above, from
    // its own parse of the answer the replay served.
    let answered = pilot_answer_elements(&captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-post-answer.utf16le.xml"
    )));
    for (name, value) in [
        ("CREATED", "1"),
        ("ALTERED", "0"),
        ("DELETED", "0"),
        ("COMBINED", "0"),
        ("IGNORED", "0"),
        ("CANCELLED", "0"),
        ("ERRORS", "0"),
        ("EXCEPTIONS", "0"),
    ] {
        let found = answered
            .iter()
            .filter(|(element, _)| element == name)
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>();
        assert_eq!(found, [value], "{name}");
    }
    // Every answer was asked for, none more; the one write is the request Tally
    // accepted, once.
    assert_eq!(observed.len(), PILOT_ORDER.len());
    for (position, (letter, request)) in PILOT_ORDER.chars().zip(&observed).enumerate() {
        if letter == 's' {
            assert_eq!(
                (request.method.as_str(), request.path.as_str()),
                ("GET", "/status"),
                "{position}"
            );
        } else {
            assert_eq!(
                request.request_body_sha256,
                pilot_request_sha256(letter),
                "{position} {letter}"
            );
        }
    }
    let write = PILOT_ORDER.find('Z').unwrap();
    assert_eq!(observed[write].request_body_sha256, PILOT_REQUEST_SHA256);
    assert_eq!(
        sha256_hex(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-post-request.utf16le.xml"
        )),
        PILOT_REQUEST_SHA256
    );
    assert_eq!(
        observed
            .iter()
            .filter(|request| request.request_body_sha256 == PILOT_REQUEST_SHA256)
            .count(),
        1
    );
    // What the build recorded from Tally, equal to what Tally's answers say.
    let saved = server.import_ledger().unwrap();
    let line = saved.last().unwrap();
    let observed_facts = &line.vouchers[0].invoice.as_ref().unwrap().observed;
    assert_eq!(
        serde_json::to_value(observed_facts).unwrap(),
        json!({"voucher_type_guid":format!("{PILOT_GUID}-000000ce"),"party_state":"Rajasthan",
               "party_registration_type":"Unregistered/Consumer","party_bill_wise":false,"company_state":"Rajasthan",
               "sales_ledgers":["BRIDGE Svc 998313 5%","BRIDGE Svc 998314 5%"]})
    );
    assert_eq!(
        (
            line.pre_import_mark.value,
            line.pre_import_mark.master_value
        ),
        (Some(16), Some(223))
    );
    // The company's marks around the import, read by the code's own parser
    // from the two committed marks answers the replay served: the voucher mark
    // stepped by one and the master mark did not move. These pin the capture's
    // own figures, the committed answers compared with literals: no code under
    // test produces them, and they say nothing of what the code does with them.
    let marks_before = crate::agent::parse_company_marks(
        &captured(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-before-post.utf16le.xml"
        )),
        PILOT_GUID,
    )
    .unwrap();
    let marks_after = crate::agent::parse_company_marks(
        &captured(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-after-post.utf16le.xml"
        )),
        PILOT_GUID,
    )
    .unwrap();
    assert_eq!(marks_before, (16, 223));
    assert_eq!(marks_after.0, 17);
    assert_eq!(marks_after.1, 223);
    assert_eq!(marks_after.1, marks_before.1);
    // A verified invoice stops nothing.
    assert_eq!(server.import_invoice_stop(PILOT_GUID), Ok(None));
}

/// The pilot invoice's arguments with e-invoice details (#2574).
fn pilot_args_with_e_invoice() -> Value {
    let mut args = pilot_args("BRIDGE Walk-in", "25.02", "1051.00");
    args["vouchers"][0]["invoice"]["e_invoice"] = json!({
        "irn":"c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0",
        "ack_no":"445566", "ack_date":"2025-04-03"
    });
    args
}

/// `build_import_xml` called as a tool on the pilot lab's answers: its answer, and whether it
/// wrote the import journal.
async fn pilot_build(args: Value) -> (Value, bool) {
    let (_simulator, server, directory) = pilot_lab();
    let response = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(PILOT_QUALIFIED, server.call_tool("build_import_xml", args))
        .await;
    let journal = directory.path().join("agent-import-ledger.jsonl").exists();
    (response, journal)
}

/// #2574: the pilot invoice's approval text is at the window's limit, and its e-invoice details
/// take it over. The build refuses it, says the details are the cause and what to do, and writes
/// no file. The same invoice without the details is built (the control).
#[tokio::test]
async fn an_invoice_its_e_invoice_details_take_over_the_window_is_refused_naming_them() {
    let (response, journal) = pilot_build(pilot_args_with_e_invoice()).await;
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(
        error["code"], "invoice_review_too_large_with_e_invoice",
        "{response}"
    );
    let remediation = error["remediation"].as_str().expect("a next step");
    for needed in [
        "because of its e-invoice details",
        "no file was written",
        "build the invoice again without e_invoice",
        "Statutory Details",
        "adding them to an invoice posted from here was not tried",
    ] {
        assert!(remediation.contains(needed), "{needed:?}: {remediation}");
    }
    assert!(!journal, "no batch is saved");

    let (response, journal) = pilot_build(pilot_args("BRIDGE Walk-in", "25.02", "1051.00")).await;
    let result = &response["structuredContent"]["result"];
    assert!(result.get("error").is_none(), "{response}");
    assert!(result["batch_id"].is_string(), "{response}");
    assert!(journal, "the batch is saved");
}

/// #2574: an invoice whose approval text is over the window's limit without its e-invoice
/// details too (a narration line longer than the window's 100 characters) keeps the invoice
/// build's own refusal, which does not blame the details.
#[tokio::test]
async fn an_invoice_over_the_window_without_its_e_invoice_details_keeps_the_plain_refusal() {
    let mut args = pilot_args_with_e_invoice();
    args["vouchers"][0]["narration"] = json!("n".repeat(120));
    let (response, journal) = pilot_build(args).await;
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "invoice_review_too_large", "{response}");
    assert!(!journal, "no batch is saved");
}

/// The walk-in ledger's row is spelled `BRIDGE Walk-in` in the pilot lab's
/// catalogue. The earlier spelling, `Bridge Walk-in`, which the book once carried, is refused as
/// a master that is not exact, before any admission read.
#[tokio::test]
async fn the_walk_in_ledgers_earlier_spelling_is_refused_on_the_pilot_labs_catalogue() {
    let (simulator, server, directory) = pilot_lab();
    let built = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            PILOT_QUALIFIED,
            server.build_import_xml(&pilot_args("Bridge Walk-in", "25.02", "1051.00")),
        )
        .await;
    let built = built_or_panic(built);
    let observed = sent(simulator);
    assert_eq!(built.payload["result"]["state"], "refused");
    assert_eq!(built.payload["result"]["reason"], "masters_not_exact");
    // Refused on the second catalogue read, before any admission read.
    assert_eq!(observed.len(), PILOT_ORDER.find('k').unwrap() + 5);
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

/// The CGST line is 6 paise above the state tax line, and the customer's
/// total is raised by the same 6 paise so that the voucher still balances. The
/// pilot lab's answers admit the invoice with equal lines; with these they are
/// refused with the code for unequal tax lines, and no file is written.
#[tokio::test]
async fn a_cgst_line_six_paise_above_the_state_tax_line_is_refused_on_the_pilot_labs_answers() {
    let (simulator, server, directory) = pilot_lab();
    let built = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            PILOT_QUALIFIED,
            server.build_import_xml(&pilot_args("BRIDGE Walk-in", "25.08", "1051.06")),
        )
        .await;
    let built = built_or_panic(built);
    let observed = sent(simulator);
    let result = &built.payload["result"];
    assert_eq!(result["reason"], "invoice_not_admitted", "{result}");
    // 600.40 and 400.40 at 2.5 percent a head, line by line: 15.01 + 10.01.
    assert_eq!(
        result["refusals"][0]["code"],
        "invoice_tax_head_not_expected"
    );
    assert_eq!(result["refusals"][0]["detail"], "CGST 25.08 expected 25.02");
    assert_eq!(result["refusals"].as_array().unwrap().len(), 1);
    assert_eq!(observed.len(), PILOT_ORDER.find("CsCse").unwrap() + 5);
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

/// The customer's registration row made Regular under the company's own GSTIN
/// (`lab_invoice_listing_with_walk_in_gstin`, a stated edit of the captured
/// listing): the tool refuses the invoice once the company's registration is
/// read, names the customer and the next step, and writes no file. Tally
/// listed such an invoice as uncertain (section 9.16).
#[tokio::test]
async fn a_customer_holding_the_companys_own_gstin_is_refused_through_build_import_xml() {
    let listing = super::super::tests::lab_invoice_listing_with_walk_in_gstin("08ZZZZZ0000Z1ZQ");
    let positions = PILOT_ORDER
        .char_indices()
        .filter(|(_, letter)| *letter == 'L')
        .map(|(at, _)| at)
        .collect();
    let (simulator, server, directory) = pilot_lab_changed(
        PILOT_ORDER,
        &[Changed {
            positions,
            body: listing,
        }],
    );
    let response = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            PILOT_QUALIFIED,
            server.call_tool(
                "build_import_xml",
                pilot_args("BRIDGE Walk-in", "25.02", "1051.00"),
            ),
        )
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{response}");
    assert_eq!(result["reason"], "invoice_not_admitted", "{response}");
    let refusals = result["refusals"].as_array().unwrap();
    assert_eq!(refusals.len(), 1, "{response}");
    assert_eq!(refusals[0]["code"], "invoice_party_gstin_is_company_own");
    assert!(refusals[0]["detail"].to_string().contains("BRIDGE Walk-in"));
    assert!(refusals[0]["remediation"]
        .as_str()
        .is_some_and(|step| step.contains("company's own GSTIN")));
    assert_eq!(observed.len(), PILOT_ORDER.find("CsCse").unwrap() + 5);
    assert!(!directory.path().join("agent-import-ledger.jsonl").exists());
}

// ---- A note's original invoice must be in the book (#2346) ----
//
// A Credit Note against an invoice of the pilot lab's book, built as a tool
// on the same answers as the Sales invoice: the build asks what the Sales
// build asks up to its marks, then reads the original's month for its Sales
// rows. That read is the request row 2162-M1 sent for August 2026, and its
// answer is that row's capture (`U`, which holds BP/26-27/0010 live and
// BP/26-27/0041 cancelled) or its DERIVED edit (`5`,
// `lab_numbers_august_without_0010`). When these were written no note had been
// built or posted on this book; one note of each kind has since been posted
// there by a source build (5 Dec 2026, the run record), but none of its answers
// is used here. These runs stop before the note's own month reads, whose
// answers carry the note's class and are not captured here.

/// Test-only: the pilot list with both notes, as the live list holds them.
const PILOT_NOTES_QUALIFIED: &[VoucherType] = &[
    VoucherType::Journal,
    VoucherType::Payment,
    VoucherType::Receipt,
    VoucherType::Contra,
    VoucherType::Sales,
    VoucherType::CreditNote,
    VoucherType::DebitNote,
];

/// What a note's build sends before its original's read: the Sales build's
/// requests up to and including its marks (`PILOT_ORDER`).
const PILOT_NOTE_BEFORE_ORIGINAL: &str = "seesesekskseemsmse";

/// The pilot invoice as a Credit Note dated `date` into the predefined
/// `Credit Note` type, against `number` of `original_date`: every leg on the
/// other side.
fn pilot_note_args(date: &str, number: &str, original_date: &str) -> Value {
    pilot_note_args_as("Credit Note", date, number, original_date)
}

/// The pilot invoice as a note of `voucher_type` into the predefined type of
/// that name: a Credit Note has every leg on the other side, a Debit Note
/// keeps the Sales invoice's sides.
fn pilot_note_args_as(voucher_type: &str, date: &str, number: &str, original_date: &str) -> Value {
    let mut args = pilot_args("BRIDGE Walk-in", "25.02", "1051.00");
    let voucher = &mut args["vouchers"][0];
    voucher["date"] = json!(date);
    voucher["voucher_type"] = json!(voucher_type);
    voucher["voucher_number"] = json!("CN/26-27/0001");
    voucher["invoice"]["voucher_type_name"] = json!(voucher_type);
    voucher["invoice"]["original_invoice"] = json!({"number": number, "date": original_date});
    if voucher_type == "Credit Note" {
        for entry in voucher["entries"].as_array_mut().unwrap() {
            let other = if entry["side"] == "Dr" { "Cr" } else { "Dr" };
            entry["side"] = json!(other);
        }
    }
    args
}

/// A note's build on `plans` that is refused with `code` alone, under the
/// list holding both notes: every request it sent is one the Sales build sends
/// at that place in `order` (so none is an import), it read something, and it
/// saved no batch.
async fn assert_note_refused(plans: Vec<ScenarioPlan>, order: &str, args: Value, code: &str) {
    let (response, observed, journal) = pilot_note_build(plans, args).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "refused", "{code}: {response}");
    assert_eq!(result["reason"], "invoice_not_admitted", "{response}");
    let refusals = result["refusals"].as_array().unwrap();
    assert_eq!(refusals.len(), 1, "{response}");
    assert_eq!(refusals[0]["code"], code, "{response}");
    assert_eq!(
        refusals[0]["remediation"].as_str(),
        crate::agent::refusal_remediation(code),
        "{response}"
    );
    assert_sent_as_pilot(order, &observed);
    assert!(!journal, "{code}: no batch is saved");
}

/// A Credit Note and a Debit Note into the book's predefined note type, whose
/// one series is numbered Automatic in the captured voucher types (`T`), are
/// refused by that numbering through the tool, the request after which nothing
/// is sent being the voucher types' read: a note is built only into a type
/// numbered Manual with duplicates prevented, as a Sales invoice is (#2346).
#[tokio::test]
async fn a_note_into_a_type_not_numbered_manual_is_refused_before_any_write() {
    let order = concat!(
        "seesesekskseemsmse",
        "eUsUse",
        "ebsbscscsbsbse",
        "see",
        "bsbsLsLsPsPsgsgsbsbs",
        "ese",
        "eQsQse",
        "eTsTse"
    );
    for voucher_type in ["Credit Note", "Debit Note"] {
        assert_note_refused(
            order.chars().map(pilot_plan).collect(),
            order,
            pilot_note_args_as(voucher_type, "2026-08-01", "BP/26-27/0010", "2026-08-01"),
            "invoice_voucher_type_numbering_not_manual",
        )
        .await;
    }
}

/// A Credit Note or Debit Note whose customer has a GSTIN in force on its date
/// is refused through the tool once the listing is read, before the voucher
/// types are: no note to a registered customer has been measured (#2346). The
/// listing is the DERIVED one with the walk-in customer made Regular
/// (`lab_invoice_listing_with_walk_in_gstin`, under another registration of the
/// company's PAN, which a Sales invoice is admitted with), and every other
/// answer is the Sales build's own.
#[tokio::test]
async fn a_note_to_a_registered_customer_is_refused_before_its_type_is_read() {
    let order = concat!(
        "seesesekskseemsmse",
        "eUsUse",
        "ebsbscscsbsbse",
        "see",
        "bsbsLsLsPsPsgsgsbsbs",
        "ese",
        "eQsQse"
    );
    let registered = || {
        order
            .chars()
            .map(|letter| match letter {
                'L' => pilot_answer(super::super::tests::lab_invoice_listing_with_walk_in_gstin(
                    "08ZZZZZ0000Z3ZO",
                )),
                other => pilot_plan(other),
            })
            .collect()
    };
    for voucher_type in ["Credit Note", "Debit Note"] {
        assert_note_refused(
            registered(),
            order,
            pilot_note_args_as(voucher_type, "2026-08-01", "BP/26-27/0010", "2026-08-01"),
            "note_registered_customer_not_supported",
        )
        .await;
    }
}

/// The pilot Sales invoice saved in `directory` made a note of `voucher_type`
/// against BP/26-27/0010 of 1 Aug 2026 (its type, its type's name and its
/// original invoice, and for a Credit Note every leg on the other side), then
/// rendered and hashed again and saved with its file as a build saves one.
fn save_the_pilot_invoice_as_a_note(
    server: &Server,
    directory: &std::path::Path,
    voucher_type: &str,
) {
    let path = directory.join("agent-import-ledger.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    let mut value: Value = serde_json::from_str(text.trim_end()).unwrap();
    let voucher = &mut value["vouchers"][0];
    voucher["voucher_type"] = json!(voucher_type);
    voucher["invoice"]["voucher_type_name"] = json!(voucher_type);
    voucher["invoice"]["original_invoice"] = json!({"number": "BP/26-27/0010", "date": "20260801"});
    if voucher_type == "Credit Note" {
        for entry in voucher["entries"].as_array_mut().unwrap() {
            let other = if entry["side"] == "Dr" { "Cr" } else { "Dr" };
            entry["side"] = json!(other);
        }
    }
    let mut line: ImportLedgerLine = serde_json::from_value(value).unwrap();
    let name = line.company.as_ref().unwrap().validated_name().unwrap();
    let rendered = render_import_xml(&name, &line.vouchers, line.identity_batch_id());
    line.sha256 = sha256_hex(rendered.as_bytes());
    fs::remove_file(&path).unwrap();
    server.append_import_ledger(&line).unwrap();
    fs::write(
        server
            .imports_dir()
            .unwrap()
            .join(format!("{}.xml", line.batch_id)),
        rendered,
    )
    .unwrap();
}

/// A saved Credit Note or Debit Note whose customer has a GSTIN in force when
/// the post reads the listing again is refused by that re-read, before the
/// dialog, and nothing is imported (#2346). No note can be built to the end on
/// captured answers (the book's note types are numbered Automatic), so the
/// saved note is DERIVED: the pilot Sales invoice is built on the pilot lab's
/// answers and its saved line made a note (`save_the_pilot_invoice_as_a_note`).
/// The post's listing answers are the DERIVED listing with the walk-in customer
/// made Regular, as in the build test above; every other answer is the pilot's
/// own, the original invoice's read being answered by the captured August. The
/// post sends what the Sales post sends up to its marks, then the original's
/// read, then the Sales re-read up to its rates, and nothing after.
#[tokio::test]
async fn a_saved_note_to_a_registered_customer_is_refused_by_the_post_before_the_dialog() {
    const MARKS: &str = "kskseemsmse";
    const RATES: &str = "eQsQse";
    // The second marks read is the post's re-read before the dialog; the first
    // is the build's.
    let at = PILOT_ORDER.match_indices(MARKS).nth(1).unwrap().0 + MARKS.len();
    let rest = &PILOT_ORDER[at..];
    let order = format!(
        "{}eUsUse{}",
        &PILOT_ORDER[..at],
        &rest[..rest.find(RATES).unwrap() + RATES.len()]
    );
    for voucher_type in ["Credit Note", "Debit Note"] {
        let plans = order
            .chars()
            .enumerate()
            .map(|(position, letter)| match letter {
                'L' if position >= at => pilot_answer(
                    super::super::tests::lab_invoice_listing_with_walk_in_gstin("08ZZZZZ0000Z3ZO"),
                ),
                other => pilot_plan(other),
            })
            .collect();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let response = TEST_QUALIFIED_VOUCHER_TYPES
            .scope(PILOT_NOTES_QUALIFIED, async {
                let built = built_or_panic(
                    server
                        .build_import_xml(&pilot_args("BRIDGE Walk-in", "25.02", "1051.00"))
                        .await,
                );
                let batch_id = built.payload["result"]["batch_id"]
                    .as_str()
                    .unwrap()
                    .to_string();
                save_the_pilot_invoice_as_a_note(&server, directory.path(), voucher_type);
                SCRIPTED_APPROVAL
                    .scope(
                        ScriptedApproval::approving(),
                        server.call_tool(
                            "post_import",
                            json!({"company_guid":PILOT_GUID,"batch_id":batch_id}),
                        ),
                    )
                    .await
            })
            .await;
        let observed = sent_after(simulator, &response);
        let error = &response["structuredContent"]["result"]["error"];
        assert_eq!(
            error["code"], "note_registered_customer_not_supported",
            "{voucher_type}: {response}"
        );
        // Each request matches the kind the order names, and the order holds
        // no import, so no import was sent.
        assert_sent_as_pilot(&order, &observed);
        assert!(!String::from_utf8(journal(directory.path()))
            .unwrap()
            .contains("\"dispatch_intent\""));
    }
}

/// `build_import_xml` called as a tool on a simulator answering `plans` (and
/// one more): its response, the requests it sent, and whether it wrote the
/// import journal.
async fn pilot_note_build(
    plans: Vec<ScenarioPlan>,
    args: Value,
) -> (Value, Vec<tally_protocol_simulator::ObservedRequest>, bool) {
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let response = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            PILOT_NOTES_QUALIFIED,
            server.call_tool("build_import_xml", args),
        )
        .await;
    let observed = sent_after(simulator, &response);
    let journal = directory.path().join("agent-import-ledger.jsonl").exists();
    (response, observed, journal)
}

/// Each request of `observed` that `order` names other than the status probe
/// is the one the Sales build sends there (`pilot_request_sha256`); the
/// original's read is row 2162-M1's August request.
fn assert_sent_as_pilot(order: &str, observed: &[tally_protocol_simulator::ObservedRequest]) {
    assert_eq!(observed.len(), order.len(), "{order}");
    for (position, (letter, request)) in order.chars().zip(observed).enumerate() {
        let letter = if letter == '5' { 'U' } else { letter };
        if letter != 's' {
            assert_eq!(
                request.request_body_sha256,
                pilot_request_sha256(letter),
                "{letter} at {position}"
            );
        }
    }
}

/// A Credit Note's original invoice is read before its masters, as the
/// Sales-class read of its month that row 2162-M1 sent, and judged on that
/// row's captured answer through the tool (#2346): an original the book holds
/// live lets the note go on to its masters, one the book does not hold and one
/// it holds cancelled each refuse the note under its own code, with nothing
/// sent after the read and nothing written.
#[tokio::test]
async fn a_notes_original_invoice_is_read_as_sales_and_must_be_live_in_the_book() {
    // Live: BP/26-27/0010 of 1 Aug 2026. The note goes on to the listing,
    // the rates and the voucher types, each the Sales build's own request,
    // and is refused there by the predefined type's numbering.
    let live = concat!(
        "seesesekskseemsmse",
        "eUsUse",
        "ebsbscscsbsbse",
        "see",
        "bsbsLsLsPsPsgsgsbsbs",
        "ese",
        "eQsQse",
        "eTsTse"
    );
    let cases = [
        (
            "live",
            live,
            pilot_note_args("2026-08-01", "BP/26-27/0010", "2026-08-01"),
            "invoice_voucher_type_numbering_not_manual",
        ),
        // Absent: the captured August with that row removed (DERIVED).
        (
            "absent",
            concat!("seesesekskseemsmse", "e5s5se"),
            pilot_note_args("2026-08-01", "BP/26-27/0010", "2026-08-01"),
            "note_original_invoice_not_in_book",
        ),
        // Cancelled: BP/26-27/0041 of 20 Aug 2026, as captured.
        (
            "cancelled",
            concat!("seesesekskseemsmse", "eUsUse"),
            pilot_note_args("2026-08-20", "BP/26-27/0041", "2026-08-20"),
            "note_original_invoice_cancelled",
        ),
    ];
    for (case, order, args, code) in cases {
        assert!(order.starts_with(PILOT_NOTE_BEFORE_ORIGINAL));
        let (response, observed, journal) =
            pilot_note_build(order.chars().map(pilot_plan).collect(), args).await;
        let result = &response["structuredContent"]["result"];
        assert_eq!(result["state"], "refused", "{case}: {response}");
        assert_eq!(
            result["reason"], "invoice_not_admitted",
            "{case}: {response}"
        );
        let refusals = result["refusals"].as_array().unwrap();
        assert_eq!(refusals.len(), 1, "{case}: {response}");
        assert_eq!(refusals[0]["code"], code, "{case}: {response}");
        assert!(
            response["structuredContent"]["evidence"]["bytes"]
                .as_u64()
                .is_some_and(|bytes| bytes > 0),
            "{case}: {response}"
        );
        assert_sent_as_pilot(order, &observed);
        assert!(!journal, "{case}: no batch is saved");
    }
}

/// A read of a note's original invoice that fails, or whose answer cannot be
/// read, fails the build under the transport's or the parse's own code, never
/// as an original not in the book (#2346). The first send of the read fails
/// both ways the transport can (an HTTP error, a reset before the answer), and
/// nothing is sent after it; the answer DERIVED from the captured August with
/// the original's cancelled flag removed fails as unreadable.
#[tokio::test]
async fn a_failed_or_unreadable_original_invoice_read_fails_closed() {
    let args = || pilot_note_args("2026-08-01", "BP/26-27/0010", "2026-08-01");
    let before = || -> Vec<ScenarioPlan> {
        format!("{PILOT_NOTE_BEFORE_ORIGINAL}e")
            .chars()
            .map(pilot_plan)
            .collect()
    };
    for (how, plan, cause) in [
        (
            "an HTTP error",
            ScenarioPlan::new(Fixture::SyntheticXml("<ENVELOPE/>".into())).with_http_status(500),
            json!("http_status_failure"),
        ),
        // Observed on this read: a reset fails with no cause and no endpoint.
        (
            "a reset",
            pilot_plan('U').with_delivery(Delivery::ResetBeforeBody),
            Value::Null,
        ),
    ] {
        let mut plans = before();
        plans.push(plan);
        let (response, observed, journal) = pilot_note_build(plans, args()).await;
        let error = &response["structuredContent"]["result"]["error"];
        // The build's code for any admitted read that failed in transport.
        assert_eq!(
            error["code"], "agent_runtime_read_failed",
            "{how}: {response}"
        );
        assert_eq!(error["cause"], cause, "{how}: {response}");
        assert_eq!(
            response["structuredContent"]["evidence"]["reason_code"], "agent_runtime_read_failed",
            "{how}: {response}"
        );
        assert!(
            response["structuredContent"]["result"]["refusals"].is_null(),
            "{how}: {response}"
        );
        assert_sent_as_pilot(&format!("{PILOT_NOTE_BEFORE_ORIGINAL}eU"), &observed);
        assert!(!journal, "{how}");
    }
    // DERIVED: the captured August with the one `ISCANCELLED` element of
    // BP/26-27/0010's row removed.
    let august = captured(super::super::tests::lab_number_months()[4].3);
    let at = august
        .find("<VOUCHERNUMBER>BP/26-27/0010</VOUCHERNUMBER>")
        .unwrap();
    let start = august[..at].rfind("<VOUCHER ").unwrap();
    let end = at + august[at..].find("</VOUCHER>").unwrap();
    let flag = "<ISCANCELLED TYPE=\"Logical\">No</ISCANCELLED>";
    assert_eq!(august[start..end].matches(flag).count(), 1);
    let unread = format!(
        "{}{}{}",
        &august[..start],
        august[start..end].replacen(flag, "", 1),
        &august[end..]
    );
    let order = format!("{PILOT_NOTE_BEFORE_ORIGINAL}eUsUse");
    let plans = order
        .chars()
        .map(|letter| match letter {
            'U' => pilot_answer(unread.clone()),
            other => pilot_plan(other),
        })
        .collect();
    let (response, observed, journal) = pilot_note_build(plans, args()).await;
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"], "invoice_read_malformed",
        "{response}"
    );
    assert!(
        response["structuredContent"]["evidence"]["bytes"]
            .as_u64()
            .is_some_and(|bytes| bytes > 0),
        "{response}"
    );
    assert_sent_as_pilot(&order, &observed);
    assert!(!journal);
}

// ---- The queue re-reads the invoice's masters (#1337) ----
//
// The build and the re-reads before the post are the pilot lab's own answers.
// What changes is only what Tally answers the queue's own re-read, after the
// approval: a master that moved while the dialog was open, or in the seconds
// between the last read and the queue. Each answer changed is a captured one
// with a stated edit; where the edit is not enough to make an answer Tally
// could give, the test says what it stands for.

const PILOT_QUEUE_BLOCK: &str = pilot_queue_block!();
const PILOT_QUEUE_ANCHOR: &str = "mekskseecscse";

/// Where the queue's re-read of the invoice's masters stands in `PILOT_ORDER`.
fn pilot_queue_range() -> std::ops::Range<usize> {
    assert_eq!(PILOT_ORDER.matches(PILOT_QUEUE_ANCHOR).count(), 1);
    let start = PILOT_ORDER.find(PILOT_QUEUE_ANCHOR).unwrap() + PILOT_QUEUE_ANCHOR.len();
    assert_eq!(
        &PILOT_ORDER[start..start + PILOT_QUEUE_BLOCK.len()],
        PILOT_QUEUE_BLOCK
    );
    start..start + PILOT_QUEUE_BLOCK.len()
}

/// The positions in `PILOT_ORDER` of the queue's requests of one kind.
fn pilot_queue_positions(letter: char) -> Vec<usize> {
    pilot_queue_range()
        .filter(|at| PILOT_ORDER[*at..].starts_with(letter))
        .collect()
}

/// The captured answer to a kind of read, as text.
fn pilot_text(letter: char) -> String {
    captured(pilot_bytes(letter).expect("a kind with an answer"))
}

/// A change of one captured answer, by its place in `PILOT_ORDER`.
struct Changed {
    positions: Vec<usize>,
    body: String,
}

/// The pilot lab's replay, with some answers changed.
fn pilot_lab_changed(
    order: &str,
    changes: &[Changed],
) -> (SequenceSimulator, Server, tempfile::TempDir) {
    let plans = order
        .chars()
        .enumerate()
        .map(|(position, letter)| {
            match changes
                .iter()
                .find(|change| change.positions.contains(&position))
            {
                Some(change) => pilot_answer(change.body.clone()),
                None => pilot_plan(letter),
            }
        })
        .collect();
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    (simulator, server, directory)
}

/// What a replay of the build and the post met.
struct PilotRun {
    response: Value,
    observed: Vec<tally_protocol_simulator::ObservedRequest>,
    journal_after_build: Vec<u8>,
    journal_after_post: Vec<u8>,
}

async fn pilot_post_changed(changes: &[Changed]) -> PilotRun {
    pilot_post_changed_in(PILOT_ORDER, changes).await
}

/// As [`pilot_post_changed`], over another order of requests.
async fn pilot_post_changed_in(order: &str, changes: &[Changed]) -> PilotRun {
    pilot_post_on(pilot_lab_changed(order, changes)).await
}

/// The build and the post of the pilot lab's invoice, over a replay.
async fn pilot_post_on(
    (simulator, server, directory): (SequenceSimulator, Server, tempfile::TempDir),
) -> PilotRun {
    let remote_id = Uuid::parse_str("00000000-0000-4000-8000-000000000777").unwrap();
    let (response, journal_after_build) = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(PILOT_QUALIFIED, async {
            let built = built_or_panic(
                server
                    .build_import_xml(&pilot_args("BRIDGE Walk-in", "25.02", "1051.00"))
                    .await,
            );
            let batch_id = built.payload["result"]["batch_id"]
                .as_str()
                .unwrap()
                .to_string();
            let journal_after_build = journal(directory.path());
            let response = SCRIPTED_REMOTE_IDS
                .scope(
                    vec![remote_id],
                    SCRIPTED_APPROVAL.scope(
                        ScriptedApproval::approving(),
                        server.call_tool(
                            "post_import",
                            json!({"company_guid":PILOT_GUID,"batch_id":batch_id}),
                        ),
                    ),
                )
                .await;
            (response, journal_after_build)
        })
        .await;
    PilotRun {
        response,
        observed: sent(simulator),
        journal_after_build,
        journal_after_post: journal(directory.path()),
    }
}

// ---- The oldest release that reads a Sales line (#2162 item 4) ----
//
// Sales keeps the one import journal (ADR 0004, the slice 4 amendment). Every
// voucher of a batch line denies fields it does not know (the line itself does
// not), so one line a release cannot read refuses the whole journal there. The
// release notes name `mcp-v0.7.0` as the oldest release to install once Sales
// is on: `mcp-v0.6.1` reads the line, but refuses the content review and the
// person's settlement a Sales batch can gain. The tests below compare every
// path, the line's own members included, so they hold a stricter bar than that
// release's reader.

/// Every field path of the Sales line `mcp-v0.7.0` wrote for this replay, run
/// on that tag (`fcfb5ff6`) on 3 Nov 2026: [`journal_line_fields`] and a test
/// that wrote `pilot_post_changed(&[])`'s `journal_after_build` to a file were
/// added to this file on a checkout of the tag, that test run alone, and the
/// written line's paths taken by [`journal_line_fields`]. The line itself is
/// not kept: its batch id is a random identifier.
const MCP_V0_7_0_SALES_LINE_FIELDS: &[&str] = &[
    "/batch_id",
    "/built_at",
    "/cash_in_hand_ledgers",
    "/company",
    "/company/books_from",
    "/company/company_number",
    "/company/guid",
    "/company/name",
    "/company_guid",
    "/date_from",
    "/date_to",
    "/endpoint_origin",
    "/identity_scheme",
    "/identity_scheme=batch_v1",
    "/ledger_identities_3",
    "/ledger_identities_3[]/guid",
    "/ledger_identities_3[]/name",
    "/on_account_approved",
    "/pre_import_mark",
    "/pre_import_mark/kind",
    "/pre_import_mark/master_value",
    "/pre_import_mark/value",
    "/sha256",
    "/status",
    "/txn_ids",
    "/vouchers",
    "/vouchers[]/bridge_txn_id",
    "/vouchers[]/date",
    "/vouchers[]/entries",
    "/vouchers[]/entries[]/amount",
    "/vouchers[]/entries[]/ledger",
    "/vouchers[]/entries[]/side",
    "/vouchers[]/entries[]/side=Cr",
    "/vouchers[]/entries[]/side=Dr",
    "/vouchers[]/invoice",
    "/vouchers[]/invoice/observed",
    "/vouchers[]/invoice/observed/company_state",
    "/vouchers[]/invoice/observed/party_bill_wise",
    "/vouchers[]/invoice/observed/party_registration_type",
    "/vouchers[]/invoice/observed/party_state",
    "/vouchers[]/invoice/observed/sales_ledgers",
    "/vouchers[]/invoice/observed/voucher_type_guid",
    "/vouchers[]/invoice/place_of_supply",
    "/vouchers[]/invoice/round_off_ledger",
    "/vouchers[]/invoice/voucher_type_name",
    "/vouchers[]/narration",
    "/vouchers[]/reference",
    "/vouchers[]/voucher_number",
    "/vouchers[]/voucher_type",
    "/vouchers[]/voucher_type=Sales",
];

/// The paths the replay never writes: its party is unregistered, with no HSN
/// warning, no cash-in-hand answer and no approval. These are read from the
/// tag's types at `fcfb5ff6`, not from a run: `InvoiceObserved`
/// (`agent_import_invoice.rs:62`), `HsnWarning`, `HsnWarningCode` and
/// `HsnLevel` (`agent_import_invoice_hsn.rs:324`, `:286`, `:91`),
/// `CashInHandLedger` (`agent_import.rs:532`) and `OnAccountApproved`
/// (`agent_import_bill_wise.rs:311`).
const MCP_V0_7_0_FILLED_LINE_FIELDS: &[&str] = &[
    "/cash_in_hand_ledgers[]/bridge_txn_id",
    "/cash_in_hand_ledgers[]/ledger",
    "/on_account_approved[]/ledger",
    "/on_account_approved[]/party_digest",
    "/vouchers[]/invoice/observed/hsn_warnings",
    "/vouchers[]/invoice/observed/hsn_warnings[]/characters",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code=hsn_warning_not_a_sac_for_services",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code=hsn_warning_not_digits",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code=hsn_warning_not_six_digits",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code=hsn_warning_sac_for_goods",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code=hsn_warning_type_of_supply_not_judged",
    "/vouchers[]/invoice/observed/hsn_warnings[]/ledger",
    "/vouchers[]/invoice/observed/hsn_warnings[]/level",
    "/vouchers[]/invoice/observed/hsn_warnings[]/level/group",
    "/vouchers[]/invoice/observed/hsn_warnings[]/level=company",
    "/vouchers[]/invoice/observed/hsn_warnings[]/level=ledger",
    "/vouchers[]/invoice/observed/party_gstin",
];

/// The string fields of a batch line that are enums in the journal's types,
/// where a value the release does not know is refused as an unknown field is.
/// A value is checked only when a line here writes it.
const JOURNAL_LINE_ENUM_FIELDS: [&str; 5] = [
    "/identity_scheme",
    "/vouchers[]/voucher_type",
    "/vouchers[]/entries[]/side",
    "/vouchers[]/invoice/observed/hsn_warnings[]/code",
    "/vouchers[]/invoice/observed/hsn_warnings[]/level",
];

/// Each member's path in `value`, an array's items under `[]`, and each enum
/// field's value as `path=value`.
fn journal_line_fields(value: &Value, at: &str, fields: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::Object(members) => {
            for (key, member) in members {
                let path = format!("{at}/{key}");
                fields.insert(path.clone());
                journal_line_fields(member, &path, fields);
            }
        }
        Value::Array(items) => {
            for item in items {
                journal_line_fields(item, &format!("{at}[]"), fields);
            }
        }
        Value::String(text) if JOURNAL_LINE_ENUM_FIELDS.contains(&at) => {
            fields.insert(format!("{at}={text}"));
        }
        _ => {}
    }
}

/// The Sales line this build writes for the pilot lab's invoice holds no field
/// and no enum value that `mcp-v0.7.0` did not write for the same invoice, so
/// that release reads it. A field added to the line fails this: leave it out
/// when it is empty, or raise the release ADR 0004 and the release notes name.
/// `mcp-v0.6.0` does not know `sales_ledgers`, which the line holds.
///
/// The same line is then given what the replay never writes: a party GSTIN,
/// one HSN warning of each code and level, and one item in each of the
/// cash-in-hand and approval lists. It is read and written again by this
/// build's own types, so a member added under any of them shows.
#[tokio::test]
async fn the_sales_line_this_build_writes_is_read_by_mcp_v0_7_0() {
    let run = pilot_post_changed(&[]).await;
    let journal = String::from_utf8(run.journal_after_build).unwrap();
    let lines: Vec<&str> = journal.lines().collect();
    assert_eq!(lines.len(), 1, "the build writes one line: {journal}");
    let line: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(line["vouchers"][0]["voucher_type"], "Sales");
    let mut written = std::collections::BTreeSet::new();
    journal_line_fields(&line, "", &mut written);
    let mut released: std::collections::BTreeSet<String> = MCP_V0_7_0_SALES_LINE_FIELDS
        .iter()
        .map(|field| field.to_string())
        .collect();
    let unknown: Vec<&String> = written.difference(&released).collect();
    assert!(
        unknown.is_empty(),
        "fields mcp-v0.7.0 never wrote, so it refuses the journal: {unknown:?}"
    );
    assert!(written.contains("/vouchers[]/invoice/observed/sales_ledgers"));

    let mut filled = line.clone();
    let warning = |code: &str, level: Value| json!({"code": code, "ledger": "Sales", "level": level, "characters": 4});
    let observed = &mut filled["vouchers"][0]["invoice"]["observed"];
    observed["party_gstin"] = json!("registered");
    observed["hsn_warnings"] = json!([
        warning("hsn_warning_not_digits", json!("ledger")),
        warning("hsn_warning_not_six_digits", json!("company")),
        warning(
            "hsn_warning_not_a_sac_for_services",
            json!({"group": "Sales Sub"})
        ),
        warning("hsn_warning_sac_for_goods", json!("ledger")),
        warning("hsn_warning_type_of_supply_not_judged", json!("ledger")),
    ]);
    filled["cash_in_hand_ledgers"] = json!([{
        "bridge_txn_id": line["vouchers"][0]["bridge_txn_id"],
        "ledger": "Cash",
    }]);
    filled["on_account_approved"] = json!([{"ledger": "Walk-in", "party_digest": "digest"}]);
    let typed: ImportLedgerLine = serde_json::from_value(filled).unwrap();
    let mut written = std::collections::BTreeSet::new();
    journal_line_fields(&serde_json::to_value(&typed).unwrap(), "", &mut written);
    let filled_fields: std::collections::BTreeSet<String> = MCP_V0_7_0_FILLED_LINE_FIELDS
        .iter()
        .map(|field| field.to_string())
        .collect();
    let unwritten: Vec<&String> = filled_fields.difference(&written).collect();
    assert!(unwritten.is_empty(), "the filled line lost: {unwritten:?}");
    released.extend(filled_fields);
    let unknown: Vec<&String> = written.difference(&released).collect();
    assert!(
        unknown.is_empty(),
        "fields mcp-v0.7.0 does not know, so it refuses the journal: {unknown:?}"
    );
}

/// The status record kinds `mcp-v0.7.0` reads, from its `StatusKind` at the
/// tag (`fcfb5ff6`, `agent_import_ledger.rs`). A record of any other kind
/// refuses the whole journal there.
const MCP_V0_7_0_STATUS_KINDS: [&str; 8] = [
    "verification_status",
    "dispatch_intent",
    "dispatch_response",
    "post_span_verdict",
    "stop_release",
    "rollback_seen",
    "content_review",
    "person_settlement",
];

/// Every field path of a status record `mcp-v0.7.0` reads, from its
/// `StatusRecord`, `DispatchResponse` and `PostedVoucherIdentity` at the tag
/// (`fcfb5ff6`), each of which refuses a field it does not know. A response's
/// `outcome` is read there without refusing one, so its members are not
/// compared.
const MCP_V0_7_0_STATUS_RECORD_FIELDS: &[&str] = &[
    "/batch_id",
    "/batch_sha256",
    "/binding_refusal",
    "/bindings",
    "/bindings[]/bridge_txn_id",
    "/bindings[]/guid",
    "/bindings[]/master_id",
    "/mark_read",
    "/native_remote_id",
    "/native_remote_ids",
    "/native_request_sha256",
    "/pre_post_voucher_mark",
    "/proof",
    "/record_type",
    "/records_before_read",
    "/release_seen",
    "/response",
    "/response/bytes",
    "/response/outcome",
    "/response/request_sha256",
    "/response/response_sha256",
    "/reviewed_binding",
    "/status",
];

/// The whole release flow (#1038): a post read back verified, the restore
/// seen by the release's own read, the release, then a fresh batch of the
/// released row posted and read back verified. The one record it writes that
/// `mcp-v0.7.0` cannot read is the release itself, which refuses the journal
/// there (ADR 0018, the #1038 amendment). Every other record is walked: the
/// batch lines hold no field and no enum value beyond those that release
/// wrote for the Sales replay, with a Journal's `voucher_type`, which its
/// `VoucherType` at the tag holds, and the status records no field beyond its
/// `StatusRecord`'s. A kind or field added to this flow fails this: leave it
/// out when it is empty, or raise the release the notes name.
#[tokio::test]
async fn a_release_flow_adds_only_row_release_to_what_mcp_v0_7_0_reads() {
    let release_tests::Restored {
        directory,
        server,
        simulator: _simulator,
        line,
    } = release_tests::posted_then_read(release_tests::rolled_back_reads(1)).await;
    let released = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool(
                "acknowledge_post_review",
                json!({"company_guid":GUID,"batch_id":line.batch_id,"doubt":"rolled_back"}),
            ),
        )
        .await;
    assert_eq!(
        released["structuredContent"]["result"]["state"], "rows_released",
        "{released}"
    );

    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(company_marks(11, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(untagged_posted_journal(), 11));
    plans.extend(probe());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let server = release_tests::moved_to(&server, simulator.address(), directory.path());
    let fresh = saved_line_as(
        &server,
        &format!("bridge-{}", Uuid::new_v4()),
        "BRIDGE_MCP_LIVE_20260906_A1",
    );
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool(
                "post_import",
                json!({"company_guid":GUID,"batch_id":fresh.batch_id}),
            ),
        )
        .await;
    let _ = sent(simulator);
    assert_eq!(
        posted["structuredContent"]["result"]["dispatch"]["state"], "posted_verified",
        "{posted}"
    );
    let records: Vec<Value> = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect();

    let kinds: std::collections::BTreeSet<&str> = records
        .iter()
        .filter_map(|record| record["record_type"].as_str())
        .collect();
    let unknown: Vec<&&str> = kinds
        .iter()
        .filter(|kind| !MCP_V0_7_0_STATUS_KINDS.contains(*kind))
        .collect();
    assert_eq!(unknown, [&"row_release"], "{kinds:?}");

    let mut known: std::collections::BTreeSet<String> = MCP_V0_7_0_SALES_LINE_FIELDS
        .iter()
        .map(|field| field.to_string())
        .collect();
    known.insert("/vouchers[]/voucher_type=Journal".into());
    let status_fields: std::collections::BTreeSet<String> = MCP_V0_7_0_STATUS_RECORD_FIELDS
        .iter()
        .map(|field| field.to_string())
        .collect();
    let mut walked = std::collections::BTreeSet::new();
    for record in records
        .iter()
        .filter(|record| record["record_type"] != "row_release")
    {
        let mut written = std::collections::BTreeSet::new();
        journal_line_fields(record, "", &mut written);
        let unknown: Vec<&String> = if record.get("record_type").is_none() {
            walked.insert(record["batch_id"].as_str().unwrap_or_default());
            written.difference(&known).collect()
        } else {
            written
                .difference(&status_fields)
                .filter(|field| !field.starts_with("/response/outcome/"))
                .collect()
        };
        assert!(
            unknown.is_empty(),
            "fields mcp-v0.7.0 does not know, so it refuses the journal: {unknown:?} in {record}"
        );
    }
    assert!(walked.contains(line.batch_id.as_str()), "{walked:?}");
    assert!(walked.contains(fresh.batch_id.as_str()), "{walked:?}");
}

/// The post was refused in the queue, loud and before anything was recorded or
/// sent: exactly `requests` requests were made and the write was not, no
/// dispatch intent was journaled, and the only record added is the one
/// verification status. Returns the refusal.
fn pilot_refused_in_the_queue(run: &PilotRun, code: &str, requests: usize) -> Value {
    let result = &run.response["structuredContent"]["result"];
    let error = &result["error"];
    assert_eq!(error["code"], code, "{}", run.response);
    assert_eq!(result["attempt_recorded"], false, "{}", run.response);
    assert_eq!(
        run.observed.len(),
        requests,
        "the requests sent, and no write"
    );
    assert!(run
        .observed
        .iter()
        .all(|request| request.request_body_sha256 != PILOT_REQUEST_SHA256));
    assert_eq!(
        appended_kinds(&run.journal_after_build, &run.journal_after_post),
        ["verification_status"]
    );
    assert!(!String::from_utf8(run.journal_after_post.clone())
        .unwrap()
        .contains("\"dispatch_intent\""));
    error.clone()
}

/// The voucher type was changed between the build and the queue's re-read (the
/// GUID the type is read with differs in its last hex digit): the post is
/// refused as a master that moved, and the cause names it. SYNTHETIC answer: the
/// captured one with that digit edited; it stands for a change, and is not
/// Tally's answer to one.
#[tokio::test]
async fn a_voucher_type_that_changed_after_the_approval_is_refused_in_the_queue() {
    let run = pilot_post_changed(&[Changed {
        positions: pilot_queue_positions('T'),
        body: replaced_once(&pilot_text('T'), "000000ce", "000000cf"),
    }])
    .await;
    let error = pilot_refused_in_the_queue(
        &run,
        "import_invoice_masters_changed",
        PILOT_ORDER.find('Z').unwrap(),
    );
    assert_eq!(error["cause"], "voucher_type", "{}", run.response);
}

/// A number another voucher took while the approval waited is refused under
/// the admission's own code, not as a master that moved. The queue's August
/// read is served the captured August answer, which holds `BP/26-27/0010`
/// (the build's was the same answer without that row): it stands for the
/// number taken in between, which the lab did not stage.
#[tokio::test]
async fn a_number_taken_after_the_approval_is_refused_in_the_queue_under_its_own_code() {
    let run = pilot_post_changed(&[Changed {
        positions: pilot_queue_positions('5'),
        body: pilot_text('U'),
    }])
    .await;
    let error = pilot_refused_in_the_queue(
        &run,
        "invoice_number_already_used",
        PILOT_ORDER.find('Z').unwrap(),
    );
    assert_eq!(error["cause"], Value::Null, "{}", run.response);
}

/// The company's registration read as composition while the approval waited
/// (the registration type of the captured unit edited): refused under the
/// admission's own code. SYNTHETIC answer: the captured tax unit with that one
/// edit; it stands for a lapse, and is not Tally's answer to one.
#[tokio::test]
async fn a_company_registration_that_lapsed_after_the_approval_is_refused_in_the_queue() {
    let from = "<REGISTRATIONTYPE>Regular</REGISTRATIONTYPE>";
    let tax_units = pilot_text('C');
    assert_eq!(tax_units.matches(from).count(), 1);
    let run = pilot_post_changed(&[Changed {
        positions: pilot_queue_positions('C'),
        body: tax_units.replacen(from, "<REGISTRATIONTYPE>Composition</REGISTRATIONTYPE>", 1),
    }])
    .await;
    pilot_refused_in_the_queue(
        &run,
        "invoice_company_registration_not_regular",
        PILOT_ORDER.find('Z').unwrap(),
    );
}

/// The company's GST turned off while the approval waited: the queue's re-read
/// of the company object is answered by row 2162-GY's answer with GST off
/// (`pilot-lab-gy`, a copy with the company number replaced; see its
/// PROVENANCE.md), the build having been admitted on the pilot lab's own.
/// Refused under the admission's own code before any write.
#[tokio::test]
async fn a_company_whose_gst_was_turned_off_after_the_approval_is_refused_in_the_queue() {
    let off = captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-gy/gy-s4-company-object.utf16le.xml"
    ));
    assert_eq!(
        off.matches("<ISGSTON TYPE=\"Logical\">No</ISGSTON>")
            .count(),
        1
    );
    assert_eq!(pilot_text('O').matches(">Yes</ISGSTON>").count(), 1);
    let positions = pilot_queue_positions('O');
    assert!(!positions.is_empty());
    let run = pilot_post_changed(&[Changed {
        positions,
        body: off,
    }])
    .await;
    pilot_refused_in_the_queue(
        &run,
        "invoice_company_gst_off",
        PILOT_ORDER.find('Z').unwrap(),
    );
}

/// The customer given the company's own GSTIN while the approval waited (its
/// registration row in the queue's listing edited, as in the build test):
/// refused under the admission's own code, not as a master that moved.
/// SYNTHETIC answer: the captured listing with that one stated edit; it stands
/// for a change, and is not Tally's answer to one.
#[tokio::test]
async fn a_customer_given_the_companys_gstin_after_the_approval_is_refused_in_the_queue() {
    let run = pilot_post_changed(&[Changed {
        positions: pilot_queue_positions('L'),
        body: super::super::tests::lab_invoice_listing_with_walk_in_gstin("08ZZZZZ0000Z1ZQ"),
    }])
    .await;
    let error = pilot_refused_in_the_queue(
        &run,
        "invoice_party_gstin_is_company_own",
        PILOT_ORDER.find('Z').unwrap(),
    );
    assert_eq!(error["cause"], Value::Null, "{}", run.response);
}

/// Where the queue's re-read of the invoice's masters starts in `PILOT_ORDER`:
/// the number of requests made when it begins.
fn pilot_queue_start() -> usize {
    pilot_queue_range().start
}

/// The size limits and the currency are judged on what the queue has already
/// read before any read of the invoice's plan is sent (#1337), as the build
/// judges them before the listing is read. A book over the voucher mark is
/// refused with the queue's reads up to its currency made and none of the
/// invoice's.
///
/// SYNTHETIC answer: the captured binding marks with the voucher mark edited
/// to 25,001. It stands for a book that grew; it is not Tally's answer for one,
/// and shows only that the queue judges the limit before it sends an invoice
/// read.
#[tokio::test]
async fn a_book_over_the_voucher_mark_after_the_approval_is_refused_before_any_invoice_read() {
    let at = PILOT_ORDER.find(PILOT_QUEUE_ANCHOR).unwrap();
    assert_eq!(&PILOT_ORDER[at..at + 1], "m");
    let marks = pilot_text('m');
    assert_eq!(marks.matches(" 16</ALTVCHID>").count(), 1);
    let run = pilot_post_changed(&[Changed {
        positions: vec![at],
        body: marks.replacen(" 16</ALTVCHID>", " 30001</ALTVCHID>", 1),
    }])
    .await;
    pilot_refused_in_the_queue(&run, "invoice_book_too_many_vouchers", pilot_queue_start());
}

/// A book past the marks the whole-book listing was held to is read and posted
/// like any other (#1331): the listing names the invoice's ledgers, so the
/// masters' mark decides nothing. SYNTHETIC answers: every captured answer that
/// carries the master mark, edited to 900,000. It stands for a large book; it
/// is not Tally's answer for one, and a post on one has not been run.
#[tokio::test]
async fn a_book_past_the_old_master_mark_is_posted_on_its_ledgers_alone() {
    let run = pilot_post_changed(&['m', 'M', 'b'].map(|letter| {
        Changed {
            positions: PILOT_ORDER
                .char_indices()
                .filter_map(|(position, kind)| (kind == letter).then_some(position))
                .collect(),
            body: replaced_once(&pilot_text(letter), " 223</ALTMSTID>", " 900000</ALTMSTID>"),
        }
    }))
    .await;
    let result = &run.response["structuredContent"]["result"];
    assert_eq!(
        result["verification_status"], "posted_verified",
        "{}",
        run.response
    );
    assert_eq!(run.observed.len(), PILOT_ORDER.len());
}

/// A currency master added while the approval waited is refused under its own
/// code before any read of the invoice.
///
/// SYNTHETIC answer: the multi-currency capture is another company's, and stands
/// for the pilot lab's currency answer after a master was added. It shows that
/// the currency is judged before an invoice read is sent, not what Tally
/// answers for the pilot lab with two currency masters.
#[tokio::test]
async fn a_currency_added_after_the_approval_is_refused_before_any_invoice_read() {
    let queue_currency = PILOT_ORDER.find(PILOT_QUEUE_ANCHOR).unwrap() + 8;
    assert_eq!(&PILOT_ORDER[queue_currency..queue_currency + 3], "csc");
    let run = pilot_post_changed(&[Changed {
        positions: vec![queue_currency, queue_currency + 2],
        body: two_currencies(),
    }])
    .await;
    pilot_refused_in_the_queue(
        &run,
        "import_multi_currency_unsupported",
        pilot_queue_start(),
    );
}

/// A master changed after the queue's last invoice read is not seen by the
/// judge; the aim check sees the company's master mark move (the aim marks
/// edited to read one higher), and refuses. SYNTHETIC answer: the captured aim
/// marks with that one edit.
#[tokio::test]
async fn a_master_mark_that_moves_after_the_invoice_reads_is_refused_by_the_aim_check() {
    let aim = PILOT_ORDER.find('Z').unwrap() - 1;
    assert_eq!(&PILOT_ORDER[aim..aim + 1], "m");
    let marks = pilot_text('m');
    let run = pilot_post_changed(&[Changed {
        positions: vec![aim],
        body: replaced_once(&marks, " 223</ALTMSTID>", " 224</ALTMSTID>"),
    }])
    .await;
    pilot_refused_in_the_queue(&run, "post_masters_moved", PILOT_ORDER.find('Z').unwrap());
}

/// What Tally used as the HSN/SAC of the two sales lines of `BP/26-27/0010`,
/// as its read-back says and the response shows it: each line's code from its
/// own ledger.
fn pilot_invoice_lines() -> Value {
    let line = |ledger: &str, code: &str| {
        json!({"ledger":ledger,"hsn_code":code,"hsn_source_type":"Ledger",
               "hsn_ledger_source":ledger,"hsn_group_source":null,"hsn_resolved":true})
    };
    json!([
        line("BRIDGE Svc 998313 5%", "998313"),
        line("BRIDGE Svc 998314 5%", "998314")
    ])
}

/// The one `tag` element of `xml`, from its open tag to its close tag.
fn pilot_element<'a>(xml: &'a str, tag: &str) -> &'a str {
    let open = format!("<{tag}");
    let starts = xml
        .match_indices(&open)
        .map(|(at, _)| at)
        .filter(|at| matches!(xml.as_bytes()[at + open.len()], b'>' | b' '))
        .collect::<Vec<_>>();
    assert_eq!(starts.len(), 1, "one {tag}");
    let close = format!("</{tag}>");
    let end = starts[0] + xml[starts[0]..].find(&close).unwrap() + close.len();
    &xml[starts[0]..end]
}

/// SYNTHETIC, not Tally's answer: the lab's read-back of `BP/26-27/0010`
/// carrying the GSTR-1 flags of an invoice Tally lists as uncertain. No capture
/// shows 0010 uncertain: the three
/// flag elements are copied, as Tally wrote them, from the lab's read-back of
/// `BP/26-27/0021` while its GSTR-1 listed it as uncertain, and nothing else
/// changes.
fn pilot_readback_uncertain() -> String {
    let included = captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-no.utf16le.xml"
    ));
    let uncertain = captured(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-status-uncertain.utf16le.xml"
    ));
    let mut answer = included.clone();
    for tag in [
        "VCHGSTSTATUSISINCLUDED",
        "VCHGSTSTATUSISUNCERTAIN",
        "VCHGSTSTATUSISEXCLUDED",
    ] {
        answer = answer.replacen(
            pilot_element(&included, tag),
            pilot_element(&uncertain, tag),
            1,
        );
    }
    assert_ne!(answer, included);
    crate::agent::agent_import::invoice::with_registration(&answer)
}

/// A month read after a clean read-back that fails is a difference, never a
/// pass (#2162): the month reads end there, and the invoice ends
/// `posted_divergent` with `invoice_number_read_failed` alone. March's first
/// send, the last month read, fails both ways the transport can: Tally
/// answering with an HTTP error, and the connection reset before the answer.
#[tokio::test]
async fn a_month_read_that_fails_after_a_clean_read_back_ends_the_invoice_divergent() {
    let after_post = PILOT_ORDER.len() - PILOT_NUMBER_READ_AFTER_POST.len();
    let failing = after_post + PILOT_NUMBER_READ_AFTER_POST.find('z').unwrap();
    for (how, plan) in [
        (
            "an HTTP error",
            ScenarioPlan::new(Fixture::SyntheticXml("<ENVELOPE/>".into())).with_http_status(500),
        ),
        (
            "a reset",
            pilot_plan('z').with_delivery(tally_protocol_simulator::Delivery::ResetBeforeBody),
        ),
    ] {
        let mut plans: Vec<ScenarioPlan> = PILOT_ORDER[..failing].chars().map(pilot_plan).collect();
        plans.push(plan);
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let run = pilot_post_on((simulator, server, directory)).await;
        let result = &run.response["structuredContent"]["result"];
        let voucher = &result["vouchers"][0];
        assert_eq!(
            voucher["status"], "posted_divergent",
            "{how}: {}",
            run.response
        );
        assert_eq!(
            voucher["diffs"],
            json!([{"invoice_fields": ["invoice_number_read_failed"]}]),
            "{how}"
        );
        assert_eq!(result["counts"]["posted_divergent"], 1, "{how}");
        assert_eq!(result["counts"]["posted_verified"], 0, "{how}");
        // The month reads before March were each the build's own request;
        // nothing was sent after the failed one.
        assert_eq!(run.observed.len(), failing + 1, "{how}");
        for (position, request) in run.observed.iter().enumerate().skip(after_post) {
            let letter = PILOT_ORDER.as_bytes()[position] as char;
            if !"123456789xyzU".contains(letter) {
                continue;
            }
            assert_eq!(
                request.request_body_sha256,
                pilot_request_sha256(letter),
                "{how} at {position}"
            );
        }
    }
}

/// #691: an invoice posted on the pilot lab's answers whose read-back Tally's
/// GSTR-1 lists as uncertain ends `posted_divergent` with that code alone, and
/// stops the company: the next invoice build is refused, naming the batch,
/// before its admission reads Tally.
#[tokio::test]
async fn an_invoice_the_gstr_1_lists_as_uncertain_ends_divergent_and_stops_the_next_invoice() {
    let readback = pilot_readback_uncertain();
    // The post as on the verified replay, up to its read-back: that read-back
    // differs, so the number read after it is not sent. Then the reads a
    // second build makes before its admission, as many as the build refused
    // on the walk-in ledger's earlier spelling makes: the admission itself
    // reads nothing.
    let order = format!(
        "{}{}",
        PILOT_ORDER
            .strip_suffix(PILOT_NUMBER_READ_AFTER_POST)
            .unwrap(),
        &PILOT_ORDER[..PILOT_ORDER.find('k').unwrap() + 5]
    );
    let simulator = SequenceSimulator::spawn(with_sentinel(
        order
            .chars()
            .map(|letter| match letter {
                'R' => ScenarioPlan::new(Fixture::SyntheticXml(readback.clone()))
                    .with_encoding(WireEncoding::Utf16LeNoBom)
                    .with_framing(ResponseFraming::ContentLength),
                other => pilot_plan(other),
            })
            .collect(),
    ))
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let remote_id = Uuid::parse_str("00000000-0000-4000-8000-000000000777").unwrap();
    let (response, again, batch_id) = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(PILOT_QUALIFIED, async {
            let built = built_or_panic(
                server
                    .build_import_xml(&pilot_args("BRIDGE Walk-in", "25.02", "1051.00"))
                    .await,
            );
            let batch_id = built.payload["result"]["batch_id"]
                .as_str()
                .unwrap()
                .to_string();
            let response = SCRIPTED_REMOTE_IDS
                .scope(
                    vec![remote_id],
                    SCRIPTED_APPROVAL.scope(
                        ScriptedApproval::approving(),
                        server.call_tool(
                            "post_import",
                            json!({"company_guid":PILOT_GUID,"batch_id":batch_id}),
                        ),
                    ),
                )
                .await;
            // Judged after the post's own result, below.
            let again = server
                .build_import_xml(&pilot_args("BRIDGE Walk-in", "25.02", "1051.00"))
                .await;
            (response, again, batch_id)
        })
        .await;
    let observed = sent(simulator);
    let result = &response["structuredContent"]["result"];
    let voucher = &result["vouchers"][0];
    assert_eq!(voucher["status"], "posted_divergent", "{response}");
    assert_eq!(
        voucher["diffs"],
        json!([{"invoice_fields": ["gst_status_uncertain"]}])
    );
    assert_eq!(voucher["invoice_lines"], pilot_invoice_lines());
    assert_eq!(
        voucher["next_step"],
        crate::agent::agent_import::verification::INVOICE_DIVERGENT_NEXT_STEP
    );
    assert_eq!(result["counts"]["posted_divergent"], 1);
    assert_eq!(result["counts"]["posted_verified"], 0);
    // The company is stopped by that batch, and the next invoice is refused.
    assert_eq!(
        server.import_invoice_stop(PILOT_GUID),
        Ok(Some(batch_id.clone()))
    );
    let again = built_or_panic(again);
    let refused = &again.payload["result"];
    assert_eq!(refused["state"], "refused", "{refused}");
    assert_eq!(refused["refusals"][0]["code"], "invoice_company_stopped");
    assert_eq!(refused["refusals"][0]["detail"], batch_id.as_str());
    assert_eq!(refused["refusals"].as_array().unwrap().len(), 1);
    // Every answer was asked for and none more: the second build's admission
    // sent Tally nothing.
    assert_eq!(observed.len(), order.len());
}

// ---- the transfer check at send ---------------------------------------------------

/// The statement row of the send-time check: a date, zeros built at run time, then a suffix.
fn statement_row() -> &'static str {
    static TEXT: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| format!("st-20260901-{:0>14}d1", 0));
    &TEXT
}

/// A statement of only skipped rows, recorded for this company through the
/// server's endpoint, that skips `statement_row()` as carried by another account.
fn skip_the_row(server: &Server) {
    use std::io::Write;
    let record = statement_facts::SkipOnlyRecord {
        record_id: format!("skips-{}", Uuid::new_v4().hyphenated()),
        company_guid: canonical_batch_guid(GUID),
        endpoint_origin: super::super::super::canonical_loopback_origin(&server.settings.endpoint)
            .unwrap(),
        built_at: "2026-09-22T00:00:01Z".into(),
        statement: statement_facts::StatementFacts {
            bank_ledger_guid: "guid-bank-a".into(),
            coverage: None,
            contra_rows: Vec::new(),
            skip_rows: vec![statement_facts::SkipRow {
                bridge_txn_id: statement_row().into(),
                date: TallyDate::parse("20260901").unwrap(),
                amount: "12.50".into(),
                direction: statement_facts::RowDirection::Outflow,
                other_ledger_guid: "guid-bank-b".into(),
                reference: None,
                instrument: None,
                reversed_same_day: false,
            }],
        },
    };
    let mut bytes = serde_json::to_vec(&record).unwrap();
    bytes.push(b'\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(server.settings.data_dir.join(statement_facts::SKIPS_FILE))
        .unwrap()
        .write_all(&bytes)
        .unwrap();
}

const SENT_FIRST: &str = "Nothing was sent to Tally, and any approval of this batch is withdrawn. ";
const SENT_LAST: &str = " This batch cannot be sent as built: build it again.";

/// A row another statement of the company skipped is refused when the batch
/// holding it is sent, as it was refused when a build would have posted it:
/// from the journal alone, before any Tally request and before the person is
/// asked; nothing is appended.
#[tokio::test]
async fn a_row_a_statement_skipped_after_the_build_is_refused_before_the_dialog() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch_of_row(&server, statement_row(), "Synthetic test only");
    skip_the_row(&server);
    let before = journal(directory.path());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "skip_row_paired_elsewhere", "{response}");
    assert_eq!(
        error["skipped_rows"],
        json!([statement_row()]),
        "{response}"
    );
    let step = error["next_step"].as_str().unwrap();
    assert!(step.starts_with(SENT_FIRST), "{step}");
    assert!(step.ends_with(SENT_LAST), "{step}");
    assert!(!step.contains("No file was written"), "{step}");
    // the batch is saved: it is not a build that posts the row
    for build_wording in ["This build", "this build", "nothing was recorded"] {
        assert!(!step.contains(build_wording), "{step}");
    }
    assert_eq!(observed.len(), 0);
    assert_eq!(journal(directory.path()), before);
}

/// The skip is recorded while the dialog is open: the check under the
/// admission lock refuses with the same code, before the intent, and its step is
/// the fixed one that sends the caller back for the whole reason.
#[tokio::test]
async fn a_skip_recorded_while_approval_is_pending_is_refused_under_the_lock() {
    let mut plans = before_approval();
    let post_at = plans.len() + after_approval(xml(created_one())).len() - 1;
    plans.extend(after_approval(xml(created_one())));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch_of_row(&server, statement_row(), "Synthetic test only");
    let recorder = Server::new(server.settings.clone());
    let scripted = ScriptedApproval::approving_after(move || skip_the_row(&recorder));
    let response = SCRIPTED_APPROVAL
        .scope(scripted, server.call_tool("post_import", args))
        .await;
    let observed = sent(simulator).len();
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "skip_row_paired_elsewhere",
        "{response}"
    );
    assert_eq!(result["attempt_recorded"], json!(false), "{response}");
    assert_eq!(observed, post_at, "the POST is never sent: {response}");
    assert_eq!(
        result["error"]["next_step"],
        "The transfer records changed after this batch was checked and before it was sent; nothing was sent and any approval of this batch is withdrawn. Call post_import again: it gives the whole reason before asking.",
        "{response}"
    );
    let intents = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .filter(|record| record.contains("\"dispatch_intent\""))
        .count();
    assert_eq!(intents, 0);
}

/// The refusal reaches the person on both surfaces, before any request and
/// before the dialog: the agent's tool, and the desktop's post.
#[tokio::test]
async fn a_skipped_row_is_refused_before_the_dialog_on_both_surfaces() {
    for desktop in [false, true] {
        let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (line, args) = saved_batch_of_row(&server, statement_row(), "Synthetic test only");
        skip_the_row(&server);
        let before = journal(directory.path());
        let scripted = ScriptedApproval::approving();
        let result = if desktop {
            let outcome = SCRIPTED_APPROVAL
                .scope(
                    scripted.clone(),
                    server.post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly),
                )
                .await
                .expect("a refusal is reported as the post's outcome");
            // What the desktop's webview receives.
            super::super::desktop_journal::DesktopJournalOperation::from_outcome(outcome).result
                ["result"]
                .clone()
        } else {
            let response = SCRIPTED_APPROVAL
                .scope(scripted.clone(), server.call_tool("post_import", args))
                .await;
            response["structuredContent"]["result"].clone()
        };
        let observed = sent(simulator);
        let error = &result["error"];
        assert_eq!(
            error["code"], "skip_row_paired_elsewhere",
            "{desktop}: {result}"
        );
        if desktop {
            // the webview gets the code and a message that says to build it
            // again, not the generic one that tells it to review the error
            let message = error["message"].as_str().unwrap();
            assert!(message.starts_with("Nothing was sent."), "{message}");
            assert!(message.contains("build it again"), "{message}");
            assert!(!message.contains("Review the error"), "{message}");
        } else {
            // the agent is told the rows and the way on
            assert_eq!(error["skipped_rows"], json!([statement_row()]), "{result}");
            let step = error["next_step"].as_str().unwrap();
            assert!(step.starts_with(SENT_FIRST), "{step}");
            assert!(step.ends_with(SENT_LAST), "{step}");
        }
        assert!(scripted.previews().is_empty(), "approval must not be asked");
        assert_eq!(observed.len(), 0, "{desktop}");
        assert_eq!(journal(directory.path()), before, "{desktop}");
    }
}

/// The desktop's post is told an unreadable record is not the batch's fault:
/// building it again meets the same record.
#[tokio::test]
async fn the_desktop_is_told_when_the_transfer_records_cannot_be_read() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_row(&server, statement_row(), "Synthetic test only");
    std::fs::write(
        directory.path().join(statement_facts::SKIPS_FILE),
        b"not a record\n",
    )
    .unwrap();
    let outcome = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.post_import_checked(&args, Some(&line.sha256), PostScope::JournalOnly),
        )
        .await
        .expect("a refusal is reported as the post's outcome");
    let result = super::super::desktop_journal::DesktopJournalOperation::from_outcome(outcome)
        .result["result"]
        .clone();
    assert_eq!(
        result["error"]["code"], "transfer_view_not_established",
        "{result}"
    );
    let message = result["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("could not read its own record"),
        "{message}"
    );
    assert!(
        message.contains("Building it again meets the same record"),
        "{message}"
    );
    assert_eq!(sent(simulator).len(), 0);
}

/// A batch that posts no statement row and carries no statement is not about
/// transfers, and a view that cannot be read does not stop it.
#[tokio::test]
async fn a_batch_that_is_not_about_transfers_is_not_held_by_an_unreadable_view() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch(&server);
    std::fs::write(
        directory.path().join(statement_facts::SKIPS_FILE),
        b"not a record\n",
    )
    .unwrap();
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let code = &response["structuredContent"]["result"]["error"]["code"];
    assert_ne!(code, "transfer_view_not_established", "{response}");
    // it went past the check: its next step, a read of Tally, was made
    assert!(
        !observed.is_empty(),
        "the post stopped before Tally: {response}"
    );
}

/// A batch that does post a statement row is held: nothing is sent while
/// ComplyEaze Bridge cannot read its own record of the skipped rows.
#[tokio::test]
async fn an_unreadable_view_stops_the_send_of_a_statement_row() {
    let simulator = SequenceSimulator::spawn(with_sentinel(Vec::new())).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (_line, args) = saved_batch_of_row(&server, statement_row(), "Synthetic test only");
    std::fs::write(
        directory.path().join(statement_facts::SKIPS_FILE),
        b"not a record\n",
    )
    .unwrap();
    let before = journal(directory.path());
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let observed = sent(simulator);
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], "transfer_view_not_established", "{response}");
    let step = error["next_step"].as_str().unwrap();
    assert!(step.starts_with(SENT_FIRST), "{step}");
    assert!(step.contains("could not read its own record"), "{step}");
    assert!(
        step.contains(
            "No batch of this company that posts a statement row can be sent until it is fixed"
        ),
        "{step}"
    );
    // not "build it again": building it meets the same record
    assert!(!step.contains("build it again"), "{step}");
    assert!(
        step.contains("if a later release has been used here, send with that release"),
        "{step}"
    );
    assert_eq!(observed.len(), 0);
    assert_eq!(journal(directory.path()), before);
}

/// #1050, a restore seen at the post: post A natively (its voucher mark 10
/// before, one create, 11 after), then a restore puts the book back at 10, and
/// a second batch B, of the same company at the same address, is posted with
/// no verification between. B's aim reads 10, below the floor 11 that A had
/// proved. Returns B's response, the journal's records, how many import
/// requests B's simulator saw, A's batch id, and B's approval lapse note.
async fn post_after_a_restore(
    fail_the_record: bool,
) -> (Value, Vec<Value>, usize, String, Option<Value>) {
    // A: the whole native post, read back.
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(company_marks(11, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(untagged_posted_journal(), 11));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let first = saved_captured_batch(&server);
    let first_batch = first["batch_id"].as_str().unwrap().to_string();
    let posted = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", first),
        )
        .await;
    let _ = sent(simulator);
    assert_eq!(
        posted["structuredContent"]["result"]["dispatch"]["state"], "posted_verified",
        "{posted}"
    );
    // B, at the same address: the journal's origin moves to the new simulator,
    // as a verification on another simulator does.
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(company_marks(11, 50, "WR2 Unicode Lab")));
    plans.extend(span_readback(untagged_posted_journal(), 11));
    plans.extend(probe());
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let later = server_at(simulator.address(), directory.path());
    let origin = super::super::super::canonical_loopback_origin(&server.settings.endpoint).unwrap();
    let later_origin =
        super::super::super::canonical_loopback_origin(&later.settings.endpoint).unwrap();
    let text = String::from_utf8(journal(directory.path())).unwrap();
    fs::write(
        directory.path().join("agent-import-ledger.jsonl"),
        text.replace(&origin, &later_origin),
    )
    .unwrap();
    let records_before = text.lines().count();
    let second = saved_line_as(
        &later,
        &crate::agent::agent_import::tests::sentinel_batch_id(0x1060),
        "BRIDGE_MCP_LIVE_20260906_B1",
    );
    let args = json!({"company_guid":GUID,"batch_id":second.batch_id});
    let call = SCRIPTED_APPROVAL.scope(
        ScriptedApproval::approving(),
        later.call_tool("post_import", args),
    );
    let response = if fail_the_record {
        crate::agent::agent_import::TEST_ROLLBACK_AT_POST_APPEND_FAILS
            .scope((), call)
            .await
    } else {
        call.await
    };
    let observed = sent(simulator);
    // An import request, in whichever encoding it was sent.
    let is_import = |bytes: &[u8]| {
        let units = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        String::from_utf8_lossy(bytes).contains("Import Data")
            || String::from_utf16_lossy(&units).contains("Import Data")
    };
    let posts = observed
        .iter()
        .filter(|request| is_import(&request.request_body))
        .count();
    let records = String::from_utf8(journal(directory.path()))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert!(records.len() > records_before);
    let lapse = later.post_approvals.lapse_note(&second.batch_id);
    (response, records, posts, first_batch, lapse)
}

/// The record is written before B's dispatch intent, on A (the batch it
/// covers: B has no intent yet), with the mark B's aim read and the journal
/// count from before that read; B is sent, and its answer names A as covered.
#[tokio::test]
async fn a_restore_the_posts_aim_reads_is_recorded_before_its_intent() {
    let (response, records, posts, first_batch, lapse) = post_after_a_restore(false).await;
    // The approval was spent on the send: nothing lapsed.
    assert!(lapse.is_none(), "{lapse:?}");
    let second_batch = crate::agent::agent_import::tests::sentinel_batch_id(0x1060);
    assert_eq!(posts, 1, "B was sent once: {response}");
    let seen = records
        .iter()
        .position(|record| record["record_type"] == "rollback_seen")
        .unwrap_or_else(|| panic!("no rollback record: {response}"));
    let intent = records
        .iter()
        .position(|record| {
            record["record_type"] == "dispatch_intent" && record["batch_id"] == second_batch
        })
        .unwrap();
    assert!(seen < intent, "recorded before B's intent");
    assert_eq!(records[seen]["batch_id"], first_batch);
    assert_eq!(records[seen]["mark_read"], 10);
    assert!(records[seen]["records_before_read"].as_u64().unwrap() as usize <= seen);
    assert_eq!(
        records
            .iter()
            .filter(|record| record["record_type"] == "rollback_seen")
            .count(),
        1
    );
    assert_eq!(
        response["structuredContent"]["result"]["rollback_recorded_at_post"],
        json!({"count": 1, "first": [first_batch]}),
        "{response}"
    );
}

/// A record that cannot be written refuses B before its intent, with the typed
/// refusal: nothing is recorded for B and nothing is sent.
#[tokio::test]
async fn a_restore_the_post_cannot_record_refuses_it_with_nothing_sent() {
    let (response, records, posts, _, lapse) = post_after_a_restore(true).await;
    // Refused before the approval was spent: it lapsed unspent, so the next
    // call asks the person again.
    assert_eq!(
        lapse.as_ref().map(|note| note["reason"].clone()),
        Some(json!("post_refused_before_intent")),
        "{lapse:?}"
    );
    let second_batch = crate::agent::agent_import::tests::sentinel_batch_id(0x1060);
    assert_eq!(posts, 0, "nothing was sent: {response}");
    assert_eq!(response["isError"], json!(true), "{response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        crate::tally::approved_import::UnderLockRefusal::RollbackUnrecorded.code(),
        "{response}"
    );
    assert!(!records.iter().any(|record| {
        record["record_type"] == "dispatch_intent" && record["batch_id"] == second_batch
    }));
    assert!(!records
        .iter()
        .any(|record| record["record_type"] == "rollback_seen"));
}

/// The captured list with the saved batch's company renamed to a name no
/// request can carry, as if renamed in Tally after the batch was built. Every
/// company still lists; this one is marked (#2433).
fn companies_with_the_batch_company_marked() -> String {
    let list = companies();
    assert_eq!(
        list.matches("WR2 Unicode Lab").count(),
        2,
        "attribute and element"
    );
    list.replace("WR2 Unicode Lab", &"x".repeat(361))
}

/// #2433: a saved batch whose company is now marked is refused by the write
/// tools with the declared code, at the company check: every request each
/// sends is a status read or the company list that marked it, so none names the
/// company, and nothing is journaled. Before, the list itself was refused, with
/// `company_collection_invalid`, for every company in the book.
#[tokio::test]
async fn verify_and_post_refuse_a_marked_company_before_any_request_names_it() {
    for tool in ["verify_import", "post_import"] {
        let marked = companies_with_the_batch_company_marked();
        let plans = vec![
            status(),
            xml(marked.clone()),
            xml(marked.clone()),
            status(),
            xml(marked),
            status(),
        ];
        let served = plans.len();
        let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let (_line, args) = saved_batch(&server);
        let before = journal(directory.path());
        let refused = server.call_tool(tool, args).await;
        let requests = sent(simulator);
        assert_eq!(
            refused["structuredContent"]["result"]["error"]["code"],
            crate::agent::failure_code::CompanyReadCode::NameInvalid.as_str(),
            "{tool}: {refused}"
        );
        let list = &requests
            .iter()
            .find(|request| !request.request_body.is_empty())
            .expect("the company list was read")
            .request_body;
        let lists = requests
            .iter()
            .filter(|request| &request.request_body == list)
            .count();
        let statuses = requests
            .iter()
            .filter(|request| request.request_body.is_empty())
            .count();
        assert_eq!(
            lists + statuses,
            requests.len(),
            "{tool}: every request is a status read or the company list"
        );
        assert!(
            lists >= 1 && requests.len() <= served,
            "{tool}: {}",
            requests.len()
        );
        assert_eq!(
            journal(directory.path()),
            before,
            "{tool}: nothing was recorded"
        );
    }
}

/// A batch post's check record, written before the POST, holds the batch's
/// step as pending: a batch whose answer is lost is left with that record, so
/// its step reads as pending, never as a record with no step at all.
#[tokio::test]
async fn a_batch_whose_answer_is_lost_keeps_its_step_pending_in_its_check_record() {
    let mut plans = before_approval();
    plans.extend(after_approval(
        xml(created_one()).with_delivery(Delivery::ResetBeforeBody),
    ));
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_two(&server);
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    let _ = sent_after(simulator, &response);
    let check: Value = serde_json::from_slice(
        &fs::read(
            server
                .imports_dir()
                .unwrap()
                .join(format!("{}.masters_check.json", line.batch_id)),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(
        check,
        json!({"state":"check_pending","batch_step":{"state":"check_pending"}}),
        "{response}"
    );
}

/// A batch whose check record cannot be read when its masters verdict is
/// written still has its step recorded as pending beside that verdict: the
/// post writes the verdict as a batch's. The record is made unreadable after
/// the step verdict, while the masters are read again after the POST.
#[tokio::test]
async fn a_batch_whose_check_record_is_lost_after_its_step_keeps_a_pending_step_with_its_verdict() {
    let gate = tally_protocol_simulator::DeliveryGate::new();
    let mut plans = before_approval();
    plans.extend(after_approval(xml(created_one())));
    plans.push(xml(masters_moved_to(8)));
    let mut catalogue = paired(catalogue());
    catalogue[0] = catalogue[0]
        .clone()
        .with_delivery(Delivery::Held(gate.clone()));
    plans.extend(catalogue);
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let (line, args) = saved_batch_of_two(&server);
    let imports = server.imports_dir().unwrap();
    let check = imports.join(format!("{}.masters_check.json", line.batch_id));
    // Once the step verdict is in the record, and while the read after it is
    // held, the record is replaced by bytes that do not parse.
    let spoiled = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        let stepped =
            || fs::read_to_string(&check).is_ok_and(|text| text.contains("target_voucher_step"));
        while !stepped() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let stepped = stepped();
        fs::write(&check, b"not a record").unwrap();
        gate.open();
        stepped
    });
    let response = SCRIPTED_APPROVAL
        .scope(
            ScriptedApproval::approving(),
            server.call_tool("post_import", args),
        )
        .await;
    assert!(spoiled.join().unwrap(), "no step verdict: {response}");
    let _ = sent_after(simulator, &response);
    let verdict: Value = serde_json::from_slice(
        &fs::read(imports.join(format!("{}.masters_verdict.json", line.batch_id))).unwrap(),
    )
    .unwrap();
    assert_eq!(
        verdict["batch_step"],
        json!({"state":"check_pending"}),
        "{verdict}: {response}"
    );
}

#[path = "agent_import_purchase_e2e_tests.rs"]
mod purchase_e2e_tests;

#[path = "agent_import_changed_company_e2e_tests.rs"]
mod changed_company_e2e_tests;
