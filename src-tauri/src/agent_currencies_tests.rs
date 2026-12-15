//! The tool through `call_tool`, against the simulator replaying the reads of a
//! whole call from captured answers only: the company list (paired) for the
//! identity, the opening identity read, the opening extent (paired), the
//! classified currency read (each paired), the closing extent (paired) and the
//! closing identity read. These tests prove the tool glue: which requests it
//! sends, what each master says and what a refusal looks like; the listing's
//! refusals are proven in `wire_company_currency_tests`.
use super::super::*;
use bridge_tally_protocol::native_outstandings::{
    render_company_currency_request, render_company_currency_request_with_originalname,
};
use tally_protocol_simulator::{
    Fixture, ObservedRequest, ProductStatus, ResponseFraming, ScenarioPlan, SequenceSimulator,
    WireEncoding,
};

/// `BRIDGE CORPUS FOREX`, the captured book with two Currency masters.
const FOREX: &str = "b14e9b2d-8a63-4779-804d-25d59eb787eb";
/// `Bridge Ageing Lab`, a captured book with one Currency master.
const SINGLE: &str = "eebb9a9f-1679-4468-9e8f-814c729674cb";

fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn companies() -> String {
    decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
    ))
}

fn originalname_forex() -> String {
    decode(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_originalname_forex_live.utf16le.xml"
    ))
}

fn xml(text: String) -> ScenarioPlan {
    ScenarioPlan::new(Fixture::SyntheticXml(text))
        .with_encoding(WireEncoding::Utf16Le)
        .with_framing(ResponseFraming::ContentLength)
}

fn status() -> ScenarioPlan {
    ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime))
}

fn pair(plans: &mut Vec<ScenarioPlan>, response: ScenarioPlan) {
    plans.extend([response.clone(), status(), response, status()]);
}

/// A whole call: the identity, the bracket around the given currency answers,
/// each paired.
fn plans(extent: String, currency: Vec<String>) -> Vec<ScenarioPlan> {
    let companies = xml(companies());
    let extent = xml(extent);
    let mut plans = Vec::new();
    pair(&mut plans, companies.clone());
    plans.push(companies.clone());
    pair(&mut plans, extent.clone());
    for answer in currency {
        pair(&mut plans, xml(answer));
    }
    pair(&mut plans, extent);
    plans.push(companies);
    plans
}

/// The two-master book: the plain read, the `ORIGINALNAME` re-read (given) and
/// the Company collection's `CURRENCYNAME`.
fn forex_plans(originalname: String) -> Vec<ScenarioPlan> {
    plans(
        decode(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/company_extents_forex_live.utf16le.xml"
        )),
        vec![
            decode(include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/currency_multi_live.utf16le.xml"
            )),
            originalname,
            decode(include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/company_currencyname_live.utf16le.xml"
            )),
        ],
    )
}

async fn call(plans: Vec<ScenarioPlan>, guid: &str) -> (Value, Vec<ObservedRequest>, usize) {
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().into(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let response = server
        .call_tool("currencies", json!({"company_guid": guid}))
        .await;
    (response, simulator.finish().unwrap(), expected)
}

fn result(response: &Value) -> &Value {
    assert_ne!(response["isError"], true, "{response}");
    &response["structuredContent"]["result"]
}

fn error(response: &Value) -> &Value {
    assert_eq!(response["isError"], true, "{response}");
    &response["structuredContent"]["result"]["error"]
}

/// How many requests carried exactly this text.
fn sent(observed: &[ObservedRequest], text: &str) -> usize {
    observed
        .iter()
        .filter(|request| decode(&request.request_body).trim_start_matches('\u{feff}') == text)
        .count()
}

#[tokio::test]
async fn a_two_master_book_lists_both_as_tally_sent_them_and_marks_the_base() {
    let (response, observed, expected) = call(forex_plans(originalname_forex()), FOREX).await;
    let result = result(&response);
    assert_eq!(observed.len(), expected, "every planned request was served");
    assert_eq!(result["state"], "observed");
    assert_eq!(result["original_names_read"], true);
    assert_eq!(
        result["currencies"],
        json!([
            {"name": "$", "mailing_name": "USD", "original_name": "$", "decimal_places": 2, "is_base": false},
            {"name": "I\u{20b9}", "mailing_name": "INR", "original_name": "\u{20b9}", "decimal_places": 2, "is_base": true},
        ])
    );
    assert_eq!(response["structuredContent"]["company"]["guid"], FOREX);
    // No request is new: the tool sends the existing renderers' text, each
    // paired, and nothing else naming a currency.
    let company = ValidatedCompanyName::new("BRIDGE CORPUS FOREX").unwrap();
    assert_eq!(
        sent(&observed, &render_company_currency_request(&company)),
        2
    );
    assert_eq!(
        sent(
            &observed,
            &render_company_currency_request_with_originalname(&company)
        ),
        2
    );
}

#[tokio::test]
async fn a_one_master_book_sends_only_the_plain_read_and_reads_no_original_name() {
    let (response, observed, expected) = call(
        plans(
            include_str!(
                "../crates/bridge-tally-protocol/tests/fixtures/agent/native-company-book-extents-with-number.utf8.xml"
            )
            .to_string(),
            vec![decode(include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/currency_inr_modern_live.utf16le.xml"
            ))],
        ),
        SINGLE,
    )
    .await;
    let result = result(&response);
    assert_eq!(observed.len(), expected, "every planned request was served");
    assert_eq!(result["original_names_read"], false);
    assert_eq!(
        result["currencies"],
        json!([
            {"name": "I\u{20b9}", "mailing_name": "INR", "original_name": null, "decimal_places": 2, "is_base": true},
        ])
    );
    let company = ValidatedCompanyName::new("Bridge Ageing Lab").unwrap();
    assert_eq!(
        sent(&observed, &render_company_currency_request(&company)),
        2
    );
    assert_eq!(
        sent(
            &observed,
            &render_company_currency_request_with_originalname(&company)
        ),
        0
    );
}

/// The base's `ORIGINALNAME` once exported as `?` (TALLY_PROTOCOL_REFERENCE
/// ENVIRONMENT_AND_REQUESTS §(c)): the captured re-read with that one value so
/// replaced refuses the whole list, naming the field, after the whole read.
#[tokio::test]
async fn an_original_name_tally_could_not_export_refuses_the_list_naming_the_field() {
    let live = originalname_forex();
    let lost = live.replace(
        "<ORIGINALNAME TYPE=\"String\">\u{20b9}</ORIGINALNAME>",
        "<ORIGINALNAME TYPE=\"String\">?</ORIGINALNAME>",
    );
    assert_ne!(lost, live);
    let (response, observed, expected) = call(forex_plans(lost), FOREX).await;
    assert_eq!(observed.len(), expected, "every planned request was served");
    let error = error(&response);
    assert_eq!(error["code"], "currencies_read_failed", "{error}");
    assert_eq!(error["cause"], "currency_original_name_lossy", "{error}");
    assert!(
        !response.to_string().contains("\"currencies\":["),
        "no partial list: {response}"
    );
}
