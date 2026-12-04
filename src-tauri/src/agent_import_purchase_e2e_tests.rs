//! A Purchase built through the tool on the pilot lab's answers turned round
//! (#628). DERIVED, not Tally's bytes: no Purchase has been read or posted on
//! the lab book. Each answer is the capture the Sales build is served, with
//! counted edits standing for a book set up for a purchase (the party under
//! Sundry Creditors and made Regular, the service ledgers under Purchase
//! Accounts, the voucher type `BRIDGE Sales` a child of Purchase, the month
//! reads' class compute answered as the Purchase class's). Each supplier-bill
//! month read (`a` for April to `r` for March) is answered in the shape of the
//! lab's answer to row 628-C0b R1 with a row for each Purchase its month's
//! number read returns, of another supplier (`supplier_bill_answers`,
//! DERIVED): the pilot book was never sent them.
use super::*;

/// The build's reads of `PILOT_ORDER`, up to the post, with the Purchase's
/// twelve supplier-bill month reads after the number's months.
const PURCHASE_BUILD_ORDER: &str = concat!(
    "seesesekskseemsmseebsbscscsbsbseseebsbsLsLsPsPsgsgsbsbseseeQsQse",
    "eTsTse",
    pilot_number_months!(),
    "easaseedsdseefsfseehshseeisiseejsjseelslseensnseeososeepspseeqsqseersrse",
    "eCsCseeOsOseemsmseseeXsXsYsYseseekskseewswseseseeses",
);

/// The supplier-bill month reads the Purchase of 1 August 2026 sends to
/// BRIDGE PILOT LAB, April 2026 to March 2027, as the request bytes' SHA-256.
fn supplier_bill_month_shas() -> Vec<String> {
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("BRIDGE PILOT LAB")
            .unwrap();
    let mut first = TallyDate::parse("20260401".to_string()).unwrap();
    let mut out = Vec::new();
    for _ in 0..12 {
        let month = crate::agent::read_profiles::CalendarMonth::holding(&first).unwrap();
        out.push(sha256_hex(
            &bridge_tally_protocol::encode_tally_xml_request_utf16le(
                &crate::agent::read_profiles::render_supplier_bill_vouchers(&company, &month),
            ),
        ));
        first = month.last().next_day().unwrap();
    }
    out
}

const PURCHASE_QUALIFIED: &[VoucherType] = &[
    VoucherType::Journal,
    VoucherType::Payment,
    VoucherType::Receipt,
    VoucherType::Contra,
    VoucherType::Sales,
    VoucherType::Purchase,
];

/// `text` with each `(from, to, times)` applied, `from` occurring exactly
/// `times` times.
fn edited(mut text: String, edits: &[(&str, &str, usize)]) -> String {
    for (from, to, times) in edits {
        assert_eq!(text.matches(from).count(), *times, "{from}");
        text = text.replace(from, to);
    }
    text
}

/// `text` with the one `from` inside the one row that opens with `row` (and
/// ends at the next `</LEDGER>` or `</VOUCHERTYPE>`) made `to`.
fn row_edited(mut text: String, row: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(row).count(), 1, "{row}");
    let start = text.find(row).unwrap();
    let close = if row.starts_with("<LEDGER") {
        "</LEDGER>"
    } else {
        "</VOUCHERTYPE>"
    };
    let end = start + text[start..].find(close).unwrap();
    assert_eq!(text[start..end].matches(from).count(), 1, "{row} {from}");
    let at = start + text[start..end].find(from).unwrap();
    text.replace_range(at..at + from.len(), to);
    text
}

fn regrouped(text: String) -> String {
    edited(
        text,
        &[
            (
                "<PARENT TYPE=\"String\">Sundry Debtors</PARENT>",
                "<PARENT TYPE=\"String\">Sundry Creditors</PARENT>",
                1,
            ),
            (
                "<PARENT TYPE=\"String\">Sales Accounts</PARENT>",
                "<PARENT TYPE=\"String\">Purchase Accounts</PARENT>",
                2,
            ),
        ],
    )
}

/// The letter of each supplier-bill month read, April to March.
const BILL_MONTHS: &str = "adfhijlnopqr";

/// The number read of the month `letter` as the Purchase build is served it:
/// the capture with its class compute answered as the Purchase class's.
fn purchase_number_month(letter: char) -> String {
    let body = captured(pilot_bytes(letter).unwrap());
    let times = body.matches("BRIDGEVCHISSALES").count();
    edited(body, &[("BRIDGEVCHISSALES", "BRIDGEVCHISPURCHASE", times)])
}

fn purchase_plan(letter: char) -> ScenarioPlan {
    let typed = |text: String, parent: &str, purchase: &str| {
        row_edited(text, "<VOUCHERTYPE NAME=\"BRIDGE Sales\"", parent, purchase)
    };
    match letter {
        'L' => pilot_answer(regrouped(
            crate::agent::agent_import::tests::lab_invoice_listing_with_walk_in_gstin(
                "08ZZZZZ0000Z3ZO",
            ),
        )),
        'P' | 'Q' => pilot_answer(regrouped(captured(pilot_bytes(letter).unwrap()))),
        'k' => {
            let mut text = captured(pilot_bytes('k').unwrap());
            for (ledger, from, to) in [
                ("BRIDGE Walk-in", "Sundry Debtors", "Sundry Creditors"),
                (
                    "BRIDGE Svc 998313 5%",
                    "Sales Accounts",
                    "Purchase Accounts",
                ),
                (
                    "BRIDGE Svc 998314 5%",
                    "Sales Accounts",
                    "Purchase Accounts",
                ),
            ] {
                text = row_edited(
                    text,
                    &format!("<LEDGER NAME=\"{ledger}\""),
                    &format!("<PARENT TYPE=\"String\">{from}</PARENT>"),
                    &format!("<PARENT TYPE=\"String\">{to}</PARENT>"),
                );
            }
            pilot_answer(text)
        }
        'T' => pilot_answer(typed(
            captured(pilot_bytes('T').unwrap()),
            "<PARENT>Sales</PARENT>",
            "<PARENT>Purchase</PARENT>",
        )),
        'X' | 'Y' => pilot_answer(typed(
            pilot_types_as_of_the_round(&captured(pilot_bytes(letter).unwrap())),
            "<PARENT TYPE=\"String\">Sales</PARENT>",
            "<PARENT TYPE=\"String\">Purchase</PARENT>",
        )),
        '1'..='9' | 'x' | 'y' | 'z' => pilot_answer(purchase_number_month(letter)),
        month if BILL_MONTHS.contains(month) => {
            let index = BILL_MONTHS.find(month).unwrap();
            let number = "123456789xyz".chars().nth(index).unwrap();
            pilot_answer(
                crate::agent::agent_import::tests::supplier_bill_answers::mirroring(
                    PILOT_GUID,
                    &purchase_number_month(number),
                ),
            )
        }
        other => pilot_plan(other),
    }
}

/// The pilot invoice turned round into a Purchase of supplier bill SB/77.
fn purchase_args() -> Value {
    json!({"company_guid":PILOT_GUID, "vouchers":[{
    "bridge_txn_id":"t1", "date":"2026-08-01", "voucher_type":"Purchase",
    "voucher_number":"BP/26-27/0010", "reference":"SB/77",
    "invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan",
        "round_off_ledger":"BRIDGE Round Off","supplier_bill_date":"2026-07-30"},
    "entries":[
        {"ledger":"BRIDGE Walk-in","amount":"1051.00","side":"Cr"},
        {"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Dr"},
        {"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Dr"},
        {"ledger":"BRIDGE CGST 2.5%","amount":"25.02","side":"Dr"},
        {"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Dr"},
        {"ledger":"BRIDGE Round Off","amount":"0.16","side":"Dr"}
    ]}]})
}

/// Through `build_import_xml`, on the turned-round answers, a Purchase is
/// built: every read of the Sales build is asked in the same order, and the
/// twelve months of the supplier's bill's year after the number's months, none
/// more; the saved line holds what the build observed, and the file carries
/// the supplier's bill. Not posted: no answer to a Purchase's post exists.
#[tokio::test]
async fn a_purchase_is_built_through_the_tool_on_the_pilot_answers_turned_round() {
    let simulator = SequenceSimulator::spawn(with_sentinel(
        PURCHASE_BUILD_ORDER.chars().map(purchase_plan).collect(),
    ))
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = server_at(simulator.address(), directory.path());
    let built = TEST_QUALIFIED_VOUCHER_TYPES
        .scope(
            PURCHASE_QUALIFIED,
            server.build_import_xml(&purchase_args()),
        )
        .await;
    let built = match built {
        Ok(outcome) => outcome,
        Err(failure) => panic!("{} {:?}", failure.code, failure.cause),
    };
    assert!(
        built.payload["result"]["error"].is_null(),
        "{}",
        built.payload
    );
    // The build asks a prefix of the order (the rest of it is the post's
    // opening reads), each status probe where the order has one.
    let observed = sent(simulator);
    // The Sales build's 188 requests and six for each of the twelve months.
    assert_eq!(observed.len(), 188 + 12 * 6);
    for (position, (letter, request)) in PURCHASE_BUILD_ORDER.chars().zip(&observed).enumerate() {
        assert_eq!(
            letter == 's',
            request.path == "/status",
            "{position} {letter} {}",
            request.path
        );
    }
    // Each month is the request row 628-C0b R1 sent, for its own month: each
    // paired read sends its request twice.
    let months = PURCHASE_BUILD_ORDER
        .chars()
        .zip(&observed)
        .filter(|(letter, _)| BILL_MONTHS.contains(*letter))
        .map(|(_, request)| request.request_body_sha256.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        months,
        supplier_bill_month_shas()
            .into_iter()
            .flat_map(|sha| [sha.clone(), sha])
            .collect::<Vec<_>>()
    );
    let last_number_month = PURCHASE_BUILD_ORDER.rfind('z').unwrap();
    assert!(PURCHASE_BUILD_ORDER.find('a').unwrap() > last_number_month);
    let saved = server.import_ledger().unwrap();
    let line = saved.last().unwrap();
    let voucher = &line.vouchers[0];
    assert_eq!(voucher.voucher_type, VoucherType::Purchase);
    assert_eq!(voucher.reference.as_deref(), Some("SB/77"));
    let detail = voucher.invoice.as_ref().unwrap();
    assert_eq!(
        detail.supplier_bill_date.as_ref().map(|date| date.as_str()),
        Some("20260730")
    );
    let observed_facts = detail.observed.as_ref().unwrap();
    assert_eq!(observed_facts.party_registration_type, "Regular");
    assert_eq!(
        observed_facts.party_gstin.as_deref(),
        Some("08ZZZZZ0000Z3ZO")
    );
    // The saved line renders as the Purchase: the supplier's bill as its
    // reference, the supplier's leg a credit.
    let xml = crate::agent::agent_import::invoice::render_sales_invoice_xml(
        voucher,
        Uuid::nil(),
        "20260801",
        "",
        crate::agent::agent_import::VoucherAction::Create,
    )
    .expect("the saved Purchase renders");
    for element in [
        "<REFERENCEDATE>20260730</REFERENCEDATE><REFERENCE>SB/77</REFERENCE>",
        "<LEDGERNAME>BRIDGE Walk-in</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>1051.00</AMOUNT>",
    ] {
        assert!(xml.contains(element), "{element}: {xml}");
    }
}

/// A Purchase whose approval text does not fit is refused under the
/// Purchase's own code, whose next step keeps the supplier's bill number as
/// the bill shows it and never asks to shorten the reference. Either line may
/// be the one longer than the window's 100 characters: a long narration, or a
/// long bill number on the `Supplier bill:` line with no narration. No batch
/// is saved.
#[tokio::test]
async fn a_purchase_over_the_window_is_refused_keeping_the_suppliers_bill_number() {
    for (case, field, value) in [
        ("narration", "narration", "n".repeat(120)),
        (
            "bill number",
            "reference",
            format!("SB-{}", "AB".repeat(45)),
        ),
    ] {
        let simulator = SequenceSimulator::spawn(with_sentinel(
            PURCHASE_BUILD_ORDER.chars().map(purchase_plan).collect(),
        ))
        .unwrap();
        let directory = tempfile::tempdir().unwrap();
        let server = server_at(simulator.address(), directory.path());
        let mut args = purchase_args();
        args["vouchers"][0][field] = json!(value);
        let response = TEST_QUALIFIED_VOUCHER_TYPES
            .scope(
                PURCHASE_QUALIFIED,
                server.call_tool("build_import_xml", args),
            )
            .await;
        let error = &response["structuredContent"]["result"]["error"];
        assert_eq!(
            error["code"], "purchase_review_too_large",
            "{case}: {response}"
        );
        let remediation = error["remediation"].as_str().expect("a next step");
        for needed in [
            "supplier's bill number, which must stay exactly as the bill shows it",
            "do not ask the user to shorten or change it",
            "whether to shorten the narration",
            "If it has none, or it still does not fit",
            "entered in Tally itself",
        ] {
            assert!(remediation.contains(needed), "{needed:?}: {remediation}");
        }
        let lower = remediation.to_lowercase();
        for word in ["narration or reference", "sales", "customer"] {
            assert!(!lower.contains(word), "{word:?}: {remediation}");
        }
        assert!(
            !directory.path().join("agent-import-ledger.jsonl").exists(),
            "{case}"
        );
    }
}
