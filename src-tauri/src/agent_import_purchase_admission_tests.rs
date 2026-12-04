//! A Purchase admitted on the pilot lab's answers turned round (#628).
//!
//! DERIVED, not Tally's bytes: no Purchase has been read or posted on the lab
//! book. Every answer here is the capture the Sales admission is served, with
//! counted edits that stand for the book set up for a purchase: the invoice's
//! party under Sundry Creditors and its two service ledgers under Purchase
//! Accounts (the listing, the paired listing, the rates read and the
//! catalogue), the voucher type `BRIDGE Sales` made a child of Purchase, and
//! the class compute of each month's number read answered as the Purchase
//! class's. Each edit asserts how many times its text occurs before it is made.
use super::*;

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
    pilot_catalogue_of(&text)
}

/// Every answer of the Purchase's admission that differs from the Sales
/// admission's, with `listing` as the compliance listing before its regroup.
fn purchase_answers(listing: String) -> Vec<(char, String)> {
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
    for month in "123456789xyz".chars() {
        let body = match month {
            '5' => utf16(super::lab_numbers_august_without_0010()),
            other => utf16(super::lab_number_months()[month_index(other)].3),
        };
        let times = body.matches("BRIDGEVCHISSALES").count();
        bodies.push((
            month,
            edited(body, &[("BRIDGEVCHISSALES", "BRIDGEVCHISPURCHASE", times)]),
        ));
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
    mut voucher: ImportVoucher,
) -> (
    Result<(), Vec<(&'static str, String)>>,
    ImportVoucher,
    usize,
) {
    let lab = pilot_lab_replacing_each(&purchase_answers(listing));
    let outcome = match lab
        .server
        .admit_sales_invoice(&lab.identity, &mut voucher, &purchase_catalogue())
        .await
    {
        Ok(_) => Ok(()),
        Err(invoice::InvoiceAdmission::Refused(refusals)) => Err(refusals
            .into_iter()
            .map(|refusal| {
                (
                    refusal.code,
                    match refusal.detail {
                        invoice::RefusalDetail::Ledger(name) => name,
                        invoice::RefusalDetail::Value(value) => value,
                        _ => String::new(),
                    },
                )
            })
            .collect()),
        Err(invoice::InvoiceAdmission::Failed(failure)) => {
            Err(vec![("FAILED", failure.code.clone())])
        }
    };
    (outcome, voucher, received(lab.simulator).len())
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
