use super::*;
use crate::agent::agent_import::tests::{pilot_lab_guid, sentinel_uuid};
use crate::agent::agent_import::ImportAmount;
use crate::agent::agent_import::VoucherAction;
use crate::agent::agent_import::VoucherType;
use serde_json::json;

/// The declared refusal code whose text is `text`, so a test can name the string a caller sees; a
/// text no enum declares fails here.
pub(super) fn declared(text: &str) -> FailureCode {
    fn of<C: Copy + Into<FailureCode>>(all: &[C]) -> impl Iterator<Item = FailureCode> + '_ {
        all.iter().map(|code| (*code).into())
    }
    of(InvoiceRefusalCode::ALL)
        .chain(of(PurchaseRefusalCode::ALL))
        .chain(of(InvoiceInputCode::ALL))
        .find(|code| code.as_str() == text)
        .unwrap_or_else(|| panic!("no refusal code reads {text}"))
}

/// The invoice refusal code that reads `text`; the test fails when none does.
fn refusal_code(text: &str) -> InvoiceRefusalCode {
    *InvoiceRefusalCode::ALL
        .iter()
        .find(|code| code.as_str() == text)
        .unwrap_or_else(|| panic!("no invoice refusal code reads {text}"))
}

const RAJ: &str = "Rajasthan";
/// The invoice date of the fixtures here, as the build normalizes it.
const AS_OF: &str = "20260310";
/// The date of the lab's August vouchers.
const AS_OF_AUG: &str = "20260802";
// Invented GSTINs that cannot be issued: the fourth letter of the PAN part
// names no kind of holder. The check digit of each was computed outside this
// code, by a few lines of Python following the published scheme (over the first
// 14 characters, each valued by its place in 0-9A-Z, the odd places weighted 1
// and the even places 2, add quotient and remainder of each product by 36; the
// digit is the character at (36 - sum mod 36) mod 36). The same script gives
// the digit of the published worked example.
const GSTIN_MH: &str = "27ZZZZZ0000Z1ZQ";
const GSTIN_RJ: &str = "08ZZZZZ0000Z1ZQ";

fn entry(ledger: &str, amount: &str, side: EntrySide) -> ImportEntry {
    ImportEntry {
        ledger: ledger.to_string(),
        amount: ImportAmount::parse(amount).unwrap(),
        side,
    }
}

fn detail() -> InvoiceDetail {
    InvoiceDetail {
        voucher_type_name: "Sales".to_string(),
        place_of_supply: RAJ.to_string(),
        round_off_ledger: None,
        e_invoice: None,
        original_invoice: None,
        supplier_bill_date: None,
        observed: None,
    }
}

/// An 18 percent invoice: 10,000.00 taxable, 900.00 and 900.00 tax.
fn voucher() -> ImportVoucher {
    ImportVoucher {
        bridge_txn_id: "t1".to_string(),
        date: bridge_tally_core::TallyDate::parse("20260310").expect("a YYYYMMDD date"),
        voucher_type: VoucherType::Sales,
        narration: Some("Invoice 278".to_string()),
        reference: None,
        voucher_number: Some("278".to_string()),
        invoice: Some(detail()),
        entries: vec![
            entry("Customer A", "11800.00", EntrySide::Dr),
            entry("Sales", "10000.00", EntrySide::Cr),
            entry("Output CGST", "900.00", EntrySide::Cr),
            entry("Output SGST", "900.00", EntrySide::Cr),
        ],
    }
}

fn facts_for(names: &[(&str, &[&str], DutyHead)]) -> BTreeMap<String, LedgerFacts> {
    names
        .iter()
        .map(|(name, groups, head)| {
            (
                name.to_string(),
                LedgerFacts {
                    reserved_groups: groups.iter().map(|g| g.to_string()).collect(),
                    group_names: groups.iter().map(|g| g.to_string()).collect(),
                    duty_head: *head,
                    gstin: GstinEvidence::NotReported,
                    registration_type: None,
                    bill_wise: None,
                    rates: None,
                },
            )
        })
        .collect()
}

/// A sales ledger's rate rows as the W7 listing returned them: one dated,
/// ledger-specified, taxable row, one all-states block, the three heads with
/// their rates and no cess.
fn sales_rates(cgst: &str, igst: &str) -> wire::LedgerRateRow {
    let head = |name: &str, rate: Option<&str>, valuation: &str| wire::HeadRate {
        head: name.to_string(),
        valuation: Some(valuation.to_string()),
        rate: rate.map(str::to_string),
    };
    wire::LedgerRateRow {
        gst_rows: vec![wire::GstRow {
            applicable_from: Some("20250401".to_string()),
            taxability: Some("Taxable".to_string()),
            source: Some("Specify Details Here".to_string()),
            shape: wire::RowShape::Plain,
            empty: false,
            states: vec![wire::StateRates {
                state: Some("Any".to_string()),
                heads: vec![
                    head("CGST", Some(cgst), "Based on Value"),
                    head("SGST/UTGST", Some(cgst), "Based on Value"),
                    head("IGST", Some(igst), "Based on Value"),
                    head("Cess", None, "Not Applicable"),
                    head("State Cess", None, "Based on Value"),
                ],
            }],
        }],
        rate_of_tax_calculation: Some("0".to_string()),
        rounding_method: None,
        rounding_limit: Some("0".to_string()),
        hsn: Ok(None),
        supply: wire::SupplyType::NotJudged,
    }
}

/// One ledger's row of the lab's rate listing, read as the build reads it.
fn lab_row(name: &str) -> wire::LedgerRateRow {
    lab_rates(&[name]).remove(name).unwrap()
}

/// The invoice's two tax ledgers as the lab's own pair at `half` percent a
/// head read: `BRIDGE CGST 2.5%` and its SGST for 2.5, the same at 9.
fn set_tax_rates(facts: &mut BTreeMap<String, LedgerFacts>, half: &str) {
    facts.get_mut("Output CGST").unwrap().rates = Some(lab_row(&format!("BRIDGE CGST {half}%")));
    facts.get_mut("Output SGST").unwrap().rates = Some(lab_row(&format!("BRIDGE SGST {half}%")));
}

fn good_facts() -> BTreeMap<String, LedgerFacts> {
    let mut facts = facts_for(&[
        (
            "Customer A",
            &["Sundry Debtors", "Current Assets"],
            DutyHead::NotTax,
        ),
        ("Sales", &["Sales Accounts"], DutyHead::NotTax),
        (
            "Output CGST",
            &["Duties & Taxes", "Current Liabilities"],
            DutyHead::Cgst,
        ),
        (
            "Output SGST",
            &["Duties & Taxes", "Current Liabilities"],
            DutyHead::State,
        ),
        ("Round Off", &["Indirect Expenses"], DutyHead::NotTax),
    ]);
    let party = facts.get_mut("Customer A").unwrap();
    party.gstin = GstinEvidence::InForce(GSTIN_RJ.to_string());
    party.registration_type = Some("Regular".to_string());
    party.bill_wise = Some(false);
    // The 18 percent of the fixture invoice: 9 and 9, IGST 18.
    facts.get_mut("Sales").unwrap().rates = Some(sales_rates("9", "18"));
    set_tax_rates(&mut facts, "9");
    // The round-off ledger's empty GST row, as the lab's read.
    facts.get_mut("Round Off").unwrap().rates =
        lab_rates(&["BRIDGE Round Off"]).remove("BRIDGE Round Off");
    facts
}

fn codes(result: Result<InvoiceRoles, Vec<InvoiceRefusal>>) -> Vec<&'static str> {
    result
        .unwrap_err()
        .into_iter()
        .map(|r| r.code.as_str())
        .collect()
}

#[test]
fn gstin_check_digit_is_the_published_scheme() {
    assert!(gstin_valid(GSTIN_MH));
    assert!(gstin_valid(GSTIN_RJ));
    assert!(!gstin_valid("27ZZZZZ0000Z1ZR"), "wrong check digit");
    assert!(!gstin_valid("27ZZZZZ0000Z1Z"), "too short");
    assert!(!gstin_valid("27zzzzz0000z1zq"), "lower case");
    assert!(!gstin_valid("27ZZZZZ0000Z0ZQ"), "entity digit 0");
    assert!(!gstin_valid("27ZZZZZ0000Z1XQ"), "14th character is Z");
    assert_eq!(gstin_state(GSTIN_MH), Some("Maharashtra"));
    assert_eq!(gstin_state(GSTIN_RJ), Some(RAJ));
}

/// Each format rule refuses a GSTIN by itself: one that breaks only that rule,
/// its check digit computed for its own first 14 characters (by the script
/// that gave the fixtures above), is refused, so no rule leans on the check
/// digit to refuse it.
#[test]
fn a_gstin_breaking_one_format_rule_is_refused_though_its_check_digit_is_right() {
    for (gstin, rule) in [
        ("Z7ZZZZZ0000Z1ZT", "the first character is a digit"),
        ("2ZZZZZZ0000Z1Z5", "the second character is a digit"),
        ("27ZZ1ZZ0000Z1ZO", "the third to seventh are letters"),
        ("27ZZZZZ00Z0Z1ZR", "the eighth to eleventh are digits"),
        ("27ZZZZZ000001ZP", "the twelfth is a letter"),
        ("27ZZZZZ0000Z0ZR", "the thirteenth is not 0"),
        ("27ZZZZZ0000Z1XU", "the fourteenth is Z"),
    ] {
        assert!(!gstin_valid(gstin), "{rule}: {gstin}");
    }
}

/// The party is the debit that is not the round off, wherever the caller put
/// it among the entries: a credit listed before it, or a round-off debit, is
/// not the party.
#[test]
fn the_party_is_the_debit_that_is_not_the_round_off_wherever_it_stands() {
    let party = |v: &ImportVoucher| party_entry(v).map(|entry| entry.ledger.clone());
    let mut credit_first = voucher();
    credit_first.entries.rotate_left(1);
    assert_eq!(credit_first.entries[0].ledger, "Sales");
    assert_eq!(party(&credit_first), Some("Customer A".to_string()));
    let mut round_off_first = voucher();
    round_off_first.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".to_string());
    round_off_first
        .entries
        .insert(0, entry("Round Off", "0.40", EntrySide::Dr));
    assert_eq!(party(&round_off_first), Some("Customer A".to_string()));
}

#[test]
fn structure_admits_the_plain_invoice_and_refuses_each_defect() {
    assert_eq!(validate_invoice_voucher(&voucher()), Ok(()));
    let mutated = |change: &dyn Fn(&mut ImportVoucher)| {
        let mut v = voucher();
        change(&mut v);
        validate_invoice_voucher(&v).unwrap_err()
    };
    assert_eq!(
        mutated(&|v| v.invoice = None),
        InvoiceInputCode::DetailRequired
    );
    // What Tally returned is refused on the way in, and required on a saved record.
    let mut supplied = voucher();
    supplied.invoice.as_mut().unwrap().observed = Some(observed());
    assert_eq!(
        validate_invoice_voucher(&supplied),
        Ok(()),
        "a saved record carries it"
    );
    assert_eq!(
        refuse_supplied_observed(&[supplied]),
        Err(InvoiceInputCode::ObservedNotInput)
    );
    assert_eq!(refuse_supplied_observed(&[voucher()]), Ok(()));
    assert_eq!(
        mutated(&|v| v.voucher_number = Some("A\"B".into())),
        InvoiceInputCode::NumberInvalid
    );
    assert_eq!(
        mutated(&|v| v.voucher_number = Some(" 278".into())),
        InvoiceInputCode::NumberInvalid
    );
    assert_eq!(
        validate_invoice_voucher(&{
            let mut v = voucher();
            v.voucher_number = Some("INV-26/27-0042".into());
            v
        }),
        Ok(())
    );
    // Outside GST rule 46(b): a space, a period, an underscore, over 16 characters.
    for bad in ["INV 0042", "INV.0042", "INV_0042", &"1".repeat(17)] {
        assert_eq!(
            mutated(&|v| v.voucher_number = Some(bad.into())),
            InvoiceInputCode::NumberInvalid,
            "{bad}"
        );
    }
    assert_eq!(
        mutated(&|v| v.voucher_number = None),
        InvoiceInputCode::NumberRequired
    );
    assert_eq!(
        mutated(&|v| v.reference = Some("r".into())),
        InvoiceInputCode::ReferenceNotForSales
    );
    assert_eq!(
        mutated(&|v| v.invoice.as_mut().unwrap().place_of_supply = "Rajastan".into()),
        InvoiceInputCode::PlaceOfSupplyUnknown
    );
    assert_eq!(
        mutated(&|v| v.invoice.as_mut().unwrap().voucher_type_name = " Sales".into()),
        InvoiceInputCode::VoucherTypeNameInvalid
    );
    assert_eq!(
        mutated(&|v| v.invoice.as_mut().unwrap().round_off_ledger = Some("Absent".into())),
        InvoiceInputCode::RoundOffLedgerInvalid
    );
    assert_eq!(
        mutated(&|v| v.entries.push(entry("Sales", "1.00", EntrySide::Dr))),
        InvoiceInputCode::LedgerRepeated
    );
    assert_eq!(
        mutated(&|v| v.entries.truncate(3)),
        InvoiceInputCode::EntryShapeInvalid
    );
    // A non-invoice voucher must not carry invoice detail.
    let mut journal = voucher();
    journal.voucher_type = VoucherType::Journal;
    assert_eq!(
        validate_invoice_voucher(&journal),
        Err(InvoiceInputCode::DetailOnNonInvoice)
    );
}

#[test]
fn roles_come_from_groups_and_duty_heads_never_from_names() {
    let roles = classify_sales_invoice(&voucher(), &good_facts(), RAJ, AS_OF).unwrap();
    assert_eq!(
        roles,
        InvoiceRoles {
            party: 0,
            sales: vec![1],
            cgst: 2,
            state_tax: 3,
            round_off: None
        }
    );
    // The same names, but the ledgers say otherwise: the head decides, not "Output SGST".
    let mut facts = good_facts();
    facts.get_mut("Output SGST").unwrap().duty_head = DutyHead::Cgst;
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        vec![
            "invoice_needs_exactly_one_cgst_ledger",
            "invoice_needs_exactly_one_state_tax_ledger"
        ]
    );
}

#[test]
fn each_master_defect_is_refused_with_its_own_code() {
    let check = |change: &dyn Fn(&mut BTreeMap<String, LedgerFacts>), expect: &str| {
        let mut facts = good_facts();
        change(&mut facts);
        let got = codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF));
        assert!(
            got.contains(&expect_static(expect)),
            "{expect}: got {got:?}"
        );
    };
    check(
        &|f| f.get_mut("Customer A").unwrap().bill_wise = None,
        "invoice_party_bill_wise_unknown",
    );
    check(
        &|f| f.get_mut("Customer A").unwrap().gstin = GstinEvidence::NoneInForce,
        "invoice_party_gstin_missing",
    );
    check(
        &|f| {
            f.get_mut("Customer A").unwrap().gstin =
                GstinEvidence::InForce("08ZZZZZ0000Z1ZR".into())
        },
        "invoice_party_gstin_invalid",
    );
    check(
        &|f| f.get_mut("Customer A").unwrap().gstin = GstinEvidence::InForce(GSTIN_MH.into()),
        "invoice_place_of_supply_not_party_state",
    );
    check(
        &|f| f.get_mut("Customer A").unwrap().registration_type = Some("Composition".into()),
        "invoice_party_not_regular",
    );
    check(
        &|f| f.get_mut("Customer A").unwrap().reserved_groups = vec![],
        "invoice_ledger_group_unresolved",
    );
    check(
        &|f| f.get_mut("Sales").unwrap().reserved_groups = vec!["Direct Incomes".into()],
        "invoice_ledger_role_unknown",
    );
    check(
        &|f| f.get_mut("Output CGST").unwrap().duty_head = DutyHead::Igst,
        "invoice_igst_not_supported",
    );
    check(
        &|f| f.get_mut("Output CGST").unwrap().duty_head = DutyHead::Cess,
        "invoice_cess_not_supported",
    );
    check(
        &|f| f.get_mut("Output CGST").unwrap().duty_head = DutyHead::NotTax,
        "invoice_tax_ledger_head_unknown",
    );
    check(
        &|f| {
            f.remove("Sales");
        },
        "invoice_ledger_not_observed",
    );
}

fn expect_static(code: &str) -> &'static str {
    // Test-only: the codes under test are string literals in the module.
    Box::leak(code.to_string().into_boxed_str())
}

/// Only a party that is not bill-wise admits. A bill-wise one is refused with
/// its own code, alone, before any write: the build does not read the
/// customer's bills, and Tally applies the invoice to one of the same name
/// (voucher-writes reference §9.16, "A bill of the same name").
#[test]
fn a_bill_wise_party_is_refused_and_one_that_is_not_is_admitted() {
    let mut facts = good_facts();
    facts.get_mut("Customer A").unwrap().bill_wise = Some(false);
    assert!(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF).is_ok());
    facts.get_mut("Customer A").unwrap().bill_wise = Some(true);
    assert_eq!(
        classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF),
        Err(vec![InvoiceRefusal {
            code: declared("invoice_party_bill_wise_not_supported"),
            detail: RefusalDetail::Ledger("Customer A".into()),
        }])
    );
    // Its next step names the way out that needs no read of the customer's bills.
    assert!(
        crate::agent::refusal_remediation("invoice_party_bill_wise_not_supported")
            .is_some_and(|step| step.contains("enter this invoice in Tally"))
    );
}

#[test]
fn arithmetic_must_close_and_each_head_must_be_the_per_line_tax() {
    let refused = |v: &ImportVoucher| codes(classify_sales_invoice(v, &good_facts(), RAJ, AS_OF));
    let mut v = voucher();
    v.entries[0].amount = ImportAmount::parse("11801.00").unwrap();
    assert_eq!(refused(&v), vec!["invoice_party_amount_does_not_close"]);
    // One head off by a rupee: that head is named, with the figure Tally expects.
    let mut v = voucher();
    v.entries[2].amount = ImportAmount::parse("1000.00").unwrap();
    let got = classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF).unwrap_err();
    assert_eq!(
        got,
        vec![refuse_value(
            declared("invoice_tax_head_not_expected"),
            "CGST 1000.00 expected 900.00"
        )]
    );
    // 9 percent a head of 10.00 is 0.90: 0.01 is no tolerance.
    let mut v = voucher();
    v.entries[0].amount = ImportAmount::parse("10.02").unwrap();
    v.entries[1].amount = ImportAmount::parse("10.00").unwrap();
    v.entries[2].amount = ImportAmount::parse("0.01").unwrap();
    v.entries[3].amount = ImportAmount::parse("0.01").unwrap();
    assert_eq!(
        refused(&v),
        vec!["invoice_tax_head_not_expected"; 2],
        "both heads"
    );
    // A paisa off, either way, either head: refused (the lab flagged 0.01).
    for (cgst, state) in [
        ("900.01", "900.00"),
        ("900.00", "899.99"),
        ("900.01", "900.01"),
    ] {
        let mut v = voucher();
        v.entries[2].amount = ImportAmount::parse(cgst).unwrap();
        v.entries[3].amount = ImportAmount::parse(state).unwrap();
        assert!(
            codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF))
                .contains(&"invoice_tax_head_not_expected"),
            "{cgst} / {state}"
        );
    }
    // 9 percent a head of 10,001.00 is 900.09, a whole paisa: both heads are the figure.
    let mut v = voucher();
    v.entries[1].amount = ImportAmount::parse("10001.00").unwrap();
    v.entries[2].amount = ImportAmount::parse("900.09").unwrap();
    v.entries[3].amount = ImportAmount::parse("900.09").unwrap();
    v.entries[0].amount = ImportAmount::parse("11801.18").unwrap();
    assert!(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF).is_ok());
    // The figure is worked out on the ledger's rate, not on the tax typed: the
    // ledger says 18 percent, so heads of a 5 percent invoice are refused.
    let mut v = voucher();
    v.entries[2].amount = ImportAmount::parse("250.00").unwrap();
    v.entries[3].amount = ImportAmount::parse("250.00").unwrap();
    v.entries[0].amount = ImportAmount::parse("10500.00").unwrap();
    assert_eq!(refused(&v), vec!["invoice_tax_head_not_expected"; 2]);
}

#[test]
fn a_line_whose_tax_is_not_a_whole_paisa_at_another_rate_than_two_and_a_half_percent_is_refused() {
    // 0.50 at 9 percent a head is 0.045, a tie; 100.10 is 9.009, no tie: the
    // lab measured the rounding of inexact figures at 2.5 percent only.
    for (line, party) in [("0.50", "0.80"), ("100.10", "100.40")] {
        let mut v = voucher();
        v.entries[0].amount = ImportAmount::parse(party).unwrap();
        v.entries[1].amount = ImportAmount::parse(line).unwrap();
        v.entries[2].amount = ImportAmount::parse("0.15").unwrap();
        v.entries[3].amount = ImportAmount::parse("0.15").unwrap();
        assert_eq!(
            codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF)),
            vec!["invoice_tax_rounding_unmeasured"],
            "{line}"
        );
    }
    // A line whose tax is whole is admitted at that rate.
    let mut v = voucher();
    v.entries[0].amount = ImportAmount::parse("118.00").unwrap();
    v.entries[1].amount = ImportAmount::parse("100.00").unwrap();
    v.entries[2].amount = ImportAmount::parse("9.00").unwrap();
    v.entries[3].amount = ImportAmount::parse("9.00").unwrap();
    assert!(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF).is_ok());
}

#[test]
fn a_round_off_is_taken_by_side_and_bounded_under_a_rupee() {
    // Customer owes 11,800.40: a credit round off of 0.40.
    let mut v = voucher();
    v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    v.entries[0].amount = ImportAmount::parse("11800.40").unwrap();
    v.entries.push(entry("Round Off", "0.40", EntrySide::Cr));
    assert_eq!(validate_invoice_voucher(&v), Ok(()));
    assert_eq!(
        classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF)
            .unwrap()
            .round_off,
        Some(4)
    );
    // Owes 11,799.60: a debit round off of 0.40.
    let mut v = voucher();
    v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    v.entries[0].amount = ImportAmount::parse("11799.60").unwrap();
    v.entries.push(entry("Round Off", "0.40", EntrySide::Dr));
    assert!(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF).is_ok());
    // Wrong direction does not close.
    let mut v = voucher();
    v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    v.entries[0].amount = ImportAmount::parse("11800.40").unwrap();
    v.entries.push(entry("Round Off", "0.40", EntrySide::Dr));
    assert_eq!(
        codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF)),
        vec!["invoice_party_amount_does_not_close"]
    );
    // A round off of a rupee or more is refused.
    let mut v = voucher();
    v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    v.entries[0].amount = ImportAmount::parse("11801.00").unwrap();
    v.entries.push(entry("Round Off", "1.00", EntrySide::Cr));
    assert_eq!(
        codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF)),
        vec!["invoice_round_off_too_large"]
    );
    // The round off ledger must sit under Indirect Expenses or Incomes.
    let mut facts = good_facts();
    facts.get_mut("Round Off").unwrap().reserved_groups = vec!["Current Assets".into()];
    let mut v = voucher();
    v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    v.entries[0].amount = ImportAmount::parse("11800.40").unwrap();
    v.entries.push(entry("Round Off", "0.40", EntrySide::Cr));
    assert!(codes(classify_sales_invoice(&v, &facts, RAJ, AS_OF))
        .contains(&"invoice_round_off_ledger_group"));
}

/// The lab's rate listing (10 Oct 2026, the `pilot-lab` fixtures), read as the
/// build reads it, for the ledgers named.
fn lab_rates(named: &[&str]) -> BTreeMap<String, wire::LedgerRateRow> {
    wire::parse_ledger_rates(
        &lab_rates_answer(),
        "6b43e498-430c-4d5c-bfef-d32e2ab93c85",
        named,
    )
    .unwrap()
}

/// The lab's rate listing as text.
fn lab_rates_answer() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// The round-off ledger's own GST row is read, and only the shape the lab's
/// round-off ledger carried is admitted: `BRIDGE Round Off`, whose
/// `GSTDETAILS.LIST` holds nothing, and it is the only row. A row that says anything
/// (Taxable, with a rate) might be counted by Tally in the tax, which was not
/// measured; a ledger the listing did not return is not known to carry none.
#[test]
fn a_round_off_ledger_is_admitted_only_with_the_empty_gst_row_the_lab_read() {
    let lab = lab_rates(&["BRIDGE Round Off", "BRIDGE Svc 998313 5%"]);
    let with = |rates: Option<wire::LedgerRateRow>| {
        let mut facts = good_facts();
        facts.get_mut("Round Off").unwrap().rates = rates;
        let mut v = voucher();
        v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
        v.entries[0].amount = ImportAmount::parse("11800.40").unwrap();
        v.entries.push(entry("Round Off", "0.40", EntrySide::Cr));
        classify_sales_invoice(&v, &facts, RAJ, AS_OF).map(|roles| roles.round_off)
    };
    let measured = lab["BRIDGE Round Off"].clone();
    assert_eq!(with(Some(measured.clone())), Ok(Some(4)));
    // No `GSTDETAILS.LIST` at all is a shape Tally was not seen to send: every
    // one of the lab listing's fourteen ledgers carried exactly one.
    let mut absent = measured.clone();
    absent.gst_rows.clear();
    assert_eq!(
        with(Some(absent)),
        Err(vec![refuse_ledger(
            declared("invoice_round_off_ledger_gst_row_absent"),
            "Round Off"
        )])
    );
    // Two rows, even both empty, are not the one row that was read.
    let mut two = measured;
    two.gst_rows.push(two.gst_rows[0].clone());
    assert_eq!(
        with(Some(two)),
        Err(vec![refuse_ledger(
            declared("invoice_round_off_ledger_gst_row"),
            "Round Off"
        )])
    );
    // A taxable row with a rate: the lab's own 5 percent services ledger's row.
    assert_eq!(
        with(Some(lab["BRIDGE Svc 998313 5%"].clone())),
        Err(vec![refuse_ledger(
            declared("invoice_round_off_ledger_gst_row"),
            "Round Off"
        )])
    );
    assert_eq!(
        with(None),
        Err(vec![refuse_ledger(
            declared("invoice_round_off_ledger_gst_unknown"),
            "Round Off"
        )])
    );
}

/// The round-off ledger as an invoice names it, with `rates` for its row of the
/// rate listing: the round-off line it is admitted on, or the refusals.
fn round_off_with(rates: wire::LedgerRateRow) -> Result<Option<usize>, Vec<InvoiceRefusal>> {
    let mut facts = good_facts();
    facts.get_mut("Round Off").unwrap().rates = Some(rates);
    let mut v = voucher();
    v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    v.entries[0].amount = ImportAmount::parse("11800.40").unwrap();
    v.entries.push(entry("Round Off", "0.40", EntrySide::Cr));
    classify_sales_invoice(&v, &facts, RAJ, AS_OF).map(|roles| roles.round_off)
}

/// A GST row that carries an attribute says something, even with no element
/// and no text: it is not the empty row the lab's round-off ledger read, in
/// either way an element can be written.
#[test]
fn a_round_off_ledgers_gst_row_with_an_attribute_is_not_the_empty_row_the_lab_read() {
    let answer = lab_rates_answer();
    let ledger = answer.find("<LEDGER NAME=\"BRIDGE Round Off\"").unwrap();
    let close = answer[ledger..].find("</LEDGER>").unwrap() + ledger;
    let row = "<GSTDETAILS.LIST>     </GSTDETAILS.LIST>";
    let at = answer[ledger..close].find(row).unwrap() + ledger;
    for attributed in [
        "<GSTDETAILS.LIST TYPE=\"String\">     </GSTDETAILS.LIST>",
        "<GSTDETAILS.LIST TYPE=\"String\"/>",
    ] {
        let mut edited = answer.clone();
        edited.replace_range(at..at + row.len(), attributed);
        let mut rates = wire::parse_ledger_rates(
            &edited,
            "6b43e498-430c-4d5c-bfef-d32e2ab93c85",
            &["BRIDGE Round Off"],
        )
        .unwrap();
        assert_eq!(
            round_off_with(rates.remove("BRIDGE Round Off").unwrap()),
            Err(vec![refuse_ledger(
                declared("invoice_round_off_ledger_gst_row"),
                "Round Off"
            )]),
            "{attributed}"
        );
    }
}

/// The round-off ledger's own rate and rounding fields are read, and only what
/// the lab's round-off ledger carried is admitted: `RATEOFTAXCALCULATION` 0,
/// `ROUNDINGLIMIT` 0 and no `ROUNDINGMETHOD` element (the `pilot-lab` rate
/// listing). An absent field, an empty one and a zero are different answers;
/// no other value of any of the three was measured on a round-off ledger.
#[test]
fn a_round_off_ledger_is_admitted_only_with_the_rate_and_rounding_fields_the_lab_read() {
    let measured = lab_rates(&["BRIDGE Round Off"])
        .remove("BRIDGE Round Off")
        .unwrap();
    assert_eq!(
        (
            measured.rate_of_tax_calculation.as_deref(),
            measured.rounding_limit.as_deref(),
            measured.rounding_method.as_deref()
        ),
        (Some("0"), Some("0"), None)
    );
    assert_eq!(round_off_with(measured.clone()), Ok(Some(4)));
    type Change = fn(&mut wire::LedgerRateRow);
    let changes: [(&str, Change); 9] = [
        ("rate 2.50", |r| {
            r.rate_of_tax_calculation = Some("2.50".into())
        }),
        ("rate 0.00", |r| {
            r.rate_of_tax_calculation = Some("0.00".into())
        }),
        ("rate empty", |r| {
            r.rate_of_tax_calculation = Some(String::new())
        }),
        ("rate absent", |r| r.rate_of_tax_calculation = None),
        ("limit 1", |r| r.rounding_limit = Some("1".into())),
        ("limit empty", |r| r.rounding_limit = Some(String::new())),
        ("limit absent", |r| r.rounding_limit = None),
        ("method empty", |r| r.rounding_method = Some(String::new())),
        ("method Not Applicable", |r| {
            r.rounding_method = Some("Not Applicable".into())
        }),
    ];
    for (label, change) in changes {
        let mut row = measured.clone();
        change(&mut row);
        assert_eq!(
            round_off_with(row),
            Err(vec![refuse_ledger(
                declared("invoice_round_off_ledger_tax_fields"),
                "Round Off"
            )]),
            "{label}"
        );
    }
}

fn observed() -> InvoiceObserved {
    InvoiceObserved {
        voucher_type_guid: "type-guid".to_string(),
        party_gstin: Some(GSTIN_RJ.to_string()),
        party_state: RAJ.to_string(),
        party_registration_type: "Regular".to_string(),
        party_bill_wise: true,
        company_state: RAJ.to_string(),
        sales_ledgers: vec!["Sales".to_string()],
        hsn_warnings: Vec::new(),
        supplier_ledger_months: Vec::new(),
    }
}

/// The e-invoice details row 2162-IRN9 imported and Tally stored as sent
/// (`lab/2162-irn-import-answers` at 9cb3ebd0).
fn irn9_e_invoice() -> EInvoiceDetails {
    serde_json::from_value(serde_json::json!({
        "irn": "c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0",
        "ack_no": "445566",
        "ack_date": "2025-04-03"
    }))
    .unwrap()
}

/// The bytes the renderer writes, pinned. The rehearsal of 7 Oct 2026 posted
/// two invoices the renderer wrote in this shape and Tally took both (section
/// 9.16). Their import files are not committed, so the bytes pinned here are
/// the renderer's own, with invented names.
#[test]
fn the_rendered_sales_invoice_is_pinned_byte_for_byte() {
    let mut v = voucher();
    v.invoice.as_mut().unwrap().observed = Some(observed());
    let id = sentinel_uuid(0x1a);
    let xml = render_sales_invoice_xml(
        &v,
        id,
        "20260310",
        "<NARRATION>Invoice 278</NARRATION>",
        VoucherAction::Create,
    )
    .unwrap();
    let expected = "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER REMOTEID=\"@ID@\" VCHTYPE=\"Sales\" ACTION=\"Create\" OBJVIEW=\"Invoice Voucher View\"><DATE>20260310</DATE><EFFECTIVEDATE>20260310</EFFECTIVEDATE><REFERENCEDATE>20260310</REFERENCEDATE><REFERENCE>278</REFERENCE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><VOUCHERNUMBER>278</VOUCHERNUMBER><PARTYLEDGERNAME>Customer A</PARTYLEDGERNAME><PARTYNAME>Customer A</PARTYNAME><BASICBASEPARTYNAME>Customer A</BASICBASEPARTYNAME><PARTYMAILINGNAME>Customer A</PARTYMAILINGNAME><BASICBUYERNAME>Customer A</BASICBUYERNAME><CONSIGNEEMAILINGNAME>Customer A</CONSIGNEEMAILINGNAME><PARTYGSTIN>@GSTIN@</PARTYGSTIN><STATENAME>Rajasthan</STATENAME><CONSIGNEESTATENAME>Rajasthan</CONSIGNEESTATENAME><PLACEOFSUPPLY>Rajasthan</PLACEOFSUPPLY><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE><VATDEALERTYPE>Regular</VATDEALERTYPE><COUNTRYOFRESIDENCE>India</COUNTRYOFRESIDENCE><CONSIGNEECOUNTRYNAME>India</CONSIGNEECOUNTRYNAME><PERSISTEDVIEW>Invoice Voucher View</PERSISTEDVIEW><VCHENTRYMODE>Accounting Invoice</VCHENTRYMODE><ISINVOICE>Yes</ISINVOICE><NARRATION>Invoice 278</NARRATION><LEDGERENTRIES.LIST><LEDGERNAME>Customer A</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-11800.00</AMOUNT><BILLALLOCATIONS.LIST><NAME>278</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>-11800.00</AMOUNT></BILLALLOCATIONS.LIST></LEDGERENTRIES.LIST><LEDGERENTRIES.LIST><LEDGERNAME>Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>10000.00</AMOUNT></LEDGERENTRIES.LIST><LEDGERENTRIES.LIST><LEDGERNAME>Output CGST</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>900.00</AMOUNT></LEDGERENTRIES.LIST><LEDGERENTRIES.LIST><LEDGERNAME>Output SGST</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>900.00</AMOUNT></LEDGERENTRIES.LIST></VOUCHER></TALLYMESSAGE>";
    assert_eq!(
        xml,
        expected
            .replace("@GSTIN@", GSTIN_RJ)
            .replace("@ID@", &id.to_string())
    );
    assert!(
        !xml.contains("ALLLEDGERENTRIES"),
        "an invoice view silently drops ALLLEDGERENTRIES"
    );
    // An invoice with e-invoice details carries the three elements right after `ISINVOICE`, as
    // row 2162-IRN9 imported them and Tally stored them as sent; nothing else moves.
    let mut with_details = v.clone();
    with_details.invoice.as_mut().unwrap().e_invoice = Some(irn9_e_invoice());
    let detailed = render_sales_invoice_xml(
        &with_details,
        id,
        "20260310",
        "<NARRATION>Invoice 278</NARRATION>",
        VoucherAction::Create,
    )
    .unwrap();
    assert_eq!(
        detailed,
        xml.replace(
            "<ISINVOICE>Yes</ISINVOICE>",
            "<ISINVOICE>Yes</ISINVOICE><IRN>c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0</IRN><IRNACKNO>445566</IRNACKNO><IRNACKDATE>20250403</IRNACKDATE>"
        )
    );
    // A party that is not bill-wise gets no New Ref; and an unobserved voucher does not render.
    let mut not_bill_wise = v.clone();
    not_bill_wise
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .party_bill_wise = false;
    assert!(
        !render_sales_invoice_xml(&not_bill_wise, id, "20260310", "", VoucherAction::Create)
            .unwrap()
            .contains("BILLALLOCATIONS")
    );
    assert!(
        render_sales_invoice_xml(&voucher(), id, "20260310", "", VoucherAction::Create).is_none()
    );
}

/// Sign-rule site 2 (#1872). The invoice renderer writes the amount as the batch holds it, in
/// the leg and in the bill allocation: `0012.50` stays `0012.50`, `0.01` stays `0.01`, and the
/// longest amount stays 256 bytes. Nothing is parsed or normalised on the way.
#[test]
fn the_invoice_renderer_writes_each_edge_amount_as_written() {
    for amount in ["0.01", "0012.50"]
        .map(String::from)
        .into_iter()
        .chain([format!("{}.99", "9".repeat(253))])
    {
        let mut v = voucher();
        v.invoice.as_mut().unwrap().observed = Some(observed());
        v.entries[0].amount = ImportAmount::parse(&amount).unwrap();
        v.entries[1].amount = ImportAmount::parse(&amount).unwrap();
        let xml = render_sales_invoice_xml(
            &v,
            sentinel_uuid(0x1a),
            "20260310",
            "",
            VoucherAction::Create,
        )
        .unwrap();
        let party = format!(
            "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-{amount}</AMOUNT><BILLALLOCATIONS.LIST><NAME>278</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>-{amount}</AMOUNT>"
        );
        let sales = format!(
            "<LEDGERNAME>Sales</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>{amount}</AMOUNT></LEDGERENTRIES.LIST>"
        );
        assert_eq!(xml.matches(&party).count(), 1, "{amount}");
        assert_eq!(xml.matches(&sales).count(), 1, "{amount}");
    }
}

#[test]
fn names_with_markup_characters_are_escaped_in_the_rendered_xml() {
    let mut v = voucher();
    v.entries[0].ledger = "A & B \"Co\" <x>".to_string();
    v.invoice.as_mut().unwrap().observed = Some(observed());
    let id = sentinel_uuid(0x1a);
    let xml = render_sales_invoice_xml(&v, id, "20260310", "", VoucherAction::Create).unwrap();
    assert!(!xml.contains("A & B"));
    assert!(xml.contains("A &amp; B"));
    assert!(!xml.contains("<x>"));
    // A state name with an ampersand (three in the list) is escaped where it is
    // written, as the voucher's state and as the consignee's.
    let mut seen = observed();
    seen.party_state = "Jammu & Kashmir".to_string();
    let mut in_jk = v.clone();
    in_jk.invoice.as_mut().unwrap().observed = Some(seen);
    let xml = render_sales_invoice_xml(&in_jk, id, "20260310", "", VoucherAction::Create).unwrap();
    assert!(!xml.contains("Jammu & Kashmir"));
    assert!(xml.contains("<CONSIGNEESTATENAME>Jammu &amp; Kashmir</CONSIGNEESTATENAME>"));
    // The type's name is also written as an attribute: a quote in it stays inside.
    v.invoice.as_mut().unwrap().voucher_type_name = "Sales \"A\"".to_string();
    let xml = render_sales_invoice_xml(&v, id, "20260310", "", VoucherAction::Create).unwrap();
    assert!(
        xml.contains("VCHTYPE=\"Sales &quot;A&quot;\" ACTION="),
        "{xml}"
    );
}

#[test]
fn the_supply_must_be_made_in_the_company_state_and_an_unregistered_customer_is_admitted() {
    // The shape posted is CGST plus state tax: a supply made elsewhere is refused.
    assert_eq!(
        codes(classify_sales_invoice(
            &voucher(),
            &good_facts(),
            "Haryana",
            AS_OF
        )),
        vec!["invoice_place_of_supply_not_company_state"]
    );
    // An unregistered customer: an entry in force that names no GSTIN and
    // says the customer is unregistered.
    let mut facts = good_facts();
    let party = facts.get_mut("Customer A").unwrap();
    party.gstin = GstinEvidence::NoneInForce;
    party.registration_type = Some("Unregistered/Consumer".into());
    party.bill_wise = Some(false);
    assert!(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF).is_ok());
    // The same entry with no type says nothing: not read as unregistered.
    let type_not_reported = vec!["invoice_party_registration_type_not_reported"];
    facts.get_mut("Customer A").unwrap().registration_type = None;
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        type_not_reported
    );
    // No entry in force on the date (the history starts later): refused.
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::NoEntryInForce;
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        vec!["invoice_party_registration_not_in_force"]
    );
    // A GSTIN in the flat field only, or one in force whose entry names no
    // type: the kind of registration is not known, so not read as Regular.
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::FlatFieldOnly;
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        type_not_reported
    );
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::InForce(GSTIN_RJ.to_string());
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        type_not_reported
    );
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::NoneInForce;
    // Registered on the ledger but no number in force: refused, not guessed unregistered.
    facts.get_mut("Customer A").unwrap().registration_type = Some("Regular".into());
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        vec!["invoice_party_gstin_missing"]
    );
    // A GSTIN history Bridge cannot settle refuses.
    let mut facts = good_facts();
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::Unsettled;
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        vec!["invoice_party_gstin_unsettled"]
    );
    // Silence is not evidence of "unregistered": a ledger Tally told nothing
    // about registration for is refused, never posted as B2C.
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::NotReported;
    assert_eq!(
        codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF)),
        vec!["invoice_party_registration_not_reported"]
    );
}

#[test]
fn an_unregistered_customer_renders_without_a_gstin_in_the_shape_the_book_keys() {
    let mut v = voucher();
    let mut seen = observed();
    seen.party_gstin = None;
    seen.party_registration_type = "Unregistered/Consumer".to_string();
    seen.party_bill_wise = false;
    v.invoice.as_mut().unwrap().observed = Some(seen);
    let id = sentinel_uuid(0x1a);
    let xml = render_sales_invoice_xml(&v, id, "20260310", "", VoucherAction::Create).unwrap();
    assert!(!xml.contains("PARTYGSTIN"));
    assert!(xml.contains("<GSTREGISTRATIONTYPE>Unregistered/Consumer</GSTREGISTRATIONTYPE>"));
    // The buyer and consignee block as the keyed unregistered invoice read it:
    // the dealer type is Regular there too.
    assert!(xml.contains(
        "<STATENAME>Rajasthan</STATENAME><CONSIGNEESTATENAME>Rajasthan</CONSIGNEESTATENAME><PLACEOFSUPPLY>Rajasthan</PLACEOFSUPPLY><GSTREGISTRATIONTYPE>Unregistered/Consumer</GSTREGISTRATIONTYPE><VATDEALERTYPE>Regular</VATDEALERTYPE>"
    ));
    assert!(!xml.contains("BILLALLOCATIONS"));
}

/// The collection answer a posted invoice reads back as: the voucher the build
/// rendered, with its entries under the export's element name and the
/// attributes Tally adds, wrapped as a collection response. Built from the
/// renderer, so what is written and what is compared cannot drift apart. Its
/// four GSTR-1 status elements are the lab's, copied as Tally wrote them for an
/// invoice it lists as included (`included_status_elements`), and so are the
/// five HSN/SAC elements each sales line carries (`resolved_hsn_elements`). The
/// registration is `with_registration`'s.
fn readback_xml(v: &ImportVoucher) -> String {
    let id = sentinel_uuid(0x1a);
    let mut rendered = render_sales_invoice_xml(
        v,
        id,
        "20260310",
        "<NARRATION>Invoice 278</NARRATION>",
        VoucherAction::Create,
    )
    .unwrap();
    let sales = v
        .invoice
        .as_ref()
        .and_then(|detail| detail.observed.as_ref());
    for ledger in sales.iter().flat_map(|observed| &observed.sales_ledgers) {
        let name = format!("<LEDGERNAME>{}</LEDGERNAME>", xml_escape(ledger));
        assert_eq!(rendered.matches(&name).count(), 1, "{ledger}");
        rendered = rendered.replacen(&name, &format!("{name}{}", resolved_hsn_elements()), 1);
    }
    let voucher = rendered
        .replace("<TALLYMESSAGE xmlns:UDF=\"TallyUDF\">", "")
        .replace("</TALLYMESSAGE>", "")
        .replace("LEDGERENTRIES.LIST", "ALLLEDGERENTRIES.LIST")
        .replace("<DATE>", &format!("<ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><GUID>g-1</GUID><ALTERID> 77</ALTERID>{}<DATE>", included_status_elements()))
        // The export also gives every leg an empty allocation container.
        .replace("</ISDEEMEDPOSITIVE>", "</ISDEEMEDPOSITIVE><BILLALLOCATIONS.LIST></BILLALLOCATIONS.LIST>");
    with_registration(&format!("<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><DATA><COLLECTION>{voucher}</COLLECTION></DATA></ENVELOPE>"))
}

/// #2062: an invoice's cancel candidate is its native request with only its
/// `ACTION` changed.
#[test]
fn the_cancel_candidate_of_an_invoice_changes_only_its_action() {
    let mut v = observed_voucher();
    let cancel_of = |v: &ImportVoucher| {
        crate::agent::agent_import::cancel::tests::assert_cancel_changes_only_the_action(
            "Synthetic company",
            &[(v, sentinel_uuid(0x1a))],
        )
    };
    cancel_of(&v);
    // A quote in the type's name stays escaped inside the attribute.
    v.invoice.as_mut().unwrap().voucher_type_name = "Sales \"A\"".to_string();
    assert!(cancel_of(&v).contains("VCHTYPE=\"Sales &quot;A&quot;\" ACTION=\"Cancel\""));
}

/// #2062: an invoice with nothing observed renders as nothing natively, so its
/// cancel is refused rather than sent as a request with no voucher.
#[test]
fn an_invoice_with_nothing_observed_has_no_cancel_request() {
    use crate::agent::agent_import::cancel::{
        render_native_cancel_xml, CancelRenderRefusal, RemoteId,
    };
    let id = RemoteId::parse(&uuid::Uuid::new_v4().to_string()).unwrap();
    assert_eq!(
        render_native_cancel_xml(
            &crate::synthetic_company_name("Synthetic company"),
            &voucher(),
            id
        ),
        Err(CancelRenderRefusal::VoucherNotRenderable)
    );
}

fn observed_voucher() -> ImportVoucher {
    let mut v = voucher();
    v.invoice.as_mut().unwrap().observed = Some(observed());
    v
}

/// What the invoice read-back of a saved invoice with details returns when the e-invoice read
/// is answered by `e_invoice` (given the captured day, its IRN changed): its differences, and
/// for each request sent whether it named the three elements, beside where the script answers
/// the e-invoice read. The script is not required to be answered to its end: a read-back that
/// stops early sends fewer requests, and each test says how many it expects.
async fn read_back_with_e_invoice_answer(
    e_invoice: impl Fn(String) -> tally_protocol_simulator::ScenarioPlan,
) -> (Vec<String>, Vec<bool>, Vec<bool>) {
    use bridge_tally_transport::TallyEndpointConfig;
    use tally_protocol_simulator::{
        Fixture, ResponseFraming, ScenarioPlan, SequenceSimulator, WireEncoding,
    };

    let company_list = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-company-extent.utf16le.xml"
    ));
    let guid = pilot_lab_guid();
    let e_invoice_answer = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-readback/einvoice-day-read.utf16le.xml"
    ))
    .replace("eb2f5190-292e-4ed8-bfd3-eace839fe699", &guid)
    .replace(
        &format!("<GUID>{guid}-00000001</GUID>"),
        &format!("<GUID>{guid}-0000000b</GUID>"),
    )
    .replace(
        "<IRN TYPE=\"String\">a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8</IRN>",
        "<IRN TYPE=\"String\">c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0</IRN>",
    );
    let answer = |body: String| {
        ScenarioPlan::new(Fixture::SyntheticXml(body))
            .with_encoding(WireEncoding::Utf16LeNoBom)
            .with_framing(ResponseFraming::ContentLength)
    };
    let order = concat!(
        "eMsMseeRsRse",
        "e1s1see2s2see3s3see4s4seeUsUsee6s6see7s7see8s8se",
        "e9s9seexsxseeysyseezszse",
        "eDsDse"
    );
    let months = crate::agent::agent_import::tests::lab_number_months();
    let mut plans = order
        .chars()
        .map(|kind| match kind {
            'e' => answer(company_list.clone()),
            's' => ScenarioPlan::new(Fixture::ProductStatus(
                tally_protocol_simulator::ProductStatus::TallyPrime,
            ))
            .with_framing(ResponseFraming::ContentLength),
            'M' => answer(utf16le(include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-marks-after-post.utf16le.xml"
            ))),
            // Captured before the read-back fetched the registration, which `with_registration` adds.
            'R' => answer(with_registration(&utf16le(include_bytes!(
                "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-no.utf16le.xml"
            )))),
            'D' => e_invoice(e_invoice_answer.clone()),
            month => {
                let index = if month == 'U' {
                    4
                } else {
                    "123456789xyz".find(month).expect("a month letter")
                };
                answer(utf16le(months[index].3))
            }
        })
        .collect::<Vec<_>>();
    plans.push(answer(company_list.clone()));
    let simulator = SequenceSimulator::spawn(plans).expect("the scripted read-back starts");
    let directory = tempfile::tempdir().expect("a temporary data directory");
    let server = super::super::super::Server::new(super::super::super::Settings {
        endpoint: TallyEndpointConfig {
            host: "127.0.0.1".into(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().into(),
        max_rows: 10,
        max_bytes: 200_000,
        redaction: super::super::super::Redaction::None,
        import_enabled: true,
        posting: crate::agent::Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let companies = bridge_tally_protocol::parse_companies_from_collection(&company_list)
        .expect("the captured company list parses");
    let company = companies
        .iter()
        .find(|row| row.guid.as_deref() == Some(guid.as_str()))
        .expect("the pilot company")
        .clone();
    let identity = crate::tally::VerifiedCompanyIdentity::from_observed_companies(
        company.name.clone(),
        crate::tally::test_company_guid(&guid),
        company.company_number.clone().unwrap(),
        company.books_from.clone().unwrap(),
        &companies,
    )
    .expect("the captured company identity verifies");
    let saved: ImportVoucher = serde_json::from_value(json!({
        "bridge_txn_id":"t1", "date":"20260801", "voucher_type":"Sales", "voucher_number":"BP/26-27/0010",
        "invoice":{
            "voucher_type_name":"BRIDGE Sales", "place_of_supply":"Rajasthan", "round_off_ledger":"BRIDGE Round Off",
            "observed":{
                "voucher_type_guid":format!("{guid}-000000ce"), "party_state":"Rajasthan",
                "party_registration_type":"Unregistered/Consumer", "party_bill_wise":false,
                "company_state":"Rajasthan", "sales_ledgers":["BRIDGE Svc 998313 5%","BRIDGE Svc 998314 5%"]
            },
            "e_invoice":{
                "irn":"a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8",
                "ack_no":"112233", "ack_date":"2025-04-03"
            }
        },
        "entries":[
            {"ledger":"BRIDGE Walk-in","amount":"1051.00","side":"Dr"},
            {"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Cr"},
            {"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Cr"},
            {"ledger":"BRIDGE CGST 2.5%","amount":"25.02","side":"Cr"},
            {"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Cr"},
            {"ledger":"BRIDGE Round Off","amount":"0.16","side":"Cr"}
        ]
    }))
    .expect("the saved invoice parses");

    let (differences, ..) = server
        .read_back_sales_invoice(&identity, &company, &saved)
        .await
        .expect("a read-back after a post is never an error");

    simulator.cancel();
    let requests = simulator
        .finish()
        .expect("the scripted read-back finishes")
        .into_iter()
        .filter(|request| !request.method.is_empty())
        .collect::<Vec<_>>();
    let names_the_details = requests
        .iter()
        .map(|request| {
            let body = utf16le(&request.request_body);
            body.contains(",IRN,IRNACKNO,IRNACKDATE</FETCH>")
                && body.contains("<SVFROMDATE TYPE=\"Date\">20260801</SVFROMDATE>")
                && body.contains("<SVTODATE TYPE=\"Date\">20260801</SVTODATE>")
        })
        .collect::<Vec<_>>();
    let scripted = order.chars().map(|kind| kind == 'D').collect::<Vec<_>>();
    (differences, names_the_details, scripted)
}

/// A captured answer, as the scripted read-backs frame it.
fn scripted(body: String) -> tally_protocol_simulator::ScenarioPlan {
    tally_protocol_simulator::ScenarioPlan::new(tally_protocol_simulator::Fixture::SyntheticXml(
        body,
    ))
    .with_encoding(tally_protocol_simulator::WireEncoding::Utf16LeNoBom)
    .with_framing(tally_protocol_simulator::ResponseFraming::ContentLength)
}

/// The invoice read-back sends the e-invoice read for a saved invoice with details, and an IRN
/// that answer changes is a difference returned by the read-back itself.
#[tokio::test]
async fn an_irn_difference_from_the_extra_read_is_returned_by_the_invoice_read_back() {
    let (differences, names_the_details, scripted_read) =
        read_back_with_e_invoice_answer(scripted).await;
    assert_eq!(differences, ["IRN"]);
    // The e-invoice read is sent where the script answers it, over the invoice's one date, and
    // no other request of the read-back names the three elements.
    assert_eq!(names_the_details, scripted_read);
}

/// An e-invoice read that fails, here Tally answering HTTP 500, is the difference
/// `e_invoice_readback_failed`, never a pass or an empty match (AGENTS.md P5).
#[tokio::test]
async fn a_failed_e_invoice_read_is_a_difference() {
    let (differences, names_the_details, scripted_read) =
        read_back_with_e_invoice_answer(|body| scripted(body).with_http_status(500)).await;
    assert_eq!(differences, ["e_invoice_readback_failed"]);
    // The read-back stops at the failed answer: the script up to and including the first
    // e-invoice read is sent, and nothing after it.
    let first = scripted_read
        .iter()
        .position(|&read| read)
        .expect("the script answers an e-invoice read");
    assert_eq!(names_the_details, scripted_read[..=first]);
}

/// An e-invoice read answered for another company does not parse for this one: it is the
/// difference `e_invoice_readback_unreadable`, never `e_invoice_not_found` or a pass.
#[tokio::test]
async fn an_e_invoice_answer_that_does_not_parse_is_a_difference() {
    let guid = pilot_lab_guid();
    let other = "00000000-0000-0000-0000-000000000000";
    let (differences, names_the_details, scripted_read) = read_back_with_e_invoice_answer(|body| {
        assert!(body.contains(&guid), "the answer names the company");
        scripted(body.replace(&guid, other))
    })
    .await;
    assert_eq!(differences, ["e_invoice_readback_unreadable"]);
    assert_eq!(names_the_details, scripted_read);
}

fn differences(v: &ImportVoucher, xml: &str) -> Vec<String> {
    match wire::parse_invoice_readback(xml).unwrap() {
        wire::Readback::One(read) => invoice_readback_differences(v, &read, "20260310"),
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// #2464: the read-back reads the registration Tally filed the invoice under,
/// by its name and its GSTIN, from the structure of the lab's answer for
/// `BP/26-27/0010` (row 2464-GN, not committed since it holds a GSTIN): the
/// name carries `TYPE="String"`. Either field not back, or back empty, is
/// missing. A GSTIN that is not a valid GSTIN of the company's recorded state
/// differs. Either way the invoice is divergent, never verified.
#[test]
fn the_registration_tally_filed_the_invoice_under_is_read_back() {
    let v = observed_voucher();
    let xml = readback_xml(&v);
    assert_eq!(differences(&v, &xml), Vec::<String>::new());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    assert_eq!(
        (xml.matches(unit).count(), xml.matches(&gstin).count()),
        (1, 1)
    );
    // The name is read by its text, with the attribute or without it.
    let bare = xml.replace(
        unit,
        "<GSTREGISTRATION>Rajasthan Registration</GSTREGISTRATION>",
    );
    assert_eq!(differences(&v, &bare), Vec::<String>::new());
    for missing in [
        xml.replace(unit, ""),
        xml.replace(&gstin, ""),
        xml.replace(unit, "").replace(&gstin, ""),
        xml.replace(unit, "<GSTREGISTRATION TYPE=\"String\"></GSTREGISTRATION>"),
        xml.replace(unit, "<GSTREGISTRATION TYPE=\"String\"> </GSTREGISTRATION>"),
        xml.replace(&gstin, "<CMPGSTIN/>"),
        xml.replace(unit, "<GSTREGISTRATION TYPE=\"String\"></GSTREGISTRATION>")
            .replace(&gstin, "<CMPGSTIN/>"),
    ] {
        assert_eq!(
            differences(&v, &missing),
            vec!["invoice_registration_missing"]
        );
    }
    for other in [GSTIN_MH, "08ZZZZZ0000Z1ZR", "08ZZZZZ0000Z1Z"] {
        let differs = xml.replace(&gstin, &format!("<CMPGSTIN>{other}</CMPGSTIN>"));
        assert_eq!(
            differences(&v, &differs),
            vec!["invoice_registration_differs"],
            "{other}"
        );
    }
    // The declared limit: a second registration in the company's recorded state
    // is not told apart. A valid GSTIN of that state other than the company's
    // own, under another unit name, reads with no difference.
    let same_state = xml
        .replace(&gstin, "<CMPGSTIN>08ZZZZZ0000Z2ZP</CMPGSTIN>")
        .replace(
            unit,
            "<GSTREGISTRATION TYPE=\"String\">Second Unit</GSTREGISTRATION>",
        );
    assert_eq!(differences(&v, &same_state), Vec::<String>::new());
    // Only the company's recorded state is the measure: the same answer for an
    // invoice the build recorded under Maharashtra differs.
    let mut maharashtra = v.clone();
    maharashtra
        .invoice
        .as_mut()
        .and_then(|detail| detail.observed.as_mut())
        .unwrap()
        .company_state = "Maharashtra".to_string();
    assert!(differences(&maharashtra, &xml).contains(&"invoice_registration_differs".to_string()));
    // A repeated field fails the whole read, as any repeated field does.
    let twice = xml.replace(&gstin, &format!("{gstin}{gstin}"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_empty_gstin_before_a_repeated_gstin_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let twice = xml.replace(&gstin, &format!("<CMPGSTIN/>{gstin}"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_empty_gstin_after_a_repeated_gstin_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let twice = xml.replace(&gstin, &format!("{gstin}<CMPGSTIN/>"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_empty_registration_before_a_repeated_registration_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let twice = xml.replace(unit, &format!("<GSTREGISTRATION TYPE=\"String\"/>{unit}"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_empty_registration_after_a_repeated_registration_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let twice = xml.replace(unit, &format!("{unit}<GSTREGISTRATION TYPE=\"String\"/>"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_gstin_before_a_repeated_gstin_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let twice = xml.replace(
        &gstin,
        &format!("<CMPGSTIN TYPE=\"String\"></CMPGSTIN>{gstin}"),
    );
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_gstin_after_a_repeated_gstin_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let twice = xml.replace(
        &gstin,
        &format!("{gstin}<CMPGSTIN TYPE=\"String\"></CMPGSTIN>"),
    );
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_gstin_without_a_type_before_a_repeated_gstin_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let twice = xml.replace(&gstin, &format!("<CMPGSTIN></CMPGSTIN>{gstin}"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_gstin_without_a_type_after_a_repeated_gstin_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let twice = xml.replace(&gstin, &format!("{gstin}<CMPGSTIN></CMPGSTIN>"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_registration_before_a_repeated_registration_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let twice = xml.replace(
        unit,
        &format!("<GSTREGISTRATION TYPE=\"String\"></GSTREGISTRATION>{unit}"),
    );
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_registration_after_a_repeated_registration_fails_the_read() {
    let xml = readback_xml(&observed_voucher());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let twice = xml.replace(
        unit,
        &format!("{unit}<GSTREGISTRATION TYPE=\"String\"></GSTREGISTRATION>"),
    );
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_registration_without_a_type_before_a_repeated_registration_fails_the_read(
) {
    let xml = readback_xml(&observed_voucher());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let twice = xml.replace(unit, &format!("<GSTREGISTRATION></GSTREGISTRATION>{unit}"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn an_open_and_closed_empty_registration_without_a_type_after_a_repeated_registration_fails_the_read(
) {
    let xml = readback_xml(&observed_voucher());
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    let twice = xml.replace(unit, &format!("{unit}<GSTREGISTRATION></GSTREGISTRATION>"));
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

#[test]
fn two_open_and_closed_empty_fields_fail_the_read() {
    let xml = readback_xml(&observed_voucher());
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    let unit = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>";
    for (empty, populated) in [
        ("<CMPGSTIN></CMPGSTIN>", gstin),
        ("<GSTREGISTRATION></GSTREGISTRATION>", unit.to_string()),
    ] {
        let twice = xml.replace(&populated, &format!("{empty}{empty}"));
        assert_eq!(
            wire::parse_invoice_readback(&twice),
            Err(InvoiceReadCode::FieldRepeated)
        );
    }
}

#[test]
fn an_open_and_closed_empty_gstin_reads_as_missing() {
    let voucher = observed_voucher();
    let xml = readback_xml(&voucher);
    let gstin = format!("<CMPGSTIN>{GSTIN_RJ}</CMPGSTIN>");
    for empty in [
        "<CMPGSTIN TYPE=\"String\"></CMPGSTIN>",
        "<CMPGSTIN></CMPGSTIN>",
    ] {
        assert_eq!(
            differences(&voucher, &xml.replace(&gstin, empty)),
            vec!["invoice_registration_missing"]
        );
    }
}

#[test]
fn what_the_renderer_writes_reads_back_clean() {
    let v = observed_voucher();
    assert_eq!(differences(&v, &readback_xml(&v)), Vec::<String>::new());
    // Unregistered, not bill-wise: no GSTIN, no allocation.
    let mut u = observed_voucher();
    let seen = u.invoice.as_mut().unwrap().observed.as_mut().unwrap();
    seen.party_gstin = None;
    seen.party_registration_type = "Unregistered/Consumer".into();
    seen.party_bill_wise = false;
    assert_eq!(differences(&u, &readback_xml(&u)), Vec::<String>::new());
}

/// The fields the standard readback also sees are compared here as well: a
/// read-back whose number, date or optional flag differs names that field.
#[test]
fn the_number_the_date_and_the_optional_flag_are_compared_by_name() {
    let v = observed_voucher();
    let good = readback_xml(&v);
    let altered = |from: &str, to: &str| {
        assert!(good.contains(from), "fixture lacks {from}");
        differences(&v, &good.replace(from, to))
    };
    assert_eq!(
        altered(
            "<VOUCHERNUMBER>278</VOUCHERNUMBER>",
            "<VOUCHERNUMBER>279</VOUCHERNUMBER>"
        ),
        vec!["VOUCHERNUMBER"]
    );
    assert_eq!(
        altered("<DATE>20260310</DATE>", "<DATE>20260311</DATE>"),
        vec!["DATE"]
    );
    assert_eq!(
        altered(
            "<ISOPTIONAL>No</ISOPTIONAL>",
            "<ISOPTIONAL>Yes</ISOPTIONAL>"
        ),
        vec!["ISOPTIONAL"]
    );
}

#[test]
fn each_field_the_standard_readback_never_sees_is_compared_by_name() {
    let v = observed_voucher();
    let good = readback_xml(&v);
    let altered = |from: &str, to: &str| {
        assert!(good.contains(from), "fixture lacks {from}");
        differences(&v, &good.replace(from, to))
    };
    assert_eq!(
        altered(&format!("<PARTYGSTIN>{GSTIN_RJ}</PARTYGSTIN>"), ""),
        vec!["PARTYGSTIN"]
    );
    assert_eq!(
        altered(
            "<PLACEOFSUPPLY>Rajasthan</PLACEOFSUPPLY>",
            "<PLACEOFSUPPLY>Haryana</PLACEOFSUPPLY>"
        ),
        vec!["PLACEOFSUPPLY"]
    );
    assert_eq!(
        altered(
            "<STATENAME>Rajasthan</STATENAME>",
            "<STATENAME>Haryana</STATENAME>"
        ),
        vec!["STATENAME"]
    );
    assert_eq!(
        altered(
            "<GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE>",
            "<GSTREGISTRATIONTYPE>Unregistered/Consumer</GSTREGISTRATIONTYPE>"
        ),
        vec!["GSTREGISTRATIONTYPE"]
    );
    assert_eq!(
        altered("<REFERENCE>278</REFERENCE>", "<REFERENCE>279</REFERENCE>"),
        vec!["REFERENCE"]
    );
    assert_eq!(
        altered(
            "<REFERENCEDATE>20260310</REFERENCEDATE>",
            "<REFERENCEDATE>20260311</REFERENCEDATE>"
        ),
        vec!["REFERENCEDATE"]
    );
    assert_eq!(
        altered(
            "<VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>",
            "<VOUCHERTYPENAME>Sales Acc</VOUCHERTYPENAME>"
        ),
        vec!["VOUCHERTYPENAME"]
    );
    assert_eq!(
        altered("<ISINVOICE>Yes</ISINVOICE>", "<ISINVOICE>No</ISINVOICE>"),
        vec!["ISINVOICE"]
    );
    assert_eq!(
        altered(
            "<ISCANCELLED>No</ISCANCELLED>",
            "<ISCANCELLED>Yes</ISCANCELLED>"
        ),
        vec!["ISCANCELLED"]
    );
    assert_eq!(
        altered(
            "<PARTYLEDGERNAME>Customer A</PARTYLEDGERNAME>",
            "<PARTYLEDGERNAME>Customer B</PARTYLEDGERNAME>"
        ),
        vec!["PARTYLEDGERNAME"]
    );
    // A leg's amount.
    assert_eq!(altered("<AMOUNT>900.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Output SGST", "<AMOUNT>901.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Output SGST"), vec!["legs"]);
    // The New Ref: another name, none at all, a wrong amount.
    assert_eq!(
        altered("<NAME>278</NAME>", "<NAME>279</NAME>"),
        vec!["bill_allocation"]
    );
    assert_eq!(
        altered(
            "<BILLTYPE>New Ref</BILLTYPE>",
            "<BILLTYPE>On Account</BILLTYPE>"
        ),
        vec!["bill_allocation"]
    );
    let no_allocation = good.replace("<BILLALLOCATIONS.LIST><NAME>278</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>-11800.00</AMOUNT></BILLALLOCATIONS.LIST>", "");
    assert_eq!(differences(&v, &no_allocation), vec!["bill_allocation"]);
    // An allocation on a party that is not bill-wise is also a difference.
    let mut not_bill_wise = observed_voucher();
    not_bill_wise
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .party_bill_wise = false;
    assert_eq!(differences(&not_bill_wise, &good), vec!["bill_allocation"]);
}

#[test]
fn an_absent_repeated_or_unreadable_voucher_is_never_a_pass() {
    let v = observed_voucher();
    let good = readback_xml(&v);
    let empty = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><DATA><COLLECTION></COLLECTION></DATA></ENVELOPE>";
    assert_eq!(
        wire::parse_invoice_readback(empty),
        Ok(wire::Readback::Absent)
    );
    let none = |difference: &str| (vec![difference.to_string()], None, None, Vec::new(), None);
    assert_eq!(
        readback_outcome(wire::parse_invoice_readback(empty), &v, "20260310"),
        none("invoice_not_found")
    );
    // A success envelope with no collection in it is not an empty collection.
    let no_collection = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><DATA></DATA></ENVELOPE>";
    assert_eq!(
        wire::parse_invoice_readback(no_collection),
        Err(InvoiceReadCode::CollectionAbsent)
    );
    assert_eq!(
        readback_outcome(wire::parse_invoice_readback(no_collection), &v, "20260310"),
        none("invoice_readback_unreadable")
    );
    let twice = good.replace(
        "</COLLECTION>",
        &format!(
            "{}</COLLECTION>",
            good.split("<COLLECTION>")
                .nth(1)
                .unwrap()
                .split("</COLLECTION>")
                .next()
                .unwrap()
        ),
    );
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Ok(wire::Readback::Several)
    );
    assert_eq!(
        readback_outcome(wire::parse_invoice_readback(&twice), &v, "20260310"),
        none("invoice_number_not_unique")
    );
    // The one voucher: its differences (none), and its AlterID and GUID as read.
    let (differences_found, alter_id, guid, _, _) =
        readback_outcome(wire::parse_invoice_readback(&good), &v, "20260310");
    assert_eq!(differences_found, Vec::<String>::new());
    assert_eq!(
        (alter_id.as_deref(), guid.as_deref()),
        (Some("77"), Some("g-1"))
    );
    // A leg whose side did not come back makes the legs unreadable, not equal.
    let no_side = good.replace("<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>", "");
    assert!(differences(&v, &no_side).contains(&"legs_unreadable".to_string()));
    // The collection is read by the entry list's own name: a voucher that
    // came back with LEDGERENTRIES only has no legs, which is a difference.
    let renamed = good.replace("ALLLEDGERENTRIES.LIST", "LEDGERENTRIES.LIST");
    assert!(differences(&v, &renamed).contains(&"legs".to_string()));
}

/// The legs are compared whatever else differs, and legs that could not be
/// read are named as that alone, never also as legs that differ.
#[test]
fn legs_are_compared_beside_other_differences_and_unreadable_legs_are_named_alone() {
    let v = observed_voucher();
    let good = readback_xml(&v);
    let leg = "<AMOUNT>900.00</AMOUNT></ALLLEDGERENTRIES.LIST><ALLLEDGERENTRIES.LIST><LEDGERNAME>Output SGST";
    let date = "<DATE>20260310</DATE>";
    assert_eq!(
        (good.matches(leg).count(), good.matches(date).count()),
        (1, 1)
    );
    let both = good
        .replace(leg, &leg.replace("900.00", "901.00"))
        .replace(date, "<DATE>20260311</DATE>");
    assert_eq!(differences(&v, &both), vec!["DATE", "legs"]);
    let no_side = good.replace("<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>", "");
    assert_ne!(no_side, good);
    assert_eq!(differences(&v, &no_side), vec!["legs_unreadable"]);
}

#[test]
fn a_matched_invoice_whose_fields_differ_stops_being_posted_verified() {
    let mut result = json!({
        "vouchers":[{"bridge_txn_id":"t1","status":"posted_verified","alter_id":77}],
        "counts":{"posted_verified":1,"posted_divergent":0}
    });
    crate::agent::agent_import::verification::mark_invoice_readback(&mut result, "t1", &[], &[]);
    assert_eq!(
        result["vouchers"][0]["status"], "posted_verified",
        "no difference leaves it"
    );
    crate::agent::agent_import::verification::mark_invoice_readback(
        &mut result,
        "t2",
        &["PARTYGSTIN".into()],
        &[],
    );
    assert_eq!(
        result["vouchers"][0]["status"], "posted_verified",
        "another voucher's difference is not this one's"
    );
    crate::agent::agent_import::verification::mark_invoice_readback(
        &mut result,
        "t1",
        &["PARTYGSTIN".into()],
        &[],
    );
    assert_eq!(result["vouchers"][0]["status"], "posted_divergent");
    assert_eq!(
        result["vouchers"][0]["diffs"][0]["invoice_fields"][0],
        "PARTYGSTIN"
    );
    assert_eq!(result["counts"]["posted_verified"], 0);
    assert_eq!(result["counts"]["posted_divergent"], 1);
}

#[test]
fn a_new_ref_party_is_not_named_to_the_on_account_gate_and_every_other_leg_still_is() {
    use crate::agent::agent_import::bill_wise::named_ledgers;
    let payload = |bill_wise: bool| {
        let mut v = voucher();
        let mut seen = observed();
        seen.party_bill_wise = bill_wise;
        v.invoice.as_mut().unwrap().observed = Some(seen);
        crate::agent::agent_import::ImportPayload {
            company_guid: "g".into(),
            vouchers: vec![v],
            amends_batch_id: None,
        }
    };
    let bill_wise = payload(true);
    let named = named_ledgers(&bill_wise);
    assert!(
        !named.contains("Customer A"),
        "the New Ref party carries an allocation, not On Account"
    );
    assert!(
        named.contains("Sales") && named.contains("Output CGST") && named.contains("Output SGST")
    );
    // A party that is not bill-wise is named as every ledger is (the gate then finds it Off).
    assert!(named_ledgers(&payload(false)).contains("Customer A"));
    assert_eq!(new_ref_party(&bill_wise.vouchers[0]), Some("Customer A"));
    assert_eq!(new_ref_party(&payload(false).vouchers[0]), None);
    let mut journal = voucher();
    journal.voucher_type = VoucherType::Journal;
    journal.invoice = None;
    assert_eq!(new_ref_party(&journal), None, "no other voucher is exempt");
}

#[test]
fn the_approval_digest_binds_every_invoice_field_and_leaves_other_vouchers_alone() {
    use crate::agent::agent_import::bill_wise::batch_content_digest;
    let base = observed_voucher();
    let digest = |v: &ImportVoucher| batch_content_digest(std::slice::from_ref(v));
    type Change = Box<dyn Fn(&mut ImportVoucher)>;
    let mut changes: Vec<Change> = vec![
        Box::new(|v| v.invoice.as_mut().unwrap().voucher_type_name = "Sales Acc".into()),
        Box::new(|v| v.invoice.as_mut().unwrap().place_of_supply = "Haryana".into()),
        Box::new(|v| v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into())),
        Box::new(|v| v.invoice.as_mut().unwrap().observed = None),
        Box::new(|v| v.invoice.as_mut().unwrap().e_invoice = Some(irn9_e_invoice())),
    ];
    for (key, value) in [
        (
            "irn",
            "d3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0",
        ),
        ("ack_no", "445567"),
        ("ack_date", "2025-04-04"),
    ] {
        let with_details = {
            let mut v = base.clone();
            v.invoice.as_mut().unwrap().e_invoice = Some(irn9_e_invoice());
            v
        };
        let mut changed = with_details.clone();
        let mut details = serde_json::to_value(irn9_e_invoice()).unwrap();
        details[key] = serde_json::json!(value);
        changed.invoice.as_mut().unwrap().e_invoice =
            Some(serde_json::from_value(details).unwrap());
        assert_ne!(digest(&with_details), digest(&changed), "{key}");
    }
    for field in 0..8 {
        changes.push(Box::new(move |v| {
            let seen = v.invoice.as_mut().unwrap().observed.as_mut().unwrap();
            match field {
                0 => seen.voucher_type_guid = "other".into(),
                1 => seen.party_gstin = None,
                2 => seen.party_state = "Haryana".into(),
                3 => seen.party_registration_type = "Unregistered/Consumer".into(),
                4 => seen.party_bill_wise = false,
                5 => seen.sales_ledgers.clear(),
                6 => seen.sales_ledgers[0] = "Output CGST".into(),
                _ => seen.company_state = "Haryana".into(),
            }
        }));
    }
    for change in &changes {
        let mut changed = base.clone();
        change(&mut changed);
        assert_ne!(digest(&base), digest(&changed));
    }
    // Each part of an HSN/SAC warning the dialog speaks for is bound too.
    let warning = |code, ledger: &str, level: wire::HsnLevel, characters| wire::HsnWarning {
        code,
        ledger: ledger.into(),
        level,
        characters,
    };
    let listed = |warnings: Vec<wire::HsnWarning>| {
        let mut voucher = base.clone();
        let seen = voucher.invoice.as_mut().unwrap().observed.as_mut().unwrap();
        seen.hsn_warnings = warnings;
        digest(&voucher)
    };
    let warned = |code, level: wire::HsnLevel, characters| {
        listed(vec![warning(code, "Sales", level, characters)])
    };
    let not_six = wire::HsnWarningCode::NotSixDigits;
    let warned_digests = [
        digest(&base),
        warned(not_six, wire::HsnLevel::Ledger, 4),
        warned(wire::HsnWarningCode::SacForGoods, wire::HsnLevel::Ledger, 4),
        warned(not_six, wire::HsnLevel::Company, 4),
        warned(not_six, wire::HsnLevel::Group("Sales Sub".into()), 4),
        warned(not_six, wire::HsnLevel::Group("Sales Top".into()), 4),
        warned(not_six, wire::HsnLevel::Ledger, 8),
        listed(vec![warning(not_six, "Sales B", wire::HsnLevel::Ledger, 4)]),
        listed(vec![
            warning(not_six, "Sales", wire::HsnLevel::Ledger, 4),
            warning(not_six, "Sales B", wire::HsnLevel::Ledger, 4),
        ]),
    ];
    let distinct = warned_digests
        .iter()
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), warned_digests.len());
    // A voucher with no invoice detail still binds its voucher number. The golden
    // pin of how a plain voucher is encoded lives in agent_import_bill_wise_tests.rs
    // (the_party_digest_of_a_known_batch_is_pinned); this checks only the number.
    let mut plain = voucher();
    plain.voucher_type = VoucherType::Journal;
    plain.invoice = None;
    let first = digest(&plain);
    plain.voucher_number = Some("1".into());
    assert_ne!(
        first,
        digest(&plain),
        "the digest still binds the voucher number"
    );
}

/// HAND-AUTHORED, not a capture. The layout (tags, order, an empty allocation
/// container on every leg, TYPE attributes, leading spaces in numbers) follows
/// a hand-keyed invoice read back on the lab; the party GSTIN and the New Ref
/// allocation were on no invoice read when it was written, and were assumed. It checks the
/// comparison against a layout this module's renderer did not produce. The
/// pilot lab's captured read-back is compared in the test after it. Names
/// and numbers are synthetic.
#[test]
fn a_hand_authored_export_of_a_registered_bill_wise_invoice_reads_back_clean() {
    let status = included_status_elements();
    let hsn = resolved_hsn_elements();
    let remote_id = sentinel_uuid(0x2b);
    let xml = format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DESC><CMPINFO><COMPANY>0</COMPANY></CMPINFO></DESC><DATA><COLLECTION>\
<VOUCHER REMOTEID=\"{remote_id}\" VCHKEY=\"k\" VCHTYPE=\"Sales\" OBJVIEW=\"Invoice Voucher View\">\
<DATE TYPE=\"Date\">20260310</DATE><EFFECTIVEDATE TYPE=\"Date\">20260310</EFFECTIVEDATE><REFERENCEDATE TYPE=\"Date\">20260310</REFERENCEDATE>\
<GUID TYPE=\"String\">g-1</GUID><PARTYGSTIN TYPE=\"String\">{GSTIN_RJ}</PARTYGSTIN><STATENAME TYPE=\"String\">Rajasthan</STATENAME>\
<PLACEOFSUPPLY TYPE=\"String\">Rajasthan</PLACEOFSUPPLY><VOUCHERTYPENAME TYPE=\"String\">Sales</VOUCHERTYPENAME><PARTYLEDGERNAME TYPE=\"String\">Customer A</PARTYLEDGERNAME>\
<VOUCHERNUMBER TYPE=\"String\">278</VOUCHERNUMBER><REFERENCE TYPE=\"String\">278</REFERENCE><GSTREGISTRATIONTYPE TYPE=\"String\">Regular</GSTREGISTRATIONTYPE>\
<ISINVOICE>Yes</ISINVOICE><ISCANCELLED TYPE=\"Logical\">No</ISCANCELLED><ISOPTIONAL TYPE=\"Logical\">No</ISOPTIONAL><ALTERID TYPE=\"Number\"> 77</ALTERID>{status}\
<ALLLEDGERENTRIES.LIST><LEDGERNAME TYPE=\"String\">Customer A</LEDGERNAME><ISDEEMEDPOSITIVE TYPE=\"Logical\">Yes</ISDEEMEDPOSITIVE><AMOUNT TYPE=\"Amount\">-11800.00</AMOUNT>\
<BILLALLOCATIONS.LIST><NAME TYPE=\"String\">278</NAME><BILLTYPE TYPE=\"String\">New Ref</BILLTYPE><AMOUNT TYPE=\"Amount\">-11800.00</AMOUNT></BILLALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME TYPE=\"String\">Sales</LEDGERNAME>{hsn}<ISDEEMEDPOSITIVE TYPE=\"Logical\">No</ISDEEMEDPOSITIVE><AMOUNT TYPE=\"Amount\">10000.00</AMOUNT><BILLALLOCATIONS.LIST></BILLALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME TYPE=\"String\">Output CGST</LEDGERNAME><ISDEEMEDPOSITIVE TYPE=\"Logical\">No</ISDEEMEDPOSITIVE><AMOUNT TYPE=\"Amount\">900.00</AMOUNT><BILLALLOCATIONS.LIST></BILLALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME TYPE=\"String\">Output SGST</LEDGERNAME><ISDEEMEDPOSITIVE TYPE=\"Logical\">No</ISDEEMEDPOSITIVE><AMOUNT TYPE=\"Amount\">900.00</AMOUNT><BILLALLOCATIONS.LIST></BILLALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>\
</VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
    );
    let xml = with_registration(&xml);
    let v = observed_voucher();
    assert_eq!(differences(&v, &xml), Vec::<String>::new());
    // An allocation whose amount did not come back is a difference, not an absence.
    let no_amount = xml.replace(
        "<BILLTYPE TYPE=\"String\">New Ref</BILLTYPE><AMOUNT TYPE=\"Amount\">-11800.00</AMOUNT>",
        "<BILLTYPE TYPE=\"String\">New Ref</BILLTYPE>",
    );
    assert_eq!(differences(&v, &no_amount), vec!["bill_allocation"]);
    // A stray allocation name on a leg that should carry none shows too.
    let stray = xml.replace("<AMOUNT TYPE=\"Amount\">10000.00</AMOUNT><BILLALLOCATIONS.LIST></BILLALLOCATIONS.LIST>", "<AMOUNT TYPE=\"Amount\">10000.00</AMOUNT><BILLALLOCATIONS.LIST><NAME TYPE=\"String\">X</NAME></BILLALLOCATIONS.LIST>");
    assert_ne!(stray, xml);
    assert_eq!(differences(&v, &stray), vec!["bill_allocation"]);
}

/// The pilot lab's captured read-back of the invoice its book took (the
/// `pilot-lab` set; its PROVENANCE table is beside the fixtures), decoded and
/// compared with `expected` as a post compares them. Each was answered before
/// the request fetched the registration, so `with_registration` adds it.
fn pilot_differences(expected: &ImportVoucher, bytes: &[u8], date: &str) -> Vec<String> {
    let xml = with_registration(&utf16le(bytes));
    match wire::parse_invoice_readback(&xml).unwrap() {
        wire::Readback::One(read) => invoice_readback_differences(expected, &read, date),
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// The invoice the pilot lab's book took (`BRIDGE Sales`, to its walk-in
/// customer, unregistered and not bill-wise), numbered `number`, as the build
/// saved it with what it observed.
fn pilot_posted(number: &str) -> ImportVoucher {
    pilot_posted_to(number, "BRIDGE Walk-in", false)
}

/// The same invoice to `party`, bill-wise as `bill_wise` says.
fn pilot_posted_to(number: &str, party: &str, bill_wise: bool) -> ImportVoucher {
    serde_json::from_value(serde_json::json!({
        "bridge_txn_id":"t1", "date":"20260801", "voucher_type":"Sales", "voucher_number":number,
        "invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan","round_off_ledger":"BRIDGE Round Off",
            "observed":{
                "voucher_type_guid":format!("{}-000000ce", pilot_lab_guid()),
                "party_state":"Rajasthan", "party_registration_type":"Unregistered/Consumer",
                "party_bill_wise":bill_wise, "company_state":"Rajasthan",
                "sales_ledgers":["BRIDGE Svc 998313 5%","BRIDGE Svc 998314 5%"]
            }},
        "entries":[
            {"ledger":party,"amount":"1051.00","side":"Dr"},
            {"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Cr"},
            {"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Cr"},
            {"ledger":"BRIDGE CGST 2.5%","amount":"25.02","side":"Cr"},
            {"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Cr"},
            {"ledger":"BRIDGE Round Off","amount":"0.16","side":"Cr"}
        ]
    }))
    .unwrap()
}

/// The invoice the pilot lab's book took (9 Oct 2026), written as the build
/// saved it, against the derived read-back `R` (Tally's answer of 3 Nov 2026
/// to the request with the GSTR-1 status fields and each line's HSN/SAC): `R`'s
/// registration name and GSTIN are inserted by `with_registration` and are not
/// part of the capture; the comparison has no difference. The same answer
/// against the invoice under another number differs in the number and the
/// reference the number gives. The 9 Oct
/// answer, whose request asked for no status field, reads as the build wrote it
/// in everything else, and says so once: the GSTR-1 status not reported.
#[test]
fn the_pilot_labs_posted_invoice_reads_back_as_planned_on_its_captured_answer() {
    assert_eq!(
        pilot_differences(&pilot_posted("BP/26-27/0010"), STATUS_INCLUDED, "20260801"),
        Vec::<String>::new()
    );
    assert_eq!(
        pilot_differences(&pilot_posted("BP/26-27/0040"), STATUS_INCLUDED, "20260801"),
        vec!["VOUCHERNUMBER", "REFERENCE"]
    );
    assert_eq!(
        pilot_differences(&pilot_posted("BP/26-27/0010"), STATUS_NOT_ASKED, "20260801"),
        vec!["gst_status_not_reported"]
    );
}

/// Tally's own answer to the request the build sends, for `BP/26-27/0105`: the
/// invoice's `GSTREGISTRATION` named `Rajasthan Registration` and its `CMPGSTIN`
/// empty (row 2464-RB; the pilot-lab PROVENANCE table). No registration is added
/// to it: the pair is where and as Tally wrote it, after `VOUCHERTYPENAME`, the
/// empty GSTIN a start and end pair with `TYPE="String"`.
const REGISTRATION_EMPTY_GSTIN: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-registration-empty-gstin.utf16le.xml"
);

/// The empty `CMPGSTIN` of Tally's answer reads as a missing registration, with
/// the other two codes that invoice reads: its sales lines' HSN/SAC unresolved
/// and its GSTR-1 status uncertain at the time of the read (#2559).
#[test]
fn an_invoice_with_an_empty_gstin_as_tally_answered_it_reads_registration_missing() {
    let xml = utf16le(REGISTRATION_EMPTY_GSTIN);
    // The capture as Tally wrote it: one voucher, and its two fields with
    // their attributes. The parse below counts them by structure.
    assert_eq!(xml.matches("<VOUCHER ").count(), 1);
    assert_eq!(
        xml.matches("<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION>")
            .count(),
        1
    );
    assert_eq!(
        xml.matches("<CMPGSTIN TYPE=\"String\"></CMPGSTIN>").count(),
        1
    );
    let read = match wire::parse_invoice_readback(&xml).unwrap() {
        wire::Readback::One(read) => read,
        other => panic!("one voucher expected, got {other:?}"),
    };
    assert_eq!(read.fields["VOUCHERNUMBER"], "BP/26-27/0105");
    assert_eq!(read.fields["GSTREGISTRATION"], "Rajasthan Registration");
    // An empty field is left out of the read, so the GSTIN reads as absent.
    assert!(!read.fields.contains_key("CMPGSTIN"), "{:?}", read.fields);
    assert_eq!(read.legs.len(), 6, "the invoice's six legs");
    assert_eq!(
        invoice_readback_differences(&pilot_posted("BP/26-27/0105"), &read, "20260801"),
        vec![
            "invoice_registration_missing",
            "invoice_line_hsn_unresolved",
            "gst_status_uncertain"
        ]
    );
}

// ---- A bill-wise customer's invoice (3 Nov 2026, the pilot lab, #2162 item 3) ----
//
// Each invoice below was imported raw, as the build renders it for a bill-wise
// party (one New Ref named by its number), and read back by the request the code
// sends. The protocol reference's voucher-writes part records the rows (§9.16,
// the bullet "A bill of the same name").

/// `BP/26-27/0047` to `BRIDGE Walk-in BW`, which held no other bill: one New Ref
/// named by the number, for the party amount (`lab/2162-s3a-answers`).
const BILL_WISE_NEW: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-bill-wise-new.utf16le.xml"
);
/// `BP/26-27/0048` to `BRIDGE Walk-in BJ`, which already held an open bill of
/// that name from a Journal: Tally stored the New Ref as an Agst Ref against it
/// (`lab/2162-s3b-answers`, b1).
const BILL_WISE_JOURNAL_BILL: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-bill-wise-journal-bill.utf16le.xml"
);
/// `BP/26-27/0049` to `BRIDGE Walk-in BS`, whose bill of that name a Receipt had
/// settled: an Agst Ref of that name on the party leg (b2; that the settled bill
/// reopened is the lab's read of the customer's bills, §9.16).
const BILL_WISE_SETTLED_BILL: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-bill-wise-settled-bill.utf16le.xml"
);
/// `BP/26-27/0050` to `BRIDGE Walk-in BO`, whose opening bill had that name: an
/// Agst Ref against the opening bill (b3).
const BILL_WISE_OPENING_BILL: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-bill-wise-opening-bill.utf16le.xml"
);

/// A bill-wise customer's invoice reads back as built only when Tally stored
/// its New Ref. Where the customer already held a bill of that name, from a
/// Journal, a settled bill or an opening balance, Tally stored an Agst Ref
/// against that bill instead, and the read-back names it `bill_allocation`.
/// The difference is read after the post: by then, by the lab's read of the
/// customer's bills (§9.16), Tally has applied the invoice to the existing
/// bill, so it fails closed for the verdict, not for the books.
#[test]
fn a_bill_wise_invoice_reads_back_as_built_only_where_tally_stored_its_new_ref() {
    assert_eq!(
        pilot_differences(
            &pilot_posted_to("BP/26-27/0047", "BRIDGE Walk-in BW", true),
            BILL_WISE_NEW,
            "20260801"
        ),
        Vec::<String>::new()
    );
    for (bytes, number, party) in [
        (BILL_WISE_JOURNAL_BILL, "BP/26-27/0048", "BRIDGE Walk-in BJ"),
        (BILL_WISE_SETTLED_BILL, "BP/26-27/0049", "BRIDGE Walk-in BS"),
        (BILL_WISE_OPENING_BILL, "BP/26-27/0050", "BRIDGE Walk-in BO"),
    ] {
        assert_eq!(
            pilot_differences(&pilot_posted_to(number, party, true), bytes, "20260801"),
            vec!["bill_allocation"],
            "{number}"
        );
        let wire::Readback::One(read) = wire::parse_invoice_readback(&utf16le(bytes)).unwrap()
        else {
            panic!("one voucher expected: {number}");
        };
        let allocations = read
            .legs
            .iter()
            .map(|leg| (leg.ledger.as_str(), leg.allocations.clone()))
            .filter(|(_, allocations)| !allocations.is_empty())
            .collect::<Vec<_>>();
        let agst_ref = (
            Some(number.to_string()),
            Some("Agst Ref".to_string()),
            "-1051.00".to_string(),
        );
        assert_eq!(allocations, vec![(party, vec![agst_ref])]);
    }
}

#[test]
fn an_amount_too_large_to_add_or_multiply_is_refused_instead_of_overflowing() {
    // The three credits cannot be added: refused at the sum.
    let mut v = voucher();
    let huge = "9".repeat(36) + ".00";
    for entry in &mut v.entries {
        entry.amount = ImportAmount::parse(&huge).unwrap();
    }
    assert_eq!(
        codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF)),
        vec!["invoice_amount_invalid"]
    );
    // The sum fits and the tax's multiplication does not: refused, never wrapped.
    let mut v = voucher();
    v.entries[1].amount =
        ImportAmount::parse(&("1".to_string() + &"0".repeat(35) + ".00")).unwrap();
    v.entries[2].amount = ImportAmount::parse("1.00").unwrap();
    v.entries[3].amount = ImportAmount::parse("1.00").unwrap();
    v.entries[0].amount =
        ImportAmount::parse(&("1".to_string() + &"0".repeat(34) + "2.00")).unwrap();
    assert_eq!(
        codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF)),
        vec!["invoice_amount_invalid"]
    );
}

/// The two invoice-number refusals name GST rule 46(b) and what it allows, so
/// a person can renumber, and tell the assistant never to alter the number.
#[test]
fn an_invoice_number_refusal_names_rule_46b_and_what_it_allows() {
    let invalid = refuse_value(declared("invoice_number_invalid"), "INV 0042").to_json();
    assert_eq!(invalid["code"], "invoice_number_invalid");
    assert_eq!(invalid["detail"], "INV 0042");
    assert_eq!(
        invalid["remediation"],
        "A voucher number of an invoice must be at most 16 characters, made only of letters, \
         digits, the hyphen (-) and the slash (/). For a Sales invoice, Credit Note or Debit \
         Note that is GST rule 46(b), which also needs it unique in the financial year; a \
         Purchase's is the company's own voucher number, held to the same form. This number is \
         longer than that or has a space or another character not allowed, so ComplyEaze Bridge \
         refuses it. Do not shorten or change the number yourself: tell the user the rule and \
         ask which number to use."
    );
    let used = refuse_value(declared("invoice_number_already_used"), "278").to_json();
    assert_eq!(
        used["remediation"],
        "GST rule 46(b) needs an invoice number to be unique in the financial year (1 April to \
         31 March), and the read of that year's Sales vouchers found this number already in use, \
         so ComplyEaze Bridge refuses it. The voucher that has the number may be this same invoice, \
         already in the book: open it in Tally first, and if an earlier batch for this invoice \
         was sent, run verify_import on it. Only if it is another invoice, tell the user the \
         number is in use and ask which invoice number to use. Do not pick another number \
         yourself."
    );
    // The structural refusal reaches the caller as a failure code, which takes
    // the same text.
    assert_eq!(
        crate::agent::refusal_remediation("invoice_number_invalid"),
        invalid["remediation"].as_str()
    );
    // A code with no next step of its own carries none, never filler.
    let plain = refuse(declared("invoice_party_missing")).to_json();
    assert_eq!(
        plain,
        json!({"code": "invoice_party_missing", "detail": ""})
    );
}

/// Each refusal of a note, and of a Sales invoice that names an original
/// invoice, carries its own next step (#2346): what the rule is, that nothing
/// was posted, and what to ask the user, never to pick an invoice or a type
/// for them. The judge's two codes and the registered customer's carry it on
/// the refusal itself, beside their detail.
#[test]
fn each_note_refusal_says_its_rule_and_what_to_ask() {
    let texts = [
        (
            "invoice_original_not_for_sales",
            "A Sales invoice does not name an original invoice: original_invoice is only for a \
             Credit Note or Debit Note, to name the Sales invoice it adjusts. This Sales voucher \
             names one, so it was refused and nothing was posted. Remove original_invoice and \
             build it again. If the user meant a note, ask them; do not change the voucher type \
             yourself.",
        ),
        (
            "note_original_invoice_required",
            "A Credit Note or Debit Note must name the Sales invoice it adjusts, in \
             invoice.original_invoice, with that invoice's number and date as Tally shows them. \
             This note names none, so it was refused and nothing was posted. Ask the user which \
             Sales invoice the note adjusts; do not choose one yourself.",
        ),
        (
            "note_original_invoice_after_note",
            "The Sales invoice a note adjusts must be dated on or before the note. This note's \
             original_invoice is dated after it, so it was refused and nothing was posted. Ask \
             the user to check both dates; do not change either yourself.",
        ),
        (
            "note_original_invoice_other_year",
            "ComplyEaze Bridge builds a Credit Note or Debit Note only against a Sales invoice of \
             the same financial year (1 April to 31 March). This note's original_invoice is dated \
             in another financial year, so it was refused and nothing was posted. Ask the user to \
             check the original invoice's date. If it is right, tell the user this note has to be \
             entered in Tally itself.",
        ),
        (
            "note_e_invoice_not_supported",
            "ComplyEaze Bridge does not send e-invoice details (IRN, ack number and ack date) on \
             a Credit Note or Debit Note: they have not been checked against Tally on a note. This \
             note carries e_invoice, so it was refused and nothing was posted. Ask the user \
             whether to build the note again without e_invoice; ComplyEaze Bridge then neither \
             sends nor checks them, and any e-invoice details of the note are for the user to \
             enter in Tally.",
        ),
        (
            "note_original_invoice_not_in_book",
            "The Sales invoice this note names in its original_invoice is not in the book: the \
             read of its month held no Sales voucher of that exact number and date. The note was \
             refused and nothing was posted. Ask the user to check the original invoice's number \
             and date as Tally shows them; do not name another invoice yourself.",
        ),
        (
            "note_original_invoice_cancelled",
            "The Sales invoice this note names in its original_invoice is cancelled in the book, \
             so ComplyEaze Bridge does not build a note against it. The note was refused and \
             nothing was posted. Tell the user; do not name another invoice in its place \
             yourself.",
        ),
        (
            "note_registered_customer_not_supported",
            "ComplyEaze Bridge builds a Credit Note or Debit Note only for a customer with no \
             GSTIN in force on the note's date: a note to a registered customer has not been \
             checked against Tally. The customer ledger of this note has one, so the note was \
             refused and nothing was posted. Tell the user this note has to be entered in Tally \
             itself.",
        ),
    ];
    for (code, text) in texts {
        assert_eq!(
            crate::agent::refusal_remediation(code),
            Some(text),
            "{code}"
        );
    }
    let absent = refuse_value(
        declared("note_original_invoice_not_in_book"),
        "BP/26-27/0010",
    )
    .to_json();
    assert_eq!(absent["detail"], "BP/26-27/0010");
    assert_eq!(absent["remediation"], texts[5].1);
    let cancelled =
        refuse_value(declared("note_original_invoice_cancelled"), "BP/26-27/0041").to_json();
    assert_eq!(cancelled["remediation"], texts[6].1);
    let registered = refuse_ledger(
        declared("note_registered_customer_not_supported"),
        "Customer A",
    )
    .to_json();
    assert_eq!(
        registered["detail"],
        json!(crate::agent::party_name("Customer A"))
    );
    assert_eq!(registered["remediation"], texts[7].1);
}

/// A control the read misses is refused naming its batch, and the refusal
/// says what the answer held (#2162 item 13): the control's number and date as
/// the journal stores them, the Sales rows of the answer, and whether its GUID
/// was looked for and where it was seen. Its next step is the code's own.
#[test]
fn a_missing_control_refusal_says_what_the_answer_held() {
    let refusal = |guid| {
        InvoiceRefusal {
            code: declared("invoice_number_control_missing"),
            detail: RefusalDetail::ControlMissing(Box::new(ControlMissing {
                batch_id: "b1".to_string(),
                number: "BP/26-27/0001".to_string(),
                date: "20260801".to_string(),
                miss: wire::ControlMiss {
                    sales_rows: 3,
                    guid,
                },
            })),
        }
        .to_json()
    };
    let not_recorded = refusal(None);
    assert_eq!(not_recorded["code"], "invoice_number_control_missing");
    assert_eq!(not_recorded["detail"], "b1");
    assert_eq!(
        not_recorded["control"],
        json!({"voucher_number": "BP/26-27/0001", "date": "20260801",
               "sales_rows_in_answer": 3, "guid_in_answer": "not_recorded"})
    );
    assert_eq!(
        not_recorded["remediation"].as_str(),
        crate::agent::refusal_remediation("invoice_number_control_missing")
    );
    assert!(not_recorded["remediation"].is_string());
    assert_eq!(
        refusal(Some(wire::GuidSeen::NotSeen))["control"]["guid_in_answer"],
        "not_seen"
    );
    let seen = refusal(Some(wire::GuidSeen::Seen {
        number: Some("BP/26-27/1".to_string()),
        date: Some("20260801".to_string()),
        voucher_type: Some("BRIDGE Sales".to_string()),
    }));
    assert_eq!(
        seen["control"]["guid_in_answer"],
        json!({"seen_as": {"voucher_number": "BP/26-27/1", "date": "20260801",
                           "voucher_type": "BRIDGE Sales"}})
    );
}

/// A date is placed in its month from the month's first day to its last, both
/// included, for every month of a financial year; a date outside the year is
/// in none. A control dated on a month's last day is looked for in that month.
#[test]
fn every_month_holds_its_first_and_last_day() {
    let date = |text: &str| bridge_tally_core::TallyDate::parse(text).expect("a YYYYMMDD date");
    let months = wire::calendar_months(&date("20260401"), &date("20270331")).expect("a year");
    assert_eq!(months.len(), 12);
    for (index, (first, last)) in months.iter().enumerate() {
        assert_eq!(month_holding(&months, first.as_str()), Some(index));
        assert_eq!(month_holding(&months, last.as_str()), Some(index));
    }
    assert_eq!(months[10].1.as_str(), "20270228");
    assert_eq!(month_holding(&months, "20260331"), None);
    assert_eq!(month_holding(&months, "20270401"), None);
}

#[test]
fn the_book_size_guard_admits_at_each_bound_and_refuses_one_past_it() {
    assert_eq!(voucher_mark_refusal(Some(30_000)), None);
    assert_eq!(
        voucher_mark_refusal(Some(30_001)),
        Some(refuse_value(
            declared("invoice_book_too_many_vouchers"),
            "voucher mark 30001"
        ))
    );
    assert_eq!(
        voucher_mark_refusal(None),
        Some(refuse(declared("invoice_book_size_unknown")))
    );
}

#[test]
fn the_invoice_read_back_must_be_the_voucher_the_batch_was_attributed() {
    let matched = json!({"guid": "ABCD-0001", "alter_id": 77});
    let same = |guid, alter_id| readback_identity_differences(guid, alter_id, &matched);
    assert_eq!(same(Some("abcd-0001"), Some(" 77")), Vec::<String>::new());
    assert_eq!(same(Some("abcd-0002"), Some("77")), vec!["guid"]);
    assert_eq!(same(Some("abcd-0001"), Some("78")), vec!["alter_id"]);
    // A value that did not come back is a difference on either read.
    assert_eq!(same(None, None), vec!["guid", "alter_id"]);
    assert_eq!(same(Some("abcd-0001"), Some("seventy")), vec!["alter_id"]);
    assert_eq!(
        readback_identity_differences(None, None, &json!({})),
        vec!["guid", "alter_id"],
        "absent on both reads is not agreement"
    );
}

/// "No GSTIN in force" from the ledger read is two things. Only an entry in
/// force is evidence; a history that starts after the invoice date is not.
#[test]
fn a_registration_that_starts_after_the_invoice_date_is_not_read_as_unregistered() {
    use bridge_tally_protocol::gst_registration::{GstRegistrationEntry, GstRegistrationHistory};
    let entry = |from: &str, gstin: Option<&str>, kind: Option<&str>| GstRegistrationEntry {
        applicable_from: from.to_string(),
        gstin: gstin.map(str::to_string),
        registration_type: kind.map(str::to_string),
    };
    let history = |entries| GstRegistrationHistory::Entries { entries };
    let on = |flat: Option<&str>, history: &GstRegistrationHistory| {
        gstin_evidence(flat, history, "20260310")
    };
    // Registered from a later date: nothing is known of the invoice date.
    let later = history(vec![entry("20260401", Some(GSTIN_RJ), Some("Regular"))]);
    assert_eq!(on(None, &later), (GstinEvidence::NoEntryInForce, None));
    // An entry in force that names no GSTIN, with the type it names.
    let unregistered = history(vec![entry("20170701", None, Some("Unregistered/Consumer"))]);
    assert_eq!(
        on(None, &unregistered),
        (
            GstinEvidence::NoneInForce,
            Some("Unregistered/Consumer".to_string())
        )
    );
    // A GSTIN in force, with its entry's type.
    let regular = history(vec![entry("20170701", Some(GSTIN_RJ), Some("Regular"))]);
    assert_eq!(
        on(None, &regular),
        (
            GstinEvidence::InForce(GSTIN_RJ.to_string()),
            Some("Regular".to_string())
        )
    );
    // Only the flat field: a GSTIN, and no word on the kind of registration.
    assert_eq!(
        on(Some(GSTIN_RJ), &history(vec![])),
        (GstinEvidence::FlatFieldOnly, None)
    );
    assert_eq!(
        on(Some(GSTIN_RJ), &GstRegistrationHistory::NotObserved),
        (GstinEvidence::FlatFieldOnly, None)
    );
    // Nothing at all, and two sources that disagree.
    assert_eq!(
        on(None, &GstRegistrationHistory::NotObserved),
        (GstinEvidence::NotReported, None)
    );
    assert_eq!(on(Some(GSTIN_MH), &regular).0, GstinEvidence::Unsettled);
}

#[test]
fn what_the_build_records_follows_the_customers_evidence() {
    let registered = observe(
        &GstinEvidence::InForce(GSTIN_MH.to_string()),
        "ab-01".into(),
        true,
        RAJ.into(),
        vec!["Sales".into()],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        registered,
        InvoiceObserved {
            voucher_type_guid: "ab-01".into(),
            party_gstin: Some(GSTIN_MH.to_string()),
            party_state: "Maharashtra".into(),
            party_registration_type: "Regular".into(),
            party_bill_wise: true,
            company_state: RAJ.into(),
            sales_ledgers: vec!["Sales".into()],
            hsn_warnings: Vec::new(),
            supplier_ledger_months: Vec::new(),
        }
    );
    let unregistered = observe(
        &GstinEvidence::NoneInForce,
        "ab-01".into(),
        false,
        RAJ.into(),
        vec!["Sales".into()],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        (
            unregistered.party_gstin,
            unregistered.party_state.as_str(),
            unregistered.party_registration_type.as_str(),
            unregistered.party_bill_wise
        ),
        (None, RAJ, "Unregistered/Consumer", false)
    );
}

#[test]
fn a_re_read_admits_only_the_observation_the_build_recorded() {
    let recorded = observed();
    let mut moved = observed();
    moved.party_bill_wise = !moved.party_bill_wise;
    assert_eq!(first_difference(Some(&recorded), Some(&observed())), None);
    assert_eq!(
        first_difference(Some(&recorded), Some(&moved)),
        Some("party_bill_wise")
    );
    for (nothing_recorded, nothing_now) in [(true, false), (false, true), (true, true)] {
        assert_eq!(
            first_difference(
                (!nothing_recorded).then_some(&recorded),
                (!nothing_now).then_some(&recorded)
            ),
            Some(NOT_RECORDED),
            "nothing recorded or nothing observed is never unchanged"
        );
    }
}

/// Each field of the observation has its own name, and when several moved the
/// first in the observation's order is the one named (#1337).
#[test]
fn the_first_field_that_moved_is_the_one_named() {
    type Move = fn(&mut InvoiceObserved);
    let moves: [(&str, Move); 8] = [
        ("voucher_type", |o| o.voucher_type_guid.push('x')),
        ("party_gstin", |o| o.party_gstin = Some("X".into())),
        ("party_state", |o| o.party_state.push('x')),
        ("party_registration", |o| {
            o.party_registration_type.push('x')
        }),
        ("party_bill_wise", |o| {
            o.party_bill_wise = !o.party_bill_wise
        }),
        ("company_state", |o| o.company_state.push('x')),
        ("sales_ledgers", |o| o.sales_ledgers.push("Other".into())),
        ("hsn_warnings", |o| {
            o.hsn_warnings.push(wire::HsnWarning {
                code: wire::HsnWarningCode::NotSixDigits,
                ledger: "Sales".into(),
                level: wire::HsnLevel::Ledger,
                characters: 4,
            })
        }),
    ];
    let recorded = observed();
    for (name, moved) in &moves {
        let mut now = observed();
        moved(&mut now);
        assert_eq!(
            first_difference(Some(&recorded), Some(&now)),
            Some(*name),
            "{name}"
        );
    }
    let mut everything = observed();
    for (_, moved) in &moves {
        moved(&mut everything);
    }
    assert_eq!(
        first_difference(Some(&recorded), Some(&everything)),
        Some("voucher_type")
    );
}

#[test]
fn each_leg_must_sit_on_its_own_side_and_each_role_be_filled_once() {
    let flipped = |index: usize| {
        let mut v = voucher();
        v.entries[index].side = match v.entries[index].side {
            EntrySide::Dr => EntrySide::Cr,
            EntrySide::Cr => EntrySide::Dr,
        };
        codes(classify_sales_invoice(&v, &good_facts(), RAJ, AS_OF))
    };
    assert_eq!(flipped(0), vec!["invoice_party_must_be_debit"]);
    assert_eq!(flipped(1), vec!["invoice_sales_must_be_credit"]);
    assert_eq!(flipped(2), vec!["invoice_tax_must_be_credit"]);
    // Two customers, two sales ledgers, no customer.
    let with = |name: &str, groups: &[&str]| {
        let mut facts = good_facts();
        facts.extend(facts_for(&[(name, groups, DutyHead::NotTax)]));
        let mut v = voucher();
        v.entries.push(entry(name, "1.00", EntrySide::Cr));
        codes(classify_sales_invoice(&v, &facts, RAJ, AS_OF))
    };
    assert!(with("Customer B", &["Sundry Debtors"]).contains(&"invoice_more_than_one_party"));
    // A second Sales Accounts ledger is a second sales leg: the listing gave
    // this one no rate, so it is refused on that (a bill that splits its
    // taxable value between two ledgers with rates is admitted, below).
    assert_eq!(
        with("Sales B", &["Sales Accounts"]),
        vec!["invoice_sales_ledger_rate_unknown"]
    );
    let mut facts = good_facts();
    facts.get_mut("Customer A").unwrap().reserved_groups = vec!["Sales Accounts".into()];
    let got = codes(classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF));
    assert!(got.contains(&"invoice_party_missing"), "{got:?}");
}

#[test]
fn each_rate_is_admitted_on_the_ledgers_own_rate_and_no_other() {
    // Taxable 10,000.00: the sales ledger says r percent, each head is half.
    let at = |ledger_half: &str, ledger_igst: &str, leg: &str, total: &str| {
        let mut facts = good_facts();
        facts.get_mut("Sales").unwrap().rates = Some(sales_rates(ledger_half, ledger_igst));
        // A slab the lab did not measure stops at the sales ledger, before
        // a tax ledger is read, and no captured tax ledger stands at one.
        if matches!(ledger_half, "2.5" | "9") {
            set_tax_rates(&mut facts, ledger_half);
        }
        let mut v = voucher();
        v.entries[2].amount = ImportAmount::parse(leg).unwrap();
        v.entries[3].amount = ImportAmount::parse(leg).unwrap();
        v.entries[0].amount = ImportAmount::parse(total).unwrap();
        classify_sales_invoice(&v, &facts, RAJ, AS_OF).map_err(|refusals| refusals[0].code.as_str())
    };
    for (half, igst, leg, total) in [
        ("2.5", "5", "250.00", "10500.00"),
        ("9", "18", "900.00", "11800.00"),
    ] {
        assert!(at(half, igst, leg, total).is_ok(), "{half}");
    }
    // The slabs the lab did not measure are refused, the invoice and the
    // ledger agreeing.
    for (half, igst, leg, total) in [
        ("6", "12", "600.00", "11200.00"),
        ("14", "28", "1400.00", "12800.00"),
        ("20", "40", "2000.00", "14000.00"),
    ] {
        assert_eq!(
            at(half, igst, leg, total),
            Err("invoice_sales_ledger_rate_not_measured"),
            "{half}"
        );
    }
    // The ledger's rate decides, not the tax typed: heads that fit another slab
    // (250.00 is 5 percent) are refused where the ledger says 18 percent, and
    // the reverse.
    assert_eq!(
        at("9", "18", "250.00", "10500.00"),
        Err("invoice_tax_head_not_expected")
    );
    assert_eq!(
        at("2.5", "5", "900.00", "11800.00"),
        Err("invoice_tax_head_not_expected")
    );
    // A paisa off the figure is refused at every rate.
    assert_eq!(
        at("9", "18", "900.01", "11800.02"),
        Err("invoice_tax_head_not_expected")
    );
}

/// The sixteen vouchers of the lab's first two lists (10 Oct 2026): Tally's
/// GSTR-1 included exactly the ones whose heads were the per-line tax. Each
/// is checked here against the code's rule, with the sales lines, the heads
/// and the round off the export read. Single-pair invoices only: 0009 carries
/// two rate pairs and 0015 repeats a ledger, and have their own refusals.
#[test]
fn the_rule_admits_what_tallys_gstr_1_included_and_refuses_what_it_flagged() {
    // (lines, CGST, state tax, round off as signed credit, Tally included it)
    /// A voucher number, its sales lines, its CGST and state tax, its round off, and
    /// whether Tally's GSTR-1 included it.
    type LabVoucher = (
        &'static str,
        &'static [&'static str],
        &'static str,
        &'static str,
        &'static str,
        bool,
    );
    let table: &[LabVoucher] = &[
        ("0001", &["1000.00"], "25.00", "25.00", "0.00", true),
        ("0002", &["1001.00"], "25.03", "25.02", "0.00", false),
        ("0003", &["1001.00"], "25.02", "25.03", "0.00", false),
        ("0004", &["1001.00"], "25.03", "25.03", "-0.01", true),
        ("0005", &["1001.00"], "25.02", "25.02", "0.01", false),
        ("0006", &["1000.00"], "25.01", "25.01", "0.00", false),
        (
            "0007",
            &["600.00", "400.00"],
            "25.00",
            "25.00",
            "0.00",
            true,
        ),
        (
            "0008",
            &["601.00", "400.00"],
            "25.03",
            "25.02",
            "0.00",
            false,
        ),
        (
            "0010",
            &["600.40", "400.40"],
            "25.02",
            "25.02",
            "0.16",
            true,
        ),
        ("0011", &["1001.00"], "25.03", "25.03", "0.00", true),
        ("0012", &["100.10", "100.10"], "5.00", "5.00", "0.00", true),
        ("0013", &["100.20", "100.20"], "5.02", "5.02", "0.00", true),
        ("0014", &["100.60", "100.60"], "5.04", "5.04", "0.00", true),
        ("0016", &["100.20", "100.20"], "5.01", "5.01", "0.00", false),
    ];
    let mut facts = good_facts();
    facts.extend(facts_for(&[(
        "Sales B",
        &["Sales Accounts"],
        DutyHead::NotTax,
    )]));
    for name in ["Sales", "Sales B"] {
        facts.get_mut(name).unwrap().rates = Some(sales_rates("2.5", "5"));
    }
    set_tax_rates(&mut facts, "2.5");
    let cents = |text: &str| -> i128 {
        let negative = text.starts_with('-');
        let (whole, fraction) = text.trim_start_matches('-').split_once('.').unwrap();
        let value = whole.parse::<i128>().unwrap() * 100 + fraction.parse::<i128>().unwrap();
        if negative {
            -value
        } else {
            value
        }
    };
    let text = |paise: i128| format!("{}.{:02}", paise / 100, paise % 100);
    for (number, lines, cgst, state, round, included) in table {
        let taxable: i128 = lines.iter().map(|line| cents(line)).sum();
        let round = cents(round);
        let party = taxable + cents(cgst) + cents(state) + round;
        let mut v = voucher();
        v.entries.clear();
        v.entries
            .push(entry("Customer A", &text(party), EntrySide::Dr));
        for (name, line) in ["Sales", "Sales B"].iter().zip(lines.iter()) {
            v.entries.push(entry(name, line, EntrySide::Cr));
        }
        v.entries.push(entry("Output CGST", cgst, EntrySide::Cr));
        v.entries.push(entry("Output SGST", state, EntrySide::Cr));
        if round != 0 {
            v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".to_string());
            let side = if round > 0 {
                EntrySide::Cr
            } else {
                EntrySide::Dr
            };
            v.entries.push(entry("Round Off", &text(round.abs()), side));
        }
        let outcome = classify_sales_invoice(&v, &facts, RAJ, AS_OF_AUG);
        match (included, outcome) {
            (true, Ok(_)) => {}
            (false, Err(refusals)) => assert!(
                refusals
                    .iter()
                    .all(|refusal| refusal.code.as_str() == "invoice_tax_head_not_expected"),
                "{number}: {refusals:?}"
            ),
            (included, outcome) => {
                panic!("{number}: Tally included {included}, the rule says {outcome:?}")
            }
        }
    }
}

/// A ledger name in a refusal goes out through the party marker, so it is
/// masked when the setting masks parties; a count or a state is not a party.
#[test]
fn refusal_details_follow_the_masking_setting() {
    use crate::agent::{redact_value, Redaction};
    let ledger = refuse_ledger(declared("invoice_party_gstin_unsettled"), "Customer A").to_json();
    assert_eq!(
        redact_value(ledger.clone(), Redaction::None)["detail"],
        "Customer A"
    );
    let masked = redact_value(ledger, Redaction::MaskParties);
    assert!(masked["detail"].is_string(), "{masked}");
    assert_ne!(masked["detail"], "Customer A", "{masked}");
    let value = refuse_value(
        declared("invoice_place_of_supply_not_company_state"),
        "Haryana",
    )
    .to_json();
    assert_eq!(
        redact_value(value, Redaction::MaskParties)["detail"],
        "Haryana"
    );
    // Every refusal that names a ledger carries it as a ledger: a classification
    // with every kind of ledger defect names no ledger outside the marker.
    let mut facts = good_facts();
    facts.get_mut("Customer A").unwrap().gstin = GstinEvidence::Unsettled;
    facts.get_mut("Customer A").unwrap().bill_wise = None;
    facts.get_mut("Sales").unwrap().reserved_groups = vec![];
    facts.get_mut("Output CGST").unwrap().duty_head = DutyHead::Igst;
    facts.remove("Output SGST");
    let refusals = classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF).unwrap_err();
    assert!(refusals.len() >= 5, "{refusals:?}");
    let names = ["Customer A", "Sales", "Output CGST", "Output SGST"];
    for refusal in &refusals {
        if let RefusalDetail::Value(text) = &refusal.detail {
            assert!(
                !names.contains(&text.as_str()),
                "a ledger name outside the marker: {refusal:?}"
            );
        }
        let shown = redact_value(refusal.to_json(), Redaction::MaskParties);
        assert!(
            !names.iter().any(|name| shown["detail"] == *name),
            "a ledger name unmasked: {shown}"
        );
    }
}

#[test]
fn an_invoice_is_built_alone_and_never_amended() {
    use crate::agent::agent_import::refuse_mixed_shapes;
    use crate::agent::failure_code::ImportPayloadCode;
    let mut journal = voucher();
    journal.voucher_type = VoucherType::Journal;
    journal.invoice = None;
    assert_eq!(refuse_mixed_shapes(&[voucher()]), Ok(()));
    assert_eq!(
        refuse_mixed_shapes(&[voucher(), voucher()]),
        Err(ImportPayloadCode::InvoiceOnePerBatch)
    );
    assert_eq!(
        refuse_mixed_shapes(&[voucher(), journal.clone()]),
        Err(ImportPayloadCode::ShapesMixed)
    );
    // Each refusal tells the caller how to split the batch.
    assert!(crate::agent::refusal_remediation("invoice_one_per_batch")
        .is_some_and(|step| step.contains("batch of its own")));
    assert!(
        crate::agent::refusal_remediation("voucher_type_shapes_mixed")
            .is_some_and(|step| step.contains("one invoice alone: a Sales invoice, Credit"))
    );
    assert_eq!(
        refuse_invoice_amendment(&[voucher()]),
        Err(InvoiceInputCode::AmendmentNotSupported)
    );
    assert_eq!(refuse_invoice_amendment(&[journal]), Ok(()));
}

#[test]
fn the_financial_year_runs_from_april_to_march() {
    let year = |date: &str| {
        let (from, to) = financial_year_window(date).unwrap();
        (from.as_str().to_string(), to.as_str().to_string())
    };
    assert_eq!(
        year("20260331"),
        ("20250401".to_string(), "20260331".to_string())
    );
    assert_eq!(
        year("20260401"),
        ("20260401".to_string(), "20270331".to_string())
    );
    assert_eq!(
        year("20251231"),
        ("20250401".to_string(), "20260331".to_string())
    );
    assert_eq!(financial_year_window("2026"), None);
}

/// The type name an invoice is filed under, which the standard readback
/// compares, is the one the caller named, not the class.
#[test]
fn an_invoice_is_filed_under_the_type_the_caller_named() {
    let mut v = voucher();
    v.invoice.as_mut().unwrap().voucher_type_name = "Sales Manual".into();
    assert_eq!(v.filed_type_name(), "Sales Manual");
    v.voucher_type = VoucherType::Journal;
    assert_eq!(
        v.filed_type_name(),
        "Journal",
        "any other type is filed under its class name"
    );
    // And only an invoice has a New Ref party, whatever detail a voucher carries.
    let mut bill_wise = observed_voucher();
    assert_eq!(new_ref_party(&bill_wise), Some("Customer A"));
    bill_wise.voucher_type = VoucherType::Journal;
    assert_eq!(new_ref_party(&bill_wise), None);
}

/// A Sales line another build saved can sit in the journal of a build that
/// does not qualify Sales (the list before Sales qualified). Its verification
/// does not send the invoice read-back, and does not call the voucher verified.
#[test]
fn a_saved_invoice_of_an_unqualified_type_is_not_read_back_and_not_called_verified() {
    use crate::agent::agent_import::verification::invoice_readback_due;
    use crate::agent::agent_import::PRE_SALES_QUALIFIED_VOUCHER_TYPES;
    let saved = [observed_voucher()];
    let matched = || {
        json!({
            "vouchers":[{"bridge_txn_id":"t1","status":"posted_verified","alter_id":77,"guid":"g-1"}],
            "counts":{"posted_verified":1,"posted_divergent":0}
        })
    };
    // A build that does not qualify Sales.
    let mut result = matched();
    assert!(invoice_readback_due(&mut result, &saved, PRE_SALES_QUALIFIED_VOUCHER_TYPES).is_none());
    assert_eq!(result["vouchers"][0]["status"], "posted_divergent");
    assert_eq!(
        result["vouchers"][0]["diffs"][0]["invoice_fields"],
        json!(["invoice_type_unqualified"])
    );
    assert_eq!(
        result["counts"],
        json!({"posted_verified":0,"posted_divergent":1})
    );
    // A build that qualifies the type: the read-back is due, and nothing is
    // marked before it runs.
    let mut result = matched();
    let (voucher, row) = invoice_readback_due(
        &mut result,
        &saved,
        crate::agent::agent_import::LIVE_QUALIFIED_VOUCHER_TYPES,
    )
    .expect("due");
    assert_eq!(
        (voucher.bridge_txn_id.as_str(), &row["alter_id"]),
        ("t1", &json!(77))
    );
    assert_eq!(result, matched());
    // A voucher the standard readback did not match has nothing due and is
    // left as it was, qualified or not.
    for qualified in [PRE_SALES_QUALIFIED_VOUCHER_TYPES, &[VoucherType::Sales][..]] {
        let unmatched = json!({
            "vouchers":[{"bridge_txn_id":"t1","status":"not_found"}],
            "counts":{"posted_verified":0,"posted_divergent":0}
        });
        let mut result = unmatched.clone();
        assert!(invoice_readback_due(&mut result, &saved, qualified).is_none());
        assert_eq!(result, unmatched);
    }
}

/// Several sales legs on one tax pair: the taxable value is their sum, the
/// slab and the party total are checked on the sum, every leg is a credit to
/// a Sales Accounts ledger, and the window's leg cap is held before any read.
#[test]
fn several_sales_legs_share_one_pair_of_tax_heads() {
    let facts = || {
        let mut facts = good_facts();
        facts.extend(facts_for(&[
            ("Sales B", &["Sales Accounts"], DutyHead::NotTax),
            ("Sales C", &["Sales Accounts"], DutyHead::NotTax),
        ]));
        for name in ["Sales B", "Sales C"] {
            facts.get_mut(name).unwrap().rates = Some(sales_rates("9", "18"));
        }
        facts
    };
    // 10,000.00 as 6,000.00 + 4,000.00: the same tax, the same party total.
    let split = |amounts: &[&str]| {
        let mut v = voucher();
        v.entries.truncate(1);
        for (name, amount) in ["Sales", "Sales B", "Sales C"].iter().zip(amounts) {
            v.entries.push(entry(name, amount, EntrySide::Cr));
        }
        v.entries
            .push(entry("Output CGST", "900.00", EntrySide::Cr));
        v.entries
            .push(entry("Output SGST", "900.00", EntrySide::Cr));
        v
    };
    let two = split(&["6000.00", "4000.00"]);
    let roles = classify_sales_invoice(&two, &facts(), RAJ, AS_OF).expect("two sales legs");
    assert_eq!(roles.sales, vec![1, 2]);
    assert!(validate_invoice_voucher(&two).is_ok());
    // Three lines fit the window but not the measured tax: two lines is the
    // most that was measured, so a third is refused until a bill of three is.
    let three = split(&["5000.00", "3000.00", "2000.00"]);
    assert_eq!(
        codes(classify_sales_invoice(&three, &facts(), RAJ, AS_OF)),
        vec!["invoice_too_many_sales_lines"]
    );
    assert!(validate_invoice_voucher(&three).is_ok());
    // The tax is worked out line by line, and the party total is checked on the sum.
    let mut short = split(&["6000.00", "3999.00"]);
    assert_eq!(
        codes(classify_sales_invoice(&short, &facts(), RAJ, AS_OF)),
        vec!["invoice_tax_head_not_expected"; 2]
    );
    // 9 percent of 3,999.00 is 359.91 and of 6,000.00 is 540.00: 899.91 a head.
    short.entries[3].amount = ImportAmount::parse("899.91").unwrap();
    short.entries[4].amount = ImportAmount::parse("899.91").unwrap();
    short.entries[0].amount = ImportAmount::parse("11798.82").unwrap();
    assert!(classify_sales_invoice(&short, &facts(), RAJ, AS_OF).is_ok());
    short.entries[0].amount = ImportAmount::parse("11800.00").unwrap();
    assert_eq!(
        codes(classify_sales_invoice(&short, &facts(), RAJ, AS_OF)),
        vec!["invoice_party_amount_does_not_close"]
    );
    // A sales leg that is a debit is still refused (a discount is netted by the
    // caller, never sent), and a ledger that is no Sales Accounts ledger is no sales leg.
    let mut discount = split(&["6000.00", "4000.00"]);
    discount.entries[2].side = EntrySide::Dr;
    assert!(
        codes(classify_sales_invoice(&discount, &facts(), RAJ, AS_OF))
            .contains(&"invoice_sales_must_be_credit")
    );
    // No Sales Accounts ledger at all is refused under its own code.
    let mut none = voucher();
    none.entries.remove(1);
    assert!(
        codes(classify_sales_invoice(&none, &good_facts(), RAJ, AS_OF))
            .contains(&"invoice_needs_a_sales_ledger")
    );
    // The window's cap on legs: a fourth sales leg, or a round off beside three,
    // is refused before any read.
    let mut four = split(&["4000.00", "3000.00", "2000.00"]);
    four.entries
        .push(entry("Sales D", "1000.00", EntrySide::Cr));
    assert_eq!(
        validate_invoice_voucher(&four),
        Err(InvoiceInputCode::TooManyEntries)
    );
    let mut with_round_off = three.clone();
    with_round_off.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    with_round_off
        .entries
        .push(entry("Round Off", "0.10", EntrySide::Cr));
    assert_eq!(
        validate_invoice_voucher(&with_round_off),
        Err(InvoiceInputCode::TooManyEntries)
    );
    // Two sales legs and a round off are within the cap.
    let mut two_and_round = two.clone();
    two_and_round.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
    two_and_round
        .entries
        .push(entry("Round Off", "0.10", EntrySide::Cr));
    assert!(validate_invoice_voucher(&two_and_round).is_ok());
}

/// "Not in use" with no known invoice to read beside it: an empty book, or
/// no invoice of the company standing as sent; while one stands sent and none
/// stands verified, refused.
#[test]
fn without_a_control_only_an_empty_book_or_no_standing_invoice_is_believed() {
    assert_eq!(
        absence_without_control(false, Some(0)).map_err(|r| r.code.as_str()),
        Ok(NumberAbsence::EmptyBook)
    );
    assert_eq!(
        absence_without_control(true, Some(0)).map_err(|r| r.code.as_str()),
        Ok(NumberAbsence::EmptyBook)
    );
    assert_eq!(
        absence_without_control(false, Some(40)).map_err(|r| r.code.as_str()),
        Ok(NumberAbsence::NoStandingInvoice)
    );
    assert_eq!(
        absence_without_control(true, Some(40)).map_err(|refusal| refusal.code.as_str()),
        Err("invoice_number_control_unavailable")
    );
}

/// Every doubt about a sales ledger's rate is its own refusal, never a guess.
#[test]
fn each_doubt_about_a_sales_ledgers_rate_has_its_own_code() {
    let with = |change: &dyn Fn(&mut wire::LedgerRateRow)| {
        let mut row = sales_rates("2.5", "5");
        change(&mut row);
        sales_rate_milli(&row, AS_OF)
    };
    assert_eq!(with(&|_| {}), Ok(2_500));
    assert_eq!(
        with(&|r| r.gst_rows.clear()),
        Err(refusal_code("invoice_sales_ledger_rate_unknown"))
    );
    assert_eq!(
        with(&|r| {
            let again = r.gst_rows[0].clone();
            r.gst_rows.push(again)
        }),
        Err(refusal_code("invoice_sales_ledger_rate_history_unmeasured"))
    );
    // A row that starts after the invoice date says nothing of that day.
    assert_eq!(
        with(&|r| r.gst_rows[0].applicable_from = Some("20260401".into())),
        Err(refusal_code("invoice_sales_ledger_rate_not_in_force"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].applicable_from = None),
        Err(refusal_code("invoice_sales_ledger_rate_not_in_force"))
    );
    // The date it starts is a calendar day: text that sorts before one is no date.
    assert_eq!(
        with(&|r| r.gst_rows[0].applicable_from = Some("!!!!!!!!".into())),
        Err(refusal_code("invoice_sales_ledger_rate_not_in_force"))
    );
    // Eight digits that name no calendar day are no date either (#2009).
    assert_eq!(
        with(&|r| r.gst_rows[0].applicable_from = Some("20251340".into())),
        Err(refusal_code("invoice_sales_ledger_rate_not_in_force"))
    );
    // A row that starts on the invoice date is in force on it.
    assert_eq!(
        with(&|r| r.gst_rows[0].applicable_from = Some(AS_OF.into())),
        Ok(2_500)
    );
    // A row with an element or a slab list the lab's rows did not carry.
    assert_eq!(
        with(&|r| r.gst_rows[0].shape = wire::RowShape::Unmeasured),
        Err(refusal_code("invoice_sales_ledger_rate_shape_unmeasured"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].taxability = Some("Exempt".into())),
        Err(refusal_code("invoice_sales_ledger_not_taxable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].taxability = None),
        Err(refusal_code("invoice_sales_ledger_not_taxable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].source = Some("As per Company/Group".into())),
        Err(refusal_code(
            "invoice_sales_ledger_rate_not_ledger_specified"
        ))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].state = Some("Rajasthan".into())),
        Err(refusal_code(
            "invoice_sales_ledger_rate_state_wise_unmeasured"
        ))
    );
    assert_eq!(
        with(&|r| {
            let again = r.gst_rows[0].states[0].clone();
            r.gst_rows[0].states.push(again)
        }),
        Err(refusal_code(
            "invoice_sales_ledger_rate_state_wise_unmeasured"
        ))
    );
    // A state head that is not the other, or an IGST that is not their sum.
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[1].rate = Some("3".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unequal"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[2].rate = Some("6".into())),
        Err(refusal_code(
            "invoice_sales_ledger_rate_igst_not_twice_state"
        ))
    );
    // A head with no rate, a rate that is not a number, a repeated head.
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[0].rate = None),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[0].rate = Some("2.5x".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[0].rate = Some("2.5555".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[0].rate = Some("0".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[0].valuation = Some("Not Applicable".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| {
            let again = r.gst_rows[0].states[0].heads[0].clone();
            r.gst_rows[0].states[0].heads.push(again)
        }),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[1].head = "CGST".into()),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[0].head = "UTGST".into()),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    // Cess: a rate on it, or a valuation other than Not Applicable, is not supported.
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[3].rate = Some("1".into())),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[3].valuation = Some("Based on Value".into())),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[4].rate = Some("1".into())),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    // A rate GST has no slab for: the ledger and the invoice may agree, and it is refused.
    for (state, igst) in [
        ("1.5", "3"),
        ("12.5", "25"),
        ("0.125", "0.25"),
        ("250", "500"),
    ] {
        let mut row = sales_rates(state, igst);
        row.gst_rows[0].states[0].heads[0].rate = Some(state.into());
        assert_eq!(
            sales_rate_milli(&row, AS_OF),
            Err(refusal_code("invoice_sales_ledger_rate_not_a_slab")),
            "{igst}"
        );
    }
    // State Cess is admitted only as the lab's rows read it: on value, with no rate.
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[4].valuation = Some("Based on Quantity".into())),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    assert_eq!(
        with(&|r| r.gst_rows[0].states[0].heads[4].valuation = None),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    // Tally writes a rate with a leading space and a decimal tail: " 2.50" reads as 2.5.
    let mut padded = sales_rates("2.50", "5");
    padded.gst_rows[0].states[0].heads[0].rate = Some("2.50".into());
    assert_eq!(sales_rate_milli(&padded, AS_OF), Ok(2_500));
}

/// A rate's whole part and its decimals are digits only: a sign in either is
/// no rate, though an integer parse would take one.
#[test]
fn a_rate_with_a_sign_in_its_whole_part_or_its_decimals_is_no_rate() {
    assert_eq!(rate_milli("2.50"), Some(2_500));
    for text in ["+5", "-5", "5.+5", "5.-5", "5.+"] {
        assert_eq!(rate_milli(text), None, "{text}");
    }
}

/// Only the rates the lab measured on this path are admitted: 5 percent (2.5
/// a head) and 18 percent (9 a head, on one exact bill, voucher 0009 of
/// §9.17). Every other GST slab is refused under its own code, apart from a
/// rate that is no slab, until a lab measurement opens it.
#[test]
fn only_the_measured_rates_are_admitted_and_each_other_slab_is_refused_as_unmeasured() {
    let rate = |half: &str, igst: &str| sales_rate_milli(&sales_rates(half, igst), AS_OF);
    assert_eq!(rate("2.5", "5"), Ok(2_500));
    assert_eq!(rate("9", "18"), Ok(9_000));
    for (half, igst) in [("6", "12"), ("14", "28"), ("20", "40")] {
        assert_eq!(
            rate(half, igst),
            Err(refusal_code("invoice_sales_ledger_rate_not_measured")),
            "{igst}"
        );
    }
    assert_eq!(
        rate("1.5", "3"),
        Err(refusal_code("invoice_sales_ledger_rate_not_a_slab"))
    );
}

/// The lab's four tax ledgers stand at their own rate and at no other, and the
/// imported one reads rate 0 and no rounding method (the `pilot-lab` rate
/// listing): their dated GST row, or their empty one, carries no rate.
#[test]
fn the_labs_tax_ledgers_are_admitted_at_their_own_rate_and_refused_at_another() {
    let check = |name: &str, half_milli| tax_ledger_refusal(&lab_row(name), half_milli);
    for name in ["BRIDGE CGST 2.5%", "BRIDGE SGST 2.5%"] {
        assert_eq!(check(name, 2_500), None, "{name}");
        assert_eq!(
            check(name, 9_000),
            Some(refusal_code("invoice_tax_ledger_rate_mismatch")),
            "{name}"
        );
    }
    for name in ["BRIDGE CGST 9%", "BRIDGE SGST 9%"] {
        assert_eq!(check(name, 9_000), None, "{name}");
        assert_eq!(
            check(name, 2_500),
            Some(refusal_code("invoice_tax_ledger_rate_mismatch")),
            "{name}"
        );
    }
    assert_eq!(
        check("BRIDGE Output CGST XML", 2_500),
        Some(refusal_code("invoice_tax_ledger_rate_mismatch"))
    );
}

/// Each changed on a captured row, since no captured tax ledger at its rate
/// reads these: no own rate at all, and any rounding but the lab's.
#[test]
fn a_tax_ledger_must_carry_the_rate_and_no_rounding() {
    let check = |change: &dyn Fn(&mut wire::LedgerRateRow)| {
        let mut row = lab_row("BRIDGE CGST 2.5%");
        change(&mut row);
        tax_ledger_refusal(&row, 2_500)
    };
    assert_eq!(
        check(&|r| r.rate_of_tax_calculation = None),
        Some(refusal_code("invoice_tax_ledger_rate_mismatch"))
    );
    assert_eq!(
        check(&|r| r.rounding_method = None),
        Some(refusal_code("invoice_tax_ledger_rounding_unsupported"))
    );
    assert_eq!(
        check(&|r| r.rounding_method = Some("Upward".into())),
        Some(refusal_code("invoice_tax_ledger_rounding_unsupported"))
    );
    assert_eq!(
        check(&|r| r.rounding_limit = Some("1".into())),
        Some(refusal_code("invoice_tax_ledger_rounding_unsupported"))
    );
    assert_eq!(
        check(&|r| r.rounding_limit = None),
        Some(refusal_code("invoice_tax_ledger_rounding_unsupported"))
    );
}

/// The lab's two service sales ledgers give the same rate from the answer
/// before lab row 2162-RW turned their rows zero per-unit and from the answer
/// after (24 Nov 2026), on a day both rows are in force.
#[test]
fn the_service_ledgers_rate_is_the_same_plain_and_zero_per_unit() {
    let read = |bytes: &[u8], name: &str| {
        let mut rates = wire::parse_ledger_rates(
            &utf16le(bytes),
            "6b43e498-430c-4d5c-bfef-d32e2ab93c85",
            &[name],
        )
        .unwrap();
        rates.remove(name).unwrap()
    };
    let before = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-svc.utf16le.xml"
    );
    let after = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-ledger-rates-svc-zero-per-unit.utf16le.xml"
    );
    for name in ["BRIDGE Svc 998313 5%", "BRIDGE Svc 998314 5%"] {
        let (was, now) = (read(before, name), read(after, name));
        assert_eq!(was.gst_rows[0].shape, wire::RowShape::Plain, "{name}");
        assert_eq!(now.gst_rows[0].shape, wire::RowShape::ZeroPerUnit, "{name}");
        assert_eq!(sales_rate_milli(&was, AS_OF_AUG), Ok(2_500), "{name}");
        assert_eq!(sales_rate_milli(&now, AS_OF_AUG), Ok(2_500), "{name}");
    }
}

/// A zero per-unit row must have one Cess head and one State Cess head, each
/// reading the lab's valuation and the rate `0` as text; a cess head with no
/// rate there, absent or repeated is a mix the lab did not see. A plain row's
/// cess heads still carry no rate, `0` included.
#[test]
fn zero_per_unit_cess_heads_are_admitted_only_at_the_text_zero() {
    const CESS: usize = 3;
    const STATE_CESS: usize = 4;
    let zero = |change: &dyn Fn(&mut Vec<wire::HeadRate>)| {
        let mut row = sales_rates("2.5", "5");
        row.gst_rows[0].shape = wire::RowShape::ZeroPerUnit;
        let heads = &mut row.gst_rows[0].states[0].heads;
        assert_eq!(
            (heads[CESS].head.as_str(), heads[STATE_CESS].head.as_str()),
            ("Cess", "State Cess")
        );
        heads[CESS].rate = Some("0".into());
        heads[STATE_CESS].rate = Some("0".into());
        change(heads);
        sales_rate_milli(&row, AS_OF)
    };
    assert_eq!(zero(&|_| {}), Ok(2_500));
    assert_eq!(
        zero(&|h| h[CESS].rate = None),
        Err(refusal_code("invoice_sales_ledger_rate_shape_unmeasured"))
    );
    assert_eq!(
        zero(&|h| h[STATE_CESS].rate = None),
        Err(refusal_code("invoice_sales_ledger_rate_shape_unmeasured"))
    );
    for rate in ["1", "0.00"] {
        assert_eq!(
            zero(&|h| h[CESS].rate = Some(rate.into())),
            Err(refusal_code("invoice_cess_rate_not_supported")),
            "Cess {rate}"
        );
        assert_eq!(
            zero(&|h| h[STATE_CESS].rate = Some(rate.into())),
            Err(refusal_code("invoice_cess_rate_not_supported")),
            "State Cess {rate}"
        );
    }
    assert_eq!(
        zero(&|h| h[CESS].valuation = Some("Based on Value".into())),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    assert_eq!(
        zero(&|h| h[STATE_CESS].valuation = Some("Not Applicable".into())),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    assert_eq!(
        zero(&|h| h[CESS].valuation = None),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    // A missing rate is named before a wrong valuation.
    assert_eq!(
        zero(&|h| {
            h[CESS].rate = None;
            h[CESS].valuation = Some("Based on Value".into());
        }),
        Err(refusal_code("invoice_sales_ledger_rate_shape_unmeasured"))
    );
    // Each captured row has one head of each cess: a zero per-unit row with
    // one absent, both absent or one repeated was not seen.
    type Change<'a> = &'a dyn Fn(&mut Vec<wire::HeadRate>);
    let unseen: [Change; 5] = [
        &|h| drop(h.remove(CESS)),
        &|h| drop(h.remove(STATE_CESS)),
        &|h| h.truncate(CESS),
        &|h| h.push(h[CESS].clone()),
        &|h| h.push(h[STATE_CESS].clone()),
    ];
    for (case, change) in unseen.iter().enumerate() {
        assert_eq!(
            zero(change),
            Err(refusal_code("invoice_sales_ledger_rate_shape_unmeasured")),
            "case {case}"
        );
    }
    // The state heads are read as in a plain row.
    assert_eq!(
        zero(&|h| h[0].rate = Some("0".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unreadable"))
    );
    assert_eq!(
        zero(&|h| h[1].rate = Some("3".into())),
        Err(refusal_code("invoice_sales_ledger_rate_heads_unequal"))
    );
    // A plain row with a cess rate of `0`, as before.
    let plain = |head: usize| {
        let mut row = sales_rates("2.5", "5");
        row.gst_rows[0].states[0].heads[head].rate = Some("0".into());
        sales_rate_milli(&row, AS_OF)
    };
    assert_eq!(
        plain(CESS),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    assert_eq!(
        plain(STATE_CESS),
        Err(refusal_code("invoice_cess_rate_not_supported"))
    );
    // A plain row with a cess head absent or repeated is read as before.
    let plain_heads = |change: &dyn Fn(&mut Vec<wire::HeadRate>)| {
        let mut row = sales_rates("2.5", "5");
        change(&mut row.gst_rows[0].states[0].heads);
        sales_rate_milli(&row, AS_OF)
    };
    assert_eq!(plain_heads(&|h| h.truncate(CESS)), Ok(2_500));
    assert_eq!(plain_heads(&|h| drop(h.remove(STATE_CESS))), Ok(2_500));
    assert_eq!(plain_heads(&|h| h.push(h[CESS].clone())), Ok(2_500));
    // An unmeasured row is refused before its heads are read.
    let mut unmeasured = sales_rates("2.5", "5");
    unmeasured.gst_rows[0].shape = wire::RowShape::Unmeasured;
    assert_eq!(
        sales_rate_milli(&unmeasured, AS_OF),
        Err(refusal_code("invoice_sales_ledger_rate_shape_unmeasured"))
    );
}

/// No tax ledger with per-unit fields was captured: a tax ledger the check
/// admits is refused once its GST row is zero per-unit, and once it is
/// unmeasured.
#[test]
fn a_tax_ledger_with_a_zero_per_unit_row_is_refused() {
    for name in ["BRIDGE CGST 2.5%", "BRIDGE SGST 2.5%"] {
        let row = lab_row(name);
        assert!(!row.gst_rows.is_empty(), "{name}");
        assert_eq!(tax_ledger_refusal(&row, 2_500), None, "{name}");
        for shape in [wire::RowShape::ZeroPerUnit, wire::RowShape::Unmeasured] {
            let mut edited = row.clone();
            for gst in &mut edited.gst_rows {
                gst.shape = shape;
            }
            assert_eq!(
                tax_ledger_refusal(&edited, 2_500),
                Some(refusal_code("invoice_tax_ledger_gst_rate_unmeasured")),
                "{name} {shape:?}"
            );
        }
    }
}

/// Where a ledger's first GST row stands in the lab's listing.
fn lab_gst_row_span(answer: &str, name: &str) -> std::ops::Range<usize> {
    const CLOSE: &str = "</GSTDETAILS.LIST>";
    let ledger = answer.find(&format!("NAME=\"{name}\"")).unwrap();
    let start = answer[ledger..].find("<GSTDETAILS.LIST>").unwrap() + ledger;
    start..answer[start..].find(CLOSE).unwrap() + start + CLOSE.len()
}

/// No captured tax ledger has a GST row that carries a rate, so a tax ledger
/// that has one is refused, its own rate and rounding being right: here the
/// row is the one a sales ledger of the lab carries, rates and all. So is a
/// row with something the lab's rows did not hold, here a slab-rate entry,
/// which may be a rate read another way.
#[test]
fn a_tax_ledger_whose_gst_row_carries_a_rate_is_refused() {
    let answer = lab_rates_answer();
    let sales_row = &answer[lab_gst_row_span(&answer, "BRIDGE Svc 998313 5%")];
    assert!(sales_row.contains("<GSTRATE"));
    let slab_row = answer[lab_gst_row_span(&answer, "BRIDGE CGST 2.5%")].replace(
        "<GSTSLABRATES.LIST>       </GSTSLABRATES.LIST>",
        "<GSTSLABRATES.LIST><FROMVALUE>1</FROMVALUE></GSTSLABRATES.LIST>",
    );
    assert!(slab_row.contains("FROMVALUE"));
    for name in ["BRIDGE CGST 2.5%", "BRIDGE SGST 2.5%"] {
        for row in [sales_row, slab_row.as_str()] {
            let mut edited = answer.clone();
            edited.replace_range(lab_gst_row_span(&answer, name), row);
            let rates =
                wire::parse_ledger_rates(&edited, "6b43e498-430c-4d5c-bfef-d32e2ab93c85", &[name])
                    .unwrap();
            assert_eq!(
                tax_ledger_refusal(&rates[name], 2_500),
                Some(refusal_code("invoice_tax_ledger_gst_rate_unmeasured")),
                "{name}"
            );
        }
    }
}

/// The refusals of an invoice's tax that come from its ledgers, through the
/// whole classification: each names the ledger it concerns.
#[test]
fn the_tax_check_refuses_on_the_ledgers_doubts_and_names_them() {
    let refused = |change: &dyn Fn(&mut BTreeMap<String, LedgerFacts>)| {
        let mut facts = good_facts();
        change(&mut facts);
        classify_sales_invoice(&voucher(), &facts, RAJ, AS_OF).unwrap_err()
    };
    // The listing returned no row for the sales ledger.
    assert_eq!(
        refused(&|f| f.get_mut("Sales").unwrap().rates = None),
        vec![refuse_ledger(
            declared("invoice_sales_ledger_rate_unknown"),
            "Sales"
        )]
    );
    // A listing that holds rows, but none of the sales ledger: the lab's own,
    // read for this invoice's ledgers, which it does not carry.
    assert_eq!(
        refused(&|f| {
            let listed = lab_rates(&["Sales"]);
            f.get_mut("Sales").unwrap().rates = listed.get("Sales").cloned();
        }),
        vec![refuse_ledger(
            declared("invoice_sales_ledger_rate_unknown"),
            "Sales"
        )]
    );
    // A tax ledger that rounds, or whose own rate is not the sales ledger's.
    assert_eq!(
        refused(&|f| f
            .get_mut("Output SGST")
            .unwrap()
            .rates
            .as_mut()
            .unwrap()
            .rounding_limit = Some("1".into())),
        vec![refuse_ledger(
            declared("invoice_tax_ledger_rounding_unsupported"),
            "Output SGST"
        )]
    );
    // A tax ledger the listing did not return: its rate is not known, which
    // is not a rate that differs.
    assert_eq!(
        refused(&|f| f.get_mut("Output CGST").unwrap().rates = None),
        vec![refuse_ledger(
            declared("invoice_tax_ledger_rate_unknown"),
            "Output CGST"
        )]
    );
    assert_eq!(
        refused(&|f| f.get_mut("Output SGST").unwrap().rates = None),
        vec![refuse_ledger(
            declared("invoice_tax_ledger_rate_unknown"),
            "Output SGST"
        )]
    );
    // A tax ledger that was returned with another rate.
    assert_eq!(
        refused(&|f| f.get_mut("Output CGST").unwrap().rates = Some(lab_row("BRIDGE CGST 2.5%"))),
        vec![refuse_ledger(
            declared("invoice_tax_ledger_rate_mismatch"),
            "Output CGST"
        )]
    );
    // The lab's own 5 percent sales ledger with its 9 percent pair: both are
    // named. Its 2.5 percent pair, the same invoice, is admitted.
    let lab_five_percent = |half: &str| {
        let mut facts = good_facts();
        facts.get_mut("Sales").unwrap().rates = Some(lab_row("BRIDGE Svc 998313 5%"));
        set_tax_rates(&mut facts, half);
        let mut v = voucher();
        v.entries[2].amount = ImportAmount::parse("250.00").unwrap();
        v.entries[3].amount = ImportAmount::parse("250.00").unwrap();
        v.entries[0].amount = ImportAmount::parse("10500.00").unwrap();
        classify_sales_invoice(&v, &facts, RAJ, AS_OF_AUG)
    };
    assert_eq!(
        lab_five_percent("9").unwrap_err(),
        vec![
            refuse_ledger(declared("invoice_tax_ledger_rate_mismatch"), "Output CGST"),
            refuse_ledger(declared("invoice_tax_ledger_rate_mismatch"), "Output SGST"),
        ]
    );
    assert!(lab_five_percent("2.5").is_ok());
    // Two sales ledgers at two rates: one tax pair cannot carry both.
    let mut two = voucher();
    two.entries.truncate(1);
    two.entries.push(entry("Sales", "6000.00", EntrySide::Cr));
    two.entries.push(entry("Sales B", "4000.00", EntrySide::Cr));
    two.entries
        .push(entry("Output CGST", "900.00", EntrySide::Cr));
    two.entries
        .push(entry("Output SGST", "900.00", EntrySide::Cr));
    let mut facts = good_facts();
    facts.extend(facts_for(&[(
        "Sales B",
        &["Sales Accounts"],
        DutyHead::NotTax,
    )]));
    facts.get_mut("Sales B").unwrap().rates = Some(sales_rates("2.5", "5"));
    assert_eq!(
        classify_sales_invoice(&two, &facts, RAJ, AS_OF).unwrap_err(),
        vec![refuse(declared("invoice_sales_ledgers_rates_differ"))]
    );
}

// ---- Tally's GSTR-1 status of a posted invoice (10 Oct 2026, the pilot lab) ----

/// The lab's read-back of `BP/26-27/0010` with the four status fields and
/// `ISPOSTDATED`, the request the code renders (3 Nov 2026): Tally lists it as
/// included, not accepted as it stands, not post-dated.
const STATUS_INCLUDED: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-no.utf16le.xml"
);
/// The same request for `BP/26-27/0021` after its sales ledger's HSN/SAC was
/// set, the voucher untouched: uncertain.
const STATUS_UNCERTAIN: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-status-uncertain.utf16le.xml"
);
/// The same request for `BP/26-27/0021` once the voucher was saved again with
/// no change: included.
const STATUS_RESAVED: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-status-resaved.utf16le.xml"
);
/// The lab's read-back of `BP/26-27/0045`, keyed post-dated, by the same request
/// (3 Nov 2026): its three flags read included.
const STATUS_POST_DATED: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-post-dated-yes.utf16le.xml"
);
/// The read-back of `BP/26-27/0010` the invoice round took (9 Oct 2026), whose
/// request asked for no status field.
const STATUS_NOT_ASKED: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-after-post.utf16le.xml"
);
/// The same field list as the read-back for three numbers at once:
/// `BP/26-27/0002` uncertain, `0010` included, `0016` accepted as it stands.
const STATUS_THREE: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/gst-status/pilot-lab-gst-status-three-vouchers.utf16le.xml"
);
const STATUS_TAGS: [&str; 5] = [
    "VCHGSTSTATUSISINCLUDED",
    "VCHGSTSTATUSISUNCERTAIN",
    "VCHGSTSTATUSISEXCLUDED",
    "ISGSTOVERRIDDEN",
    "ISPOSTDATED",
];

/// DERIVED, not Tally's bytes: a read-back from before the request named
/// `ISPOSTDATED`, with Tally's `No` for it added once to each voucher (counted),
/// where the 3 Nov answers carry it: straight after `VCHGSTSTATUSISEXCLUDED`,
/// with nothing else changed.
fn with_post_dated_no(bytes: &[u8]) -> String {
    let xml = utf16le(bytes);
    assert!(!xml.contains("<ISPOSTDATED"));
    let close = "</VCHGSTSTATUSISEXCLUDED>";
    assert_eq!(xml.matches(close).count(), xml.matches("<VOUCHER ").count());
    xml.replace(
        close,
        &format!("{close}\r\n     <ISPOSTDATED TYPE=\"Logical\">No</ISPOSTDATED>"),
    )
}

fn utf16le(bytes: &[u8]) -> String {
    assert_eq!(bytes.len() % 2, 0, "UTF-16LE is whole code units");
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// The one element `tag` of `xml`, from its open tag to its close tag.
fn status_element<'a>(xml: &'a str, tag: &str) -> &'a str {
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

/// The four status elements of the lab's read-back of an included invoice, as
/// Tally wrote them.
fn included_status_elements() -> String {
    let xml = utf16le(STATUS_INCLUDED);
    STATUS_TAGS
        .iter()
        .map(|tag| status_element(&xml, tag))
        .collect()
}

/// `xml` with the text of its one `tag` element set to `value`.
fn with_flag(xml: &str, tag: &str, value: &str) -> String {
    let element = status_element(xml, tag);
    let text_at = element.find('>').unwrap() + 1;
    let text_end = element.rfind("</").unwrap();
    let edited = format!("{}{value}{}", &element[..text_at], &element[text_end..]);
    xml.replacen(element, &edited, 1)
}

/// `xml` without its one `tag` element.
fn without(xml: &str, tag: &str) -> String {
    let element = status_element(xml, tag).to_string();
    xml.replacen(&element, "", 1)
}

fn codes_of(fields: &BTreeMap<String, String>) -> Vec<&'static str> {
    codes_of_class(InvoiceClass::Sales, fields)
}

fn codes_of_class(class: InvoiceClass, fields: &BTreeMap<String, String>) -> Vec<&'static str> {
    gst_status_differences(class, fields)
        .into_iter()
        .map(GstStatusDifference::code)
        .collect()
}

/// The status codes and the shown status of the one voucher a read-back answer
/// holds, for an invoice of `class`.
fn class_status(xml: &str, class: InvoiceClass) -> (Vec<&'static str>, Option<serde_json::Value>) {
    match wire::parse_invoice_readback(xml).unwrap() {
        wire::Readback::One(read) => (
            codes_of_class(class, &read.fields),
            gst_status_shown(class, &read.fields),
        ),
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// The GST status comparison takes the invoice's class (#628). For a Purchase
/// alone, uncertain is not a difference and is shown beside the row; every
/// other finding is a difference for a Purchase as for Sales and the notes,
/// and Sales and the notes keep uncertain a difference. DERIVED from the lab's
/// captured read-backs, each edited only in its flags (counted).
#[test]
fn only_a_purchase_lets_an_uncertain_status_stand() {
    let uncertain = with_post_dated_no(STATUS_UNCERTAIN);
    let included = utf16le(STATUS_INCLUDED);
    let excluded = with_flag(
        &with_flag(&included, "VCHGSTSTATUSISINCLUDED", "No"),
        "VCHGSTSTATUSISEXCLUDED",
        "Yes",
    );
    let (codes, shown) = class_status(&uncertain, InvoiceClass::Purchase);
    assert!(codes.is_empty(), "{codes:?}");
    let shown = shown.expect("an uncertain Purchase shows its status");
    assert_eq!(shown["status"], "uncertain");
    assert_eq!(
        shown["note"].as_str(),
        Some(PURCHASE_GST_STATUS_UNCERTAIN_NOTE)
    );
    for class in [
        InvoiceClass::Sales,
        InvoiceClass::CreditNote,
        InvoiceClass::DebitNote,
    ] {
        assert_eq!(
            class_status(&uncertain, class),
            (vec!["gst_status_uncertain"], None),
            "{class:?}"
        );
    }
    for class in [
        InvoiceClass::Sales,
        InvoiceClass::CreditNote,
        InvoiceClass::DebitNote,
        InvoiceClass::Purchase,
    ] {
        for (xml, code) in [
            (excluded.clone(), "gst_status_excluded"),
            (
                with_flag(&included, "VCHGSTSTATUSISINCLUDED", "No"),
                "gst_status_not_in_return",
            ),
            (utf16le(STATUS_POST_DATED), "gst_status_post_dated"),
            (
                with_flag(&included, "ISGSTOVERRIDDEN", "Yes"),
                "gst_status_overridden",
            ),
            (
                with_flag(&included, "VCHGSTSTATUSISUNCERTAIN", "Yes"),
                "gst_status_unreadable",
            ),
            (utf16le(STATUS_NOT_ASKED), "gst_status_not_reported"),
        ] {
            assert_eq!(
                class_status(&xml, class),
                (vec![code], None),
                "{class:?} {code}"
            );
        }
        assert_eq!(class_status(&included, class), (vec![], None), "{class:?}");
    }
    // Uncertain and accepted together: the acceptance stays a difference for
    // a Purchase, and the uncertain status is still shown.
    let both = with_flag(&uncertain, "ISGSTOVERRIDDEN", "Yes");
    let (codes, shown) = class_status(&both, InvoiceClass::Purchase);
    assert_eq!(codes, ["gst_status_overridden"]);
    assert!(shown.is_some());
}

/// The status codes of the one voucher a read-back answer holds.
fn status_codes(xml: &str) -> Vec<&'static str> {
    match wire::parse_invoice_readback(xml).unwrap() {
        wire::Readback::One(read) => codes_of(&read.fields),
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// Each voucher's number and status codes, each voucher's fields read as the
/// read-back reads its one voucher's.
fn status_codes_by_number(xml: &str) -> Vec<(String, Vec<&'static str>)> {
    wire::rows(xml, "VOUCHER")
        .unwrap()
        .iter()
        .map(|row| {
            let fields = wire::readback_fields(row).unwrap();
            (fields["VOUCHERNUMBER"].clone(), codes_of(&fields))
        })
        .collect()
}

/// Every state the lab's answers show, each read by the read-back's own parse
/// and the GST status read's readings: included (twice, one after a re-save),
/// uncertain, accepted as it stands and not in the return. Only included and not
/// accepted is clean.
#[test]
fn each_gstr_1_status_the_lab_answered_reads_as_its_own_code() {
    assert_eq!(status_codes(&utf16le(STATUS_INCLUDED)), Vec::<&str>::new());
    // A post-dated invoice reads included on its three flags and is not clean.
    assert_eq!(
        status_codes(&utf16le(STATUS_POST_DATED)),
        ["gst_status_post_dated"]
    );
    assert_eq!(
        status_codes(&with_post_dated_no(STATUS_UNCERTAIN)),
        ["gst_status_uncertain"]
    );
    // The ledger's HSN/SAC alone left it uncertain; saving the voucher again
    // (AlterID 34 to 35) made it included.
    assert_eq!(
        status_codes(&with_post_dated_no(STATUS_RESAVED)),
        Vec::<&str>::new()
    );
    let number_and_alter_id = |bytes: &[u8]| match wire::parse_invoice_readback(&utf16le(bytes)) {
        Ok(wire::Readback::One(read)) => (
            read.fields["VOUCHERNUMBER"].clone(),
            read.fields["ALTERID"].clone(),
        ),
        other => panic!("one voucher expected, got {other:?}"),
    };
    assert_eq!(
        number_and_alter_id(STATUS_UNCERTAIN),
        ("BP/26-27/0021".to_string(), "34".to_string())
    );
    assert_eq!(
        number_and_alter_id(STATUS_RESAVED),
        ("BP/26-27/0021".to_string(), "35".to_string())
    );
    assert_eq!(
        status_codes_by_number(&with_post_dated_no(STATUS_THREE)),
        [
            ("BP/26-27/0002".to_string(), vec!["gst_status_uncertain"]),
            ("BP/26-27/0010".to_string(), vec![]),
            ("BP/26-27/0016".to_string(), vec!["gst_status_overridden"]),
        ]
    );
    // The same codes reach the invoice's differences after its own fields.
    let v = observed_voucher();
    let uncertain = with_post_dated_no(STATUS_UNCERTAIN);
    let mut flagged = readback_xml(&v);
    for tag in STATUS_TAGS {
        flagged = flagged.replacen(
            status_element(&readback_xml(&v), tag),
            status_element(&uncertain, tag),
            1,
        );
    }
    assert_eq!(differences(&v, &flagged), vec!["gst_status_uncertain"]);
}

/// An answer that carries no status field is one difference, never a pass and
/// never two: the read-back the invoice round took before the fields were asked
/// for says `gst_status_not_reported` once, although both of the status read's
/// readings (the three flags and the override flag) report it.
#[test]
fn status_fields_that_did_not_come_back_are_one_difference_never_a_pass() {
    let not_asked = utf16le(STATUS_NOT_ASKED);
    assert!(STATUS_TAGS.iter().all(|tag| !not_asked.contains(tag)));
    assert_eq!(status_codes(&not_asked), ["gst_status_not_reported"]);
    // DERIVED, not Tally's bytes: edited in one place each (counted), from the
    // included answer: no capture lacks a single field.
    let included = utf16le(STATUS_INCLUDED);
    assert_eq!(
        status_codes(&without(&included, "ISGSTOVERRIDDEN")),
        ["gst_status_not_reported"]
    );
    assert_eq!(
        status_codes(&without(&included, "ISPOSTDATED")),
        ["gst_status_not_reported"]
    );
    assert_eq!(
        status_codes(&without(&included, "VCHGSTSTATUSISUNCERTAIN")),
        ["gst_status_unreadable"]
    );
    assert_eq!(
        status_codes(&without(
            &without(&included, "VCHGSTSTATUSISUNCERTAIN"),
            "ISGSTOVERRIDDEN"
        )),
        ["gst_status_unreadable", "gst_status_not_reported"]
    );
    // An empty flag came back as nothing, so it is read as one not reported.
    assert_eq!(
        status_codes(&with_flag(&included, "ISGSTOVERRIDDEN", "")),
        ["gst_status_not_reported"]
    );
}

/// DERIVED, not Tally's bytes: the states no capture shows, each from a
/// captured answer edited in one place (the flag's text, counted): excluded (never observed), not in the
/// return, post-dated alongside a cancel, uncertain and accepted together, two flags Yes, and a value that
/// is neither Yes nor No.
#[test]
fn a_state_no_capture_shows_is_read_from_a_captured_answer_edited_in_one_place() {
    let included = utf16le(STATUS_INCLUDED);
    let excluded = with_flag(
        &with_flag(&included, "VCHGSTSTATUSISINCLUDED", "No"),
        "VCHGSTSTATUSISEXCLUDED",
        "Yes",
    );
    assert_eq!(status_codes(&excluded), ["gst_status_excluded"]);
    assert_eq!(
        status_codes(&with_flag(&included, "VCHGSTSTATUSISINCLUDED", "No")),
        ["gst_status_not_in_return"]
    );
    assert_eq!(
        status_codes(&with_flag(
            &utf16le(STATUS_POST_DATED),
            "ISCANCELLED",
            "Yes"
        )),
        ["gst_status_unreadable"]
    );
    assert_eq!(
        status_codes(&with_flag(
            &with_post_dated_no(STATUS_UNCERTAIN),
            "ISGSTOVERRIDDEN",
            "Yes"
        )),
        ["gst_status_uncertain", "gst_status_overridden"]
    );
    assert_eq!(
        status_codes(&with_flag(&included, "VCHGSTSTATUSISUNCERTAIN", "Yes")),
        ["gst_status_unreadable"]
    );
    assert_eq!(
        status_codes(&with_flag(&included, "ISGSTOVERRIDDEN", "Unknown")),
        ["gst_status_unreadable"]
    );
}

// ---- The HSN/SAC Tally used for each sales line (10 Oct 2026, the pilot lab) ----

/// The five elements of a ledger entry that say which HSN/SAC Tally used and
/// where it took it from.
const HSN_TAGS: [&str; 5] = [
    "HSNSOURCETYPE",
    "HSNLEDGERSOURCE",
    "HSNGROUPSOURCE",
    "GSTHSNNAME",
    "GSTHSNINFERAPPLICABILITY",
];

/// The one ledger entry of `xml` on `ledger`, from its open tag to its close tag.
fn leg_of<'a>(xml: &'a str, ledger: &str) -> &'a str {
    let name = format!(">{ledger}</LEDGERNAME>");
    assert_eq!(xml.matches(&name).count(), 1, "one leg on {ledger}");
    let at = xml.find(&name).unwrap();
    let start = xml[..at].rfind("<ALLLEDGERENTRIES.LIST>").unwrap();
    let close = "</ALLLEDGERENTRIES.LIST>";
    &xml[start..at + xml[at..].find(close).unwrap() + close.len()]
}

/// The one `tag` element of `leg`, written empty (`<TAG/>`) or with its text.
fn leg_element<'a>(leg: &'a str, tag: &str) -> &'a str {
    let empty = format!("<{tag}/>");
    let open = format!("<{tag}>");
    match (leg.matches(&empty).count(), leg.matches(&open).count()) {
        (1, 0) => &leg[leg.find(&empty).unwrap()..][..empty.len()],
        (0, 1) => {
            let start = leg.find(&open).unwrap();
            let close = format!("</{tag}>");
            &leg[start..start + leg[start..].find(&close).unwrap() + close.len()]
        }
        other => panic!("one {tag} expected, found {other:?}"),
    }
}

/// `xml` with the `tag` element of the leg on `ledger` replaced by `element`
/// (empty text to remove it), nothing else changed.
fn with_leg_element(xml: &str, ledger: &str, tag: &str, element: &str) -> String {
    let leg = leg_of(xml, ledger);
    let edited = leg.replacen(leg_element(leg, tag), element, 1);
    assert_ne!(edited, leg, "{ledger} {tag}");
    xml.replacen(leg, &edited, 1)
}

/// The five HSN/SAC elements of the first sales line of the lab's read-back of
/// `BP/26-27/0010`, as Tally wrote them: code 998313, from its own ledger.
fn resolved_hsn_elements() -> String {
    let xml = utf16le(STATUS_INCLUDED);
    let leg = leg_of(&xml, SVC_998313);
    HSN_TAGS.iter().map(|tag| leg_element(leg, tag)).collect()
}

/// A Sales invoice of the pilot lab's `BRIDGE Sales` type to its walk-in
/// customer, as a build records it, written from what the lab's read-back says
/// the voucher holds.
fn pilot_invoice(
    (number, date): (&str, &str),
    total: &str,
    credits: &[(&str, &str)],
    sales: &[&str],
) -> ImportVoucher {
    let mut entries = vec![entry("BRIDGE Walk-in", total, EntrySide::Dr)];
    entries.extend(
        credits
            .iter()
            .map(|(ledger, amount)| entry(ledger, amount, EntrySide::Cr)),
    );
    ImportVoucher {
        bridge_txn_id: "pilot".to_string(),
        date: bridge_tally_core::TallyDate::parse(date).expect("a pilot date"),
        voucher_type: VoucherType::Sales,
        narration: None,
        reference: None,
        voucher_number: Some(number.to_string()),
        invoice: Some(InvoiceDetail {
            voucher_type_name: "BRIDGE Sales".to_string(),
            place_of_supply: RAJ.to_string(),
            round_off_ledger: credits
                .iter()
                .find(|(ledger, _)| *ledger == "BRIDGE Round Off")
                .map(|(ledger, _)| ledger.to_string()),
            e_invoice: None,
            original_invoice: None,
            supplier_bill_date: None,
            observed: Some(InvoiceObserved {
                voucher_type_guid: "6b43e498-430c-4d5c-bfef-d32e2ab93c85-000000ce".to_string(),
                party_gstin: None,
                party_state: RAJ.to_string(),
                party_registration_type: "Unregistered/Consumer".to_string(),
                party_bill_wise: false,
                company_state: RAJ.to_string(),
                sales_ledgers: sales.iter().map(|ledger| ledger.to_string()).collect(),
                hsn_warnings: Vec::new(),
                supplier_ledger_months: Vec::new(),
            }),
        }),
        entries,
    }
}

const SVC_998313: &str = "BRIDGE Svc 998313 5%";
const SVC_998314: &str = "BRIDGE Svc 998314 5%";
const SVC_998315: &str = "BRIDGE Svc 998315 5%";

/// `BP/26-27/0010` as the pilot replay builds and posts it.
fn pilot_0010() -> ImportVoucher {
    pilot_invoice(
        ("BP/26-27/0010", "20260801"),
        "1051.00",
        &[
            (SVC_998313, "600.40"),
            (SVC_998314, "400.40"),
            ("BRIDGE CGST 2.5%", "25.02"),
            ("BRIDGE SGST 2.5%", "25.02"),
            ("BRIDGE Round Off", "0.16"),
        ],
        &[SVC_998313, SVC_998314],
    )
}

/// `BP/26-27/0021`, three sales lines on three sibling ledgers. Its read-backs
/// carry no reference, so a build's expectation differs there as well.
fn pilot_0021() -> ImportVoucher {
    pilot_invoice(
        ("BP/26-27/0021", "20260805"),
        "315.30",
        &[
            (SVC_998313, "100.10"),
            (SVC_998314, "100.10"),
            (SVC_998315, "100.10"),
            ("BRIDGE CGST 2.5%", "7.50"),
            ("BRIDGE SGST 2.5%", "7.50"),
        ],
        &[SVC_998313, SVC_998314, SVC_998315],
    )
}

/// The differences and the sales-line evidence of a read-back answer, as a
/// post reads them.
/// Each answer it judges was answered before the request fetched the
/// registration, so `with_registration` adds it.
fn hsn_outcome(v: &ImportVoucher, xml: &str) -> (Vec<String>, Vec<serde_json::Value>) {
    let date = v.date.as_str().to_string();
    let xml = with_registration(xml);
    let (differences, _, _, lines, _) =
        readback_outcome(wire::parse_invoice_readback(&xml), v, &date);
    (differences, lines)
}

/// One sales line's evidence: Tally used `code` from the line's own ledger, or
/// gave no code and no source.
fn line_evidence(ledger: &str, code: Option<&str>) -> serde_json::Value {
    let name = |text: &str| json!(crate::agent::party_name(text));
    json!({
        "ledger": name(ledger),
        "hsn_code": code,
        "hsn_source_type": code.map(|_| "Ledger"),
        "hsn_ledger_source": code.map(|_| name(ledger)),
        "hsn_group_source": null,
        "hsn_resolved": code.is_some(),
    })
}

/// The leg of a parsed read-back on `ledger`.
fn read_leg(xml: &str, ledger: &str) -> wire::ReadLeg {
    match wire::parse_invoice_readback(xml).unwrap() {
        wire::Readback::One(read) => read
            .legs
            .into_iter()
            .find(|leg| leg.ledger == ledger)
            .unwrap(),
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// #691: `BP/26-27/0021` read while Tally's GSTR-1 listed it as uncertain: its
/// third sales line carries the HSN/SAC elements empty (the applicability alone
/// filled), the other two carry their codes from their own ledgers. It is
/// divergent with `invoice_line_hsn_unresolved`, and the evidence names the
/// line: `BRIDGE Svc 998315 5%`, with no code.
#[test]
fn a_sales_line_tally_filled_no_hsn_for_is_divergent_and_named() {
    let uncertain = with_post_dated_no(STATUS_UNCERTAIN);
    let (differences, lines) = hsn_outcome(&pilot_0021(), &uncertain);
    assert_eq!(
        differences,
        [
            "REFERENCE",
            "REFERENCEDATE",
            "invoice_line_hsn_unresolved",
            "gst_status_uncertain"
        ]
    );
    assert_eq!(
        lines,
        [
            line_evidence(SVC_998313, Some("998313")),
            line_evidence(SVC_998314, Some("998314")),
            line_evidence(SVC_998315, None),
        ]
    );
    // What the parse read on that line: present and empty, never absent.
    let empty = wire::EntryText::Empty;
    assert_eq!(
        read_leg(&uncertain, SVC_998315).hsn,
        wire::LegHsn {
            code: empty.clone(),
            source_type: empty.clone(),
            ledger_source: empty.clone(),
            group_source: empty,
            applicability: wire::EntryText::Text("As per Masters/Company".into()),
        }
    );
}

/// The same voucher once it was saved again (AlterID 35), and `BP/26-27/0010`:
/// every sales line names its code and its ledger, and nothing differs for
/// this check. The party, tax and round-off legs carry the elements empty and
/// are not judged.
#[test]
fn every_sales_line_with_a_code_and_a_source_is_clean_and_shown() {
    let (differences, lines) = hsn_outcome(&pilot_0021(), &with_post_dated_no(STATUS_RESAVED));
    assert_eq!(differences, ["REFERENCE", "REFERENCEDATE"]);
    assert_eq!(
        lines,
        [
            line_evidence(SVC_998313, Some("998313")),
            line_evidence(SVC_998314, Some("998314")),
            line_evidence(SVC_998315, Some("998315")),
        ]
    );
    let included = utf16le(STATUS_INCLUDED);
    let (differences, lines) = hsn_outcome(&pilot_0010(), &included);
    assert_eq!(differences, Vec::<String>::new());
    assert_eq!(
        lines,
        [
            line_evidence(SVC_998313, Some("998313")),
            line_evidence(SVC_998314, Some("998314")),
        ]
    );
    for ledger in ["BRIDGE Walk-in", "BRIDGE CGST 2.5%", "BRIDGE Round Off"] {
        assert!(!read_leg(&included, ledger).hsn.resolved(), "{ledger}");
    }
}

/// DERIVED, not Tally's bytes: the states no capture shows, each from the
/// re-saved read-back of `BP/26-27/0021` edited in one place (counted) on its third sales line: a source with
/// no code, a code with no source, the five elements not returned at all, and
/// a code behind a control-character reference (cleaned as every other
/// value). Only a code and a source together are clean.
#[test]
fn a_sales_line_missing_its_code_or_its_source_is_unresolved() {
    let resaved = with_post_dated_no(STATUS_RESAVED);
    let unresolved = |xml: &str| {
        let (differences, lines) = hsn_outcome(&pilot_0021(), xml);
        assert_eq!(lines[2]["hsn_resolved"], false, "{lines:?}");
        differences
    };
    let expected = ["REFERENCE", "REFERENCEDATE", "invoice_line_hsn_unresolved"];
    let no_code = with_leg_element(&resaved, SVC_998315, "GSTHSNNAME", "<GSTHSNNAME/>");
    assert_eq!(unresolved(&no_code), expected);
    assert_eq!(
        read_leg(&no_code, SVC_998315).hsn.source_type,
        wire::EntryText::Text("Ledger".into())
    );
    let no_source = with_leg_element(&resaved, SVC_998315, "HSNSOURCETYPE", "<HSNSOURCETYPE/>");
    assert_eq!(unresolved(&no_source), expected);
    assert_eq!(
        read_leg(&no_source, SVC_998315).hsn.code,
        wire::EntryText::Text("998315".into())
    );
    let absent = HSN_TAGS.iter().fold(resaved.clone(), |xml, tag| {
        with_leg_element(&xml, SVC_998315, tag, "")
    });
    assert_eq!(unresolved(&absent), expected);
    let gone = wire::EntryText::Absent;
    assert_eq!(
        read_leg(&absent, SVC_998315).hsn,
        wire::LegHsn {
            code: gone.clone(),
            source_type: gone.clone(),
            ledger_source: gone.clone(),
            group_source: gone.clone(),
            applicability: gone,
        }
    );
    // A control-character reference alone is no value; before a code it is
    // not part of it.
    let marked_empty = with_leg_element(
        &resaved,
        SVC_998315,
        "GSTHSNNAME",
        "<GSTHSNNAME>&#4;</GSTHSNNAME>",
    );
    assert_eq!(unresolved(&marked_empty), expected);
    let marked = with_leg_element(
        &resaved,
        SVC_998315,
        "GSTHSNNAME",
        "<GSTHSNNAME>&#4; 998315</GSTHSNNAME>",
    );
    assert_eq!(
        read_leg(&marked, SVC_998315).hsn.code,
        wire::EntryText::Text("998315".into())
    );
    assert_eq!(
        hsn_outcome(&pilot_0021(), &marked).0,
        ["REFERENCE", "REFERENCEDATE"]
    );
    // An element Tally wrote twice on a leg fails the read, never picks one.
    let twice = with_leg_element(
        &resaved,
        SVC_998315,
        "GSTHSNNAME",
        "<GSTHSNNAME>998315</GSTHSNNAME><GSTHSNNAME/>",
    );
    assert_eq!(
        wire::parse_invoice_readback(&twice),
        Err(InvoiceReadCode::FieldRepeated)
    );
}

// ---- A stock item under a sales line (row 1379-IT, 10 Nov 2026, the pilot lab) ----

/// Row 1379-IT's read-back answer, as Tally sent it
/// (`pilot-lab-invoice-readback-item-line.utf16le.xml`, captured from
/// `lab/1379-it-answers` at a5b9d603, `answers/a-s4r-R-0093.xml`).
const ITEM_LINE_READBACK: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-item-line.utf16le.xml"
);

/// One stock item under a sales leg, with the structure of row 1379-IT's
/// read-back answer for an amount-only item line (`ITEM_LINE_READBACK`): the
/// item; the HSN/SAC Tally filled on the item line, from the ledger, and not
/// on the leg; the line's side; an empty rate; the amount; empty quantities;
/// and one batch allocation Tally added for the book's one godown. DERIVED,
/// not Tally's bytes: only the elements the parse reads, in that answer's
/// order, with this leg's ledger and amount, so that the off-form cases below
/// can each change one of them on `BP/26-27/0010`'s answer.
fn item_allocation(ledger: &str, amount: &str) -> String {
    format!(
        "<INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>BRIDGE Item A</STOCKITEMNAME>\
         <HSNSOURCETYPE>Ledger</HSNSOURCETYPE><HSNLEDGERSOURCE>{ledger}</HSNLEDGERSOURCE>\
         <HSNGROUPSOURCE/><GSTHSNNAME>998313</GSTHSNNAME>\
         <GSTHSNINFERAPPLICABILITY>As per Masters/Company</GSTHSNINFERAPPLICABILITY>\
         <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><RATE/><AMOUNT>{amount}</AMOUNT>\
         <ACTUALQTY/><BILLEDQTY/><BATCHALLOCATIONS.LIST><GODOWNNAME>Main Location</GODOWNNAME>\
         <BATCHNAME>Primary Batch</BATCHNAME><AMOUNT>{amount}</AMOUNT><ACTUALQTY/><BILLEDQTY/>\
         </BATCHALLOCATIONS.LIST></INVENTORYALLOCATIONS.LIST>"
    )
}

/// The lab's read-back of `BP/26-27/0010` with its first sales line made an
/// item line the way row 1379-IT's answer held one: the leg's own five
/// HSN/SAC elements written empty, and `allocation` under the leg where that
/// answer put it (after `INPUTCRALLOCS.LIST`).
fn as_item_line(allocation: &str) -> String {
    let xml = HSN_TAGS.iter().fold(utf16le(STATUS_INCLUDED), |xml, tag| {
        let empty = format!("<{tag}/>");
        if leg_element(leg_of(&xml, SVC_998313), tag) == empty {
            return xml;
        }
        with_leg_element(&xml, SVC_998313, tag, &empty)
    });
    let leg = leg_of(&xml, SVC_998313);
    let anchor = "<DUTYHEADDETAILS.LIST>";
    assert_eq!(leg.matches(anchor).count(), 1);
    let edited = leg.replacen(anchor, &format!("{allocation}{anchor}"), 1);
    xml.replacen(leg, &edited, 1)
}

/// On Tally's own bytes: row 1379-IT's read-back of `BP/26-27/0093`, whose one
/// sales line holds one stock item, reads that item under its leg, with the
/// HSN/SAC Tally filled on the item line and the batch Tally added, while the
/// leg's own HSN/SAC is empty. No other leg holds an item.
#[test]
fn the_captured_item_line_reads_back_as_one_item_under_its_leg() {
    let xml = utf16le(ITEM_LINE_READBACK);
    let leg = read_leg(&xml, SVC_998313);
    assert_eq!(leg.hsn.code, wire::EntryText::Empty);
    let text = |value: &str| wire::EntryText::Text(value.into());
    let empty = wire::EntryText::Empty;
    assert_eq!(
        leg.items,
        wire::LegItems::One(Box::new(wire::ReadItem {
            item: text("BRIDGE Item A"),
            deemed_positive: text("No"),
            amount: text("1000.80"),
            rate: empty.clone(),
            actual_qty: empty.clone(),
            billed_qty: empty.clone(),
            batches: vec![(
                Some("Main Location".into()),
                Some("Primary Batch".into()),
                "1000.80".into()
            )],
            hsn: wire::LegHsn {
                code: text("998313"),
                source_type: text("Ledger"),
                ledger_source: text(SVC_998313),
                group_source: empty,
                applicability: text("As per Masters/Company"),
            },
        }))
    );
    assert!(leg.line_hsn().resolved());
    for other in ["BRIDGE CGST 2.5%", "BRIDGE SGST 2.5%", "BRIDGE Round Off"] {
        assert_eq!(read_leg(&xml, other).items, wire::LegItems::None, "{other}");
    }
}

/// The item line reads back under its leg, and its HSN/SAC is the one Tally
/// filled on the item line: the leg's own elements are empty, as row 1379-IT
/// found, so reading them alone would call the line unresolved. The build
/// sends no item line yet, so the item is a difference of its own, and the
/// only one.
#[test]
fn an_item_line_reads_back_under_its_leg_with_the_items_hsn() {
    let xml = as_item_line(&item_allocation(SVC_998313, "600.40"));
    let leg = read_leg(&xml, SVC_998313);
    assert_eq!(leg.hsn.code, wire::EntryText::Empty);
    let text = |value: &str| wire::EntryText::Text(value.into());
    let empty = wire::EntryText::Empty;
    assert_eq!(
        leg.items,
        wire::LegItems::One(Box::new(wire::ReadItem {
            item: text("BRIDGE Item A"),
            deemed_positive: text("No"),
            amount: text("600.40"),
            rate: empty.clone(),
            actual_qty: empty.clone(),
            billed_qty: empty.clone(),
            batches: vec![(
                Some("Main Location".into()),
                Some("Primary Batch".into()),
                "600.40".into()
            )],
            hsn: wire::LegHsn {
                code: text("998313"),
                source_type: text("Ledger"),
                ledger_source: text(SVC_998313),
                group_source: empty,
                applicability: text("As per Masters/Company"),
            },
        }))
    );
    assert!(leg.line_hsn().resolved());
    assert_eq!(
        read_leg(&xml, SVC_998314).items,
        wire::LegItems::None,
        "the other sales line holds no item"
    );
    let (differences, lines) = hsn_outcome(&pilot_0010(), &xml);
    assert_eq!(differences, ["invoice_line_item_not_sent"]);
    assert_eq!(
        lines,
        [
            line_evidence(SVC_998313, Some("998313")),
            line_evidence(SVC_998314, Some("998314")),
        ]
    );
}

/// DERIVED, not Tally's bytes: the committed clean read-back of
/// `BP/26-27/0010`, with only this batch-only inventory list added under its
/// first sales leg, whose own resolved ledger HSN/SAC is left in place.
#[test]
fn an_inventory_list_with_only_unmodelled_content_is_not_clean() {
    let allocation = "<INVENTORYALLOCATIONS.LIST><BATCHALLOCATIONS.LIST>\
         <GODOWNNAME>Main Location</GODOWNNAME><BATCHNAME>Primary Batch</BATCHNAME>\
         <AMOUNT>600.40</AMOUNT></BATCHALLOCATIONS.LIST></INVENTORYALLOCATIONS.LIST>";
    let xml = utf16le(STATUS_INCLUDED);
    assert_eq!(hsn_outcome(&pilot_0010(), &xml).0, Vec::<String>::new());
    let leg = leg_of(&xml, SVC_998313);
    let anchor = "<DUTYHEADDETAILS.LIST>";
    assert_eq!(leg.matches(anchor).count(), 1);
    let edited = leg.replacen(anchor, &format!("{allocation}{anchor}"), 1);
    let xml = xml.replacen(leg, &edited, 1);
    let differences = hsn_outcome(&pilot_0010(), &xml).0;
    assert_eq!(differences, ["invoice_readback_unreadable"]);
}

/// DERIVED, each from the item line above edited in one place: a rate, an
/// amount that is not the leg's, no batch allocation, a smaller, larger or
/// unparsable batch amount, two items under one leg, and a whitespace-only
/// list, which holds no item.
#[test]
fn an_item_line_off_the_measured_form_is_named() {
    let measured = item_allocation(SVC_998313, "600.40");
    let differences = |allocation: &str| hsn_outcome(&pilot_0010(), &as_item_line(allocation)).0;
    let edit = |old: &str, new: &str| {
        assert_eq!(measured.matches(old).count(), 1, "{old}");
        measured.replacen(old, new, 1)
    };
    assert_eq!(
        differences(&edit("<RATE/>", "<RATE>600.40</RATE>")),
        ["invoice_line_item_not_sent", "invoice_line_item_differs"]
    );
    assert_eq!(
        differences(&item_allocation(SVC_998313, "600.00")),
        ["invoice_line_item_not_sent", "invoice_line_item_differs"]
    );
    let batch_start = measured.find("<BATCHALLOCATIONS.LIST>").unwrap();
    let batch_end = measured.find("</INVENTORYALLOCATIONS.LIST>").unwrap();
    assert_eq!(
        differences(&edit(&measured[batch_start..batch_end], "")),
        ["invoice_line_item_not_sent", "invoice_line_item_batch"]
    );
    let batch_amount = |amount: &str| {
        edit(
            "<AMOUNT>600.40</AMOUNT><ACTUALQTY/><BILLEDQTY/></BATCHALLOCATIONS.LIST>",
            &format!("<AMOUNT>{amount}</AMOUNT><ACTUALQTY/><BILLEDQTY/></BATCHALLOCATIONS.LIST>"),
        )
    };
    for amount in ["600.00", "600.80", "not-a-number"] {
        assert_eq!(
            differences(&batch_amount(amount)),
            ["invoice_line_item_not_sent", "invoice_line_item_batch"],
            "{amount}"
        );
    }
    let two = as_item_line(&measured.repeat(2));
    assert_eq!(read_leg(&two, SVC_998313).items, wire::LegItems::Several);
    assert_eq!(
        hsn_outcome(&pilot_0010(), &two).0,
        [
            "invoice_line_hsn_unresolved",
            "invoice_line_item_not_sent",
            "invoice_line_items_several"
        ]
    );
    let blank = as_item_line("<INVENTORYALLOCATIONS.LIST>      </INVENTORYALLOCATIONS.LIST>");
    assert_eq!(read_leg(&blank, SVC_998313).items, wire::LegItems::None);
    assert_eq!(
        hsn_outcome(&pilot_0010(), &blank).0,
        ["invoice_line_hsn_unresolved"]
    );
}

/// DERIVED, not Tally's bytes: the measured item line edited in one place,
/// with its side the opposite of its leg's.
#[test]
fn an_item_whose_side_is_not_its_legs_differs() {
    let measured = item_allocation(SVC_998313, "600.40");
    let edited = measured.replacen(
        "<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>",
        "<ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE>",
        1,
    );
    assert_ne!(edited, measured);
    assert_eq!(
        hsn_outcome(&pilot_0010(), &as_item_line(&edited)).0,
        ["invoice_line_item_not_sent", "invoice_line_item_differs"]
    );
}

/// DERIVED, not Tally's bytes: the measured item line edited in one place for
/// each case, with an actual or billed quantity where the measured line's is
/// empty.
#[test]
fn an_item_with_a_quantity_differs() {
    let measured = item_allocation(SVC_998313, "600.40");
    for (tag, value) in [("ACTUALQTY", "1"), ("BILLEDQTY", "1")] {
        let old = "<AMOUNT>600.40</AMOUNT><ACTUALQTY/><BILLEDQTY/><BATCHALLOCATIONS.LIST>";
        assert_eq!(measured.matches(old).count(), 1);
        let new = match tag {
            "ACTUALQTY" => format!("<AMOUNT>600.40</AMOUNT><ACTUALQTY>{value}</ACTUALQTY><BILLEDQTY/><BATCHALLOCATIONS.LIST>"),
            _ => format!("<AMOUNT>600.40</AMOUNT><ACTUALQTY/><BILLEDQTY>{value}</BILLEDQTY><BATCHALLOCATIONS.LIST>"),
        };
        let edited = measured.replacen(old, &new, 1);
        assert_eq!(
            hsn_outcome(&pilot_0010(), &as_item_line(&edited)).0,
            ["invoice_line_item_not_sent", "invoice_line_item_differs"],
            "{tag}"
        );
    }
}

/// DERIVED, not Tally's bytes: the measured item line edited in one place for
/// each case, with an empty godown name, an empty batch name, or a second
/// batch allocation.
#[test]
fn an_item_batch_must_name_a_godown_and_a_batch_and_be_alone() {
    let measured = item_allocation(SVC_998313, "600.40");
    let edit = |old: &str, new: &str| {
        assert_eq!(measured.matches(old).count(), 1, "{old}");
        measured.replacen(old, new, 1)
    };
    for (old, new) in [
        ("<GODOWNNAME>Main Location</GODOWNNAME>", "<GODOWNNAME/>"),
        ("<BATCHNAME>Primary Batch</BATCHNAME>", "<BATCHNAME/>"),
    ] {
        assert_eq!(
            hsn_outcome(&pilot_0010(), &as_item_line(&edit(old, new))).0,
            ["invoice_line_item_not_sent", "invoice_line_item_batch"],
            "{old}"
        );
    }
    let batch_start = measured.find("<BATCHALLOCATIONS.LIST>").unwrap();
    let batch_end = measured.find("</INVENTORYALLOCATIONS.LIST>").unwrap();
    let batch = &measured[batch_start..batch_end];
    let two = edit(batch, &format!("{batch}{batch}"));
    assert_eq!(
        hsn_outcome(&pilot_0010(), &as_item_line(&two)).0,
        ["invoice_line_item_not_sent", "invoice_line_item_batch"]
    );
}

/// DERIVED, not Tally's bytes: the measured item line edited in one place,
/// with its own amount empty while its batch amount remains the leg's.
#[test]
fn an_item_without_its_own_amount_differs_and_has_no_matching_batch() {
    let measured = item_allocation(SVC_998313, "600.40");
    let old = "<RATE/><AMOUNT>600.40</AMOUNT><ACTUALQTY/>";
    assert_eq!(measured.matches(old).count(), 1);
    let edited = measured.replacen(old, "<RATE/><AMOUNT/><ACTUALQTY/>", 1);
    assert_eq!(
        hsn_outcome(&pilot_0010(), &as_item_line(&edited)).0,
        [
            "invoice_line_item_not_sent",
            "invoice_line_item_differs",
            "invoice_line_item_batch"
        ]
    );
}

/// DERIVED, not Tally's bytes: the committed clean read-back of
/// `BP/26-27/0010`, with only the measured item line added under its CGST leg.
#[test]
fn an_item_under_a_non_sales_leg_is_not_sent() {
    let xml = utf16le(STATUS_INCLUDED);
    assert_eq!(hsn_outcome(&pilot_0010(), &xml).0, Vec::<String>::new());
    let leg = leg_of(&xml, "BRIDGE CGST 2.5%");
    let anchor = "<DUTYHEADDETAILS.LIST>";
    assert_eq!(leg.matches(anchor).count(), 1);
    let allocation = item_allocation("BRIDGE CGST 2.5%", "25.02");
    let edited = leg.replacen(anchor, &format!("{allocation}{anchor}"), 1);
    let xml = xml.replacen(leg, &edited, 1);
    assert_eq!(
        hsn_outcome(&pilot_0010(), &xml).0,
        ["invoice_line_item_not_sent"]
    );
}

/// DERIVED, not Tally's bytes: the committed clean read-back of
/// `BP/26-27/0010`, with only an inventory list whose only content is an empty
/// godown element added under its first sales leg.
#[test]
fn an_inventory_list_with_only_an_empty_element_is_unreadable() {
    let allocation = "<INVENTORYALLOCATIONS.LIST><BATCHALLOCATIONS.LIST>\
         <GODOWNNAME/></BATCHALLOCATIONS.LIST></INVENTORYALLOCATIONS.LIST>";
    let xml = utf16le(STATUS_INCLUDED);
    assert_eq!(hsn_outcome(&pilot_0010(), &xml).0, Vec::<String>::new());
    let leg = leg_of(&xml, SVC_998313);
    let anchor = "<DUTYHEADDETAILS.LIST>";
    assert_eq!(leg.matches(anchor).count(), 1);
    let edited = leg.replacen(anchor, &format!("{allocation}{anchor}"), 1);
    let xml = xml.replacen(leg, &edited, 1);
    assert_eq!(
        hsn_outcome(&pilot_0010(), &xml).0,
        ["invoice_readback_unreadable"]
    );
}

/// A batch saved before the build recorded its sales lines cannot say which
/// legs to judge: its read-back is `invoice_not_observed`, never a pass.
#[test]
fn an_invoice_whose_sales_lines_were_not_recorded_is_not_observed() {
    let mut v = pilot_0010();
    v.invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .sales_ledgers
        .clear();
    let (differences, lines) = hsn_outcome(&v, &utf16le(STATUS_INCLUDED));
    assert_eq!(differences, ["invoice_not_observed"]);
    assert_eq!(lines, Vec::<serde_json::Value>::new());
}

/// A sales ledger whose code resolved is warned about and never refused; one
/// whose code did not is refused and carries no warning.
#[test]
fn a_resolved_code_is_warned_about_and_an_unresolved_one_refused() {
    let resolved = |code: &str| wire::HsnStep::Resolved {
        code: code.to_string(),
        level: wire::HsnLevel::Ledger,
    };
    let (refusals, warnings) = hsn_admission(vec![
        ("A", resolved("9983"), wire::SupplyType::Services),
        ("B", resolved("998313"), wire::SupplyType::Services),
        (
            "C",
            wire::HsnStep::Refused(wire::HSN_NOT_MEASURED),
            wire::SupplyType::Services,
        ),
        ("D", wire::HsnStep::NeedsGroups, wire::SupplyType::Services),
    ]);
    assert_eq!(
        refusals,
        [
            refuse_ledger(wire::HSN_NOT_MEASURED, "C"),
            refuse_ledger(wire::HSN_NOT_MEASURED, "D")
        ]
    );
    assert_eq!(
        warnings,
        wire::hsn_warnings(
            "A",
            "9983",
            &wire::HsnLevel::Ledger,
            wire::SupplyType::Services
        )
    );
    assert_eq!(warnings.len(), 1);
}

/// The divergent invoice's next step must not promise that saving the invoice again repairs it.
/// What it says of a re-saved invoice is row 2162-RS's, PARTIAL (one run, an invoice that had read
/// back as built): an unchanged save kept the GUID and MASTERID and moved, of the fields read,
/// only the AlterID and fields the read-back fetches and does not compare. It says that a save of
/// an invoice that read back divergent was not tried (ADR 0004, the 2026-10-31 checklist, item 8;
/// the re-save test below pins it on those bytes).
#[test]
fn the_divergent_next_step_does_not_promise_a_resave_repairs_the_invoice() {
    let text = crate::agent::agent_import::verification::INVOICE_DIVERGENT_NEXT_STEP;
    assert!(!text.contains("then open the invoice and save it again"));
    assert!(!text.contains("has not been established"));
    assert!(text.contains(
        "Saving an invoice that had read back as built again in Tally, unchanged, kept its \
         identity on a test company (one run) and changed, of the fields read, only its AlterID \
         and fields this check does not compare; a later verification judges an invoice on the \
         fields it compares. That was not tried on an invoice that read back divergent."
    ));
    assert!(!text.contains("on the fields ComplyEaze Bridge wrote"));
    assert!(text.ends_with("Do not post it again."));
}

// ---- An invoice saved again, unchanged, on Tally's screen (9 Nov 2026, the pilot lab, row 2162-RS) ----

/// The lab's read-back of `BP/26-27/0057`, created by the build's request, with no key pressed
/// since the write: ALTERID 69.
const RESAVE_BEFORE: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-resave-before.utf16le.xml"
);
/// The same read once the voucher was opened from the Day Book and saved with no change.
const RESAVE_AFTER: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-invoice-readback-resave-after.utf16le.xml"
);

fn read_one(xml: &str) -> wire::ReadInvoice {
    match wire::parse_invoice_readback(xml).unwrap() {
        wire::Readback::One(read) => read,
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// The save moved the AlterID and filled two leg fields, which the read-back fetches and does not
/// compare, so the invoice reads back as built on both reads. Its identity check compares the
/// read-back with the voucher the same verification matched, which the save moved too, so it
/// agrees. A field the read-back compares, changed, still reads divergent: a header field and a leg's
/// amount. ADR 0004, the
/// 2026-10-31 checklist, item 8: PARTIAL, one run.
#[test]
fn an_invoice_saved_again_unchanged_reads_back_as_built_under_its_new_alter_id() {
    let (before_xml, after_xml) = (utf16le(RESAVE_BEFORE), utf16le(RESAVE_AFTER));
    // What the save changed in the bytes: two leg fields the read-back fetches and does not compare.
    assert!(!before_xml.contains("<VATEXPAMOUNT>600.40</VATEXPAMOUNT>"));
    assert!(after_xml.contains("<VATEXPAMOUNT>600.40</VATEXPAMOUNT>"));
    assert_eq!(before_xml.matches("<RATEOFINVOICETAX.LIST").count(), 0);
    assert_eq!(after_xml.matches("<RATEOFINVOICETAX.LIST").count(), 2);
    let (mut before, mut after) = (read_one(&before_xml), read_one(&after_xml));
    let guid = after.fields["GUID"].clone();
    assert_eq!(before.fields["GUID"], guid);
    let alter_id = |read: &mut wire::ReadInvoice| {
        read.fields
            .remove("ALTERID")
            .map(|id| id.trim().to_string())
    };
    assert_eq!(alter_id(&mut before).as_deref(), Some("69"));
    assert_eq!(alter_id(&mut after).as_deref(), Some("70"));
    assert_eq!(
        before, after,
        "the read-back's parse keeps nothing else the save changed"
    );
    // Both reads are the invoice as built.
    let built = pilot_posted("BP/26-27/0057");
    for bytes in [RESAVE_BEFORE, RESAVE_AFTER] {
        assert_eq!(
            pilot_differences(&built, bytes, "20260801"),
            Vec::<String>::new()
        );
    }
    // A later verification matches the voucher as it now is, AlterID 70, and its read-back reads
    // 70: they agree. Only against the post's own AlterID would the save show.
    let now = json!({"guid": guid, "alter_id": 70});
    assert_eq!(
        readback_identity_differences(Some(&guid), Some(" 70"), &now),
        Vec::<String>::new()
    );
    let at_post = json!({"guid": guid, "alter_id": 69});
    assert_eq!(
        readback_identity_differences(Some(&guid), Some(" 70"), &at_post),
        vec!["alter_id"]
    );
    // The control: a field the read-back compares, changed on the re-saved bytes, reads divergent.
    // The capture predates the two registration fields (#2464), inserted here as `pilot_differences`
    // inserts them.
    let reference = "<REFERENCE TYPE=\"String\">BP/26-27/0057</REFERENCE>";
    assert_eq!(after_xml.matches(reference).count(), 1);
    let changed = after_xml.replacen(
        reference,
        "<REFERENCE TYPE=\"String\">BP/26-27/0058</REFERENCE>",
        1,
    );
    assert_eq!(
        invoice_readback_differences(&built, &read_one(&with_registration(&changed)), "20260801"),
        vec!["REFERENCE"]
    );
    // And a leg: one sales leg's amount, changed by a paisa.
    let amount = "<AMOUNT>600.40</AMOUNT>";
    assert_eq!(after_xml.matches(amount).count(), 1);
    let leg_changed = after_xml.replacen(amount, "<AMOUNT>600.41</AMOUNT>", 1);
    assert_eq!(
        invoice_readback_differences(
            &built,
            &read_one(&with_registration(&leg_changed)),
            "20260801"
        ),
        vec!["legs"]
    );
}

/// Row 2162-S9b's customer after `Regular - SEZ` was chosen on Tally's Ledger Alteration screen
/// and saved: the build's compliance read answered on `BRIDGE PILOT LAB`, byte for byte as
/// captured (`lab/2162-s9b-answers` at 6c80eb43). The
/// ledger holds two dated entries, 20260401 `Regular` and 20260915 `Regular - SEZ`
/// (voucher-writes reference §9.16).
fn s9b_customer() -> bridge_tally_protocol::PartyLedgerMasterRecord {
    let xml = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-s9b-customer-sez-compliance.utf16le.xml"
    ));
    let records = bridge_tally_protocol::parse_native_party_ledger_master_records_with_evidence(
        &xml,
        &pilot_lab_guid(),
    )
    .expect("the captured compliance read parses")
    .records
    .into_iter()
    .map(|row| row.record)
    .filter(|record| record.ledger.name == "BRIDGE Customer RJ")
    .collect::<Vec<_>>();
    let [customer] = <[_; 1]>::try_from(records).expect("one row for the customer");
    customer
}

/// The entry in force on the invoice's date decides the type: before the first entry nothing is
/// known, from it the customer is Regular, and from the day Tally dated the new entry it is not.
#[test]
fn a_customer_made_sez_on_screen_is_refused_from_the_date_of_its_new_entry() {
    let customer = s9b_customer();
    let on = |date: &str| {
        gstin_evidence(
            customer.ledger.party_gstin.returned_text(),
            &customer.fields.gst_registrations,
            date,
        )
    };
    // The synthetic GSTIN the setup seed gave the customer, as the capture holds it.
    const CUSTOMER: &str = "08ZZZZZ0000Z3ZO";
    let in_force = |kind: &str| {
        (
            GstinEvidence::InForce(CUSTOMER.to_string()),
            Some(kind.to_string()),
        )
    };
    assert_eq!(on("20260331"), (GstinEvidence::NoEntryInForce, None));
    assert_eq!(on("20260401"), in_force("Regular"));
    assert_eq!(on("20260914"), in_force("Regular"));
    assert_eq!(on("20260915"), in_force("Regular - SEZ"));

    // Both GSTINs the answer holds pass the build's check digit: the customer's, and the
    // company's own registration in the same answer.
    assert!(gstin_valid(CUSTOMER));
    assert!(gstin_valid("08ZZZZZ0000Z2ZP"));
    // The judge is given the GSTIN and the entry's type exactly as the read gives them.
    let judged = |date: &str| {
        let (gstin, kind) = on(date);
        let mut facts = good_facts();
        let party = facts.get_mut("Customer A").unwrap();
        party.gstin = gstin;
        party.registration_type = kind;
        classify_sales_invoice(&voucher(), &facts, RAJ, date)
    };
    assert_eq!(
        codes(judged("20260331")),
        vec!["invoice_party_registration_not_in_force"]
    );
    assert!(judged("20260914").is_ok());
    assert_eq!(codes(judged("20260915")), vec!["invoice_party_not_regular"]);
}

/// The other side.
fn flip(side: &EntrySide) -> EntrySide {
    match side {
        EntrySide::Dr => EntrySide::Cr,
        EntrySide::Cr => EntrySide::Dr,
    }
}

/// An original invoice, as a caller names it.
fn original(number: &str, date: &str) -> Option<OriginalInvoice> {
    Some(OriginalInvoice {
        number: InvoiceNumber::parse(number).expect("an invoice number"),
        date: TallyDate::parse(date).expect("a YYYYMMDD date"),
    })
}

/// The fixture invoice as a note of `class`: a Credit Note mirrors every side,
/// a Debit Note keeps the Sales invoice's. It adjusts invoice `270` of 1 March
/// 2026, nine days before it and in its financial year (#2346).
fn note(class: VoucherType) -> ImportVoucher {
    let mut v = voucher();
    if class == VoucherType::CreditNote {
        for entry in &mut v.entries {
            entry.side = flip(&entry.side);
        }
    }
    let detail = v.invoice.as_mut().unwrap();
    detail.voucher_type_name = class.as_str().to_string();
    detail.original_invoice = original("270", "20260301");
    v.voucher_type = class;
    v
}

/// Each invoice class has one row of the side table, the tool spells its type
/// as Tally's reserved name, and both notes are qualified (#2346).
#[test]
fn each_invoice_class_has_its_own_row_of_the_side_table() {
    use crate::agent::agent_import::{
        refuse_unqualified_types, InvoiceReference, LIVE_QUALIFIED_VOUCHER_TYPES,
        PRE_NOTES_QUALIFIED_VOUCHER_TYPES,
    };
    use crate::agent::failure_code::ImportPayloadCode;
    use crate::agent::voucher_type_class::ReservedVoucherClass;
    let rows = [
        (
            VoucherType::Sales,
            InvoiceClass::Sales,
            ReservedVoucherClass::Sales,
            EntrySide::Dr,
            InvoiceReference::OwnNumber,
            "Sales invoice",
        ),
        (
            VoucherType::CreditNote,
            InvoiceClass::CreditNote,
            ReservedVoucherClass::CreditNote,
            EntrySide::Cr,
            InvoiceReference::OriginalInvoice,
            "Credit Note",
        ),
        (
            VoucherType::DebitNote,
            InvoiceClass::DebitNote,
            ReservedVoucherClass::DebitNote,
            EntrySide::Dr,
            InvoiceReference::OriginalInvoice,
            "Debit Note",
        ),
    ];
    for (voucher_type, class, reserved, side, reference, label) in rows {
        assert_eq!(voucher_type.invoice_class(), Some(class));
        assert_eq!(class.reserved(), reserved);
        assert_eq!(class.party_side(), side);
        assert_eq!(class.reference(), reference);
        assert_eq!(class.label(), label);
        assert!(voucher_type.bank_shape().is_none(), "{label}");
        // The input spelling is the reserved name, both ways.
        assert_eq!(voucher_type.as_str(), reserved.name());
        assert_eq!(
            serde_json::to_value(&voucher_type).unwrap(),
            json!(reserved.name())
        );
        assert_eq!(
            serde_json::from_value::<VoucherType>(json!(reserved.name())).unwrap(),
            voucher_type
        );
    }
    for spelling in ["CreditNote", "DebitNote", "Credit note"] {
        assert!(serde_json::from_value::<VoucherType>(json!(spelling)).is_err());
    }
    for class in [VoucherType::CreditNote, VoucherType::DebitNote] {
        assert!(LIVE_QUALIFIED_VOUCHER_TYPES.contains(&class));
        assert_eq!(
            refuse_unqualified_types(&[note(class.clone())], LIVE_QUALIFIED_VOUCHER_TYPES),
            Ok(())
        );
        assert_eq!(
            refuse_unqualified_types(&[note(class)], PRE_NOTES_QUALIFIED_VOUCHER_TYPES),
            Err(ImportPayloadCode::VoucherTypeUnqualified)
        );
    }
}

/// A note's party is its entry on its class's side that is not the round off,
/// and its structure is one party entry on that side and at least three on
/// the other. A voucher that is not an invoice has no party.
#[test]
fn a_notes_party_and_shape_follow_its_classs_side() {
    let party = |v: &ImportVoucher| party_entry(v).map(|entry| entry.ledger.clone());
    for class in [VoucherType::CreditNote, VoucherType::DebitNote] {
        let mut v = note(class.clone());
        assert_eq!(party(&v), Some("Customer A".to_string()), "{class:?}");
        assert_eq!(validate_invoice_voucher(&v), Ok(()), "{class:?}");
        // With its round off on the party's side, listed first.
        v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".to_string());
        let side = v.entries[0].side.clone();
        v.entries.insert(0, entry("Round Off", "0.40", side));
        assert_eq!(party(&v), Some("Customer A".to_string()), "{class:?}");
        assert_eq!(validate_invoice_voucher(&v), Ok(()), "{class:?}");
    }
    assert_eq!(note(VoucherType::CreditNote).entries[0].side, EntrySide::Cr);
    // Each note with the other class's sides is refused.
    let mut sales_sided = note(VoucherType::CreditNote);
    sales_sided.entries = voucher().entries;
    let mut credit_sided = note(VoucherType::DebitNote);
    credit_sided.entries = note(VoucherType::CreditNote).entries;
    for v in [sales_sided, credit_sided] {
        assert_eq!(
            validate_invoice_voucher(&v),
            Err(InvoiceInputCode::EntryShapeInvalid)
        );
    }
    let mut journal = voucher();
    journal.voucher_type = VoucherType::Journal;
    assert_eq!(party(&journal), None);
}

/// A note classifies to the same roles as the Sales invoice it mirrors, and a
/// leg on the wrong side is refused under its class's own code: Sales keeps
/// its codes, so none changes meaning.
#[test]
fn a_note_is_classified_by_its_classs_sides_under_its_own_codes() {
    let classify = |v: &ImportVoucher| classify_sales_invoice(v, &good_facts(), RAJ, AS_OF);
    let roles = classify(&voucher()).unwrap();
    for class in [VoucherType::CreditNote, VoucherType::DebitNote] {
        assert_eq!(
            classify(&note(class.clone())),
            Ok(roles.clone()),
            "{class:?}"
        );
    }
    for (class, expected) in [
        (
            VoucherType::Sales,
            [
                "invoice_party_must_be_debit",
                "invoice_sales_must_be_credit",
                "invoice_tax_must_be_credit",
            ],
        ),
        (
            VoucherType::CreditNote,
            [
                "note_party_must_be_credit",
                "note_sales_must_be_debit",
                "note_tax_must_be_debit",
            ],
        ),
        (
            VoucherType::DebitNote,
            [
                "note_party_must_be_debit",
                "note_sales_must_be_credit",
                "note_tax_must_be_credit",
            ],
        ),
    ] {
        for (index, code) in expected.into_iter().enumerate() {
            let mut v = note(class.clone());
            v.entries[index].side = flip(&v.entries[index].side);
            assert_eq!(codes(classify(&v)), vec![code], "{class:?} {index}");
        }
    }
}

/// The round off moves the party's amount by the side it stands on: opposite
/// the party it raises the amount, on the party's side it lowers it. On a
/// Credit Note a debit round off raises what is owed to the customer.
#[test]
fn a_round_off_counts_by_the_partys_side_of_each_class() {
    let with = |class: VoucherType, side: EntrySide, party: &str| {
        let mut facts = good_facts();
        facts.get_mut("Round Off").unwrap().rates = Some(lab_row("BRIDGE Round Off"));
        let mut v = note(class);
        v.invoice.as_mut().unwrap().round_off_ledger = Some("Round Off".into());
        v.entries[0].amount = ImportAmount::parse(party).unwrap();
        v.entries.push(entry("Round Off", "0.40", side));
        classify_sales_invoice(&v, &facts, RAJ, AS_OF).map(|roles| roles.round_off)
    };
    let closes = Ok(Some(4));
    let open = Err(vec![refuse(declared(
        "invoice_party_amount_does_not_close",
    ))]);
    for (class, raises) in [
        (VoucherType::Sales, EntrySide::Cr),
        (VoucherType::DebitNote, EntrySide::Cr),
        (VoucherType::CreditNote, EntrySide::Dr),
    ] {
        let lowers = flip(&raises);
        assert_eq!(
            with(class.clone(), raises.clone(), "11800.40"),
            closes,
            "{class:?}"
        );
        assert_eq!(
            with(class.clone(), lowers.clone(), "11799.60"),
            closes,
            "{class:?}"
        );
        assert_eq!(with(class.clone(), lowers, "11800.40"), open, "{class:?}");
        assert_eq!(with(class.clone(), raises, "11799.60"), open, "{class:?}");
    }
}

/// A note's reference is the Sales invoice it adjusts: it renders and reads
/// back against that invoice's number and date, never its own. A note that
/// names none, or whose customer reads bill-wise, renders nothing, and a note
/// never writes or expects a New Ref. A Sales invoice that names an original
/// renders nothing either (#2346).
#[test]
fn a_notes_reference_is_its_original_invoice_and_it_carries_no_bill_allocation() {
    let id = sentinel_uuid(0x1a);
    let render =
        |v: &ImportVoucher| render_sales_invoice_xml(v, id, "20260310", "", VoucherAction::Create);
    let bill_wise = |v: &mut ImportVoucher, on: bool| {
        v.invoice
            .as_mut()
            .unwrap()
            .observed
            .as_mut()
            .unwrap()
            .party_bill_wise = on;
    };
    let mut sales = observed_voucher();
    bill_wise(&mut sales, false);
    let xml = readback_xml(&sales);
    assert_eq!(differences(&sales, &xml), Vec::<String>::new());
    let own = "<REFERENCEDATE>20260310</REFERENCEDATE><REFERENCE>278</REFERENCE>";
    assert!(render(&sales).unwrap().contains(own));
    for class in [VoucherType::CreditNote, VoucherType::DebitNote] {
        let mut v = note(class.clone());
        v.invoice.as_mut().unwrap().observed = Some(observed());
        bill_wise(&mut v, false);
        let rendered = render(&v).unwrap();
        // The original's number and date, in the place a Sales invoice has its
        // own; the note's own date and number stay where they are.
        assert!(
            rendered.contains("<DATE>20260310</DATE><EFFECTIVEDATE>20260310</EFFECTIVEDATE><REFERENCEDATE>20260301</REFERENCEDATE><REFERENCE>270</REFERENCE>"),
            "{class:?}: {rendered}"
        );
        assert!(rendered.contains("<VOUCHERNUMBER>278</VOUCHERNUMBER>"));
        assert!(!rendered.contains("BILLALLOCATIONS"), "{class:?}");
        assert_eq!(new_ref_party(&v), None, "{class:?}");
        // Naming no original, it renders nothing.
        let mut bare = v.clone();
        bare.invoice.as_mut().unwrap().original_invoice = None;
        assert_eq!(render(&bare), None, "{class:?}");
        // Bill-wise as observed: nothing rather than a note On Account.
        let mut on_bills = v.clone();
        bill_wise(&mut on_bills, true);
        assert_eq!(render(&on_bills), None, "{class:?}");
        assert_eq!(new_ref_party(&on_bills), None, "{class:?}");
    }
    let mut sales_with_original = sales.clone();
    sales_with_original
        .invoice
        .as_mut()
        .unwrap()
        .original_invoice = original("270", "20260301");
    assert_eq!(render(&sales_with_original), None);
    assert_eq!(new_ref_party(&observed_voucher()), Some("Customer A"));
    // The Sales invoice's own answer, expected as a Debit Note (whose sides
    // are the Sales invoice's): naming that invoice's own number and date as
    // its original, nothing differs; naming another, or none, both reference
    // fields differ, and a number or a date alone differs alone.
    let mut as_note = sales.clone();
    as_note.voucher_type = VoucherType::DebitNote;
    let expect = |as_note: &mut ImportVoucher, named: Option<OriginalInvoice>| {
        as_note.invoice.as_mut().unwrap().original_invoice = named;
        differences(as_note, &xml)
    };
    assert_eq!(
        expect(&mut as_note, original("278", "20260310")),
        Vec::<String>::new()
    );
    assert_eq!(
        expect(&mut as_note, original("270", "20260301")),
        vec!["REFERENCE", "REFERENCEDATE"]
    );
    assert_eq!(
        expect(&mut as_note, original("270", "20260310")),
        vec!["REFERENCE"]
    );
    assert_eq!(
        expect(&mut as_note, original("278", "20260301")),
        vec!["REFERENCEDATE"]
    );
    assert_eq!(
        expect(&mut as_note, None),
        vec!["REFERENCE", "REFERENCEDATE"]
    );
    // A Sales invoice that names an original has no reference to compare.
    assert_eq!(
        differences(&sales_with_original, &xml),
        vec!["REFERENCE", "REFERENCEDATE"]
    );
    // The answer of a Sales invoice to a bill-wise customer carries its New
    // Ref, which a note never expects, whatever the customer was observed as.
    let on_bills = observed_voucher();
    let bills_xml = readback_xml(&on_bills);
    assert_eq!(differences(&on_bills, &bills_xml), Vec::<String>::new());
    let mut bills_note = on_bills;
    bills_note.voucher_type = VoucherType::DebitNote;
    bills_note.invoice.as_mut().unwrap().original_invoice = original("278", "20260310");
    assert_eq!(
        differences(&bills_note, &bills_xml),
        vec!["bill_allocation"]
    );
}

/// A note must name the Sales invoice it adjusts, dated on or before the note
/// and in the note's financial year, and carries no e-invoice details; a Sales
/// invoice names none. A voucher `reference` stays refused on every class.
/// Each is refused under its own code, before any read (#2346).
#[test]
fn a_notes_original_invoice_is_required_dated_on_or_before_it_in_its_year() {
    let judged = |mut v: ImportVoucher, edit: &dyn Fn(&mut ImportVoucher)| {
        edit(&mut v);
        validate_invoice_voucher(&v)
    };
    let named = |number: &'static str, date: &'static str| {
        move |v: &mut ImportVoucher| {
            v.invoice.as_mut().unwrap().original_invoice = original(number, date);
        }
    };
    for class in [VoucherType::CreditNote, VoucherType::DebitNote] {
        let make = || note(class.clone());
        assert_eq!(judged(make(), &|_| {}), Ok(()), "{class:?}");
        // The note is dated 10 March 2026, in the year from 1 April 2025.
        for (date, expected) in [
            ("20260310", Ok(())),
            ("20250401", Ok(())),
            (
                "20260311",
                Err(InvoiceInputCode::NoteOriginalInvoiceAfterNote),
            ),
            (
                "20250331",
                Err(InvoiceInputCode::NoteOriginalInvoiceOtherYear),
            ),
            (
                "20240310",
                Err(InvoiceInputCode::NoteOriginalInvoiceOtherYear),
            ),
        ] {
            assert_eq!(
                judged(make(), &named("270", date)),
                expected,
                "{class:?} {date}"
            );
        }
        assert_eq!(
            judged(make(), &|v| v.invoice.as_mut().unwrap().original_invoice =
                None),
            Err(InvoiceInputCode::NoteOriginalInvoiceRequired),
            "{class:?}"
        );
        assert_eq!(
            judged(make(), &|v| v.invoice.as_mut().unwrap().e_invoice =
                Some(irn9_e_invoice())),
            Err(InvoiceInputCode::NoteEInvoiceNotSupported),
            "{class:?}"
        );
        assert_eq!(
            judged(make(), &|v| v.reference = Some("R-1".to_string())),
            Err(InvoiceInputCode::ReferenceNotForSales),
            "{class:?}"
        );
    }
    // A note dated 1 April is in the year that starts that day: an original of
    // 31 March is in another.
    let mut april = note(VoucherType::CreditNote);
    april.date = TallyDate::parse("20260401").unwrap();
    assert_eq!(
        judged(april.clone(), &named("270", "20260331")),
        Err(InvoiceInputCode::NoteOriginalInvoiceOtherYear)
    );
    assert_eq!(judged(april, &named("270", "20260401")), Ok(()));
    assert_eq!(validate_invoice_voucher(&voucher()), Ok(()));
    assert_eq!(
        judged(voucher(), &named("270", "20260301")),
        Err(InvoiceInputCode::OriginalNotForSales)
    );
}

/// The original invoice is parsed at the edge: its number in GST rule 46(b)'s
/// alphabet, its date a calendar date written as a voucher's is, kept as
/// `YYYYMMDD`; both required, nothing else admitted. A saved Sales invoice,
/// which names none, serialises byte for byte as before the field existed and
/// reads back to itself (#2346).
#[test]
fn an_original_invoice_is_parsed_at_the_edge_and_a_saved_sales_invoice_serialises_as_before() {
    for date in ["2026-08-01", "20260801"] {
        let parsed: OriginalInvoice =
            serde_json::from_value(json!({"number":"BP/26-27/0010","date":date})).unwrap();
        assert_eq!(parsed, original("BP/26-27/0010", "20260801").unwrap());
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            json!({"number":"BP/26-27/0010","date":"20260801"})
        );
    }
    for refused in [
        json!({"number":"BP 0010","date":"2026-08-01"}),
        json!({"number":"","date":"2026-08-01"}),
        // Seventeen characters, each in the alphabet: refused for its length.
        json!({"number":"BP/26-27/00010-AB","date":"2026-08-01"}),
        json!({"number":"BP/26-27/0010","date":"2026-02-30"}),
        json!({"number":"BP/26-27/0010","date":"1-Aug-2026"}),
        json!({"number":"BP/26-27/0010"}),
        json!({"date":"2026-08-01"}),
        json!({"number":"BP/26-27/0010","date":"2026-08-01","party":"X"}),
    ] {
        assert!(
            serde_json::from_value::<OriginalInvoice>(refused.clone()).is_err(),
            "{refused}"
        );
    }
    let saved = r#"{"bridge_txn_id":"t1","date":"20260801","voucher_type":"Sales","narration":null,"reference":null,"voucher_number":"BP/26-27/0010","invoice":{"voucher_type_name":"BRIDGE Sales","place_of_supply":"Rajasthan","round_off_ledger":"BRIDGE Round Off","observed":{"voucher_type_guid":"6b43e498-430c-4d5c-bfef-d32e2ab93c85-000000ce","party_state":"Rajasthan","party_registration_type":"Unregistered/Consumer","party_bill_wise":false,"company_state":"Rajasthan","sales_ledgers":["BRIDGE Svc 998313 5%","BRIDGE Svc 998314 5%"]}},"entries":[{"ledger":"BRIDGE Walk-in","amount":"1051.00","side":"Dr"},{"ledger":"BRIDGE Svc 998313 5%","amount":"600.40","side":"Cr"},{"ledger":"BRIDGE Svc 998314 5%","amount":"400.40","side":"Cr"},{"ledger":"BRIDGE CGST 2.5%","amount":"25.02","side":"Cr"},{"ledger":"BRIDGE SGST 2.5%","amount":"25.02","side":"Cr"},{"ledger":"BRIDGE Round Off","amount":"0.16","side":"Cr"}]}"#;
    let sales = pilot_posted("BP/26-27/0010");
    assert_eq!(serde_json::to_string(&sales).unwrap(), saved);
    let read: ImportVoucher = serde_json::from_str(saved).unwrap();
    assert_eq!(read.invoice, sales.invoice);
    assert_eq!(serde_json::to_string(&read).unwrap(), saved);
    // A note's detail carries its original, and reads back to itself.
    let mut credit = note(VoucherType::CreditNote);
    credit.invoice.as_mut().unwrap().observed = Some(observed());
    let written = serde_json::to_string(&credit).unwrap();
    assert!(written.contains(r#""original_invoice":{"number":"270","date":"20260301"}"#));
    let read: ImportVoucher = serde_json::from_str(&written).unwrap();
    assert_eq!(read.invoice, credit.invoice);
    assert_eq!(serde_json::to_string(&read).unwrap(), written);
}

/// The approval digest covers the original invoice: a note naming another
/// number or date is another approval, and a Sales invoice's digest is the
/// one it was before the field existed (it names none, so nothing is added).
#[test]
fn the_approval_digest_covers_a_notes_original_invoice() {
    let encoded = |detail: &InvoiceDetail| {
        let mut fields = Vec::new();
        encode_detail(&mut |field| fields.push(field.to_vec()), detail);
        fields
    };
    let sales = observed_voucher();
    let sales_fields = encoded(sales.invoice.as_ref().unwrap());
    assert!(!sales_fields
        .iter()
        .any(|field| field == b"original_invoice"));
    let mut credit = note(VoucherType::CreditNote);
    credit.invoice.as_mut().unwrap().observed = Some(observed());
    let base = encoded(credit.invoice.as_ref().unwrap());
    for (number, date) in [("271", "20260301"), ("270", "20260302")] {
        let mut other = credit.clone();
        other.invoice.as_mut().unwrap().original_invoice = original(number, date);
        assert_ne!(
            encoded(other.invoice.as_ref().unwrap()),
            base,
            "{number} {date}"
        );
    }
    // The note's fields are those without it, with the original's three
    // inserted just before what was observed (whose first field is "0" when
    // nothing was).
    let mut without = credit.invoice.clone().unwrap();
    without.original_invoice = None;
    let at = encoded(&InvoiceDetail {
        observed: None,
        ..without.clone()
    })
    .len()
        - 1;
    let mut expected = encoded(&without);
    expected.splice(
        at..at,
        [
            b"original_invoice".to_vec(),
            b"270".to_vec(),
            b"20260301".to_vec(),
        ],
    );
    assert_eq!(base, expected);
}

/// A note to a bill-wise customer is refused as a Sales invoice to one is, with
/// the same code, for each class: `new_ref_party` and the render rely on it.
#[test]
fn a_note_to_a_bill_wise_customer_is_refused_with_the_sales_invoices_code() {
    let mut facts = good_facts();
    facts.get_mut("Customer A").unwrap().bill_wise = Some(true);
    for class in [
        VoucherType::Sales,
        VoucherType::CreditNote,
        VoucherType::DebitNote,
    ] {
        let v = if class == VoucherType::Sales {
            voucher()
        } else {
            note(class.clone())
        };
        assert_eq!(
            classify_sales_invoice(&v, &facts, RAJ, AS_OF),
            Err(vec![InvoiceRefusal {
                code: declared("invoice_party_bill_wise_not_supported"),
                detail: RefusalDetail::Ledger("Customer A".into()),
            }]),
            "{class:?}"
        );
    }
}

// ---- Row 2346-N134: a Credit Note sent and read back (11 Nov 2026) ----

/// The request that created `CN/26-27/0001` on the pilot lab's book (its
/// PROVENANCE table is beside the fixtures).
const N134_REQUEST: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-credit-note-request.utf16le.xml"
);
/// Tally's read-back of that note at once after the import's answer.
const N134_READBACK: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/pilot-lab/pilot-lab-credit-note-readback.utf16le.xml"
);

/// Row 2346-N134's Credit Note as a build would save it: `CN/26-27/0001` in
/// `BRIDGE Credit Note Manual` (GUID ending `-000000e8`), against
/// `BP/26-27/0010` of 1 Aug 2026, to the walk-in customer, unregistered and
/// not bill-wise: `BP/26-27/0010`'s legs, each on the other side.
fn n134_credit_note() -> ImportVoucher {
    let mut v = pilot_0010();
    for entry in &mut v.entries {
        entry.side = flip(&entry.side);
    }
    v.voucher_type = VoucherType::CreditNote;
    v.voucher_number = Some("CN/26-27/0001".to_string());
    let detail = v.invoice.as_mut().unwrap();
    detail.voucher_type_name = "BRIDGE Credit Note Manual".to_string();
    detail.original_invoice = original("BP/26-27/0010", "20260801");
    detail.observed.as_mut().unwrap().voucher_type_guid = format!("{}-000000e8", pilot_lab_guid());
    v
}

/// The native request for row 2346-N134's Credit Note, under the REMOTEID the
/// row sent, is byte for byte the request Tally created the note from: the
/// encoding, the envelope, the class's sides, and the original invoice as its
/// reference. The row's note was dated the day of its original, so the same
/// render with the original's date moved shows which date goes where: the
/// note's own `DATE` stays, only `REFERENCEDATE` moves (DERIVED, not sent).
#[test]
fn row_n134s_credit_note_renders_byte_for_byte_as_the_request_tally_took() {
    use crate::agent::agent_import::render_native_vouchers_xml;
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("BRIDGE PILOT LAB")
            .unwrap();
    let remote_id = sentinel_uuid(0x0e31);
    let note = n134_credit_note();
    assert_eq!(validate_invoice_voucher(&note), Ok(()));
    let xml = render_native_vouchers_xml(&company, std::iter::once((&note, remote_id)));
    let sent = bridge_tally_protocol::encode_tally_xml_request_utf16le(&xml);
    assert_eq!(utf16le(&sent), utf16le(N134_REQUEST));
    assert_eq!(sent, N134_REQUEST);
    let mut earlier = note.clone();
    earlier.invoice.as_mut().unwrap().original_invoice = original("BP/26-27/0010", "20260731");
    let moved = render_native_vouchers_xml(&company, std::iter::once((&earlier, remote_id)));
    assert_eq!(
        moved,
        xml.replacen(
            "<REFERENCEDATE>20260801</REFERENCEDATE>",
            "<REFERENCEDATE>20260731</REFERENCEDATE>",
            1
        )
    );
    assert!(moved.contains("<DATE>20260801</DATE><EFFECTIVEDATE>20260801</EFFECTIVEDATE>"));
}

/// Tally's read-back of row 2346-N134's Credit Note compares with the note as
/// a build saves it with no difference. The comparer had read only Sales
/// invoices' answers before. The row's request predates the fetch of
/// `GSTREGISTRATION` and `CMPGSTIN`, so the answer holds neither:
/// `pilot_differences` adds them with `with_registration` (DERIVED), as for the
/// Sales answers. The controls show the comparison can fail on each field the
/// class decides: the reference's number and date, and the bill allocation.
#[test]
fn row_n134s_read_back_of_its_credit_note_has_no_difference() {
    let note = n134_credit_note();
    let xml = with_registration(&utf16le(N134_READBACK));
    let wire::Readback::One(read) = wire::parse_invoice_readback(&xml).unwrap() else {
        panic!("one voucher expected");
    };
    assert_eq!(
        read.fields.get("REFERENCE").map(String::as_str),
        Some("BP/26-27/0010")
    );
    assert_eq!(
        read.fields.get("REFERENCEDATE").map(String::as_str),
        Some("20260801")
    );
    assert_eq!(
        read.fields.get("VOUCHERNUMBER").map(String::as_str),
        Some("CN/26-27/0001")
    );
    assert_eq!(read.legs.len(), 6);
    assert_eq!(
        pilot_differences(&note, N134_READBACK, "20260801"),
        Vec::<String>::new()
    );
    let with = |edit: &dyn Fn(&mut ImportVoucher)| {
        let mut v = n134_credit_note();
        edit(&mut v);
        pilot_differences(&v, N134_READBACK, "20260801")
    };
    let named = |number: &'static str, date: &'static str| {
        move |v: &mut ImportVoucher| {
            v.invoice.as_mut().unwrap().original_invoice = original(number, date);
        }
    };
    assert_eq!(with(&named("BP/26-27/0011", "20260801")), vec!["REFERENCE"]);
    assert_eq!(
        with(&named("BP/26-27/0010", "20260731")),
        vec!["REFERENCEDATE"]
    );
    // The note's own number as its reference, as a Sales invoice has it, differs.
    assert_eq!(with(&named("CN/26-27/0001", "20260801")), vec!["REFERENCE"]);
    // Observed bill-wise, a note still expects no allocation: the answer has none.
    assert_eq!(
        with(&|v| v
            .invoice
            .as_mut()
            .unwrap()
            .observed
            .as_mut()
            .unwrap()
            .party_bill_wise = true),
        Vec::<String>::new()
    );
    // An allocation on the customer's leg is a difference.
    let customer_leg = "<LEDGERNAME>BRIDGE Walk-in</LEDGERNAME>";
    let raw = utf16le(N134_READBACK);
    assert_eq!(raw.matches(customer_leg).count(), 1);
    let allocated = raw.replacen(
        customer_leg,
        &format!("{customer_leg}<BILLALLOCATIONS.LIST><NAME>CN/26-27/0001</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>1051.00</AMOUNT></BILLALLOCATIONS.LIST>"),
        1,
    );
    let wire::Readback::One(read) =
        wire::parse_invoice_readback(&with_registration(&allocated)).unwrap()
    else {
        panic!("one voucher expected");
    };
    assert_eq!(
        invoice_readback_differences(&note, &read, "20260801"),
        vec!["bill_allocation"]
    );
}

#[path = "agent_import_purchase_tests.rs"]
mod purchase_tests;
