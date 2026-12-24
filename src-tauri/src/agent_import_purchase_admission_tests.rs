//! A Purchase admitted on the pilot lab's answers turned round (#628).
//!
//! DERIVED, not Tally's bytes: when these were written no Purchase had been
//! read or posted on the lab book, and no answer here is from the one Purchase a
//! source build has since posted there (5 Dec 2026, the run record). Every answer here is the capture the Sales admission is served, with
//! counted edits that stand for the book set up for a purchase: the invoice's
//! party under Sundry Creditors and its two service ledgers under Purchase
//! Accounts (the listing, the paired listing, the rates read and the
//! catalogue), the voucher type `BRIDGE Sales` made a child of Purchase, and
//! the class compute of each month's number read answered as the Purchase
//! class's. Each edit asserts how many times its text occurs before it is made.
//!
//! A Purchase also reads every month of its bill's financial year for a copy of
//! the bill (#628): `BILL_MONTHS` in `purchase_order`, each answered in the
//! shape of the lab's answer to row 628-C0b R1 with a row for each Purchase its
//! month's number read returns, of another supplier (`supplier_bill_answers`,
//! DERIVED: the pilot book was never sent that read), so no month holds a copy
//! unless a test serves one, and each month's control holds.
use super::*;
use crate::agent::agent_import::tests::supplier_bill_answers::{
    answer_of, mirroring, BillRow, Kind, Leg,
};

/// The letter of each supplier-bill month read, April to March.
const BILL_MONTHS: [char; 12] = ['a', 'd', 'f', 'h', 'i', 'j', 'l', 'n', 'o', 'p', 'q', 'r'];

/// The first request of the supplier-bill month read `letter` in `order`.
fn bill_read_at(order: &str, letter: char) -> usize {
    order.find(&format!("e{letter}s{letter}se")).unwrap()
}

/// The Purchase's admission: `ADMISSION_ORDER` with its twelve supplier-bill
/// month reads, April to March, after the number's months and before the
/// company's tax units.
fn purchase_order() -> String {
    purchase_order_with(&[])
}

/// [`purchase_order`] with the supplier-bill month at each index answered by
/// its letter instead of its own in `BILL_MONTHS`.
fn purchase_order_with(months: &[(usize, char)]) -> String {
    let bills = (0..12)
        .map(|index| {
            let letter = months
                .iter()
                .find(|(month, _)| *month == index)
                .map_or(BILL_MONTHS[index], |(_, letter)| *letter);
            format!("e{letter}s{letter}se")
        })
        .collect::<String>();
    assert_eq!(ADMISSION_ORDER.matches("eCsCse").count(), 1);
    ADMISSION_ORDER.replace("eCsCse", &format!("{bills}eCsCse"))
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

const DEBTORS: &str = "<PARENT TYPE=\"String\">Sundry Debtors</PARENT>";
const CREDITORS: &str = "<PARENT TYPE=\"String\">Sundry Creditors</PARENT>";
const SALES_ACCOUNTS: &str = "<PARENT TYPE=\"String\">Sales Accounts</PARENT>";
const PURCHASE_ACCOUNTS: &str = "<PARENT TYPE=\"String\">Purchase Accounts</PARENT>";

/// A ledger answer with the party and the two service ledgers regrouped.
fn regrouped(text: String) -> String {
    edited(
        text,
        &[
            (DEBTORS, CREDITORS, 1),
            (SALES_ACCOUNTS, PURCHASE_ACCOUNTS, 2),
        ],
    )
}

/// The catalogue with the same three ledgers regrouped.
fn purchase_catalogue() -> bridge_tally_protocol::StandardLedgerCatalogV2 {
    pilot_catalogue_of(&purchase_catalogue_text())
}

/// [`purchase_catalogue`]'s text.
fn purchase_catalogue_text() -> String {
    let mut text = pilot_catalogue_text();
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
        let row = format!("<LEDGER NAME=\"{ledger}\"");
        assert_eq!(text.matches(&row).count(), 1, "{ledger}");
        let start = text.find(&row).unwrap();
        let end = start + text[start..].find("</LEDGER>").unwrap();
        let open = start + text[start..end].find("<PARENT").unwrap();
        let from_at = open + text[open..end].find('>').unwrap() + 1;
        let to_end = from_at + text[from_at..end].find("</PARENT>").unwrap();
        assert_eq!(&text[from_at..to_end], from, "{ledger}");
        text.replace_range(from_at..to_end, to);
    }
    text
}

/// Every answer of the Purchase's admission that differs from the Sales
/// admission's, with `listing` as the compliance listing before its regroup
/// and `august` as August's number read before its class compute is turned
/// round.
fn purchase_answers(listing: String, august: &[u8]) -> Vec<(char, String)> {
    let mut bodies = vec![
        ('L', regrouped(listing)),
        ('P', regrouped(utf16(super::lab_invoice_balances()))),
        ('Q', regrouped(pilot_rate_listing())),
        (
            'T',
            utf16(include_bytes!("../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-voucher-types.utf16le.xml")),
        ),
    ];
    // The `BRIDGE Sales` row's own parent, inside that row only.
    let types = &mut bodies[3].1;
    let start = types.find("<VOUCHERTYPE NAME=\"BRIDGE Sales\"").unwrap();
    let end = start + types[start..].find("</VOUCHERTYPE>").unwrap();
    let row = types[start..end].to_string();
    let row = edited(
        row,
        &[("<PARENT>Sales</PARENT>", "<PARENT>Purchase</PARENT>", 1)],
    );
    types.replace_range(start..end, &row);
    for (index, month) in "123456789xyz".chars().enumerate() {
        let body = match month {
            '5' => utf16(august),
            other => utf16(super::lab_number_months()[month_index(other)].3),
        };
        let times = body.matches("BRIDGEVCHISSALES").count();
        let body = edited(body, &[("BRIDGEVCHISSALES", "BRIDGEVCHISPURCHASE", times)]);
        bodies.push((BILL_MONTHS[index], mirroring(&pilot_lab_guid(), &body)));
        bodies.push((month, body));
    }
    bodies
}

/// The pilot invoice turned round: the supplier's leg a credit, every other
/// leg a debit, the supplier's bill SB/77 of 30 July 2026 as its reference.
fn pilot_purchase(party: &str) -> ImportVoucher {
    serde_json::from_value(json!({
        "bridge_txn_id":"t1", "date":"20260801", "voucher_type":"Purchase",
        "voucher_number":"BP/26-27/0010", "reference":"SB/77",
        "invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan",
            "round_off_ledger":"BRIDGE Round Off","supplier_bill_date":"20260730"},
        "entries":[
            {"ledger":party,"amount":"1051.00","side":"Cr"},
            {"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Dr"},
            {"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Dr"},
            {"ledger":"BRIDGE CGST 2.5%","amount":"25.02","side":"Dr"},
            {"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Dr"},
            {"ledger":"BRIDGE Round Off","amount":"0.16","side":"Dr"}
        ]
    }))
    .unwrap()
}

/// The admission of `voucher` on the turned-round answers, with `listing` as
/// the compliance listing before its regroup, and the requests it sent.
async fn admit_purchase(
    listing: String,
    voucher: ImportVoucher,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    usize,
) {
    let lab = pilot_lab_over_replacing(
        &purchase_order(),
        &purchase_answers(listing, super::lab_numbers_august_without_0010()),
    );
    admit_purchase_on(lab, voucher).await
}

/// The admission of `voucher` on `lab`, and the requests it sent.
async fn admit_purchase_on(
    lab: Lab,
    voucher: ImportVoucher,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    usize,
) {
    let (seen, voucher, requests) = admit_purchase_in(lab, voucher, &purchase_catalogue()).await;
    (seen, voucher, requests.len())
}

/// The admission of `voucher` on `lab` against `catalogue`, and the requests
/// it sent.
async fn admit_purchase_in(
    lab: Lab,
    mut voucher: ImportVoucher,
    catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    Vec<tally_protocol_simulator::ObservedRequest>,
) {
    let outcome = match lab
        .server
        .admit_sales_invoice(&lab.identity, &mut voucher, catalogue)
        .await
    {
        Ok(_) => Ok(()),
        Err(invoice::InvoiceAdmission::Refused(refusals)) => Err(refusals
            .into_iter()
            .map(|refusal| {
                (
                    refusal.code.as_str(),
                    match refusal.detail {
                        invoice::RefusalDetail::Nothing => String::new(),
                        invoice::RefusalDetail::Ledger(name) => name,
                        invoice::RefusalDetail::Value(value) => value,
                        invoice::RefusalDetail::ControlMissing(missing) => missing.batch_id,
                    },
                )
            })
            .collect()),
        Err(invoice::InvoiceAdmission::Failed(failure)) => {
            Err(vec![("FAILED", failure.code.clone())])
        }
    };
    (outcome, voucher, received(lab.simulator))
}

/// On the turned-round answers a Purchase from an unregistered supplier is
/// refused at the classification, under the Purchase's own code, after the
/// company's registration is read and before anything is posted.
#[tokio::test]
async fn an_unregistered_supplier_is_refused_on_the_pilot_answers_turned_round() {
    let (seen, voucher, _) = admit_purchase(
        utf16(super::lab_invoice_listing()),
        pilot_purchase("BRIDGE Walk-in"),
    )
    .await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_unregistered",
            "BRIDGE Walk-in".to_string()
        )])
    );
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// A Regular supplier of the company's state is admitted and its observation
/// filled from the answers; one holding the company's own GSTIN is refused
/// once the registration is read, under the Purchase's own code (the pair the
/// Sales admission measures, `lab_invoice_listing_with_walk_in_gstin`). The
/// admitted Purchase renders with the supplier's bill as its reference.
#[tokio::test]
async fn a_supplier_holding_the_companys_own_gstin_is_refused_and_another_registration_is_admitted()
{
    let walk_in = "BRIDGE Walk-in";
    let (seen, _, own_sent) = admit_purchase(
        super::lab_invoice_listing_with_walk_in_gstin("08ZZZZZ0000Z1ZQ"),
        pilot_purchase(walk_in),
    )
    .await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_gstin_is_company_own",
            walk_in.to_string()
        )])
    );
    let (seen, voucher, admitted_sent) = admit_purchase(
        super::lab_invoice_listing_with_walk_in_gstin("08ZZZZZ0000Z3ZO"),
        pilot_purchase(walk_in),
    )
    .await;
    assert_eq!(seen, Ok(()));
    assert!(own_sent < admitted_sent, "{own_sent} {admitted_sent}");
    let observed = voucher.invoice.as_ref().unwrap().observed.as_ref().unwrap();
    assert_eq!(observed.party_gstin.as_deref(), Some("08ZZZZZ0000Z3ZO"));
    assert_eq!(observed.party_registration_type, "Regular");
    assert_eq!(observed.company_state, "Rajasthan");
    assert_eq!(
        observed.sales_ledgers,
        ["BRIDGE Svc 998313 5%", "BRIDGE Svc 998314 5%"]
    );
    let xml = invoice::render_sales_invoice_xml(
        &voucher,
        sentinel_uuid(0x1a),
        "20260801",
        "",
        crate::agent::agent_import::VoucherAction::Create,
    )
    .expect("an admitted Purchase renders");
    for element in [
        "<REFERENCEDATE>20260730</REFERENCEDATE><REFERENCE>SB/77</REFERENCE>",
        "<PARTYGSTIN>08ZZZZZ0000Z3ZO</PARTYGSTIN>",
        "<LEDGERNAME>BRIDGE Walk-in</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>1051.00</AMOUNT>",
    ] {
        assert!(xml.contains(element), "{element}: {xml}");
    }
}

/// The listing with the supplier registered Regular in the company's state.
fn regular_supplier_listing() -> String {
    super::lab_invoice_listing_with_walk_in_gstin("08ZZZZZ0000Z3ZO")
}

/// A number the turned-round August answer holds as a Purchase's
/// (`BP/26-27/0001`, its class compute answered as the Purchase class's) is
/// refused under the Purchase's own code at that answer, and no later month
/// is read.
#[tokio::test]
async fn a_purchase_number_the_purchase_months_hold_is_refused_at_that_month() {
    let mut voucher = pilot_purchase("BRIDGE Walk-in");
    voucher.voucher_number = Some("BP/26-27/0001".to_string());
    let (seen, voucher, sent) = admit_purchase(regular_supplier_listing(), voucher).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_number_already_used",
            "BP/26-27/0001".to_string()
        )])
    );
    assert_eq!(sent, ADMISSION_ORDER.find("e5s5se").unwrap() + 6);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// A verified Purchase in the journal is the Purchase's number control. The
/// turned-round August answer holds it (`BP/26-27/0001`), and the Purchase is
/// admitted. Served the empty month at August (SYNTHETIC pairing), the
/// answer does not show the control, and the build is refused under the
/// Purchase's own code naming the control's batch, before the company's tax
/// units are read.
#[tokio::test]
async fn a_purchase_control_the_purchase_months_do_not_show_refuses_naming_its_batch() {
    let controlled = |august: &[u8]| {
        let lab = pilot_lab_over_replacing(
            &purchase_order(),
            &purchase_answers(regular_supplier_listing(), august),
        );
        let mut first = pilot_purchase("BRIDGE Walk-in");
        first.voucher_number = Some("BP/26-27/0001".to_string());
        journal_a_sent_invoice(&lab, first, Then::Status("posted_verified"));
        lab
    };
    let (seen, _, _) = admit_purchase_on(
        controlled(super::lab_numbers_august_without_0010()),
        pilot_purchase("BRIDGE Walk-in"),
    )
    .await;
    assert_eq!(seen, Ok(()));
    let (seen, voucher, sent) = admit_purchase_on(
        controlled(super::lab_number_months()[0].3),
        pilot_purchase("BRIDGE Walk-in"),
    )
    .await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_number_control_missing",
            sentinel_batch_id(1)
        )])
    );
    assert_eq!(sent, bill_read_at(&purchase_order(), BILL_MONTHS[0]));
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// The admission of the pilot Purchase on the turned-round answers, with the
/// supplier-bill month at each index answered by its body.
async fn admit_purchase_with_months(
    months: &[(usize, char, String)],
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    usize,
    String,
) {
    let order = purchase_order_with(
        &months
            .iter()
            .map(|(index, letter, _)| (*index, *letter))
            .collect::<Vec<_>>(),
    );
    let mut answers = purchase_answers(
        regular_supplier_listing(),
        super::lab_numbers_august_without_0010(),
    );
    answers.extend(
        months
            .iter()
            .map(|(_, letter, body)| (*letter, body.clone())),
    );
    let lab = pilot_lab_over_replacing(&order, &answers);
    let (seen, voucher, sent) = admit_purchase_on(lab, pilot_purchase("BRIDGE Walk-in")).await;
    (seen, voucher, sent, order)
}

/// DERIVED: a Purchase of the pilot book in the shape of the lab's C0 row
/// (`supplier_bill_answers`), dated `date` in the month it is served for,
/// carrying the pilot Purchase's bill SB/77 of 30 July 2026, of `party` with
/// `gstin`, its supplier's leg the pilot Purchase's 1,051.00.
fn pilot_bill_row(date: &'static str, party: &'static str, gstin: &'static str) -> BillRow {
    BillRow {
        serial: 0x2a,
        date,
        reference_date: "20260730",
        gstin,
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
                bill: Some((date, "SB/77", "New Ref")),
            },
            Leg {
                ledger: "BRIDGE Svc 998313 5%",
                positive: true,
                amount: "-1051.00",
                bill: None,
            },
        ],
    }
}

/// A copy of the supplier's bill SB/77 booked in October, after the Purchase's
/// own August date, is found: the reads cover the bill's whole financial year.
/// It is refused as already booked, naming the voucher, at October's read, and
/// no later month and none of the reads after the months is sent. A copy under
/// another ledger holding the supplier's GSTIN is refused the same way; a copy
/// of another supplier (another ledger and GSTIN) does not stop the Purchase.
#[tokio::test]
async fn a_copy_of_the_bill_in_any_month_of_the_year_is_refused_at_that_month() {
    let october = |party, gstin| {
        vec![(
            6,
            'H',
            answer_of(
                &pilot_lab_guid(),
                &[pilot_bill_row("20261010", party, gstin)],
            ),
        )]
    };
    for party in ["BRIDGE Walk-in", "BRIDGE Walk-in Old"] {
        let (seen, voucher, sent, order) =
            admit_purchase_with_months(&october(party, "08ZZZZZ0000Z3ZO")).await;
        assert_eq!(
            seen,
            Err(vec![(
                "purchase_supplier_bill_already_booked",
                "Purchase No. P-9 dated 20261010".to_string()
            )]),
            "{party}"
        );
        assert_eq!(sent, order.find("eHsHse").unwrap() + 6, "{party}");
        assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    }
    // DERIVED: the same copy saved as optional, as the lab's K2 was.
    let optional = vec![(
        6,
        'H',
        answer_of(
            &pilot_lab_guid(),
            &[BillRow {
                optional: true,
                ..pilot_bill_row("20261010", "BRIDGE Walk-in", "08ZZZZZ0000Z3ZO")
            }],
        ),
    )];
    let (seen, voucher, sent, order) = admit_purchase_with_months(&optional).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bill_possibly_booked",
            "Purchase No. P-9 dated 20261010".to_string()
        )])
    );
    assert_eq!(sent, order.find("eHsHse").unwrap() + 6);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    let (seen, voucher, _, _) =
        admit_purchase_with_months(&october("BRIDGE Other Supplier", "08ZZZZZ0000Z4ZN")).await;
    assert_eq!(seen, Ok(()));
    assert!(voucher.invoice.as_ref().unwrap().observed.is_some());
}

/// An April answer that is a failed answer (Tally's line error) or is cut
/// short refuses the Purchase as not checked, naming the month, and nothing is
/// sent after April's read. A copy is never taken as absent from an answer
/// that cannot be read.
#[tokio::test]
async fn a_failed_or_truncated_month_refuses_as_not_checked_with_nothing_sent_after() {
    let whole = answer_of(
        &pilot_lab_guid(),
        &[pilot_bill_row(
            "20260410",
            "BRIDGE Other Supplier",
            "08ZZZZZ0000Z4ZN",
        )],
    );
    let failed = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA><LINEERROR>Could not find Report</LINEERROR></DATA></BODY></ENVELOPE>".to_string();
    let truncated = whole[..whole.len() / 2].to_string();
    for (case, body) in [("failed", failed), ("truncated", truncated)] {
        let (seen, voucher, sent, order) = admit_purchase_with_months(&[(0, 'F', body)]).await;
        let Err(refusals) = &seen else {
            panic!("{case}: admitted");
        };
        assert_eq!(refusals.len(), 1, "{case}: {seen:?}");
        assert_eq!(
            refusals[0].0, "purchase_supplier_bills_not_checked",
            "{case}: {seen:?}"
        );
        assert!(
            refusals[0].1.starts_with("20260401 to 20260430: "),
            "{case}: {seen:?}"
        );
        assert_eq!(sent, order.find("eFsFse").unwrap() + 6, "{case}");
        assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    }
}

/// A Purchase's plan carries its bill's twelve month reads, April to March, in
/// order, each the read the build sends; a Sales invoice's carries none. A
/// carried plan whose months are missing, one short or one swapped for
/// another read does not fit the Purchase: a wiring fault.
#[test]
fn a_purchases_plan_carries_its_years_months_and_a_plan_without_them_does_not_fit() {
    use crate::tally::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent;
    let never = ledger::NumberControl::NoneStanding;
    let purchase = pilot_purchase("BRIDGE Walk-in");
    let plan = plan_of_in(&purchase, &never, &purchase_catalogue());
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new(PILOT).unwrap();
    let mut first = TallyDate::parse("20260401".to_string()).unwrap();
    let mut wanted = Vec::new();
    for _ in 0..12 {
        let month = crate::agent::read_profiles::CalendarMonth::holding(&first).unwrap();
        wanted.push(crate::tally::approved_import::SupplierBillRead {
            first: month.first().clone(),
            last: month.last().clone(),
            request: crate::tally::agent_read_request::AgentReadRequest::parse(
                crate::agent::read_profiles::render_supplier_bill_vouchers(&company, &month),
            )
            .unwrap(),
            // `BRIDGE Walk-in` holds a hyphen: no supplier-ledger read can name it.
            supplier_ledger: Err("ledger_scope_name_character"),
        });
        first = month.last().next_day().unwrap();
    }
    assert_eq!(plan.supplier_bills, wanted);
    assert!(
        plan_of(&pilot_invoice("BRIDGE Walk-in", "BRIDGE Sales"), &never)
            .supplier_bills
            .is_empty()
    );
    assert_eq!(invoice::fit_plan(&plan, &plan), Ok(()));
    let mut none = plan.clone();
    none.supplier_bills.clear();
    let mut short = plan.clone();
    short.supplier_bills.pop();
    let mut swapped = plan.clone();
    swapped.supplier_bills[3] = plan.supplier_bills[4].clone();
    for (case, carried) in [("none", none), ("short", short), ("swapped", swapped)] {
        assert_eq!(
            invoice::fit_plan(&plan, &carried),
            Err(AdmissionInconsistent),
            "{case}"
        );
    }
}

/// August's number read returns the Purchases of August (the pilot's August
/// with BP/26-27/0010 left out, turned round). A supplier-bill answer for
/// August with no row, well formed and saying nothing is booked, does not hold
/// them: the Purchase is refused as not checked, naming August and the missing
/// control, and nothing is sent after August's read. The same answer for a
/// month whose number read holds no Purchase (April) passes the check.
#[tokio::test]
async fn an_empty_month_whose_number_read_holds_purchases_is_not_checked() {
    let empty = answer_of(&pilot_lab_guid(), &[]);
    let (seen, voucher, sent, order) = admit_purchase_with_months(&[(4, 'F', empty.clone())]).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bills_not_checked",
            "20260801 to 20260831: supplier_bills_control_missing".to_string()
        )])
    );
    assert_eq!(sent, bill_read_at(&order, 'F') + 6);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    let (seen, _, _, _) = admit_purchase_with_months(&[(0, 'F', empty)]).await;
    assert_eq!(seen, Ok(()));
}

/// The pilot lab answering the Purchase's admission as `purchase_answers`
/// does, except April's supplier-bill read, which gets `april`; with the
/// admission's order.
fn lab_with_april(april: ScenarioPlan) -> (Lab, String) {
    let order = purchase_order_with(&[(0, 'F')]);
    let answers = purchase_answers(
        regular_supplier_listing(),
        super::lab_numbers_august_without_0010(),
    );
    let lab = server_over(
        order
            .chars()
            .map(|letter| match letter {
                'F' => april.clone(),
                letter => match answers.iter().find(|(kind, _)| *kind == letter) {
                    Some((_, body)) => answer(body.clone()),
                    None => pilot_plan(letter),
                },
            })
            .collect(),
        &pilot_company_list(),
        &pilot_lab_guid(),
    );
    (lab, order)
}

/// A month whose answer is over the transport's response cap fails the read in
/// transport, which refuses the Purchase as not checked, naming the month and
/// the limit, never as a read failure that may be retried: the month is too
/// large to check. Nothing is sent after that read.
#[tokio::test]
async fn a_month_over_the_response_cap_refuses_as_not_checked_naming_it() {
    let (lab, order) = lab_with_april(ScenarioPlan::new(Fixture::Oversized {
        minimum_bytes: bridge_tally_transport::XML_RESPONSE_MAX_BYTES + 1024,
    }));
    let (seen, voucher, sent) = admit_purchase_on(lab, pilot_purchase("BRIDGE Walk-in")).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bills_not_checked",
            "20260401 to 20260430: supplier_bills_month_too_large (response_size_limit_exceeded)"
                .to_string()
        )])
    );
    let at = bill_read_at(&order, 'F');
    assert!(sent > at && sent <= at + 6, "{sent} {at}");
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// A month whose answer does not come before the per-read deadline (here cut
/// to 2 s, April's answer alone held 6 s; every other answer is served at
/// once) refuses the Purchase as not checked, naming the month as too slow this
/// time, never as too large and never as a read failure. Nothing is sent after
/// that read.
#[tokio::test]
async fn a_month_past_the_read_deadline_refuses_as_not_checked_naming_it_too_slow() {
    let april = answer(answer_of(&pilot_lab_guid(), &[])).with_delivery(
        tally_protocol_simulator::Delivery::SlowHeaders(std::time::Duration::from_secs(6)),
    );
    let (mut lab, order) = lab_with_april(april);
    lab.server.runtime = crate::tally::runtime::TallyRuntime::with_transport_policy(
        bridge_tally_transport::TransportPolicy {
            request_timeout: std::time::Duration::from_secs(2),
            ..Default::default()
        },
    );
    let (seen, voucher, sent) = admit_purchase_on(lab, pilot_purchase("BRIDGE Walk-in")).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bills_not_checked",
            "20260401 to 20260430: supplier_bills_month_too_slow (request_deadline_exceeded)"
                .to_string()
        )])
    );
    let at = bill_read_at(&order, 'F');
    assert!(sent > at && sent <= at + 6, "{sent} {at}");
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// A bill dated in March is read from the April that opens its year to that
/// March; a bill dated 1 April from that April to the next March. The
/// Purchase is dated in the bill's own year, as the edge requires.
#[test]
fn the_months_read_are_the_financial_year_of_the_bill() {
    let never = ledger::NumberControl::NoneStanding;
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new(PILOT).unwrap();
    for (voucher_date, bill_date, first) in [
        ("20260315", "20260310", "20250401"),
        ("20260402", "20260401", "20260401"),
    ] {
        let mut purchase = pilot_purchase("BRIDGE Walk-in");
        purchase.date = TallyDate::parse(voucher_date.to_string()).unwrap();
        purchase.invoice.as_mut().unwrap().supplier_bill_date =
            Some(TallyDate::parse(bill_date.to_string()).unwrap());
        let plan = plan_of_in(&purchase, &never, &purchase_catalogue());
        let mut month_first = TallyDate::parse(first.to_string()).unwrap();
        let mut wanted = Vec::new();
        for _ in 0..12 {
            let month = crate::agent::read_profiles::CalendarMonth::holding(&month_first).unwrap();
            wanted.push(crate::tally::approved_import::SupplierBillRead {
                first: month.first().clone(),
                last: month.last().clone(),
                request: crate::tally::agent_read_request::AgentReadRequest::parse(
                    crate::agent::read_profiles::render_supplier_bill_vouchers(&company, &month),
                )
                .unwrap(),
                supplier_ledger: Err("ledger_scope_name_character"),
            });
            month_first = month.last().next_day().unwrap();
        }
        assert_eq!(plan.supplier_bills, wanted, "{bill_date}");
        // The last month read is the March that closes the year.
        assert_eq!(&month_first.as_str()[4..], "0401", "{bill_date}");
    }
}

/// June's number read answered with one voucher more than the window read
/// budget allows at the supplier-bill read's cost per voucher (`with_vouchers`,
/// DERIVED: one Purchase and the rest Journals, generated here). The Purchase
/// is refused as not checked at June, naming the month and the predicted count
/// and size. April's and May's supplier-bill reads are sent; June's is not, and
/// nothing after it.
#[tokio::test]
async fn a_month_its_number_read_predicts_over_the_budget_is_refused_before_its_read() {
    use crate::agent::agent_import::tests::supplier_bill_answers::with_vouchers;
    let budget = crate::agent::voucher_window::WINDOW_READ_BUDGET_BYTES
        / crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER;
    let over = usize::try_from(budget).unwrap() + 1;
    let order = purchase_order();
    let mut answers = purchase_answers(
        regular_supplier_listing(),
        super::lab_numbers_august_without_0010(),
    );
    let june = answers.iter_mut().find(|(kind, _)| *kind == '3').unwrap();
    june.1 = with_vouchers(
        &june.1,
        (&pilot_lab_guid(), "BRIDGEVCHISPURCHASE", "20260610"),
        over,
        1,
    );
    let lab = pilot_lab_over_replacing(&order, &answers);
    let (seen, voucher, sent) = admit_purchase_on(lab, pilot_purchase("BRIDGE Walk-in")).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bills_not_checked",
            format!(
                "20260601 to 20260630: supplier_bills_month_too_large (predicted: {over} vouchers, about 16 MiB; supplier's ledger not read alone: ledger_scope_name_character)"
            )
        )])
    );
    // Every request up to June's supplier-bill read, May's included, and none
    // from it on.
    assert_eq!(sent, bill_read_at(&order, 'f'));
    assert!(bill_read_at(&order, 'd') + 6 <= sent);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// The supplier's ledger renamed `BRIDGE Walkin` (DERIVED: the pilot's
/// `BRIDGE Walk-in` holds a hyphen, which no ledger-scoped read can name).
const WALKIN: &str = "BRIDGE Walkin";

/// The admission of the pilot Purchase on the turned-round answers with its
/// supplier renamed [`WALKIN`] in the catalogue and in every answer that names
/// it, June's number read grown one voucher over the window read budget
/// (`with_vouchers`, DERIVED: its first added voucher a Purchase, the rest
/// Journals), and June's supplier-bill read answered by `june`; with the
/// admission's order.
async fn admit_busy_june_by_ledger(
    june: ScenarioPlan,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    Vec<tally_protocol_simulator::ObservedRequest>,
    String,
) {
    use crate::agent::agent_import::tests::supplier_bill_answers::with_vouchers;
    let budget = crate::agent::voucher_window::WINDOW_READ_BUDGET_BYTES
        / crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER;
    let over = usize::try_from(budget).unwrap() + 1;
    let order = purchase_order_with(&[(2, 'F')]);
    let mut answers = purchase_answers(
        regular_supplier_listing(),
        super::lab_numbers_august_without_0010(),
    );
    for (_, body) in &mut answers {
        *body = body.replace("BRIDGE Walk-in", WALKIN);
    }
    let number = answers.iter_mut().find(|(kind, _)| *kind == '3').unwrap();
    number.1 = with_vouchers(
        &number.1,
        (&pilot_lab_guid(), "BRIDGEVCHISPURCHASE", "20260610"),
        over,
        1,
    );
    let lab = server_over(
        order
            .chars()
            .map(|letter| match letter {
                'F' => june.clone(),
                letter => match answers.iter().find(|(kind, _)| *kind == letter) {
                    Some((_, body)) => answer(body.clone()),
                    None => pilot_plan(letter),
                },
            })
            .collect(),
        &pilot_company_list(),
        &pilot_lab_guid(),
    );
    let catalogue = purchase_catalogue_text();
    let times = catalogue.matches("BRIDGE Walk-in").count();
    let catalogue = pilot_catalogue_of(&edited(catalogue, &[("BRIDGE Walk-in", WALKIN, times)]));
    let (seen, voucher, requests) =
        admit_purchase_in(lab, pilot_purchase(WALKIN), &catalogue).await;
    (seen, voucher, requests, order)
}

/// The text of a request `received` as sent, UTF-16LE or UTF-8.
fn request_text(request: &tally_protocol_simulator::ObservedRequest) -> String {
    if request.request_content_type_is_tally_xml_utf16 {
        let units = request
            .request_body
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        String::from_utf16(&units).unwrap()
    } else {
        String::from_utf8(request.request_body.clone()).unwrap()
    }
}

/// Each request of `order`'s paired read `letter`, as text.
fn read_texts(
    order: &str,
    requests: &[tally_protocol_simulator::ObservedRequest],
    letter: char,
) -> Vec<String> {
    order
        .chars()
        .zip(requests)
        .filter(|(sent, _)| *sent == letter)
        .map(|(_, request)| request_text(request))
        .collect()
}

/// DERIVED: June's answer to the supplier-ledger read, in the shape of the
/// lab's capture of that read (`ledger_answer_of`), holding the Purchase June's
/// grown number read adds (its GUID and class there), of [`WALKIN`], carrying
/// the bill `reference`.
fn june_ledger_answer(reference: &'static str) -> String {
    use crate::agent::agent_import::tests::supplier_bill_answers::ledger_answer_of;
    let date = "20260610";
    let row = BillRow {
        serial: 0x10000,
        date,
        reference_date: "20260605",
        gstin: "08ZZZZZ0000Z3ZO",
        kind: Kind::Purchase,
        party: WALKIN,
        number: "P-11",
        reference,
        optional: false,
        cancelled: false,
        legs: vec![
            Leg {
                ledger: WALKIN,
                positive: false,
                amount: "1051.00",
                bill: Some((date, reference, "New Ref")),
            },
            Leg {
                ledger: "BRIDGE Svc 998313 5%",
                positive: true,
                amount: "-1051.00",
                bill: None,
            },
        ],
    };
    ledger_answer_of(&pilot_lab_guid(), &[row])
}

/// June predicted over the budget, its supplier's name one a ledger-scoped read
/// can carry: June is read for that ledger alone, in the whole month read's
/// place: both requests of June's paired read name the supplier's ledger, and
/// April's and May's name none. A clean answer admits the Purchase, its
/// observation naming June as checked by the supplier's ledger only, and every
/// later month is read. The
/// same answer holding the bill SB/77 refuses it as possibly booked, never as
/// booked (that read carries no bill date), with nothing sent after June.
#[tokio::test]
async fn a_busy_month_is_read_for_the_suppliers_ledger_and_its_copy_refused() {
    let (seen, voucher, requests, order) =
        admit_busy_june_by_ledger(answer(june_ledger_answer("SB/12"))).await;
    assert_eq!(seen, Ok(()));
    assert_eq!(requests.len(), order.len());
    let observed = voucher.invoice.as_ref().unwrap().observed.as_ref().unwrap();
    assert_eq!(
        observed.supplier_ledger_months,
        vec!["20260601".to_string()]
    );
    // June's read is the ledger-scoped one, naming the supplier's ledger; April's
    // and May's are the whole month's, which name no ledger.
    let june = read_texts(&order, &requests, 'F');
    assert_eq!(june.len(), 2);
    for text in &june {
        assert!(text.contains("<TYPE>Vouchers : Ledger</TYPE>"), "{text}");
        assert!(
            text.contains(&format!("<CHILDOF>{WALKIN}</CHILDOF>")),
            "{text}"
        );
    }
    for letter in ['a', 'd'] {
        let whole = read_texts(&order, &requests, letter);
        assert_eq!(whole.len(), 2, "{letter}");
        for text in &whole {
            assert!(!text.contains("CHILDOF"), "{letter}: {text}");
        }
    }
    let (seen, voucher, requests, order) =
        admit_busy_june_by_ledger(answer(june_ledger_answer("SB/77"))).await;
    let sent = requests.len();
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bill_possibly_booked",
            "Purchase No. P-11 dated 20260610".to_string()
        )])
    );
    assert_eq!(sent, bill_read_at(&order, 'F') + 6);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}

/// June's supplier-ledger read itself over the response cap refuses the
/// Purchase as not checked, naming June and that read; a failed (Tally's line
/// error) or truncated answer to it is refused as not checked, never taken as
/// clean: the read itself fails as `agent_read_protocol_invalid` before any
/// row is judged. Nothing is sent after June's read.
#[tokio::test]
async fn a_busy_months_ledger_read_too_large_or_unreadable_refuses_as_not_checked() {
    let (seen, voucher, requests, order) =
        admit_busy_june_by_ledger(ScenarioPlan::new(Fixture::Oversized {
            minimum_bytes: bridge_tally_transport::XML_RESPONSE_MAX_BYTES + 1024,
        }))
        .await;
    let sent = requests.len();
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bills_not_checked",
            "20260601 to 20260630: supplier_bills_month_too_large (supplier's ledger read: \
             response_size_limit_exceeded)"
                .to_string()
        )])
    );
    let at = bill_read_at(&order, 'F');
    assert!(sent > at && sent <= at + 6, "{sent} {at}");
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    let whole = june_ledger_answer("SB/12");
    let failed = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA><LINEERROR>Could not find Report</LINEERROR></DATA></BODY></ENVELOPE>".to_string();
    let truncated = whole[..whole.len() / 2].to_string();
    for (case, body, code) in [
        ("failed", failed, "agent_read_protocol_invalid"),
        ("truncated", truncated, "agent_read_protocol_invalid"),
    ] {
        let (seen, voucher, requests, order) = admit_busy_june_by_ledger(answer(body)).await;
        assert_eq!(
            seen,
            Err(vec![(
                "purchase_supplier_bills_not_checked",
                format!("20260601 to 20260630: {code}")
            )]),
            "{case}"
        );
        assert_eq!(requests.len(), bill_read_at(&order, 'F') + 6, "{case}");
        assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
    }
}

/// What the supplier-ledger read cannot tell apart, pinned as it stands: an
/// answer that is well formed and holds no voucher (as a `CHILDOF` matching no
/// ledger might answer, not measured) is taken as a month with no copy, and
/// the Purchase is admitted with June named as read by the supplier's ledger
/// only, the note the approval and the result carry. The control there is
/// only that each row returned is in June's number read; nothing requires a
/// row. The name sent is the party ledger the build resolved by its exact name
/// in the live catalogue, so it names a ledger the book holds; whether Tally
/// reads it as that ledger is not measured.
#[tokio::test]
async fn an_empty_ledger_answer_is_taken_as_a_month_with_no_copy_and_noted() {
    use crate::agent::agent_import::tests::supplier_bill_answers::ledger_answer_of;
    let empty = ledger_answer_of(&pilot_lab_guid(), &[]);
    let (seen, voucher, requests, order) = admit_busy_june_by_ledger(answer(empty)).await;
    assert_eq!(seen, Ok(()));
    assert_eq!(requests.len(), order.len());
    let observed = voucher.invoice.as_ref().unwrap().observed.as_ref().unwrap();
    assert_eq!(
        observed.supplier_ledger_months,
        vec!["20260601".to_string()]
    );
}

/// An answer cut just after a whole voucher row, its collection and envelope
/// never closed, is refused as not checked, the read failing as
/// `agent_read_protocol_invalid`, never judged on the rows it holds. Nothing
/// is sent after June's read.
#[tokio::test]
async fn a_ledger_answer_cut_at_a_row_boundary_refuses_as_not_checked() {
    let whole = june_ledger_answer("SB/12");
    let end = whole.find("</VOUCHER>").unwrap() + "</VOUCHER>".len();
    assert!(whole[end..].contains("</COLLECTION>"));
    let cut = whole[..end].to_string();
    let (seen, voucher, requests, order) = admit_busy_june_by_ledger(answer(cut)).await;
    assert_eq!(
        seen,
        Err(vec![(
            "purchase_supplier_bills_not_checked",
            "20260601 to 20260630: agent_read_protocol_invalid".to_string()
        )])
    );
    assert_eq!(requests.len(), bill_read_at(&order, 'F') + 6);
    assert!(voucher.invoice.as_ref().unwrap().observed.is_none());
}
