//! A Purchase built through the tool on the pilot lab's answers turned round
//! (#628). DERIVED, not Tally's bytes: when these were written no Purchase had
//! been read or posted on the lab book, and no answer here is from the one
//! Purchase a source build has since posted there (5 Dec 2026, the run record).
//! Each answer is the capture the Sales build is served, with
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

/// `text` with the one voucher row numbered BP/26-27/0010 turned round from
/// the Sales invoice the lab posted into the Purchase `purchase_args` builds:
/// every side flipped (each `ISDEEMEDPOSITIVE` and `ISLASTDEEMEDPOSITIVE`, the
/// header's included) and every leg's `AMOUNT` negated, then each `(from, to)`
/// of `edits` made once inside that row. DERIVED, not Tally's bytes: no
/// Purchase has been read back on the lab book.
fn turned_round(mut text: String, edits: &[(&str, &str)]) -> String {
    const NUMBER: &str = "<VOUCHERNUMBER>BP/26-27/0010</VOUCHERNUMBER>";
    assert_eq!(text.matches(NUMBER).count(), 1);
    let at = text.find(NUMBER).unwrap();
    let start = text[..at].rfind("<VOUCHER ").unwrap();
    let end = at + text[at..].find("</VOUCHER>").unwrap();
    let mut row = text[start..end].to_string();
    for tag in ["ISDEEMEDPOSITIVE", "ISLASTDEEMEDPOSITIVE"] {
        let (yes, no) = (format!(">Yes</{tag}>"), format!(">No</{tag}>"));
        let flipped = row.matches(&yes).count() + row.matches(&no).count();
        assert!(flipped > 0, "{tag}");
        row = row
            .replace(&yes, "\u{1}")
            .replace(&no, &yes)
            .replace('\u{1}', &no);
    }
    let mut out = String::new();
    let mut rest = row.as_str();
    let mut amounts = 0;
    while let Some(open) = rest.find("<AMOUNT") {
        let value_at = open + rest[open..].find('>').unwrap() + 1;
        let close = value_at + rest[value_at..].find("</AMOUNT>").unwrap();
        let value = rest[value_at..close].trim();
        out.push_str(&rest[..value_at]);
        match value.strip_prefix('-') {
            Some(positive) => out.push_str(positive),
            None => out.push_str(&format!("-{value}")),
        }
        amounts += 1;
        rest = &rest[close..];
    }
    out.push_str(rest);
    assert_eq!(amounts, 6, "the invoice's six legs");
    for (from, to) in edits {
        assert_eq!(out.matches(from).count(), 1, "{from}");
        out = out.replacen(from, to, 1);
    }
    text.replace_range(start..end, &out);
    text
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
    purchase_body(letter).map_or_else(|| pilot_plan(letter), pilot_answer)
}

/// The answer this file serves for `letter` in place of the pilot's own,
/// `None` where the pilot's own answer is served.
fn purchase_body(letter: char) -> Option<String> {
    let typed = |text: String, parent: &str, purchase: &str| {
        row_edited(text, "<VOUCHERTYPE NAME=\"BRIDGE Sales\"", parent, purchase)
    };
    Some(match letter {
        'L' => regrouped(
            crate::agent::agent_import::tests::lab_invoice_listing_with_walk_in_gstin(
                "08ZZZZZ0000Z3ZO",
            ),
        ),
        'P' | 'Q' => regrouped(captured(pilot_bytes(letter).unwrap())),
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
            text
        }
        'T' => typed(
            captured(pilot_bytes('T').unwrap()),
            "<PARENT>Sales</PARENT>",
            "<PARENT>Purchase</PARENT>",
        ),
        'X' | 'Y' => typed(
            pilot_types_as_of_the_round(&captured(pilot_bytes(letter).unwrap())),
            "<PARENT TYPE=\"String\">Sales</PARENT>",
            "<PARENT TYPE=\"String\">Purchase</PARENT>",
        ),
        '1'..='9' | 'x' | 'y' | 'z' | 'U' => purchase_number_month(letter),
        'W' => turned_round(captured(pilot_bytes('W').unwrap()), &[]),
        'R' => purchase_readback(),
        month if BILL_MONTHS.contains(month) => {
            let index = BILL_MONTHS.find(month).unwrap();
            let number = "123456789xyz".chars().nth(index).unwrap();
            crate::agent::agent_import::tests::supplier_bill_answers::mirroring(
                PILOT_GUID,
                &purchase_number_month(number),
            )
        }
        _ => return None,
    })
}

/// The read-back of the posted Purchase: the lab's read-back of BP/26-27/0010
/// turned round, its reference the supplier's bill and its party Regular.
fn purchase_readback() -> String {
    turned_round(
        crate::agent::agent_import::invoice::with_registration(&captured(
            pilot_bytes('R').unwrap(),
        )),
        &[
            (
                "<REFERENCE TYPE=\"String\">BP/26-27/0010</REFERENCE>",
                "<REFERENCE TYPE=\"String\">SB/77</REFERENCE>",
            ),
            (
                "<REFERENCEDATE TYPE=\"Date\">20260801</REFERENCEDATE>",
                "<REFERENCEDATE TYPE=\"Date\">20260730</REFERENCEDATE>",
            ),
            (
                "<GSTREGISTRATIONTYPE TYPE=\"String\">Unregistered/Consumer</GSTREGISTRATIONTYPE>",
                "<GSTREGISTRATIONTYPE TYPE=\"String\">Regular</GSTREGISTRATIONTYPE>",
            ),
            (
                "<PARTYGSTIN TYPE=\"String\"></PARTYGSTIN>",
                "<PARTYGSTIN TYPE=\"String\">08ZZZZZ0000Z3ZO</PARTYGSTIN>",
            ),
        ],
    )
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
    // Under the live list: no test list is in scope.
    let built = server.build_import_xml(&purchase_args()).await;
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
        let response = server.call_tool("build_import_xml", args).await;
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

// ---- The Purchase posted end to end on the turned-round answers ----
//
// The order is `PILOT_ORDER` with the Purchase's twelve supplier-bill months
// after the number's months each time the admission reads them: at the build,
// at the re-reads before and after the approval, and in the endpoint queue.
// The read-back `R` and the window after the post `W` are the Sales captures
// turned round (`turned_round`, DERIVED), and the number's months sent again
// after the read-back are the captures with their class compute turned round
// (`purchase_number_month`, DERIVED, `U` included). Tally's answer to the
// import `Z` is the Sales post's own, not the answer to the one Purchase a
// source build has since posted on the lab book (5 Dec 2026, the run record).

/// The supplier-bill months' paired reads, April to March, as an order writes
/// them.
const BILL_READS: &str = "easaseedsdseefsfseehshseeisiseejsjseelslseensnseeososeepspseeqsqseersrse";

/// `PILOT_ORDER` as a Purchase's build and post ask it.
fn purchase_post_order() -> String {
    let months = pilot_number_months!();
    assert_eq!(PILOT_ORDER.matches(months).count(), 4);
    PILOT_ORDER.replace(months, &format!("{months}{BILL_READS}"))
}

/// Where the endpoint queue's number months begin in `order`: the fourth
/// time the admission reads them, after the build and the two re-reads.
fn queue_at(order: &str) -> usize {
    let months = pilot_number_months!();
    assert_eq!(order.matches(months).count(), 4);
    order.match_indices(months).nth(3).unwrap().0
}

/// The first request of the paired read `letter` in `order` at or after `from`.
fn paired_at(order: &str, from: usize, letter: char) -> usize {
    from + order[from..]
        .find(&format!("e{letter}s{letter}se"))
        .unwrap()
}

/// `order` answered as the turned-round Purchase is, except that each
/// `(position, plan)` of `served` answers its position instead.
fn purchase_plans(order: &str, served: Vec<(usize, ScenarioPlan)>) -> Vec<ScenarioPlan> {
    let mut plans: Vec<ScenarioPlan> = order.chars().map(purchase_plan).collect();
    for (position, plan) in served {
        plans[position] = plan;
    }
    plans
}

/// The Purchase built and then posted with an approving dialog, on a
/// simulator answering `plans` and one more, with each request given
/// `request_timeout` when one is named: the post's response, the requests sent
/// and the `record_type` of each record of the journal.
async fn post_purchase(
    plans: Vec<ScenarioPlan>,
    request_timeout: Option<Duration>,
) -> (
    Value,
    Vec<tally_protocol_simulator::ObservedRequest>,
    Vec<String>,
) {
    let posted = post_purchase_of(plans, request_timeout, &purchase_args()).await;
    (posted.response, posted.observed, posted.kinds)
}

/// What [`post_purchase_of`] saw.
struct PostedPurchase {
    /// The post's response.
    response: Value,
    /// Every request sent, the build's included.
    observed: Vec<tally_protocol_simulator::ObservedRequest>,
    /// The `record_type` of each record the post added to the journal.
    kinds: Vec<String>,
    /// The build's payload.
    built: Value,
    /// The approval text of the saved batch, as the post shows it.
    preview: String,
}

/// [`post_purchase`] for the Purchase `args`, with the build's payload and the
/// saved batch's approval text.
async fn post_purchase_of(
    plans: Vec<ScenarioPlan>,
    request_timeout: Option<Duration>,
    args: &Value,
) -> PostedPurchase {
    let simulator = SequenceSimulator::spawn(with_sentinel(plans)).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut server = server_at(simulator.address(), directory.path());
    if let Some(request_timeout) = request_timeout {
        server.runtime = crate::tally::runtime::TallyRuntime::with_transport_policy(
            bridge_tally_transport::TransportPolicy {
                request_timeout,
                ..Default::default()
            },
        );
    }
    let remote_id = crate::agent::agent_import::tests::sentinel_uuid(0x628);
    // The journal as the build left it: the post's records are what follows.
    let before = std::sync::Mutex::new(Vec::new());
    let built_payload = std::sync::Mutex::new(Value::Null);
    // Under the live list: no test list is in scope.
    let response = async {
        let built = built_or_panic(server.build_import_xml(args).await);
        let batch_id = built.payload["result"]["batch_id"]
            .as_str()
            .unwrap_or_else(|| panic!("not built: {}", built.payload))
            .to_string();
        *built_payload.lock().unwrap() = built.payload;
        *before.lock().unwrap() = journal(directory.path());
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
    }
    .await;
    let observed = sent_after(simulator, &response);
    let kinds = appended_kinds(&before.into_inner().unwrap(), &journal(directory.path()));
    let saved = server.import_ledger().unwrap();
    let preview = crate::agent::agent_import::post::agent_review_preview(
        saved.last().unwrap(),
        &server.settings.endpoint,
    )
    .unwrap_or_else(|code| format!("no preview: {code:?}"));
    PostedPurchase {
        response,
        observed,
        kinds,
        built: built_payload.into_inner().unwrap(),
        preview,
    }
}

/// Each request of `observed` is a status probe exactly where `order` has one,
/// and there are `count` of them.
fn assert_sent_as(
    order: &str,
    observed: &[tally_protocol_simulator::ObservedRequest],
    count: usize,
) {
    assert_eq!(
        observed.len(),
        count,
        "{}",
        &order[..count.min(order.len())]
    );
    for (position, (letter, request)) in order.chars().zip(observed).enumerate() {
        assert_eq!(
            letter == 's',
            request.path == "/status",
            "{position} {letter} {}",
            request.path
        );
    }
}

/// A post refused before any write: under `code`, with `detail` where the
/// refusal carries one; the requests sent are the first `count` of `order`,
/// none of them the import; and the journal holds no dispatch intent.
fn assert_refused_before_any_write(
    (response, observed, kinds): &(
        Value,
        Vec<tally_protocol_simulator::ObservedRequest>,
        Vec<String>,
    ),
    order: &str,
    count: usize,
    (code, detail): (&str, Option<&str>),
) {
    let error = &response["structuredContent"]["result"]["error"];
    assert_eq!(error["code"], code, "{response}");
    assert_eq!(error["detail"].as_str(), detail, "{response}");
    assert_sent_as(order, observed, count);
    assert!(!order[..count].contains('Z'));
    assert!(
        !kinds.iter().any(|kind| kind == "dispatch_intent"),
        "{kinds:?}"
    );
}

/// The Purchase is built and posted on the turned-round answers, and its own
/// read-back verifies it: every request of the order is asked, none more; the
/// one import is answered created; and the read-back is the request the lab
/// answered for BP/26-27/0010 in the type `BRIDGE Sales` (the Purchase's type
/// here, made a child of Purchase), which finds the posted Purchase by its own
/// number in its own type.
#[tokio::test]
async fn a_purchase_is_posted_and_verified_by_its_own_number_in_its_own_type() {
    let order = purchase_post_order();
    let (response, observed, kinds) = post_purchase(purchase_plans(&order, Vec::new()), None).await;
    let result = &response["structuredContent"]["result"];
    assert_eq!(
        result["verification_status"], "posted_verified",
        "{response}"
    );
    assert_eq!(result["counts"]["posted_verified"], 1);
    assert_eq!(result["vouchers"][0]["status"], "posted_verified");
    assert_eq!(result["vouchers"][0]["voucher_number"], "BP/26-27/0010");
    assert_eq!(result["vouchers"][0]["alter_id"], 17);
    assert_eq!(result["dispatch"]["counters"]["created"], 1);
    assert_sent_as(&order, &observed, order.len());
    assert_eq!(order.matches('Z').count(), 1);
    let readback = order.find('R').unwrap();
    assert_eq!(
        observed[readback].request_body_sha256,
        pilot_request_sha256('R')
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| *kind == "dispatch_intent")
            .count(),
        1,
        "{kinds:?}"
    );
}

/// The Purchase posted as in the test above, both requests of its paired
/// read-back answered with only its GST status flags edited (`(from, to)`,
/// each found exactly once): the post's result.
async fn post_purchase_with_flags(edits: &[(&str, &str)]) -> Value {
    let order = purchase_post_order();
    assert_eq!(order.matches("eRsRse").count(), 1);
    assert_eq!(order.matches('R').count(), 2);
    let flags = edits
        .iter()
        .map(|(from, to)| (*from, *to, 1))
        .collect::<Vec<_>>();
    let served = order
        .match_indices('R')
        .map(|(at, _)| (at, pilot_answer(edited(purchase_readback(), &flags))))
        .collect();
    let (response, _, _) = post_purchase(purchase_plans(&order, served), None).await;
    response["structuredContent"]["result"].clone()
}

const INCLUDED_YES: &str = "<VCHGSTSTATUSISINCLUDED TYPE=\"Logical\">Yes</VCHGSTSTATUSISINCLUDED>";
const INCLUDED_NO: &str = "<VCHGSTSTATUSISINCLUDED TYPE=\"Logical\">No</VCHGSTSTATUSISINCLUDED>";
const UNCERTAIN_NO: &str = "<VCHGSTSTATUSISUNCERTAIN TYPE=\"Logical\">No</VCHGSTSTATUSISUNCERTAIN>";
const UNCERTAIN_YES: &str =
    "<VCHGSTSTATUSISUNCERTAIN TYPE=\"Logical\">Yes</VCHGSTSTATUSISUNCERTAIN>";
const EXCLUDED_NO: &str = "<VCHGSTSTATUSISEXCLUDED TYPE=\"Logical\">No</VCHGSTSTATUSISEXCLUDED>";
const EXCLUDED_YES: &str = "<VCHGSTSTATUSISEXCLUDED TYPE=\"Logical\">Yes</VCHGSTSTATUSISEXCLUDED>";

/// A Purchase whose read-back Tally marks uncertain (`VCHGSTSTATUSISUNCERTAIN`
/// Yes, the other two No, as lab row 628-C0 read a Purchase keyed by hand) is
/// posted and verified, and its row says so in `gst_status` with its note
/// (#628). DERIVED: the turned-round read-back with its two flags edited.
#[tokio::test]
async fn a_purchase_tally_marks_uncertain_is_verified_and_its_row_says_so() {
    let result =
        post_purchase_with_flags(&[(INCLUDED_YES, INCLUDED_NO), (UNCERTAIN_NO, UNCERTAIN_YES)])
            .await;
    assert_eq!(result["verification_status"], "posted_verified", "{result}");
    assert_eq!(result["counts"]["posted_verified"], 1);
    let row = &result["vouchers"][0];
    assert_eq!(row["status"], "posted_verified", "{result}");
    assert!(row.get("diffs").is_none(), "{result}");
    assert_eq!(
        row["gst_status"],
        json!({
            "status": "uncertain",
            "note": crate::agent::agent_import::invoice::PURCHASE_GST_STATUS_UNCERTAIN_NOTE,
        })
    );
    // The flags as built: no status is shown.
    let clean = post_purchase_with_flags(&[]).await;
    assert_eq!(clean["vouchers"][0]["status"], "posted_verified");
    assert!(clean["vouchers"][0].get("gst_status").is_none(), "{clean}");
}

/// Every other GST status finding still makes a Purchase divergent: excluded,
/// the flags missing from the answer, and uncertain accepted as it stands
/// (overridden), each under its own code alone, and its row carries no
/// `gst_status` (#628). DERIVED: the turned-round read-back with only its
/// flags edited.
#[tokio::test]
async fn a_purchase_read_back_excluded_or_without_its_flags_is_divergent() {
    let overridden_no = "<ISGSTOVERRIDDEN TYPE=\"Logical\">No</ISGSTOVERRIDDEN>";
    let overridden_yes = "<ISGSTOVERRIDDEN TYPE=\"Logical\">Yes</ISGSTOVERRIDDEN>";
    let missing = [
        INCLUDED_YES,
        UNCERTAIN_NO,
        EXCLUDED_NO,
        overridden_no,
        "<ISPOSTDATED TYPE=\"Logical\">No</ISPOSTDATED>",
    ]
    .map(|element| (element, ""));
    for (edits, code) in [
        (
            vec![(INCLUDED_YES, INCLUDED_NO), (EXCLUDED_NO, EXCLUDED_YES)],
            "gst_status_excluded",
        ),
        (missing.to_vec(), "gst_status_not_reported"),
        (
            vec![
                (INCLUDED_YES, INCLUDED_NO),
                (UNCERTAIN_NO, UNCERTAIN_YES),
                (overridden_no, overridden_yes),
            ],
            "gst_status_overridden",
        ),
    ] {
        let result = post_purchase_with_flags(&edits).await;
        let row = &result["vouchers"][0];
        assert_eq!(row["status"], "posted_divergent", "{code}: {result}");
        assert_eq!(
            row["diffs"],
            json!([{"invoice_fields": [code]}]),
            "{code}: {result}"
        );
        assert_eq!(result["counts"]["posted_divergent"], 1, "{code}");
        assert!(row.get("gst_status").is_none(), "{code}: {result}");
    }
}

/// A copy of the bill booked after the build passed (here served to the
/// queue's October read, DERIVED in the shape of the lab's C0 row) refuses the
/// post as already booked, through the queue's judge, before any write.
#[tokio::test]
async fn a_bill_found_booked_at_the_post_refuses_it_before_any_write() {
    use crate::agent::agent_import::tests::supplier_bill_answers::{answer_of, BillRow, Kind, Leg};
    let order = purchase_post_order();
    let october = paired_at(&order, queue_at(&order), 'l');
    let party = "BRIDGE Walk-in";
    let booked = answer_of(
        PILOT_GUID,
        &[BillRow {
            serial: 0x2a,
            date: "20261010",
            reference_date: "20260730",
            gstin: "08ZZZZZ0000Z3ZO",
            kind: Kind::Purchase,
            party,
            number: "P-9",
            reference: "SB/77",
            optional: false,
            cancelled: false,
            legs: vec![
                Leg {
                    ledger: party,
                    positive: false,
                    amount: "1051.00",
                    bill: Some(("20261010", "SB/77", "New Ref")),
                },
                Leg {
                    ledger: "BRIDGE Svc 998313 5%",
                    positive: true,
                    amount: "-1051.00",
                    bill: None,
                },
            ],
        }],
    );
    let plans = purchase_plans(
        &order,
        vec![
            (october + 1, pilot_answer(booked.clone())),
            (october + 3, pilot_answer(booked)),
        ],
    );
    let posted = post_purchase(plans, None).await;
    // The queue judges its reads after its last read before the import, the
    // marks: every request up to the import is sent, and the import is not.
    assert_refused_before_any_write(
        &posted,
        &order,
        order.find('Z').unwrap(),
        ("purchase_supplier_bill_already_booked", None),
    );
}

/// The queue's April read answered over the transport's response cap refuses
/// the post as not checked, naming April and the limit as the build does,
/// before any write and with nothing sent after that read.
#[tokio::test]
async fn a_bill_month_over_the_cap_at_the_post_refuses_it_naming_the_month() {
    let order = purchase_post_order();
    let april = paired_at(&order, queue_at(&order), 'a');
    let plans = purchase_plans(
        &order,
        vec![(
            april + 1,
            ScenarioPlan::new(Fixture::Oversized {
                minimum_bytes: bridge_tally_transport::XML_RESPONSE_MAX_BYTES + 1024,
            }),
        )],
    );
    let posted = post_purchase(plans, None).await;
    assert_refused_before_any_write(
        &posted,
        &order,
        april + 2,
        (
            "purchase_supplier_bills_not_checked",
            Some("20260401 to 20260430: supplier_bills_month_too_large (response_size_limit_exceeded)"),
        ),
    );
}

/// The queue's April read answered after the per-read deadline (here cut to
/// 2 s, April's answer alone held 6 s) refuses the post as not checked, naming
/// April as too slow, before any write and with nothing sent after that read.
#[tokio::test]
async fn a_bill_month_past_the_deadline_at_the_post_refuses_it_naming_the_month() {
    let order = purchase_post_order();
    let april = paired_at(&order, queue_at(&order), 'a');
    let slow = purchase_plan('a').with_delivery(Delivery::SlowHeaders(Duration::from_secs(6)));
    let plans = purchase_plans(&order, vec![(april + 1, slow)]);
    let posted = post_purchase(plans, Some(Duration::from_secs(2))).await;
    assert_refused_before_any_write(
        &posted,
        &order,
        april + 2,
        (
            "purchase_supplier_bills_not_checked",
            Some("20260401 to 20260430: supplier_bills_month_too_slow (request_deadline_exceeded)"),
        ),
    );
}

/// June's number read in the queue answered with one voucher more than the
/// read budget allows (`with_vouchers`, DERIVED, generated here), after the
/// build and both re-reads read June small: the post is refused as not
/// checked, naming June and the predicted count, before June's supplier-bill
/// read is sent and before any write. The pilot supplier's name holds a
/// character a ledger-scoped read cannot carry, so June is not read for that
/// ledger alone either, and the detail names why.
#[tokio::test]
async fn a_number_month_grown_over_the_budget_by_the_post_refuses_it_before_its_bill_read() {
    use crate::agent::agent_import::tests::supplier_bill_answers::with_vouchers;
    let budget = crate::agent::voucher_window::WINDOW_READ_BUDGET_BYTES
        / crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER;
    let over = usize::try_from(budget).unwrap() + 1;
    let order = purchase_post_order();
    let queue = queue_at(&order);
    let june = paired_at(&order, queue, '3');
    let grown = with_vouchers(
        &purchase_number_month('3'),
        (PILOT_GUID, "BRIDGEVCHISPURCHASE", "20260610"),
        over,
        1,
    );
    let plans = purchase_plans(
        &order,
        vec![
            (june + 1, pilot_answer(grown.clone())),
            (june + 3, pilot_answer(grown)),
        ],
    );
    let posted = post_purchase(plans, None).await;
    assert_refused_before_any_write(
        &posted,
        &order,
        paired_at(&order, queue, 'f'),
        (
            "purchase_supplier_bills_not_checked",
            Some(
                format!(
                    "20260601 to 20260630: supplier_bills_month_too_large (predicted: {over} vouchers, \
                     about 16 MiB; supplier's ledger not read alone: ledger_scope_name_character)"
                )
                .as_str(),
            ),
        ),
    );
}

/// Any other read of the queue failing in transport keeps its own failure:
/// the company's tax units read after the supplier-bill months, answered over
/// the response cap, fails the post as the queue's read failure, naming the
/// limit as its cause, never as a supplier bill not checked.
#[tokio::test]
async fn another_read_failing_at_the_post_keeps_its_own_failure() {
    let order = purchase_post_order();
    let units = paired_at(&order, queue_at(&order), 'C');
    let plans = purchase_plans(
        &order,
        vec![(
            units + 1,
            ScenarioPlan::new(Fixture::Oversized {
                minimum_bytes: bridge_tally_transport::XML_RESPONSE_MAX_BYTES + 1024,
            }),
        )],
    );
    let posted = post_purchase(plans, None).await;
    assert_refused_before_any_write(&posted, &order, units + 2, ("post_queue_read_failed", None));
    let error = &posted.0["structuredContent"]["result"]["error"];
    assert_eq!(
        error["cause"], "response_size_limit_exceeded",
        "{}",
        posted.0
    );
}

// ---- A month too busy to read whole, read for the supplier's ledger ----
//
// DERIVED: the supplier renamed `BRIDGE Walkin` in every answer this file
// edits and in the Purchase (the pilot's `BRIDGE Walk-in` holds a hyphen, which
// no ledger-scoped read can name), June's number read grown one voucher over
// the read budget (`with_vouchers`: its first added voucher a Purchase), and
// June's supplier-bill read answered in the shape of the lab's capture of the
// ledger-scoped read (`ledger_answer_of`) with that Purchase of the supplier,
// carrying another bill.

const WALKIN: &str = "BRIDGE Walkin";

/// [`purchase_plan`] with the supplier renamed [`WALKIN`].
fn walkin_plan(letter: char) -> ScenarioPlan {
    purchase_body(letter).map_or_else(
        || pilot_plan(letter),
        |body| pilot_answer(body.replace("BRIDGE Walk-in", WALKIN)),
    )
}

/// [`purchase_args`] for the supplier renamed [`WALKIN`].
fn walkin_args() -> Value {
    let mut args = purchase_args();
    args["vouchers"][0]["entries"][0]["ledger"] = json!(WALKIN);
    args
}

/// June's number read grown one voucher over the read budget.
fn grown_june() -> String {
    use crate::agent::agent_import::tests::supplier_bill_answers::with_vouchers;
    let budget = crate::agent::voucher_window::WINDOW_READ_BUDGET_BYTES
        / crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER;
    with_vouchers(
        &purchase_number_month('3').replace("BRIDGE Walk-in", WALKIN),
        (PILOT_GUID, "BRIDGEVCHISPURCHASE", "20260610"),
        usize::try_from(budget).unwrap() + 1,
        1,
    )
}

/// June's answer to the supplier-ledger read: the Purchase [`grown_june`] adds,
/// of [`WALKIN`], carrying the bill SB/12.
fn june_ledger_answer() -> String {
    use crate::agent::agent_import::tests::supplier_bill_answers::{
        ledger_answer_of, BillRow, Kind, Leg,
    };
    let row = BillRow {
        serial: 0x10000,
        date: "20260610",
        reference_date: "20260605",
        gstin: "08ZZZZZ0000Z3ZO",
        kind: Kind::Purchase,
        party: WALKIN,
        number: "P-11",
        reference: "SB/12",
        optional: false,
        cancelled: false,
        legs: vec![
            Leg {
                ledger: WALKIN,
                positive: false,
                amount: "1051.00",
                bill: Some(("20260610", "SB/12", "New Ref")),
            },
            Leg {
                ledger: "BRIDGE Svc 998313 5%",
                positive: true,
                amount: "-1051.00",
                bill: None,
            },
        ],
    };
    ledger_answer_of(PILOT_GUID, &[row])
}

/// The SHA-256 of June's supplier-ledger read for [`WALKIN`], as sent.
fn june_ledger_request_sha() -> String {
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("BRIDGE PILOT LAB")
            .unwrap();
    let ledger = bridge_tally_protocol::ledger_scope::LedgerScopeName::new(WALKIN).unwrap();
    let june = crate::agent::read_profiles::CalendarMonth::holding(
        &TallyDate::parse("20260601".to_string()).unwrap(),
    )
    .unwrap();
    sha256_hex(&bridge_tally_protocol::encode_tally_xml_request_utf16le(
        crate::agent::read_profiles::supplier_ledger_month_read(&company, &ledger, &june).as_str(),
    ))
}

/// June predicted over the budget at the build, both re-reads and the queue:
/// each time June is read for the supplier's ledger alone, in the whole
/// month's read's place (the request the `outstandings` party detail sends, by
/// its bytes), and April, May and July are read whole. The Purchase is posted
/// and verified; the build names June in `supplier_bill_ledger_only_months`
/// with its warning, the approval's checked line counts one month read by the
/// ledger only, and the post's result names June too.
#[tokio::test]
async fn a_purchase_with_a_busy_month_read_by_the_suppliers_ledger_is_posted_saying_so() {
    let order = purchase_post_order();
    let served = order
        .char_indices()
        .filter_map(|(at, letter)| match letter {
            '3' => Some((at, pilot_answer(grown_june()))),
            'f' => Some((at, pilot_answer(june_ledger_answer()))),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut plans: Vec<ScenarioPlan> = order.chars().map(walkin_plan).collect();
    for (at, plan) in served {
        plans[at] = plan;
    }
    let posted = post_purchase_of(plans, None, &walkin_args()).await;
    let result = &posted.response["structuredContent"]["result"];
    assert_eq!(
        result["verification_status"], "posted_verified",
        "{}",
        posted.response
    );
    assert_eq!(
        result["supplier_bill_ledger_only_months"],
        json!(["20260601"])
    );
    assert_sent_as(&order, &posted.observed, order.len());
    let june = june_ledger_request_sha();
    let whole = supplier_bill_month_shas();
    for (position, (letter, request)) in order.chars().zip(&posted.observed).enumerate() {
        let wanted = match letter {
            'f' => &june,
            'a' => &whole[0],
            'd' => &whole[1],
            'h' => &whole[3],
            _ => continue,
        };
        assert_eq!(&request.request_body_sha256, wanted, "{position} {letter}");
    }
    assert_eq!(order.matches("efsfse").count(), 4);
    let built = &posted.built["result"];
    assert_eq!(
        built["supplier_bill_ledger_only_months"],
        json!(["20260601"])
    );
    assert!(
        built["warnings"].as_array().unwrap().contains(&json!(
            crate::agent::agent_import::PURCHASE_SUPPLIER_LEDGER_ONLY_WARNING
        )),
        "{built}"
    );
    assert!(
        posted.preview.lines().any(|line| line
            == "1 mo. by supplier ledger only, may miss copies; others: bill not in FY Purchases of ledger/GSTIN."),
        "{}",
        posted.preview
    );
}

/// June read whole at the build and both re-reads, and grown over the budget
/// only by the queue's number read: the queue reads June for the supplier's
/// ledger alone, and the post is refused before any write as the invoice's
/// facts changed (`import_invoice_masters_changed`, cause
/// `supplier_ledger_months`): the month read narrower than approved.
#[tokio::test]
async fn a_month_grown_busy_by_the_post_is_read_by_the_ledger_and_refused_as_a_change() {
    let order = purchase_post_order();
    let queue = queue_at(&order);
    let june = paired_at(&order, queue, '3');
    let bill = paired_at(&order, queue, 'f');
    let mut plans: Vec<ScenarioPlan> = order.chars().map(walkin_plan).collect();
    for at in [june + 1, june + 3] {
        plans[at] = pilot_answer(grown_june());
    }
    for at in [bill + 1, bill + 3] {
        plans[at] = pilot_answer(june_ledger_answer());
    }
    let posted = post_purchase_of(plans, None, &walkin_args()).await;
    let error = &posted.response["structuredContent"]["result"]["error"];
    assert_eq!(
        error["code"], "import_invoice_masters_changed",
        "{}",
        posted.response
    );
    assert_eq!(
        error["cause"], "supplier_ledger_months",
        "{}",
        posted.response
    );
    assert_eq!(
        posted.observed[bill + 1].request_body_sha256,
        june_ledger_request_sha()
    );
    assert!(
        !posted.kinds.iter().any(|kind| kind == "dispatch_intent"),
        "{:?}",
        posted.kinds
    );
}
