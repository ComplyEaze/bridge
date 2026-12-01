//! The registers against a scripted transport replaying the bytes of live runs.
//!
//! The register call's own tests replay one call on BRIDGE PILOT LAB for 4 to 5 August 2026,
//! recorded with its census spanned (#2145, `pilot-lab-register/PROVENANCE.md`). The scripted order
//! and every request's fingerprint are the recorded ones, so a change to the order or shape of
//! Bridge's reads fails here. The empty-window tests serve the masters answers of an earlier
//! record of the same call (`register-e2e/PROVENANCE.md`), with its census and window answers
//! replaced by Tally's own empty collection. The STOCK LAB, sales and note days replay their own
//! calls, each beside its provenance.
use tally_protocol_simulator::{
    Fixture, ProductStatus, ResponseFraming, ScenarioPlan, SequenceSimulator, WireEncoding,
};

use super::*;
use crate::agent::failure_code::VoucherReadCode;

const COMPANY_GUID: &str = "ae1490be-52c5-4544-9ffc-4b7da85f9797";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Extent,
    Status,
    BookExtent,
    Currencies,
    LedgersCompliance,
    Groups,
    Census,
    Window,
    Marks,
}

impl Kind {
    fn of(letter: char) -> Self {
        match letter {
            'e' => Self::Extent,
            's' => Self::Status,
            'b' => Self::BookExtent,
            'c' => Self::Currencies,
            'L' => Self::LedgersCompliance,
            'g' => Self::Groups,
            'n' => Self::Census,
            'w' => Self::Window,
            'm' => Self::Marks,
            other => panic!("unknown kind {other}"),
        }
    }
}

/// The request kinds Bridge sends, in order, for one call: e company list, s status probe,
/// b book extent, c currencies, L the compliance ledger listing, g groups, n voucher census,
/// w voucher window, m company marks. The book keeps one Currency master, so the balance reads
/// the call was recorded with are not sent since #2265.
const RECORDED_ORDER: &str = "esesebsbscscsbsbseseebsbsLsLsgsgsbsbseseensnseewswseemsmseebsbscscsbsbseseebsbsLsLsgsgsbsbsese";

/// The fingerprint of the window request this call recorded, which the STOCK LAB day's window
/// request is checked against with only the company and the day changed.
const RECORDED_WINDOW_SHA256: &str =
    "34847acdf64088170371e86f5aff33e991753778290dfe47122ff0498a64b90c";

/// The fingerprint of an empty request body: the status probe's.
const STATUS_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// The synthetic company the register call was recorded on again with its census spanned
/// (#2145): `pilot-lab-register/PROVENANCE.md`.
const PILOT_GUID: &str = "6b43e498-430c-4d5c-bfef-d32e2ab93c85";

/// The fingerprint of each request kind that call sent, in the same order as [`RECORDED_ORDER`].
/// Each is the request Bridge renders now, REFERENCEDATE and the census span included.
fn pilot_request_sha256(kind: Kind) -> &'static str {
    match kind {
        Kind::Status => STATUS_SHA256,
        Kind::Extent => "9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8",
        Kind::BookExtent => "eff1280ac2e8244c49855d4b178d3006fc31ad4e517d17941fcc25080a783c49",
        Kind::Currencies => "56e9306e2a5128da625ed35be222f790d69cc30ce34f5d76cb2ffd98c8727661",
        Kind::LedgersCompliance => {
            "b0c02fc724502e10dc23a9d6b430c9cbb20c191df948082f06fab9d7e4c8f9bc"
        }
        Kind::Groups => "20d147b548e716b876a013ec58593327a6b5b52ce20d68747c45d878dc98699f",
        Kind::Census => "93de22bb34b918c04683ea085947c5474317c2c0d7e53d8e2a308b15aad9a4c0",
        Kind::Window => "d093bfc36aa7ea10b07dd050ce6e33226d8b597baeb0986d4851a9c752c344a1",
        Kind::Marks => "81892a744009b6cf462a6f8d2fd505e650f8ad022e1462b23414cf2b8b3d2d7c",
    }
}

/// Tally's answer to each request kind of that call. The currencies, groups, compliance ledger
/// listing and marks answers were byte-identical to answers already kept from the same book, so
/// those are read from where they are kept.
fn pilot_body_of(kind: Kind) -> String {
    match kind {
        Kind::Extent => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-register/pilot-lab-register-extent.utf16le.xml")),
        Kind::Status => body_of(kind),
        Kind::BookExtent => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-register/pilot-lab-register-book-extent.utf16le.xml")),
        Kind::Currencies => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-currencies.utf16le.xml")),
        Kind::LedgersCompliance => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-w18/w18-ledgers-compliance.utf16le.xml")),
        Kind::Groups => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-w18/w18-groups.utf16le.xml")),
        Kind::Census => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-register/pilot-lab-register-census.utf16le.xml")),
        Kind::Window => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab-register/pilot-lab-register-window.utf16le.xml")),
        Kind::Marks => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/gst-status/pilot-lab-gst-uncertain-august-marks.utf16le.xml")),
    }
}

fn utf16(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn body_of(kind: Kind) -> String {
    match kind {
        Kind::Extent => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-extent.utf16le.xml")),
        Kind::Status => String::from_utf8(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-status.txt").to_vec()).unwrap(),
        Kind::BookExtent => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-book-extent.utf16le.xml")),
        Kind::Currencies => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-currencies.utf16le.xml")),
        Kind::LedgersCompliance => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-ledgers-compliance.utf16le.xml")),
        Kind::Groups => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-groups.utf16le.xml")),
        Kind::Census => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-census.utf16le.xml")),
        Kind::Window => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-window.utf16le.xml")),
        Kind::Marks => utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/register-e2e/native-register-e2e-marks.utf16le.xml")),
    }
}

fn plan(kind: Kind, body: String) -> ScenarioPlan {
    if kind == Kind::Status {
        return ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime));
    }
    ScenarioPlan::new(Fixture::SyntheticXml(body))
        .with_encoding(WireEncoding::Utf16LeNoBom)
        .with_framing(ResponseFraming::ContentLength)
}

fn server_for(
    simulator: &SequenceSimulator,
    directory: &std::path::Path,
    redaction: Redaction,
) -> Server {
    Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    })
}

async fn run(plans: Vec<ScenarioPlan>, from_to: (&str, &str)) -> (Value, usize) {
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            "purchase_register",
            json!({"company_guid": PILOT_GUID, "from": from_to.0, "to": from_to.1}),
        )
        .await;
    // Not every scripted answer is used when a read refuses early, so the count is what the
    // server asked for, and the simulator is stopped rather than waited on.
    let received = simulator.received();
    simulator.cancel();
    (response, received)
}

#[tokio::test]
async fn the_register_reads_masters_then_the_window_then_the_marks_then_the_masters_again() {
    let (response, requests) = run(pilot_plans(), ("20260804", "20260805")).await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    // The recorded read sent a voucher census (the `n` requests) and the window's vouchers were
    // admitted against it, so the window is `complete` by the rule `vouchers` uses (#1031).
    assert_eq!(result["state"], "complete");
    assert!(result["reason"].is_null(), "{result}");
    assert_eq!(
        response["structuredContent"]["evidence"]["state"], "complete",
        "{response}"
    );
    assert!(
        response["structuredContent"]["evidence"]["reason_code"].is_null(),
        "{response}"
    );
    // The two Purchases are listed; the sale is not a purchase register's row.
    assert_eq!(result["total"], 2, "{result}");
    assert_eq!(result["vouchers_observed"], 3, "{result}");
    for item in result["items"].as_array().unwrap() {
        assert_eq!(item["status"], "complete", "{item}");
        assert_eq!(item["party_group"], "Sundry Creditors", "{item}");
        assert_eq!(item["tax_in_books"][0]["head"], "cgst", "{item}");
    }
    assert_eq!(result["ledger_masters_observed"], 18, "{result}");
    assert_eq!(
        requests,
        RECORDED_ORDER.len(),
        "every recorded request was sent, no more"
    );
}

fn pilot_plans() -> Vec<ScenarioPlan> {
    RECORDED_ORDER
        .chars()
        .map(|letter| {
            let kind = Kind::of(letter);
            plan(kind, pilot_body_of(kind))
        })
        .collect()
}

/// Every request a register sent is the one the PILOT LAB call sent, in order.
fn assert_pilot_requests(observed: &[tally_protocol_simulator::ObservedRequest]) {
    assert_eq!(observed.len(), RECORDED_ORDER.len());
    for (position, (request, letter)) in observed.iter().zip(RECORDED_ORDER.chars()).enumerate() {
        assert_eq!(
            request.request_body_sha256,
            pilot_request_sha256(Kind::of(letter)),
            "request {position} ({letter}) is not the recorded one"
        );
    }
}

#[tokio::test]
async fn the_sales_register_sends_the_same_requests_and_lists_the_purchases_apart() {
    // The sales register reads exactly as the purchase register does, so one record of the call
    // serves both: of the window's three vouchers it lists the sale as a row and names the two
    // Purchases apart.
    let simulator = SequenceSimulator::spawn(pilot_plans()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            "sales_register",
            json!({"company_guid": PILOT_GUID, "from": "20260804", "to": "20260805"}),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["profile"], "agent_sales_register_v1");
    assert_eq!(result["state"], "complete", "{result}");
    assert_eq!(result["total"], 1, "{result}");
    assert_eq!(result["vouchers_observed"], 3, "{result}");
    let other = &result["other_voucher_types_touching_duties_taxes"];
    assert_eq!(other["total"], 2, "{result}");
    assert_eq!(other["listed"][0]["voucher_class"], "Purchase", "{result}");
    assert_eq!(other["listed"][1]["voucher_class"], "Purchase", "{result}");
    assert_pilot_requests(&simulator.finish().unwrap());
}

#[tokio::test]
async fn the_requests_sent_are_the_recorded_ones_in_the_recorded_order() {
    // The scripted transport answers by position, so this is what pins the order and shape of
    // Bridge's reads: each request body's fingerprint must be the recorded one.
    let simulator = SequenceSimulator::spawn(pilot_plans()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            "purchase_register",
            json!({"company_guid": PILOT_GUID, "from": "20260804", "to": "20260805"}),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "complete", "{result}");
    assert_eq!(result["total"], 2, "{result}");
    assert_eq!(result["vouchers_observed"], 3, "{result}");
    assert_pilot_requests(&simulator.finish().unwrap());
}

/// Every occurrence of the company-marks response, with the voucher mark moved by one.
fn marks_with_moved_voucher_mark() -> String {
    let body = pilot_body_of(Kind::Marks);
    let start = body.find("<ALTVCHID").unwrap();
    let open_end = start + body[start..].find('>').unwrap() + 1;
    let close = open_end + body[open_end..].find('<').unwrap();
    let mark: u64 = body[open_end..close].trim().parse().unwrap();
    format!("{}{}{}", &body[..open_end], mark + 1, &body[close..])
}

#[tokio::test]
async fn a_voucher_mark_that_moved_while_the_window_was_read_refuses_and_releases_no_rows() {
    let mut plans = pilot_plans();
    let moved = marks_with_moved_voucher_mark();
    for (position, letter) in RECORDED_ORDER.chars().enumerate() {
        if letter == 'm' {
            plans[position] = plan(Kind::Marks, moved.clone());
        }
    }
    let (response, requests) = run(plans, ("20260804", "20260805")).await;
    assert_eq!(response["isError"], true, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "voucher_window_changed_during_read",
        "{response}"
    );
    assert!(
        result.get("items").is_none(),
        "no row is released: {response}"
    );
    // The second masters read is never sent once the window has drifted: the requests stop
    // before the compliance listing that follows the marks in the recorded order.
    let last_marks = RECORDED_ORDER.rfind('m').unwrap();
    let second_listing = last_marks + RECORDED_ORDER[last_marks..].find('L').unwrap();
    assert!(
        requests > last_marks && requests < second_listing,
        "{requests}"
    );
}

#[tokio::test]
async fn a_duty_head_changed_between_the_two_masters_reads_refuses_and_releases_no_rows() {
    // The marks cannot be trusted alone (whether a head change moves them is unmeasured), so
    // the masters are read again: the second listing names another head for the first ledger
    // that carries one, under the same marks.
    let mut plans = pilot_plans();
    let first_marks = RECORDED_ORDER.find('m').unwrap();
    let altered = pilot_body_of(Kind::LedgersCompliance).replacen(
        ">CGST</GSTDUTYHEAD>",
        ">IGST</GSTDUTYHEAD>",
        1,
    );
    assert_ne!(altered, pilot_body_of(Kind::LedgersCompliance));
    for (position, letter) in RECORDED_ORDER.chars().enumerate() {
        if letter == 'L' && position > first_marks {
            plans[position] = plan(Kind::LedgersCompliance, altered.clone());
        }
    }
    let (response, requests) = run(plans, ("20260804", "20260805")).await;
    assert_eq!(response["isError"], true, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["error"]["code"], "ledger_snapshot_drifted",
        "{response}"
    );
    assert!(
        result.get("items").is_none(),
        "no row is released: {response}"
    );
    assert_eq!(requests, RECORDED_ORDER.len());
}

/// The recorded plans with a composite opening on `ledger`, in both masters reads.
fn plans_with_composite_opening_on(ledger: &str) -> Vec<ScenarioPlan> {
    let body = pilot_body_of(Kind::LedgersCompliance);
    let row = body.find(&format!(r#"<LEDGER NAME="{ledger}""#)).unwrap();
    let opening = r#"<OPENINGBALANCE TYPE="Amount">0.00<"#;
    let at = row + body[row..].find(opening).unwrap();
    let composite = format!(
        r#"{}<OPENINGBALANCE TYPE="Amount">$10.00 @ ? 90.00/$ = ? 900.00<{}"#,
        &body[..at],
        &body[at + opening.len()..],
    );
    let mut plans = pilot_plans();
    for (position, letter) in RECORDED_ORDER.chars().enumerate() {
        if letter == 'L' {
            plans[position] = plan(Kind::LedgersCompliance, composite.clone());
        }
    }
    plans
}

/// With no balance read, a composite opening on a book of one Currency master still sets its
/// ledger's balance aside (#2265), and the register classifies the ledger by its master all the
/// same (#683): a window that touches it answers as one that does not.
#[tokio::test]
async fn a_composite_master_opening_with_no_balance_read_is_classified_by_its_master() {
    for ledger in ["Cash", "BRIDGE CGST 2.5%"] {
        let (response, requests) = run(
            plans_with_composite_opening_on(ledger),
            ("20260804", "20260805"),
        )
        .await;
        assert_eq!(response["isError"], false, "{ledger}: {response}");
        assert_eq!(requests, RECORDED_ORDER.len());
        assert_eq!(
            response["structuredContent"]["result"]["items"]
                .as_array()
                .unwrap()
                .len(),
            2,
            "{ledger}: {response}"
        );
    }
}

#[tokio::test]
async fn a_window_whose_dates_the_caller_did_not_ask_for_is_refused() {
    // The recorded answer is for 4 to 5 August 2026; asking for another day makes Tally's
    // answer a window it did not honour (and changes the request, so the order is not asserted).
    let (response, _) = run(pilot_plans(), ("20260810", "20260810")).await;
    assert_eq!(response["isError"], true, "{response}");
    assert!(
        response["structuredContent"]["result"]
            .get("items")
            .is_none(),
        "no row is released for a window that was not the one asked for: {response}"
    );
}

#[tokio::test]
async fn the_servers_redaction_setting_masks_the_party_and_every_ledger_of_a_real_response() {
    let simulator = SequenceSimulator::spawn(pilot_plans()).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::MaskParties);
    let response = server
        .call_tool(
            "purchase_register",
            json!({"company_guid": PILOT_GUID, "from": "20260804", "to": "20260805"}),
        )
        .await;
    assert_eq!(response["isError"], false, "{response}");
    let text = response["structuredContent"]["result"].to_string();
    for name in [
        "BRIDGE Supplier RJ",
        "BRIDGE CGST 2.5%",
        "BRIDGE SGST 2.5%",
        "BRIDGE Purchase Svc 5%",
    ] {
        assert!(!text.contains(name), "{name} survived masking: {text}");
    }
    let _ = simulator.finish();
}

#[tokio::test]
async fn the_servers_redaction_setting_masks_what_the_sales_register_lists() {
    // Read as a sales register, the window's two Purchases are listed apart with the ledger
    // names they touch; with parties masked none of them may survive, and unmasked they are there.
    for (redaction, expect_names) in [(Redaction::None, true), (Redaction::MaskParties, false)] {
        let simulator = SequenceSimulator::spawn(pilot_plans()).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_for(&simulator, directory.path(), redaction);
        let response = server
            .call_tool(
                "sales_register",
                json!({"company_guid": PILOT_GUID, "from": "20260804", "to": "20260805"}),
            )
            .await;
        assert_eq!(response["isError"], false, "{response}");
        let text = response["structuredContent"]["result"].to_string();
        for name in ["BRIDGE CGST 2.5%", "BRIDGE SGST 2.5%"] {
            assert_eq!(text.contains(name), expect_names, "{name}: {text}");
        }
        let _ = simulator.finish();
    }
}

/// The two captured sales-day window requests are the request the code sends for a one-day
/// window, with the lab company and the day substituted: hashed like the recorded purchase
/// window request (UTF-16LE with a byte-order mark), they equal its fingerprint.
#[test]
fn the_captured_sales_day_requests_are_the_window_request_the_code_sends() {
    use sha2::{Digest, Sha256};
    for (bytes, day) in [
        (
            &include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/sales-day/register_window_sales_day_request.utf16le.xml"
            )[..],
            "20250420",
        ),
        (
            &include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/sales-day/register_window_taxed_sales_day_request.utf16le.xml"
            )[..],
            "20250421",
        ),
    ] {
        assert_eq!(&bytes[..2], &[0xff, 0xfe], "a byte-order mark, as sent");
        let text = utf16(&bytes[2..]);
        assert!(text.contains("<SVCURRENTCOMPANY>BRIDGE STOCK LAB</SVCURRENTCOMPANY>"));
        let substituted = text
            .replace("BRIDGE STOCK LAB", "BRIDGE GST RECON LAB")
            .replace(day, "20250903");
        let mut wire = vec![0xff, 0xfe];
        for unit in substituted.encode_utf16() {
            wire.extend(unit.to_le_bytes());
        }
        assert_eq!(
            Sha256::digest(&wire)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            RECORDED_WINDOW_SHA256,
            "the {day} request is not the window request the code sends"
        );
    }
}

// A Credit Note day through `sales_register` and a Debit Note day through `purchase_register`,
// each replayed from a live call on one synthetic company (see `note-days/PROVENANCE.md`). The
// scripted transport follows the call's own sequence record: it answers each request, in order,
// with the response bytes the record names, and the fingerprint of every request the code sends
// must be the recorded one.

const NOTE_DAYS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/crates/bridge-tally-protocol/tests/fixtures/note-days"
);

fn recorded_file(directory: &str, name: &str) -> Vec<u8> {
    std::fs::read(format!("{directory}/{name}")).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn recorded_json(directory: &str, name: &str) -> Value {
    serde_json::from_slice(&recorded_file(directory, name)).unwrap()
}

fn note_day_json(name: &str) -> Value {
    recorded_json(NOTE_DAYS, name)
}

async fn replay_note_day(prefix: &str) -> (Value, Value, Vec<String>) {
    replay_recorded(NOTE_DAYS, prefix, 118).await
}

/// A call recorded before a register counted a small book (#1029) sent no voucher census. The
/// register now sends one, so the record is given the six legs of that read (company, census,
/// status, census, status, company) just before the window's own. Its request is the one the
/// code renders for the call's company and dates, and its answer is
/// `{prefix}_voucher_census_response.utf16le.xml`: the lab sent that request, spanned to the
/// mark the record read, to the same book on 30 Oct 2026 (#2145; the directory's PROVENANCE.md).
/// A record that already holds a census is returned unchanged.
fn with_census_a_small_book_now_sends(
    mut requests: Vec<Value>,
    prefix: &str,
    arguments: &Value,
) -> Vec<Value> {
    const STOCK_LAB_COMPANY: &str = "BRIDGE STOCK LAB";
    let census_id = "Bridge Agent Voucher Census";
    if requests
        .iter()
        .any(|request| request["request_id"] == census_id)
    {
        return requests;
    }
    let window = requests
        .iter()
        .position(|request| request["request_id"] == "Bridge Agent Vouchers")
        .expect("the record holds a voucher window read");
    let census_request = render_agent_voucher_census(
        &ValidatedCompanyName::new(STOCK_LAB_COMPANY).unwrap(),
        &tally_date(arguments["from"].as_str().unwrap()),
        &tally_date(arguments["to"].as_str().unwrap()),
        // The census the code sends now: spanned to the mark the record read (3).
        AlterIdSpan {
            after: 0,
            through: 3,
        },
    );
    let mut census = requests[window].clone();
    census["request_id"] = json!(census_id);
    census["fixture"] = json!(format!("{prefix}_voucher_census_response.utf16le.xml"));
    census["request_sha256"] = json!(sha256_hex(
        &bridge_tally_protocol::encode_tally_xml_request_utf16le(&census_request)
    ));
    // The window's read opens with a company leg (`window - 1`) and its first body is followed
    // by a status read (`window + 1`).
    let company = requests[window - 1].clone();
    let status = requests[window + 1].clone();
    assert_eq!(status["method"], "GET");
    let legs = [
        company.clone(),
        census.clone(),
        status.clone(),
        census,
        status,
        company,
    ];
    requests.splice(window - 1..window - 1, legs);
    requests
}

/// The record of a book of one Currency master, without the balance reads a register no longer
/// sends there (#2265): each of their posts and the status read after it. A record of a book
/// with several masters holds no such fixture name, and is returned unchanged.
fn without_balance_reads(requests: Vec<Value>) -> Vec<Value> {
    let balance = |request: &Value| {
        request["fixture"] == "stock_lab_taxed_day_ledgers_2_response.utf16le.xml"
    };
    let mut kept: Vec<Value> = Vec::with_capacity(requests.len());
    let mut after_balance = false;
    for request in requests {
        let skip = balance(&request) || after_balance;
        after_balance = balance(&request);
        if !skip {
            kept.push(request);
        }
    }
    kept
}

/// Replays one recorded call (the files `<prefix>_sequence.json` and the responses it names, in
/// `directory`) and returns the tool's response, the record and the requests that were not the
/// recorded ones. `expected_requests` is what the call is known to have sent.
/// `requests` with each census leg asking for the census the code sends now, spanned to the mark
/// (#2145): where `{prefix}_voucher_census_spanned_request.utf16le.xml` is kept, each census leg's
/// fingerprint becomes that file's. The file is the request the lab sent spanned and found answered
/// byte for byte as recorded (see the directory's PROVENANCE.md), so the recorded answer stays; the
/// replay checks the code renders exactly those bytes.
fn with_the_spanned_census(directory: &str, prefix: &str, mut requests: Vec<Value>) -> Vec<Value> {
    let name = format!("{prefix}_voucher_census_spanned_request.utf16le.xml");
    if !std::path::Path::new(directory).join(&name).exists() {
        return requests;
    }
    let spanned = sha256_hex(&recorded_file(directory, &name));
    let mut legs = 0;
    for request in &mut requests {
        if request["request_id"] == "Bridge Agent Voucher Census" {
            request["request_sha256"] = json!(spanned);
            legs += 1;
        }
    }
    assert_eq!(legs, 2, "{prefix}: the census is one paired read");
    requests
}

async fn replay_recorded(
    directory: &str,
    prefix: &str,
    expected_requests: usize,
) -> (Value, Value, Vec<String>) {
    let sequence = recorded_json(directory, &format!("{prefix}_sequence.json"));
    let recorded = sequence["requests"].as_array().unwrap();
    assert_eq!(
        recorded.len(),
        expected_requests,
        "the record lists every request of the call"
    );
    assert_eq!(sequence["requests_sent"], expected_requests);
    let requests = with_the_spanned_census(
        directory,
        prefix,
        without_balance_reads(with_census_a_small_book_now_sends(
            recorded.clone(),
            prefix,
            &sequence["arguments"],
        )),
    );
    let plans = requests
        .iter()
        .map(|request| {
            if request["method"] == "GET" {
                plan(Kind::Status, String::new())
            } else {
                let fixture = request["fixture"].as_str().unwrap();
                plan(Kind::Window, utf16(&recorded_file(directory, fixture)))
            }
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            sequence["tool"].as_str().unwrap(),
            sequence["arguments"].clone(),
        )
        .await;
    let observed = simulator.finish().unwrap();
    assert_eq!(
        observed.len(),
        requests.len(),
        "every recorded request was sent, no more"
    );
    let mut wrong = Vec::new();
    for (position, (sent, recorded)) in observed.iter().zip(&requests).enumerate() {
        let want = recorded["request_sha256"].as_str().unwrap_or(STATUS_SHA256);
        if sent.request_body_sha256_without_reference_date != want {
            wrong.push(format!("request {position} is not the recorded one"));
        }
    }
    (response, sequence, wrong)
}

#[tokio::test]
async fn a_credit_note_day_replays_through_the_sales_register_with_the_signs_tally_sent() {
    let (response, _, wrong) = replay_note_day("credit_note_day").await;
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["profile"], "agent_sales_register_v1");
    // This call (118 requests) added a voucher census, which the window's voucher was admitted
    // against: `complete` by the same rule as `vouchers` (#1031).
    assert_eq!(result["state"], "complete");
    assert!(result["reason"].is_null(), "{result}");
    assert_eq!(result["total"], 1);
    assert_eq!(result["vouchers_observed"], 1);
    assert_eq!(result["ledger_masters_observed"], 44);
    for list in [
        "other_voucher_types_touching_duties_taxes",
        "unclassified_voucher_type",
        "vouchers_with_unplaced_ledgers",
        "sales_vouchers_without_duties_taxes_entry",
    ] {
        assert_eq!(result[list]["total"], 0, "{list}");
    }
    let row = &result["items"][0];
    assert_eq!(row["voucher_class"], "Credit Note");
    assert_eq!(row["voucher_number"], "1");
    assert_eq!(row["is_invoice"], false);
    assert_eq!(row["status"], "complete");
    assert_eq!(row["party"], "Shape Buyer 1");
    assert_eq!(row["party_group"], "Sundry Debtors");
    // The signs are Tally's: the party is positive and the sales and tax entries negative, the
    // reverse of a Sales row, and nothing is netted or flipped.
    assert_eq!(row["party_entries"][0]["amount"], "1180.00");
    assert_eq!(
        row["party_entries"][0]["bill_allocations"][0]["bill_type"],
        "On Account"
    );
    assert_eq!(row["has_taxable_entry"], true);
    assert_eq!(row["taxable_entries"][0]["ledger"], "Sales - Local");
    assert_eq!(row["taxable_entries"][0]["amount"], "-1000.00");
    let tax = row["tax_in_books"].as_array().unwrap();
    assert_eq!(tax.len(), 2);
    assert_eq!(
        (tax[0]["head"].as_str(), tax[0]["amount"].as_str()),
        (Some("cgst"), Some("-90.00"))
    );
    // This book's state-side head is `state_tax`; the other lab book's is `sgst_utgst`.
    assert_eq!(
        (tax[1]["head"].as_str(), tax[1]["raw_head"].as_str()),
        (Some("state_tax"), Some("State Tax"))
    );
    assert_eq!(tax[1]["amount"], "-90.00");
    assert!(row["other_entries"].as_array().unwrap().is_empty());
    // A Credit Note in voucher view, on account, is a measured kind: no marker.
    assert!(row.get("not_measured_live").is_none(), "{row}");
    // What the live call returned, row for row, apart from the marker the first build
    // put on every credit note and this one no longer puts on this kind.
    let answer = note_day_json("credit_note_day_answer.json");
    let mut live_row = answer["result"]["items"][0].clone();
    assert_eq!(live_row["not_measured_live"], json!(["credit_note"]));
    live_row
        .as_object_mut()
        .unwrap()
        .remove("not_measured_live");
    assert_eq!(row, &live_row);
    assert_eq!(answer["result"]["ledger_masters_observed"], 44);
}

#[tokio::test]
async fn a_debit_note_day_replays_through_the_purchase_register_with_the_signs_tally_sent() {
    let (response, _, wrong) = replay_note_day("debit_note_day").await;
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["profile"], "agent_purchase_register_v1");
    assert_eq!(result["state"], "complete");
    assert_eq!(result["total"], 1);
    let row = &result["items"][0];
    assert_eq!(row["voucher_class"], "Debit Note");
    assert_eq!(row["status"], "complete");
    assert_eq!(row["party_group"], "Sundry Creditors");
    assert_eq!(row["party_entries"][0]["amount"], "-1180.00");
    assert_eq!(row["taxable_entries"][0]["amount"], "1000.00");
    let tax = row["tax_in_books"].as_array().unwrap();
    assert_eq!(tax.len(), 2);
    assert_eq!(
        (tax[0]["head"].as_str(), tax[0]["amount"].as_str()),
        (Some("cgst"), Some("90.00"))
    );
    assert_eq!(
        (tax[1]["head"].as_str(), tax[1]["amount"].as_str()),
        (Some("state_tax"), Some("90.00"))
    );
    assert!(row.get("not_measured_live").is_none());
    // The purchase register returns exactly what the live call did.
    let answer = note_day_json("debit_note_day_answer.json");
    assert_eq!(row, &answer["result"]["items"][0]);
}

/// Every request file of `note-days/` is a request one of the three calls sent, or the census the
/// code sends for that call now (spanned, #2145), and every such request has its file: the record's
/// fingerprints and the files' own bytes agree.
#[test]
fn the_note_day_request_files_are_exactly_the_requests_the_three_calls_sent() {
    request_files_are_exactly_the_requests_sent(
        NOTE_DAYS,
        &[
            "credit_note_day",
            "debit_note_day",
            "cancelled_purchase_day",
        ],
    );
}

fn request_files_are_exactly_the_requests_sent(directory: &str, prefixes: &[&str]) {
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;
    let hex = |bytes: &[u8]| {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let files = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with("_request.utf16le.xml"))
        .collect::<Vec<_>>();
    let mut on_disk = BTreeSet::new();
    for name in &files {
        let bytes = recorded_file(directory, name);
        assert_eq!(
            &bytes[..2],
            &[0xff, 0xfe],
            "{name}: a byte-order mark, as sent"
        );
        on_disk.insert(hex(&bytes));
    }
    assert_eq!(
        on_disk.len(),
        files.len(),
        "no two request files are the same request"
    );
    let mut sent = BTreeSet::new();
    for prefix in prefixes {
        let sequence = recorded_json(directory, &format!("{prefix}_sequence.json"));
        sent.extend(
            sequence["requests"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|request| request["request_sha256"].as_str().map(str::to_string)),
        );
        // The census the code sends for this call now, where one was captured (#2145).
        let spanned = format!("{prefix}_voucher_census_spanned_request.utf16le.xml");
        if std::path::Path::new(directory).join(&spanned).exists() {
            sent.insert(hex(&recorded_file(directory, &spanned)));
        }
    }
    assert_eq!(on_disk, sent);
}

#[tokio::test]
async fn a_cancelled_purchase_is_never_a_row_and_is_listed_with_its_cancelled_flag() {
    // A cancelled voucher keeps no entries, so it has no Duties & Taxes entry and lands in the
    // list of register-class vouchers without one, flagged, rather than among the rows. This
    // is a Purchase read through the purchase register; a cancelled SALE is not measured.
    let (response, _, wrong) = replay_note_day("cancelled_purchase_day").await;
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "complete");
    assert_eq!(result["total"], 0);
    assert!(result["items"].as_array().unwrap().is_empty());
    assert_eq!(result["vouchers_observed"], 1);
    let listed = &result["purchase_vouchers_without_duties_taxes_entry"];
    assert_eq!(listed["total"], 1);
    assert_eq!(listed["listed"][0]["voucher_class"], "Purchase");
    assert_eq!(listed["listed"][0]["cancelled"], true);
    // What the live call returned, side list for side list.
    let answer = note_day_json("cancelled_purchase_day_answer.json");
    assert_eq!(
        listed,
        &answer["result"]["purchase_vouchers_without_duties_taxes_entry"]
    );
    // The response says why the cancelled voucher is in that list (#1013).
    assert!(result["coverage"].as_str().unwrap().contains(
        "a cancelled voucher is listed there too, with cancelled true, because the cancelled \
         vouchers measured came back from Tally with no ledger entries"
    ));
}

// A taxed Sales item invoice through `sales_register`, replayed from a live call on the stock lab
// book with that book's own ledger masters, groups and company listings (see
// `stock-lab-day/PROVENANCE.md`). This is the register's end-to-end proof for an item invoice:
// the masters the invoice's ledgers are classified against were read in the same call.

const STOCK_LAB_DAY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/crates/bridge-tally-protocol/tests/fixtures/stock-lab-day"
);

#[tokio::test]
async fn a_taxed_sales_item_invoice_replays_through_the_sales_register_against_its_own_masters() {
    let (response, _, wrong) = replay_recorded(STOCK_LAB_DAY, "stock_lab_taxed_day", 96).await;
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["profile"], "agent_sales_register_v1");
    // This call was recorded in 96 requests with no voucher census; a register now counts a
    // small book too (#1029), so the replay adds the census's six legs and leaves out the
    // eight of the balance reads (94 requests, #2265), and the window's voucher is admitted
    // against it: `complete`, by the rule `vouchers` uses (#1031).
    // The live answer recorded below carries the older label; only its rows are compared.
    assert_eq!(result["state"], "complete");
    assert!(result["reason"].is_null(), "{result}");
    assert_eq!(
        response["structuredContent"]["evidence"]["state"], "complete",
        "{response}"
    );
    assert!(
        response["structuredContent"]["evidence"]["reason_code"].is_null(),
        "{response}"
    );
    assert_eq!(result["total"], 1);
    assert_eq!(result["vouchers_observed"], 1);
    assert_eq!(result["ledger_masters_observed"], 8);
    for list in [
        "other_voucher_types_touching_duties_taxes",
        "unclassified_voucher_type",
        "vouchers_with_unplaced_ledgers",
        "sales_vouchers_without_duties_taxes_entry",
    ] {
        assert_eq!(result[list]["total"], 0, "{list}");
    }
    let row = &result["items"][0];
    assert_eq!(row["voucher_class"], "Sales");
    assert_eq!(row["is_invoice"], true);
    assert_eq!(row["status"], "complete");
    assert_eq!(row["party_group"], "Sundry Debtors");
    // A sale's party is negative and its sales and tax entries positive, as Tally sends them.
    assert_eq!(row["party_entries"][0]["amount"], "-118.00");
    assert_eq!(row["has_taxable_entry"], true);
    assert_eq!(row["taxable_entries"].as_array().unwrap().len(), 1);
    assert_eq!(row["taxable_entries"][0]["amount"], "100.00");
    // Both heads come from the ledger masters: the state side is `sgst_utgst` on this book.
    let tax = row["tax_in_books"].as_array().unwrap();
    assert_eq!(tax.len(), 2);
    assert_eq!(
        (
            tax[0]["head"].as_str(),
            tax[0]["raw_head"].as_str(),
            tax[0]["amount"].as_str()
        ),
        (Some("cgst"), Some("CGST"), Some("9.00"))
    );
    assert_eq!(
        (
            tax[1]["head"].as_str(),
            tax[1]["raw_head"].as_str(),
            tax[1]["amount"].as_str()
        ),
        (Some("sgst_utgst"), Some("SGST/UTGST"), Some("9.00"))
    );
    assert!(row["other_entries"].as_array().unwrap().is_empty());
    // A captured invoice-mode Sale is a measured kind: no marker.
    assert!(row.get("not_measured_live").is_none(), "{row}");
    // What the live call returned, row for row.
    let answer = recorded_json(STOCK_LAB_DAY, "stock_lab_taxed_day_answer.json");
    assert_eq!(row, &answer["result"]["items"][0]);
    assert_eq!(answer["result"]["ledger_masters_observed"], 8);
}

#[test]
fn the_stock_lab_day_request_files_are_exactly_the_requests_the_call_sent() {
    request_files_are_exactly_the_requests_sent(STOCK_LAB_DAY, &["stock_lab_taxed_day"]);
}

/// The recorded purchase read with the window's census and window answers spliced out for
/// Tally's own empty collection (a committed capture of an empty collection, not a capture of an
/// empty-window call), followed by the empty-window corroboration the register then makes: a
/// census of the wider window (paired; no window read, #1240), then the company marks read again
/// after it (#2145), whose voucher mark is also the one the corroboration decides by.
const EMPTY_WINDOW_TAIL: &str = "ensnseemsmse";

/// The company-marks response with the voucher mark one above the recorded one: a voucher saved.
fn marks_with_a_voucher_saved() -> String {
    let body = body_of(Kind::Marks);
    let recorded = voucher_mark_of(&body);
    with_voucher_mark(&body, recorded + 1)
}

/// `corroborating_marks` answers the marks read again after the corroboration's census (the
/// tail's `m`s); the recorded marks when `None`, so the book did not move during the read.
async fn empty_window_register(corroborating_marks: Option<String>) -> Value {
    let empty = ScenarioPlan::new(Fixture::SyntheticXml(utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    ))))
    .with_encoding(WireEncoding::Utf16Le)
    .with_framing(ResponseFraming::ContentLength);
    let recorded = RECORDED_ORDER.len();
    let plans = RECORDED_ORDER
        .chars()
        .chain(EMPTY_WINDOW_TAIL.chars())
        .enumerate()
        .map(|(position, letter)| {
            let kind = Kind::of(letter);
            if matches!(kind, Kind::Census | Kind::Window) {
                empty.clone()
            } else if kind == Kind::Marks && position >= recorded && corroborating_marks.is_some() {
                plan(kind, corroborating_marks.clone().unwrap())
            } else {
                plan(kind, body_of(kind))
            }
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            "purchase_register",
            json!({"company_guid": COMPANY_GUID, "from": "20250903", "to": "20250903"}),
        )
        .await;
    // Every scripted answer was asked for, in this order: the corroboration really ran.
    let observed = simulator.finish().unwrap();
    assert_eq!(
        observed.len(),
        RECORDED_ORDER.len() + EMPTY_WINDOW_TAIL.len(),
        "{response}"
    );
    response
}

#[tokio::test]
async fn an_empty_window_its_wider_read_cannot_corroborate_is_partial_in_a_register() {
    // No voucher in the window, none in the wider window, and the company's voucher mark is not
    // zero: nothing corroborates the emptiness, so the register says `partial` with the reason
    // `vouchers` gives the same window (agent.rs `corroborate_empty_by_days`), not
    // `complete`. This is the empty-window half of #1031, read end to end.
    let response = empty_window_register(None).await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["total"], 0, "{result}");
    assert_eq!(result["vouchers_observed"], 0, "{result}");
    assert_eq!(result["state"], "partial", "{result}");
    assert_eq!(result["reason"], "empty_uncorroborated", "{result}");
    assert_eq!(
        response["structuredContent"]["evidence"]["state"], "partial",
        "{response}"
    );
    assert_eq!(
        response["structuredContent"]["evidence"]["reason_code"],
        "empty_uncorroborated"
    );
}

/// Where the text of `body`'s voucher mark (`ALTVCHID`) starts and ends.
fn voucher_mark_text(body: &str) -> (usize, usize) {
    let start = body.find("<ALTVCHID").unwrap();
    let open_end = start + body[start..].find('>').unwrap() + 1;
    (open_end, open_end + body[open_end..].find('<').unwrap())
}

/// `body`'s voucher mark (`ALTVCHID`).
fn voucher_mark_of(body: &str) -> u64 {
    let (start, end) = voucher_mark_text(body);
    body[start..end].trim().parse().unwrap()
}

/// `body` with its voucher mark (`ALTVCHID`) set to `mark`.
fn with_voucher_mark(body: &str, mark: u64) -> String {
    let (start, end) = voucher_mark_text(body);
    format!("{}{mark}{}", &body[..start], &body[end..])
}

#[tokio::test]
async fn an_empty_window_on_a_book_with_no_vouchers_is_complete_in_a_register_with_no_reason() {
    // A book that has never held a voucher, end to end: every marks answer, the book extent's
    // included, carries a voucher mark of zero. So the register sends no census, reads its window
    // whole and finds it empty, and the corroboration sends no census either: it reads the
    // widened window whole, finds it empty too, and the company's voucher mark, read at zero,
    // says nothing could be missing. The window is `complete`. `vouchers` returns the reason
    // `company_has_no_vouchers` beside it; a register returns none, in `result` and in the
    // evidence.
    const CENSUS: &str = "ensnse";
    assert_eq!(RECORDED_ORDER.matches(CENSUS).count(), 1);
    // The recorded read without its census, then the corroboration: the widened window whole
    // (paired) and the company's voucher mark (paired).
    let order = format!("{}ewswseemsmse", RECORDED_ORDER.replacen(CENSUS, "", 1));
    let empty = ScenarioPlan::new(Fixture::SyntheticXml(utf16(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    ))))
    .with_encoding(WireEncoding::Utf16Le)
    .with_framing(ResponseFraming::ContentLength);
    let plans = order
        .chars()
        .map(|letter| match Kind::of(letter) {
            Kind::Window => empty.clone(),
            kind @ (Kind::Marks | Kind::BookExtent) => {
                plan(kind, with_voucher_mark(&body_of(kind), 0))
            }
            kind => plan(kind, body_of(kind)),
        })
        .collect::<Vec<_>>();
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            "purchase_register",
            json!({"company_guid": COMPANY_GUID, "from": "20250903", "to": "20250903"}),
        )
        .await;
    // Every scripted answer was asked for, in this order: no census was sent, and the
    // corroboration really ran.
    let observed = simulator.finish().unwrap();
    assert_eq!(observed.len(), order.len(), "{response}");
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["total"], 0, "{result}");
    assert_eq!(result["vouchers_observed"], 0, "{result}");
    assert_eq!(result["state"], "complete", "{result}");
    assert!(result["reason"].is_null(), "{result}");
    assert_eq!(
        response["structuredContent"]["evidence"]["state"], "complete",
        "{response}"
    );
    assert!(
        response["structuredContent"]["evidence"]["reason_code"].is_null(),
        "{response}"
    );
}

#[tokio::test]
async fn an_empty_window_whose_voucher_mark_moved_during_the_corroboration_is_refused_in_a_register(
) {
    // The marks read again after the corroboration's census answer a voucher mark one above the
    // recorded one the register's own read took: a voucher was saved during the read, outside
    // the census's span, so the register refuses rather than calling the window empty (#2145).
    // A book with no vouchers at all is the test above.
    let response = empty_window_register(Some(marks_with_a_voucher_saved())).await;
    assert_eq!(response["isError"], true, "{response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        "voucher_window_changed_during_read",
        "{response}"
    );
}

// #683: the registers on a book with two Currency masters, BRIDGE FOREXGROUP LAB (synthetic), on
// 1 Apr 2025, where eight of the day's eleven vouchers carry foreign-currency composites in
// their entry and bill-allocation amounts. Every answer is Tally's own, kept by the relay of
// `lab/683-register-answers` at 32f896c7 (`forex-register/PROVENANCE.md`).

const FOREX_GUID: &str = "1bb48be5-baba-45b2-90d8-7593244915a9";

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/crates/bridge-tally-protocol/tests/fixtures"
);

/// One register call on that book, in the letters of [`RECORDED_ORDER`] and three more: C the
/// currencies read that also asks for each master's original name, k the base currency and B
/// the balance listing. To the window's last leg it is the order the lab's sales_register call
/// sent (exchanges 49 to 112; purchase_register and gst_by_counter_ledger sent the same), which
/// refused there. After it come the base read for the window's composites (the lab's `vouchers`
/// call sent these legs after its window), then the marks and the masters again, in the order
/// of the PILOT LAB record with this book's currency and balance legs.
const FOREX_HEAD: &str = "esesebsbscscsCsCsksksbsbseseebsbsLsLsBsBsgsgsbsbseseensnseewswse";
const FOREX_BASE: &str = "ebsbscscsCsCsksksbsbse";
const FOREX_TAIL: &str = "emsmseebsbscscsCsCsksksbsbseseebsbsLsLsBsBsgsgsbsbsese";

/// Each letter's answer file and the fingerprint of the request the lab sent for it. Five of the
/// answers are byte-identical to ones committed from the same book before, and are read from
/// there.
fn forex_leg(letter: char) -> (Option<&'static str>, &'static str) {
    match letter {
        's' => (None, STATUS_SHA256),
        'e' => (
            Some("agent/forex-register/forex-register-extent"),
            "9df2a53f085dac2636e9435462b612c1487ec6f903677815036c9f39163f7dd8",
        ),
        'b' => (
            Some("agent/forex-register/forex-register-book-extent"),
            "017dd78479ff02e4aae52d7c372da34f061ceb676b7272c0f34a44f72248cd62",
        ),
        'c' => (
            Some("native/currency_masters_forex_72"),
            "df26219283f66347545cb3b93261014a2448719cc04778b40b734ebb799769cb",
        ),
        'C' => (
            Some("native/currency_masters_originalname_forex_72"),
            "0f10c96e7a00445ab6655dd915cb7ff50f9e1adbacef99bc42167a1d43a4c1bd",
        ),
        'k' => (
            Some("native/company_base_currency_forex_72"),
            "8f6205332f84a0b8bf3df5f55d9869dd79a0bd551d2e51b37a4fa6552a4b1fe0",
        ),
        'L' => (
            Some("agent/forex-register/forex-register-ledgers-master"),
            "b20e80b785c040a31c70051dab8ded0af0a7e5bdcff479a0ed78e8e5c3d2abb4",
        ),
        'B' => (
            Some("native/ledger_snapshot_forex_decimal_rate"),
            "71e429b8c54e890e08152b37b5844932f653b89743462719b16eac4c4100de7b",
        ),
        'g' => (
            Some("native/group_snapshot_forexgroup_lab"),
            "205458f1ef405f132ff4e87703f258f7cae16f6aadbafda2ea12943d434ec0e8",
        ),
        'n' => (
            Some("agent/forex-register/forex-register-census"),
            "12e97cc3a11334e443568e1d5a956718d429f1afce590246dc0cb0b1f3bf853c",
        ),
        'w' => (
            Some("agent/forex-register/forex-register-window"),
            "ab78fbe5afeb6734a3ec36a940dc098371560faf0a1210ca7e511927ee3dd2f5",
        ),
        'm' => (
            Some("agent/forex-register/forex-register-marks"),
            "5b447d03d63414bb46753503faee9b105347e13c28cac548bfd51d6fdb9fb4b7",
        ),
        // `ledger_movement` from the book's first day: its opening export at 1 April, the
        // currency Trial Balance of 1 April and the window of 1 April, each answer the lab's
        // (`FOREXGROUP_FIRST_DAY_CAPTURE_PROVENANCE.md`) and each request the one the lab sent.
        'X' => (
            Some("native/ledgers_native_forexgroup_first_day"),
            "de2c64d48e9538ab15bc4eefd8ab7e823e1f1cf031d9d62602e9fc21a3ffbac1",
        ),
        'T' => (
            Some("native/trial_balance_currency_forexgroup_first_day"),
            "1853d0dfbbe92bece1cef034ed4e91b13ff604ec4537e77ef9a2cf80bdd0ad1a",
        ),
        'V' => (
            Some("agent/movement-forexgroup-book-20250401"),
            "294ee078e9ae3cdbf7f406f5c0c236b15f05d630ec8995b7032a869d1431e70c",
        ),
        other => panic!("unknown leg {other}"),
    }
}

/// The company number the replay gives this book in place of `redacted`: the lab's copy of the
/// extent and book-extent answers (exchanges 49 and 54) replaced it, and Bridge reads the field,
/// so the replay puts back a short synthetic number, the one #2314's test gives this book.
const FOREX_COMPANY_NUMBER: &str = " 1";

/// A captured answer as the replay serves it: as committed, but for an extent answer's
/// redacted company number, which [`FOREX_COMPANY_NUMBER`] takes.
fn with_synthetic_company_number(name: &str, answer: String) -> String {
    const REDACTED: &str = ">redacted</COMPANYNUMBER>";
    if !name.ends_with("extent") {
        return answer;
    }
    assert_eq!(answer.matches(REDACTED).count(), 1, "{name}");
    answer.replace(
        REDACTED,
        &format!(">{FOREX_COMPANY_NUMBER}</COMPANYNUMBER>"),
    )
}

fn forex_plan(letter: char) -> ScenarioPlan {
    match forex_leg(letter).0 {
        None => plan(Kind::Status, String::new()),
        Some(name) => plan(
            Kind::Window,
            with_synthetic_company_number(
                name,
                utf16(&recorded_file(FIXTURES, &format!("{name}.utf16le.xml"))),
            ),
        ),
    }
}

/// Calls `tool` for the day against `plans`, and checks the server sent exactly the requests
/// `order` names, each the one the lab sent.
async fn replay_forex(tool: &str, order: &str, plans: Vec<ScenarioPlan>) -> Value {
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_for(&simulator, directory.path(), Redaction::None);
    let response = server
        .call_tool(
            tool,
            json!({"company_guid": FOREX_GUID, "from": "20250401", "to": "20250401"}),
        )
        .await;
    let received = simulator.received();
    if received != order.len() {
        simulator.cancel();
        panic!(
            "{tool}: {received} requests sent, {} expected: {response}",
            order.len()
        );
    }
    let observed = simulator.finish().unwrap();
    for (position, (request, letter)) in observed.iter().zip(order.chars()).enumerate() {
        assert_eq!(
            request.request_body_sha256,
            forex_leg(letter).1,
            "{tool}: request {position} ({letter}) is not the one the lab sent"
        );
    }
    response
}

const FOREX_TOOLS: [&str; 3] = [
    "sales_register",
    "purchase_register",
    "gst_by_counter_ledger",
];

/// The bill-allocation composites that refused all three tools in the lab (as
/// `bill_allocation_amount_invalid`) are read at their rupee figure with the foreign amount
/// apart, as `vouchers` reads them, and the window is complete. The book keeps no GST ledger, so
/// no voucher is a register row: each is counted, and all eight ledgers classify, the six whose
/// balances the compliance read sets aside among them.
#[tokio::test]
async fn a_window_of_foreign_currency_composites_is_read_at_its_rupee_figures_by_all_three_tools() {
    let order = format!("{FOREX_HEAD}{FOREX_BASE}{FOREX_TAIL}");
    for tool in FOREX_TOOLS {
        let response = replay_forex(tool, &order, order.chars().map(forex_plan).collect()).await;
        assert_eq!(response["isError"], false, "{tool}: {response}");
        let result = &response["structuredContent"]["result"];
        assert_eq!(result["state"], "complete", "{tool}: {response}");
        assert!(result.get("withheld_total").is_none(), "{tool}: {response}");
        assert_eq!(result["vouchers_observed"], 11, "{tool}: {response}");
        assert_eq!(result["ledger_masters_observed"], 8, "{tool}: {response}");
        let (list, counted) = match tool {
            "sales_register" => ("sales_vouchers_without_duties_taxes_entry", 3),
            "purchase_register" => ("purchase_vouchers_without_duties_taxes_entry", 2),
            _ => {
                assert_eq!(result["vouchers_without_gst_entry"], 11, "{response}");
                continue;
            }
        };
        assert_eq!(result["total"], 0, "{tool}: {response}");
        assert_eq!(result[list]["total"], counted, "{tool}: {response}");
    }
}

/// Where the base read for the composites fails, each of the eight composite vouchers is withheld
/// and named: a register answers `partial` with what it could read, its reason naming the failed
/// read rather than the amounts, and gst_by_counter_ledger, which totals only a whole window,
/// refuses with its typed code.
#[tokio::test]
async fn a_window_whose_composites_cannot_be_read_withholds_and_names_them_in_all_three_tools() {
    // The base read's first leg fails, so none of its other legs is sent.
    let order = format!("{FOREX_HEAD}e{FOREX_TAIL}");
    for tool in FOREX_TOOLS {
        let mut plans: Vec<ScenarioPlan> = order.chars().map(forex_plan).collect();
        plans[FOREX_HEAD.len()] = forex_plan('e').with_http_status(500);
        let response = replay_forex(tool, &order, plans).await;
        let result = &response["structuredContent"]["result"];
        if tool == "gst_by_counter_ledger" {
            assert_eq!(response["isError"], true, "{response}");
            assert_eq!(
                result["error"]["code"], "gst_by_ledger_window_partial",
                "{response}"
            );
            continue;
        }
        assert_eq!(response["isError"], false, "{tool}: {response}");
        assert_eq!(result["state"], "partial", "{tool}: {response}");
        assert_eq!(
            result["reason"], "company_currency_probe_failed",
            "{tool}: {response}"
        );
        // Each of the register's own vouchers is withheld or, with nothing composite on it,
        // counted as carrying no Duties & Taxes entry; every voucher is observed.
        assert_eq!(result["vouchers_observed"], 11, "{tool}: {response}");
        let (list, own) = if tool == "sales_register" {
            ("sales_vouchers_without_duties_taxes_entry", 3)
        } else {
            ("purchase_vouchers_without_duties_taxes_entry", 2)
        };
        let withheld = result["withheld_total"].as_u64().unwrap();
        assert!(withheld > 0, "{tool}: {response}");
        assert_eq!(
            withheld + result[list]["total"].as_u64().unwrap(),
            own,
            "{tool}: {response}"
        );
        let listed = result["withheld_vouchers"].as_array().unwrap();
        assert_eq!(listed.len() as u64, withheld, "{tool}: {response}");
        for voucher in listed {
            assert_eq!(
                voucher["cause"], WITHHELD_FOREIGN_CURRENCY,
                "{tool}: {response}"
            );
            assert!(voucher["guid"].is_string(), "{tool}: {response}");
        }
    }
}

/// The lab's refusal and its end, on the captured class-entry window itself. Under the parse every
/// register used before #683 it refuses at a typed bill allocation, which closes inside its entry
/// before the entry's own amount is judged. Read as the registers read it now, under the book's
/// own captured base and masters, every voucher is read, and each of the eight composite bill
/// allocations carries its rupee figure with the foreign amount apart.
#[test]
fn the_class_entry_window_refused_at_a_bill_allocation_and_now_reads_each_at_its_rupee_figure() {
    use crate::agent::voucher_parse::captured_72_book;
    let window = utf16(&recorded_file(
        FIXTURES,
        "agent/forex-register/forex-register-window.utf16le.xml",
    ));
    assert_eq!(
        parse_agent_rows(&window, FOREX_GUID).err(),
        Some(VoucherReadCode::BillAllocationAmountInvalid.into())
    );
    let shape = VoucherReadShape::ClassEntryWildcard;
    let rows = parse_agent_rows_withholding_reading_gst(
        &window,
        FOREX_GUID,
        GstDetailsShown::Withheld,
        shape.named_fields(),
        shape.stock_lines(),
    )
    .unwrap();
    assert_eq!(rows.iter().filter(|row| row.is_withheld()).count(), 8);
    let book = captured_72_book();
    let rows: Vec<Value> = rows
        .into_iter()
        .map(|row| row.read_under(&book))
        .inspect(|row| assert!(!row.is_withheld(), "{row:?}"))
        .map(VoucherRow::into_filter_row)
        .collect();
    assert_eq!(rows.len(), 11);
    let read: Vec<&Value> = rows
        .iter()
        .flat_map(|row| row["amounts"].as_array().unwrap())
        .flat_map(|entry| entry["bill_allocations"].as_array().unwrap())
        .filter(|allocation| allocation.get("foreign").is_some())
        .collect();
    assert_eq!(read.len(), 8);
    for allocation in read {
        let amount = allocation["amount"].as_str().unwrap().to_string();
        assert!(
            bridge_tally_core::ExactDecimal::parse(amount).is_ok(),
            "{allocation}"
        );
        assert_eq!(allocation["foreign"]["currency"], "$", "{allocation}");
    }
}

/// The order `ledger_movement` sends for the day on that book from its first day, in
/// [`forex_leg`]'s letters: identity, the opening read with the base Tally identifies among the
/// masters, the currency Trial Balance, the window after its marks, the opening read
/// again, and the window again.
const FOREX_MOVEMENT: &str = "esesseebsbscscsCsCsksksXsXsbsbseseseebsbscscsCsCsksksTsTsbsbseseemsmseeVsVseseebsbscscsCsCsksksXsXsbsbseseeVsVse";

/// #683: `ledger_movement` on this book from its first day, through the handler, on the book's
/// own answers. The six ledgers the currency Trial Balance sets aside are named with no figure,
/// the two plain rupee ledgers are returned with the movement Tally's own Trial Balance shows for
/// them (`Cash` and `BRIDGE INR Customer` each close at 3,000.00 Dr from a zero opening), and the
/// result is partial. Every request is the one the lab sent.
#[tokio::test]
async fn a_first_day_movement_on_a_book_with_several_currencies_returns_the_plain_ledgers_partial()
{
    let response = replay_forex(
        "ledger_movement",
        FOREX_MOVEMENT,
        FOREX_MOVEMENT.chars().map(forex_plan).collect(),
    )
    .await;
    assert_eq!(response["isError"], false, "{response}");
    let result = &response["structuredContent"]["result"];
    assert_eq!(result["state"], "partial", "{response}");
    assert_eq!(result["partial_reason"], "base_currency_ledgers_only");
    assert_eq!(
        response["structuredContent"]["evidence"]["state"],
        "partial"
    );
    assert_eq!(result["voucher_rows_observed"], 11, "{response}");
    assert_eq!(result["ledgers_scope"], "base_currency_ledgers_only");
    assert_eq!(result["foreign_currency_ledgers_excluded"]["count"], 0);
    let mixed = &result["base_currency_ledgers_mixed_excluded"];
    assert_eq!(mixed["count"], 6, "{mixed}");
    assert_eq!(mixed["reason"], "mixed_currency_movement");
    assert_eq!(
        mixed["ledgers"],
        json!([
            "BRIDGE Export Sales",
            "BRIDGE Import Purchases",
            "BRIDGE Lab Bank",
            "BRIDGE USD Customer",
            "BRIDGE USD Supplier",
            "Profit & Loss A/c"
        ])
    );
    // The Trial Balance closes each of the two at -3000.00 from a zero opening.
    let rows: Vec<Value> = result["ledgers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            json!([
                row["ledger"],
                row["opening"],
                row["debit"],
                row["credit"],
                row["closing"],
                row["vouchers_touching"]
            ])
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            json!(["BRIDGE INR Customer", "0.00", "-5000", "2000", "-3000", 2]),
            json!(["Cash", "0.00", "-3000", "0", "-3000", 2]),
        ],
        "{response}"
    );
}

/// The Trial Balance row 683-LD read with the same request, after two vouchers dated 30 April were
/// saved and Tally's current date had moved to 30 April: every ledger plain
/// (`FOREXGROUP_FIRST_DAY_CAPTURE_PROVENANCE.md`).
const FOREX_ALL_PLAIN_TRIAL_BALANCE: &str =
    "native/trial_balance_currency_forexgroup_first_day_all_plain";

/// #683: the same call with that Trial Balance in place of the first. It sets nothing aside, so
/// `Profit & Loss A/c`, which only the Trial Balance can set aside, would be read; the window's
/// composite entries show the Trial Balance missed five ledgers, and the read refuses with no
/// figure. Every request is the one the lab sent.
#[tokio::test]
async fn a_first_day_movement_refuses_when_the_trial_balance_reads_a_ledger_with_a_composite_entry_as_plain(
) {
    let plans = FOREX_MOVEMENT
        .chars()
        .map(|letter| match letter {
            'T' => plan(
                Kind::Window,
                utf16(&recorded_file(
                    FIXTURES,
                    &format!("{FOREX_ALL_PLAIN_TRIAL_BALANCE}.utf16le.xml"),
                )),
            ),
            other => forex_plan(other),
        })
        .collect();
    let response = replay_forex("ledger_movement", FOREX_MOVEMENT, plans).await;
    assert_eq!(response["isError"], true, "{response}");
    assert_eq!(
        response["structuredContent"]["result"]["error"]["code"],
        "ledger_currency_scope_inconclusive",
        "{response}"
    );
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(
        error["set_aside_reason"], "composite_entry_in_window",
        "{error}"
    );
    assert!(
        [
            "BRIDGE Export Sales",
            "BRIDGE Import Purchases",
            "BRIDGE Lab Bank",
            "BRIDGE USD Customer",
            "BRIDGE USD Supplier"
        ]
        .contains(&error["ledger"].as_str().unwrap()),
        "{error}"
    );
    assert!(
        response["structuredContent"]["result"]["ledgers"].is_null(),
        "{response}"
    );
    assert!(!response.to_string().contains("-3000"), "{response}");
}
