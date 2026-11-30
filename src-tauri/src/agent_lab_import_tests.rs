//! Unit tests for the lab writer (Phase 3.4/3.5). Synthetic fixtures only, no
//! client data and no live Tally connection -- matching `agent_lab.rs`'s own
//! test discipline. Golden XML strings below are asserted verbatim; any
//! change to the rendered shape must be a deliberate, reviewed edit here.
use super::*;

const REMOTE_ID: Uuid = Uuid::from_u128(1);
const ATTRIBUTION_ID: Uuid = Uuid::from_u128(2);

// ---------------------------------------------------------------------------
// Master XML -- golden fixtures
// ---------------------------------------------------------------------------

#[test]
fn unit_create_xml_golden() {
    let u = BookUnit {
        name: "Kgs".into(),
        is_simple_unit: Some("Yes".into()),
        decimal_places: Some("3".into()),
    };
    assert_eq!(
        render_unit_xml(&u),
        "<TALLYMESSAGE><UNIT NAME=\"Kgs\" ACTION=\"Create\"><NAME>Kgs</NAME>\
<ISSIMPLEUNIT>Yes</ISSIMPLEUNIT><DECIMALPLACES>3</DECIMALPLACES></UNIT></TALLYMESSAGE>"
    );
}

#[test]
fn godown_create_xml_golden() {
    // This used to pin `<PARENT>Primary</PARENT>` for a book parent of
    // `Primary`. The first measurement in bridge#974 refuted that shape: on
    // TallyPrime 7.1 Silver (1 October 2026, a synthetic lab company) the
    // request answered `CREATED 0, ERRORS 0, EXCEPTIONS 1` with
    // `LINEERROR: Godown 'Primary' does not exist!`, because Tally read the
    // bare word as a godown name. The answer is held on the issue, not in this
    // repository. The form Tally accepted (the third measurement) is pinned
    // here instead.
    let g = BookNamedParent {
        name: "Main Godown".into(),
        parent: BookParent::Root,
    };
    assert_eq!(
        render_parented_xml(MasterKind::Godown, &g).unwrap(),
        "<TALLYMESSAGE><GODOWN NAME=\"Main Godown\" ACTION=\"Create\"><NAME>Main Godown</NAME>\
<PARENT>&#4; Primary</PARENT></GODOWN></TALLYMESSAGE>"
    );
}

// Golden fixtures below are derived byte-for-byte from the proven-good,
// live-created shape of a masters import file kept outside this repository
// (a company's masters were created with it on TallyPrime 7.1), with the
// ledger names replaced by synthetic ones:
// `<NAME>` mirrors the attribute, `ISBILLWISEON` is always explicit,
// `OPENINGBALANCE` appears only when the source ledger's balance is
// non-zero, and no `TALLYMESSAGE` declares `xmlns:UDF`.

#[test]
fn ledger_create_xml_golden_captured_bank_ledger_with_negative_opening() {
    // "Test Bank 0001" (synthetic name, captured shape): non-zero (negative) opening balance, no GST
    // fields, ISBILLWISEON explicit No.
    let l = BookLedger {
        name: "Test Bank 0001".into(),
        parent: Some("Bank Accounts".into()),
        opening_balance: Some("-5013.35".into()),
        is_billwise_on: Some(false),
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    assert_eq!(
        render_ledger_xml(&l),
        "<TALLYMESSAGE><LEDGER NAME=\"Test Bank 0001\" ACTION=\"Create\">\
<NAME>Test Bank 0001</NAME><PARENT>Bank Accounts</PARENT><ISBILLWISEON>No</ISBILLWISEON>\
<OPENINGBALANCE>-5013.35</OPENINGBALANCE></LEDGER></TALLYMESSAGE>"
    );
}

#[test]
fn ledger_create_xml_golden_captured_zero_balance_ledger_omits_opening_balance() {
    // "Sales" (synthetic name, captured shape): zero opening balance -- the proven capture carries no
    // `OPENINGBALANCE` element at all for this ledger.
    let l = BookLedger {
        name: "Sales".into(),
        parent: Some("Sales Accounts".into()),
        opening_balance: Some("0.00".into()),
        is_billwise_on: Some(false),
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    assert_eq!(
        render_ledger_xml(&l),
        "<TALLYMESSAGE><LEDGER NAME=\"Sales\" ACTION=\"Create\">\
<NAME>Sales</NAME><PARENT>Sales Accounts</PARENT><ISBILLWISEON>No</ISBILLWISEON></LEDGER></TALLYMESSAGE>"
    );
}

#[test]
fn ledger_create_xml_golden_captured_billwise_party_with_gstin() {
    // "Sample Cables Private Limited" (synthetic name, captured shape): ISBILLWISEON=Yes, zero
    // opening balance (so still no OPENINGBALANCE), plus a GSTIN this
    // module's own book model carries that the capture itself did not.
    let l = BookLedger {
        name: "Sample Cables Private Limited".into(),
        parent: Some("Sundry Debtors".into()),
        opening_balance: Some("0.00".into()),
        is_billwise_on: Some(true),
        party_gstin: Some("27ZZZZZ0000Z1Z5".into()),
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    assert_eq!(
        render_ledger_xml(&l),
        "<TALLYMESSAGE><LEDGER NAME=\"Sample Cables Private Limited\" ACTION=\"Create\">\
<NAME>Sample Cables Private Limited</NAME><PARENT>Sundry Debtors</PARENT>\
<ISBILLWISEON>Yes</ISBILLWISEON><PARTYGSTIN>27ZZZZZ0000Z1Z5</PARTYGSTIN></LEDGER></TALLYMESSAGE>"
    );
}

#[test]
fn ledger_create_xml_billwise_defaults_to_no_when_unspecified() {
    let l = BookLedger {
        name: "Wages and Salary".into(),
        parent: Some("Direct Expenses".into()),
        opening_balance: None,
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    let xml = render_ledger_xml(&l);
    // ISBILLWISEON is explicit even though the book model left it unset.
    assert!(xml.contains("<ISBILLWISEON>No</ISBILLWISEON>"));
    assert!(!xml.contains("OPENINGBALANCE"));
}

#[test]
fn ledger_create_xml_uses_the_irregular_9_4d_duty_head_vocabulary_verbatim() {
    // §8.3: the state head is "State Tax", never "SGST" -- passed through
    // exactly as the source carried it, never synthesised or normalised.
    let l = BookLedger {
        name: "Output State Tax 9%".into(),
        parent: Some("Duties & Taxes".into()),
        opening_balance: None,
        is_billwise_on: None,
        party_gstin: None,
        tax_type: Some("GST".into()),
        gst_duty_head: Some("State Tax".into()),
        opening_bill_allocations: vec![],
    };
    let xml = render_ledger_xml(&l);
    assert!(xml.contains("<TAXTYPE>GST</TAXTYPE>"));
    assert!(xml.contains("<GSTDUTYHEAD>State Tax</GSTDUTYHEAD>"));
    assert!(!xml.contains("SGST"));
    // §9.1b: `&` in a group name must be escaped or the whole request is malformed.
    assert!(xml.contains("Duties &amp; Taxes"));
}

#[test]
fn ledger_create_xml_never_emits_taxtype_others() {
    // The 2026-09-14 rehearsal bug: every ledger, including a bank account
    // and a wages ledger, carried `<TAXTYPE>Others</TAXTYPE>` -- Tally's own
    // inert default, not a real classification, and not appropriate outside
    // Duties & Taxes. Tally answered CREATED=0 EXCEPTIONS=17.
    let l = BookLedger {
        name: "Test Bank 0001".into(),
        parent: Some("Bank Accounts".into()),
        opening_balance: Some("-5013.35".into()),
        is_billwise_on: Some(false),
        party_gstin: None,
        tax_type: Some("Others".into()),
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    assert!(!render_ledger_xml(&l).contains("TAXTYPE"));
}

#[test]
fn ledger_create_xml_never_emits_taxtype_outside_duties_and_taxes() {
    // A real, non-"Others" tax_type value must still be withheld if the
    // ledger is not parented under Duties & Taxes.
    let l = BookLedger {
        name: "GST Paid".into(),
        parent: Some("Loans & Advances (Asset)".into()),
        opening_balance: None,
        is_billwise_on: None,
        party_gstin: None,
        tax_type: Some("GST".into()),
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    assert!(!render_ledger_xml(&l).contains("TAXTYPE"));
}

#[test]
fn stock_item_create_xml_golden() {
    let s = BookStockItem {
        name: "Sodium Bicarbonate".into(),
        parent: BookParent::Named("Chemicals".into()),
        base_unit: Some("Kgs".into()),
        opening_qty: Some("100".into()),
        opening_rate: Some("50.00".into()),
        opening_value: Some("5000.00".into()),
        gst_applicable: Some("Applicable".into()),
        hsn_code: Some("28362000".into()),
    };
    let xml = render_stock_item_xml(&s);
    assert_eq!(
        xml,
        "<TALLYMESSAGE><STOCKITEM NAME=\"Sodium Bicarbonate\" ACTION=\"Create\">\
<NAME>Sodium Bicarbonate</NAME><PARENT>Chemicals</PARENT><BASEUNITS>Kgs</BASEUNITS>\
<OPENINGBALANCE>100</OPENINGBALANCE>\
<OPENINGRATE>50.00</OPENINGRATE><OPENINGVALUE>5000.00</OPENINGVALUE>\
<GSTAPPLICABLE>Applicable</GSTAPPLICABLE><HSNCODE>28362000</HSNCODE></STOCKITEM></TALLYMESSAGE>"
    );
}

#[test]
fn stock_item_create_xml_omits_opening_balance_when_zero() {
    let s = BookStockItem {
        name: "Sample Item".into(),
        parent: BookParent::Root,
        base_unit: Some("Kgs".into()),
        opening_qty: Some("0".into()),
        opening_rate: Some("0".into()),
        opening_value: Some("0.00".into()),
        gst_applicable: None,
        hsn_code: None,
    };
    let xml = render_stock_item_xml(&s);
    assert!(!xml.contains("OPENINGBALANCE"));
    assert!(!xml.contains("OPENINGRATE"));
    assert!(!xml.contains("OPENINGVALUE"));
}

// ---------------------------------------------------------------------------
// Voucher XML -- golden fixtures, mirroring §9.13/§9.12a
// ---------------------------------------------------------------------------

fn payment_voucher() -> BookVoucher {
    BookVoucher {
        source_guid: "src-1".into(),
        voucher_type: "Payment".into(),
        date: "2026-04-05".into(),
        voucher_number: Some("59".into()),
        narration: Some("UPI payment".into()),
        party: Some("Test Bank 0001".into()),
        is_invoice_mode: false,
        ledger_lines: vec![
            BookLedgerLine {
                ledger: "Test Bank 0001".into(),
                side: "Cr".into(),
                amount: "30000.00".into(),
                bill_allocations: vec![],
            },
            BookLedgerLine {
                ledger: "Labour Charges".into(),
                side: "Dr".into(),
                amount: "30000.00".into(),
                bill_allocations: vec![],
            },
        ],
        inventory_lines: vec![],
    }
}

#[test]
fn payment_voucher_xml_is_dr_first_with_effective_date_and_counterparty_party() {
    let voucher = payment_voucher();
    let xml = render_accounting_voucher_xml(&voucher, REMOTE_ID, ATTRIBUTION_ID).unwrap();
    // §9.13: Dr leg first regardless of input order; EFFECTIVEDATE present;
    // PARTYLEDGERNAME is the counterparty (Dr side for a Payment), not the bank.
    let dr_pos = xml.find("Labour Charges").unwrap();
    let cr_pos = xml.find("Test Bank 0001</LEDGERNAME>").unwrap();
    assert!(dr_pos < cr_pos, "Dr leg must render before Cr leg");
    assert!(xml.contains("<EFFECTIVEDATE>20260405</EFFECTIVEDATE>"));
    assert!(xml.contains("<PARTYLEDGERNAME>Labour Charges</PARTYLEDGERNAME>"));
    assert!(
        xml.contains("<AMOUNT>-30000.00</AMOUNT>"),
        "Dr amount must be negative on the wire"
    );
    assert!(xml.contains(&format!("[BRIDGE-LAB:{ATTRIBUTION_ID}]")));
    assert!(xml.contains("OBJVIEW=\"Accounting Voucher View\""));
    assert!(xml.contains("VCHTYPE=\"Payment\""));
}

#[test]
fn contra_voucher_has_no_party_ledger_name() {
    let mut voucher = payment_voucher();
    voucher.voucher_type = "Contra".into();
    voucher.ledger_lines = vec![
        BookLedgerLine {
            ledger: "Cash".into(),
            side: "Dr".into(),
            amount: "100000.00".into(),
            bill_allocations: vec![],
        },
        BookLedgerLine {
            ledger: "Test Bank 0001".into(),
            side: "Cr".into(),
            amount: "100000.00".into(),
            bill_allocations: vec![],
        },
    ];
    let xml = render_accounting_voucher_xml(&voucher, REMOTE_ID, ATTRIBUTION_ID).unwrap();
    assert!(
        !xml.contains("PARTYLEDGERNAME"),
        "Contra names no counterparty (§9.13)"
    );
    assert!(xml.contains("<EFFECTIVEDATE>20260405</EFFECTIVEDATE>"));
}

#[test]
fn journal_voucher_keeps_book_order_and_has_no_effective_date_or_party() {
    let mut voucher = payment_voucher();
    voucher.voucher_type = "Journal".into();
    // Deliberately Cr-first in the book -- a Journal must NOT be reordered.
    let xml = render_accounting_voucher_xml(&voucher, REMOTE_ID, ATTRIBUTION_ID).unwrap();
    let first = xml.find("LEDGERNAME").unwrap();
    assert!(
        xml[first..].starts_with("LEDGERNAME>Test Bank 0001"),
        "Journal preserves input order"
    );
    assert!(!xml.contains("EFFECTIVEDATE"));
    assert!(!xml.contains("PARTYLEDGERNAME"));
}

#[test]
fn accounting_mode_sales_carries_bill_allocations_with_matching_sign() {
    let voucher = BookVoucher {
        source_guid: "src-2".into(),
        voucher_type: "Sales".into(),
        date: "2025-05-09".into(),
        voucher_number: Some("1".into()),
        narration: Some("Invoice 21".into()),
        party: Some("Sample Cables Private Limited".into()),
        is_invoice_mode: false,
        ledger_lines: vec![
            BookLedgerLine {
                ledger: "Sample Cables Private Limited".into(),
                side: "Dr".into(),
                amount: "673364.64".into(),
                bill_allocations: vec![BookBillAllocation {
                    name: None,
                    bill_type: "On Account".into(),
                    amount: "673364.64".into(),
                }],
            },
            BookLedgerLine {
                ledger: "Sales".into(),
                side: "Cr".into(),
                amount: "570648.00".into(),
                bill_allocations: vec![],
            },
        ],
        inventory_lines: vec![],
    };
    let xml = render_accounting_voucher_xml(&voucher, REMOTE_ID, ATTRIBUTION_ID).unwrap();
    assert!(
        !xml.contains("PARTYLEDGERNAME"),
        "accounting-mode Sales names no PARTYLEDGERNAME (observed wire shape)"
    );
    assert!(xml.contains("<BILLALLOCATIONS.LIST><NAME></NAME><BILLTYPE>On Account</BILLTYPE><AMOUNT>-673364.64</AMOUNT></BILLALLOCATIONS.LIST>"));
    assert!(xml.contains("ALLLEDGERENTRIES.LIST"));
}

#[test]
fn invoice_voucher_uses_ledgerentries_not_allledgerentries() {
    // §9.12's TRAP: ALLLEDGERENTRIES.LIST is silently discarded on an invoice
    // voucher. LEDGERENTRIES.LIST is the required element.
    let voucher = BookVoucher {
        source_guid: "src-3".into(),
        voucher_type: "Sales".into(),
        date: "2026-04-05".into(),
        voucher_number: Some("1".into()),
        narration: Some("Invoice".into()),
        party: Some("Fixture Acid & Chemicals".into()),
        is_invoice_mode: true,
        ledger_lines: vec![
            BookLedgerLine {
                ledger: "Fixture Acid & Chemicals".into(),
                side: "Dr".into(),
                amount: "118.00".into(),
                bill_allocations: vec![BookBillAllocation {
                    name: Some("Inv-1".into()),
                    bill_type: "New Ref".into(),
                    amount: "118.00".into(),
                }],
            },
            BookLedgerLine {
                ledger: "Output CGST 9%".into(),
                side: "Cr".into(),
                amount: "9.00".into(),
                bill_allocations: vec![],
            },
            BookLedgerLine {
                ledger: "Output SGST 9%".into(),
                side: "Cr".into(),
                amount: "9.00".into(),
                bill_allocations: vec![],
            },
        ],
        inventory_lines: vec![BookInventoryLine {
            stock_item: Some("Widget".into()),
            rate: Some("100.00/Nos".into()),
            qty: Some("1 Nos".into()),
            billed_qty: Some("1 Nos".into()),
            amount: Some("100.00".into()),
            godown: Some("Main Godown".into()),
            accounting_allocations: vec![BookAccountingAllocation {
                ledger: "Sales".into(),
                amount: "100.00".into(),
            }],
            batch_allocations: vec![],
        }],
    };
    let xml = render_invoice_voucher_xml(&voucher, REMOTE_ID, ATTRIBUTION_ID).unwrap();
    assert!(xml.contains("<LEDGERENTRIES.LIST>"));
    assert!(!xml.contains("ALLLEDGERENTRIES.LIST"));
    assert!(xml.contains("ISINVOICE>Yes"));
    assert!(xml.contains("OBJVIEW=\"Invoice Voucher View\""));
    assert!(xml.contains("<PARTYLEDGERNAME>Fixture Acid &amp; Chemicals</PARTYLEDGERNAME>"));
    assert!(xml.contains("<ALLINVENTORYENTRIES.LIST>"));
    assert!(xml.contains("<BILLTYPE>New Ref</BILLTYPE>"));
    assert!(xml.contains("<ACCOUNTINGALLOCATIONS.LIST>"));
    assert!(xml.contains("<GODOWNNAME>Main Godown</GODOWNNAME>"));
}

#[test]
fn invoice_voucher_without_party_is_refused_before_any_xml_is_sent() {
    let mut voucher = payment_voucher();
    voucher.is_invoice_mode = true;
    voucher.party = None;
    voucher.inventory_lines = vec![BookInventoryLine {
        stock_item: Some("Widget".into()),
        rate: None,
        qty: None,
        billed_qty: None,
        amount: Some("1.00".into()),
        godown: None,
        accounting_allocations: vec![],
        batch_allocations: vec![],
    }];
    assert_eq!(
        render_voucher_message(&voucher, REMOTE_ID, ATTRIBUTION_ID),
        Err(FailureCode::from(LabImportCode::InvoicePartyRequired))
    );
}

#[test]
fn service_inventory_line_omits_quantity_fields() {
    let line = BookInventoryLine {
        stock_item: Some("Consulting".into()),
        rate: None,
        qty: None,
        billed_qty: None,
        amount: Some("500.00".into()),
        godown: None,
        accounting_allocations: vec![],
        batch_allocations: vec![],
    };
    let xml = render_inventory_entry_xml(&line).unwrap();
    assert!(!xml.contains("ACTUALQTY"));
    assert!(!xml.contains("BILLEDQTY"));
    assert!(!xml.contains("<RATE>"));
    assert!(xml.contains("<AMOUNT>500.00</AMOUNT>"));
}

// ---------------------------------------------------------------------------
// Master read-back diff / existing-master collision
// ---------------------------------------------------------------------------

fn row(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn find_readback_row_matches_the_9_4d_fold() {
    let rows = vec![row(&[("NAME", "MB-PROBE-LEDGER-A")])];
    assert!(find_readback_row(&rows, "mb probe ledger a").is_some());
    assert!(find_readback_row(&rows, "an entirely different name").is_none());
}

/// #2499: the pre-check matches on master's name index keys, so a name that
/// differs from an existing row's by a comma or one space, which the gateway
/// took as an alteration of that row (lab row 2480-SK, one synthetic book), is
/// refused, not read as absent.
#[test]
fn find_target_row_refuses_a_name_whose_key_a_row_shares() {
    let shares = |names: &[&str], name: &str| {
        let rows: Vec<_> = names.iter().map(|n| row(&[("NAME", n)])).collect();
        let index = index_target_rows(&rows, MasterKind::Ledger).unwrap();
        match find_target_row(&rows, &index, name) {
            TargetRow::SharesKey(other) => other,
            other => panic!("{name:?} was not refused: {other:?}"),
        }
    };
    assert_eq!(
        shares(&["BRIDGE Sk Ak Am"], "BRIDGE Sk Ak, Am"),
        "BRIDGE Sk Ak Am"
    );
    assert_eq!(
        shares(&["BRIDGE Sk Bk, Bm"], "BRIDGE Sk Bk Bm"),
        "BRIDGE Sk Bk, Bm"
    );
    assert_eq!(
        shares(&["BRIDGE Sk EkEm"], "BRIDGE Sk Ek Em"),
        "BRIDGE Sk EkEm"
    );
    // A same-name row beside one that only shares a key is still refused.
    assert_eq!(
        shares(&["BRIDGE Sk Ak Am", "BRIDGE Sk Ak, Am"], "BRIDGE Sk Ak Am"),
        "BRIDGE Sk Ak, Am"
    );
}

#[test]
fn find_target_row_keeps_the_first_same_name_row_and_reads_absence() {
    let rows = vec![
        row(&[("NAME", "BRIDGE Sk Zk Zm")]),
        row(&[("NAME", "BRIDGE Sk Ak Am"), ("PARENT", "Sundry Debtors")]),
        row(&[("NAME", "bridge sk ak am"), ("PARENT", "Sundry Creditors")]),
    ];
    let index = index_target_rows(&rows, MasterKind::Ledger).unwrap();
    match find_target_row(&rows, &index, "BRIDGE SK AK AM") {
        TargetRow::Same(found) => assert!(std::ptr::eq(found, &rows[1])),
        other => panic!("the same-name row was not found: {other:?}"),
    }
    assert!(matches!(
        find_target_row(&rows, &index, "BRIDGE Sk Ck Cm"),
        TargetRow::Absent
    ));
    assert!(matches!(
        find_target_row(&rows, &index, "  "),
        TargetRow::Blank
    ));
}

#[test]
fn index_target_rows_fails_closed_on_a_row_without_a_name() {
    for rows in [
        vec![
            row(&[("NAME", "BRIDGE Sk Ak Am")]),
            row(&[("PARENT", "Primary")]),
        ],
        vec![row(&[("NAME", " ")])],
    ] {
        assert!(matches!(
            index_target_rows(&rows, MasterKind::Group),
            Err(MasterNameIndexError::BlankName { .. })
        ));
    }
}

#[test]
fn diff_ledger_flags_a_wrong_opening_balance() {
    let l = BookLedger {
        name: "Cash".into(),
        parent: Some("Cash-in-Hand".into()),
        opening_balance: Some("100.00".into()),
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    let good = row(&[("PARENT", "Cash-in-Hand"), ("OPENINGBALANCE", "100.00")]);
    assert!(diff_ledger(&l, &good).is_empty());
    let bad = row(&[("PARENT", "Cash-in-Hand"), ("OPENINGBALANCE", "50.00")]);
    let mismatches = diff_ledger(&l, &bad);
    assert_eq!(mismatches.len(), 1);
    assert!(mismatches[0].contains("opening_balance"));
}

#[test]
fn diff_ledger_treats_equal_decimals_as_equal_regardless_of_formatting() {
    let l = BookLedger {
        name: "Cash".into(),
        parent: None,
        opening_balance: Some("0.00".into()),
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    let observed = row(&[("OPENINGBALANCE", "0")]);
    assert!(diff_ledger(&l, &observed).is_empty());
}

#[test]
fn diff_parented_uses_the_9_4d_fold_not_exact_equality() {
    let item = BookNamedParent {
        name: "Main Godown".into(),
        parent: BookParent::Named("Sub-Location".into()),
    };
    let observed = row(&[("PARENT", "Sub Location")]);
    assert!(diff_parented("godown", &item, &observed).is_empty());
}

#[test]
fn diff_stock_item_flags_a_wrong_parent_and_an_unspecified_one_that_is_not_the_root() {
    let s = BookStockItem {
        name: "Widget".into(),
        parent: BookParent::Named("Chemicals".into()),
        base_unit: None,
        opening_qty: None,
        opening_rate: None,
        opening_value: None,
        gst_applicable: None,
        hsn_code: None,
    };
    let mismatched = diff_stock_item(&s, &row(&[("PARENT", "Consumables")]));
    assert_eq!(mismatched.len(), 1);
    // No parent in the book is the root, and is compared (bridge#974).
    let at_the_root = BookStockItem {
        parent: BookParent::Root,
        ..s
    };
    assert_eq!(
        diff_stock_item(&at_the_root, &row(&[("PARENT", "Anything")])).len(),
        1
    );
    assert!(diff_stock_item(&at_the_root, &row(&[("PARENT", "\u{fffd}#4; Primary")])).is_empty());
}

// ---------------------------------------------------------------------------
// Resume: narration marker + type/date/amount fingerprint
// ---------------------------------------------------------------------------

fn observed(
    voucher_type: &str,
    date: &str,
    number: Option<&str>,
    narration: Option<&str>,
    entries: &[(&str, &str, &str)],
) -> ObservedVoucher {
    ObservedVoucher {
        date: date.to_string(),
        voucher_number: number.map(str::to_string),
        voucher_type: Some(voucher_type.to_string()),
        narration: narration.map(str::to_string),
        is_cancelled: false,
        ledger_entries: entries
            .iter()
            .map(|(l, d, a)| (l.to_string(), d.to_string(), a.to_string()))
            .collect(),
    }
}

#[test]
fn voucher_already_verified_matches_by_narration_marker_and_amounts() {
    let expected = payment_voucher_with_marker(&ATTRIBUTION_ID.to_string());
    let matching = observed(
        "Payment",
        "20260405",
        Some("59"),
        Some(&format!("UPI payment [BRIDGE-LAB:{ATTRIBUTION_ID}]")),
        &[
            ("Test Bank 0001", "No", "30000.00"),
            ("Labour Charges", "Yes", "-30000.00"),
        ],
    );
    assert!(voucher_already_verified(&expected, &[matching]));
}

fn payment_voucher_with_marker(_marker: &str) -> BookVoucher {
    // The book model never carries the marker itself (it is stamped at
    // render time); resume matches on voucher_number when present, as here.
    payment_voucher()
}

#[test]
fn voucher_already_verified_rejects_a_content_only_match_without_number_or_marker() {
    let mut expected = payment_voucher();
    expected.voucher_number = None; // forces reliance on the marker alone
    let same_shape_different_voucher = observed(
        "Payment",
        "20260405",
        None,
        Some("An unrelated payment, same date and amount"),
        &[
            ("Test Bank 0001", "No", "30000.00"),
            ("Labour Charges", "Yes", "-30000.00"),
        ],
    );
    // §9.3: content (date/ledger/amount) alone is not an attribution key.
    assert!(!voucher_already_verified(
        &expected,
        &[same_shape_different_voucher]
    ));
}

#[test]
fn voucher_already_verified_ignores_a_cancelled_voucher() {
    let expected = payment_voucher();
    let mut cancelled = observed(
        "Payment",
        "20260405",
        Some("59"),
        Some("UPI payment"),
        &[
            ("Test Bank 0001", "No", "30000.00"),
            ("Labour Charges", "Yes", "-30000.00"),
        ],
    );
    cancelled.is_cancelled = true;
    assert!(!voucher_already_verified(&expected, &[cancelled]));
}

#[test]
fn narration_marker_extracts_the_bracketed_uuid() {
    assert_eq!(
        narration_marker(Some(
            "Some text [BRIDGE-LAB:00000000-0000-4000-8000-000000000002]"
        )),
        Some("00000000-0000-4000-8000-000000000002".to_string())
    );
    assert_eq!(narration_marker(Some("no marker here")), None);
    assert_eq!(narration_marker(None), None);
}

// ---------------------------------------------------------------------------
// lab_marker_id -- deterministic marker (2026-09-14 rehearsal fix)
// ---------------------------------------------------------------------------

#[test]
fn lab_marker_id_is_deterministic_and_distinct_per_source_guid() {
    assert_eq!(lab_marker_id("src-1"), lab_marker_id("src-1"));
    assert_ne!(lab_marker_id("src-1"), lab_marker_id("src-2"));
}

#[test]
fn voucher_already_verified_matches_via_the_deterministic_marker_when_the_number_is_absent() {
    // Simulates a resume: the book no longer supplies a voucher_number
    // (or Tally reassigned it), but the marker this module embedded at
    // write time -- now derived from source_guid, not a random UUID -- is
    // still recoverable from the readback.
    let mut expected = payment_voucher();
    expected.voucher_number = None;
    let marker = lab_marker_id(&expected.source_guid);
    let matching = observed(
        "Payment",
        "20260405",
        Some("999"), // Tally's own reassigned number -- deliberately not "59"
        Some(&format!("UPI payment [BRIDGE-LAB:{marker}]")),
        &[
            ("Test Bank 0001", "No", "30000.00"),
            ("Labour Charges", "Yes", "-30000.00"),
        ],
    );
    assert!(voucher_already_verified(&expected, &[matching]));
}

#[test]
fn narration_text_strips_the_marker_suffix_and_trims() {
    assert_eq!(
        narration_text(Some(
            "UPI payment [BRIDGE-LAB:00000000-0000-4000-8000-000000000002]"
        )),
        Some("UPI payment".to_string())
    );
    assert_eq!(
        narration_text(Some("  plain narration  ")),
        Some("plain narration".to_string())
    );
    assert_eq!(narration_text(Some("   ")), None);
    assert_eq!(narration_text(None), None);
}

#[test]
fn voucher_already_verified_matches_via_narration_text_when_tally_reassigned_the_number() {
    // Reproduces the exact 2026-09-14 rehearsal batch-1 failure: Tally
    // silently reassigned VOUCHERNUMBER (protocol reference §12a.4 row 6,
    // §9.8) and the observed marker is a stale random one from a write
    // attempt that predates the `lab_marker_id` fix -- so neither the
    // number nor the marker matches. The narration TEXT (minus any marker
    // suffix) is the only surviving identity signal, and it must still be
    // enough on its own when the ledger lines also agree.
    let expected = payment_voucher(); // voucher_number = Some("59")
    let renumbered_by_tally = observed(
        "Payment",
        "20260405",
        Some("57"), // NOT "59" -- Tally's own receipt-order number
        Some("UPI payment [BRIDGE-LAB:11111111-1111-4111-8111-111111111111]"), // stale, pre-fix marker
        &[
            ("Test Bank 0001", "No", "30000.00"),
            ("Labour Charges", "Yes", "-30000.00"),
        ],
    );
    assert!(voucher_already_verified(&expected, &[renumbered_by_tally]));
}

#[test]
fn voucher_already_verified_still_refuses_a_narration_collision_with_wrong_ledger_content() {
    // The narration-text key is an ADDITIONAL alternate, not a licence to
    // skip the ledger-line check: same narration text, wrong amount, must
    // still be refused.
    let expected = payment_voucher();
    let wrong_amount = observed(
        "Payment",
        "20260405",
        Some("57"),
        Some("UPI payment [BRIDGE-LAB:11111111-1111-4111-8111-111111111111]"),
        &[
            ("Test Bank 0001", "No", "5.00"),
            ("Labour Charges", "Yes", "-5.00"),
        ],
    );
    assert!(!voucher_already_verified(&expected, &[wrong_amount]));
}

// ---------------------------------------------------------------------------
// voucher_sort_key -- numeric, not lexicographic (2026-09-14 rehearsal fix)
// ---------------------------------------------------------------------------

#[test]
fn voucher_sort_key_orders_voucher_numbers_numerically_within_a_date() {
    // The 2026-09-14 rehearsal's exact digit-boundary case: a plain string
    // compare puts "100".."106" before "98"/"99" (since '1' < '9'), which
    // is what scrambled batch 1's posting order in the first place.
    let mut numbers = vec!["100", "101", "106", "98", "99"];
    numbers.sort_by_key(|n| {
        let raw: &str = n;
        raw.parse::<i64>().ok()
    });
    assert_eq!(numbers, vec!["98", "99", "100", "101", "106"]);

    fn voucher(date: &str, number: &str) -> BookVoucher {
        let mut v = payment_voucher();
        v.date = date.to_string();
        v.voucher_number = Some(number.to_string());
        v
    }
    let mut vouchers = [
        voucher("20250518", "100"),
        voucher("20250518", "98"),
        voucher("20250518", "99"),
        voucher("20250518", "101"),
    ];
    vouchers.sort_by(|a, b| voucher_sort_key(a).cmp(&voucher_sort_key(b)));
    let ordered: Vec<&str> = vouchers
        .iter()
        .map(|v| v.voucher_number.as_deref().unwrap())
        .collect();
    assert_eq!(ordered, vec!["98", "99", "100", "101"]);
}

// ---------------------------------------------------------------------------
// voucher_mismatch_detail -- per-voucher diagnostic (2026-09-14 rehearsal fix)
// ---------------------------------------------------------------------------

#[test]
fn voucher_mismatch_detail_reports_not_found_when_no_candidate_exists() {
    let expected = payment_voucher();
    let detail = voucher_mismatch_detail(&expected, &[]);
    assert_eq!(detail["source_guid"], "src-1");
    assert_eq!(detail["field"], "presence");
}

#[test]
fn voucher_mismatch_detail_names_the_voucher_number_field_for_a_tally_renumbered_candidate() {
    // Same scenario as the narration-text test above, but this time from
    // the reporting side: the tool must surface the wrong-number,
    // wrong-marker candidate it found, not just a bare count.
    let expected = payment_voucher();
    let renumbered_by_tally = observed(
        "Payment",
        "20260405",
        Some("57"),
        Some("UPI payment [BRIDGE-LAB:11111111-1111-4111-8111-111111111111]"),
        &[
            ("Test Bank 0001", "No", "30000.00"),
            ("Labour Charges", "Yes", "-30000.00"),
        ],
    );
    let detail = voucher_mismatch_detail(&expected, &[renumbered_by_tally]);
    assert_eq!(detail["source_guid"], "src-1");
    assert_eq!(detail["candidate_observed_voucher_number"], "57");
    let fields = detail["field_mismatches"].as_array().unwrap();
    assert!(fields
        .iter()
        .any(|f| f["field"] == "voucher_number" && f["expected"] == "59" && f["observed"] == "57"));
    assert!(fields.iter().any(|f| f["field"] == "narration_marker"));
    // The narration TEXT matched, so it must not appear as a mismatched field.
    assert!(!fields.iter().any(|f| f["field"] == "narration_text"));
}

// ---------------------------------------------------------------------------
// Voucher read-back parsing (synthetic Tally export)
// ---------------------------------------------------------------------------

#[test]
fn parses_ledger_entries_and_bill_allocations_per_voucher() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER><DATE>20260405</DATE><VOUCHERNUMBER>59</VOUCHERNUMBER><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME>\
<PARTYLEDGERNAME>Labour Charges</PARTYLEDGERNAME><GUID>g-1</GUID><ISCANCELLED>No</ISCANCELLED>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME>Test Bank 0001</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>30000.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME>Labour Charges</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-30000.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
</VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let rows = parse_voucher_readback_nested(xml).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].voucher_number.as_deref(), Some("59"));
    assert_eq!(rows[0].ledger_entries.len(), 2);
    assert_eq!(
        rows[0].ledger_entries[1],
        (
            "Labour Charges".to_string(),
            "Yes".to_string(),
            "-30000.00".to_string()
        )
    );
}

#[test]
fn a_non_voucher_child_of_collection_is_refused() {
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<CMPINFO><VOUCHER>1</VOUCHER></CMPINFO></COLLECTION></DATA></BODY></ENVELOPE>";
    assert_eq!(
        parse_voucher_readback_nested(xml),
        Err(ReadCode::ReadProtocolInvalid)
    );
}

#[test]
fn voucher_readback_survives_an_indented_response_and_cdata() {
    // bridge#379 again, in the third parser of the same family: this one is
    // what the import mismatch report compares, so an AMOUNT that grows an
    // indentation tail reports a false mismatch against a target Tally has
    // stored correctly. The nested allocation carries a `STATUS` element --
    // Tally's own name for a bank data field, and the bridge#378 shape -- so
    // this also holds the two fixes together: the envelope must be accepted
    // (bridge#389) and the nested field must not reach the entry above it.
    //
    // It also carries its own `AMOUNT`, as a real bank allocation does, and
    // that is the part that makes this a control rather than a description.
    // The stale tag misroutes by exactly one nesting level, so it only
    // corrupts a value when the nested child's name COLLIDES with a field the
    // entry itself reads. With `STATUS` alone the leak lands on a key nothing
    // reads and every assertion below passes against the broken parser. Real gateway responses are CRLF-indented and dense
    // with self-closing elements, and `Event::Empty` never disturbed the
    // tag being accumulated into.
    let entry = |amount: &str| {
        format!(
            "<ALLLEDGERENTRIES.LIST>\r\n      <LEDGERNAME>Bank Account</LEDGERNAME>\r\n      \
<ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>\r\n      <AMOUNT>{amount}</AMOUNT>\r\n      \
<BANKALLOCATIONS.LIST>\r\n      <STATUS>No</STATUS>\r\n      <AMOUNT>{amount}</AMOUNT>\r\n      </BANKALLOCATIONS.LIST>\r\n      \
</ALLLEDGERENTRIES.LIST>"
        )
    };
    let xml = format!(
        "<ENVELOPE>\r\n      <HEADER>\r\n      <STATUS>1</STATUS>\r\n      </HEADER>\r\n      \
<BODY>\r\n      <DATA>\r\n      <COLLECTION>\r\n      <VOUCHER>\r\n      \
<DATE>20260405</DATE>\r\n      <NARRATION/>\r\n      <VOUCHERNUMBER>61</VOUCHERNUMBER>\r\n      \
<VOUCHERTYPENAME>Payment</VOUCHERTYPENAME>\r\n      <GUID>g-3</GUID>\r\n      \
<ISCANCELLED>No</ISCANCELLED>\r\n      {}\r\n      {}\r\n      </VOUCHER>\r\n      \
</COLLECTION>\r\n      </DATA>\r\n      </BODY>\r\n      </ENVELOPE>",
        entry("30000.00"),
        entry("-30000.00"),
    );
    let rows = parse_voucher_readback_nested(&xml).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].voucher_number.as_deref(), Some("61"));
    assert_eq!(rows[0].ledger_entries.len(), 2);
    // Exact values: no indentation tail on the amount, and the nested bank
    // allocation's own STATUS does not reach the entry.
    assert_eq!(
        rows[0].ledger_entries[0],
        (
            "Bank Account".to_string(),
            "No".to_string(),
            "30000.00".to_string()
        )
    );
    assert_eq!(rows[0].ledger_entries[1].2, "-30000.00");
    for entry in &rows[0].ledger_entries {
        assert!(
            !entry.2.contains('\r'),
            "amount carries an indentation run: {:?}",
            entry.2
        );
        assert_eq!(entry.0.trim(), entry.0);
    }

    // And a scalar split across CDATA rejoins rather than reading short.
    let split = xml.replacen(
        "<AMOUNT>30000.00</AMOUNT>",
        "<AMOUNT>300<![CDATA[00]]>.00</AMOUNT>",
        1,
    );
    let rows = parse_voucher_readback_nested(&split).unwrap();
    assert_eq!(rows[0].ledger_entries[0].2, "30000.00");
}

#[test]
fn voucher_readback_decodes_entities_in_party_ledger_and_narration() {
    // 2026-09-14 coordinator finding: quick_xml delivers `&amp;` as its own
    // `GeneralRef` event, separate from the surrounding `Text` events. Before
    // this fix that reference was silently dropped, so "Fixture Acid & Sons"
    // read back as "Fixture Acid  Sons" (two spaces, the entity gone) --
    // producing a false parent/party mismatch on a target Tally itself
    // reports correctly.
    let xml = "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<VOUCHER><DATE>20260405</DATE><VOUCHERNUMBER>60</VOUCHERNUMBER><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME>\
<PARTYLEDGERNAME>Fixture Acid &amp; Sons</PARTYLEDGERNAME><GUID>g-2</GUID><ISCANCELLED>No</ISCANCELLED>\
<NARRATION>Invoice for R &amp; D chemicals [BRIDGE-LAB:abc]</NARRATION>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME>Duties &amp; Taxes</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>900.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
<ALLLEDGERENTRIES.LIST><LEDGERNAME>Fixture Acid &amp; Sons</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-900.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
</VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>";
    let rows = parse_voucher_readback_nested(xml).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].narration.as_deref(),
        Some("Invoice for R & D chemicals [BRIDGE-LAB:abc]")
    );
    assert_eq!(rows[0].ledger_entries[0].0, "Duties & Taxes");
    assert_eq!(rows[0].ledger_entries[1].0, "Fixture Acid & Sons");
    // Never the entity literal, and never dropped to a bare double space.
    for entry in &rows[0].ledger_entries {
        assert!(!entry.0.contains("&amp;"));
        assert!(!entry.0.contains("  "));
    }
}

// ---------------------------------------------------------------------------
// parse_book_value: inline vs book_path
// ---------------------------------------------------------------------------

#[test]
fn parse_book_value_reads_inline_json() {
    let args = json!({"masters": {"units": [{"name": "Nos"}]}});
    let masters: BookMasters = parse_book_value(&args, "masters", "masters").unwrap();
    assert_eq!(masters.units.len(), 1);
}

#[test]
fn parse_book_value_reads_a_book_path_section() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.json");
    fs::write(
        &path,
        json!({"masters": {"units": [{"name": "Kgs"}]}, "vouchers": []}).to_string(),
    )
    .unwrap();
    let args = json!({"book_path": path.to_string_lossy()});
    let masters: BookMasters = parse_book_value(&args, "masters", "masters").unwrap();
    assert_eq!(masters.units[0].name, "Kgs");
}

#[test]
fn parse_book_value_requires_one_of_inline_or_book_path() {
    let args = json!({});
    let result: Result<BookMasters, ToolFailure> = parse_book_value(&args, "masters", "masters");
    assert_eq!(result.unwrap_err().code, "masters_or_book_path_required");
}

// ---------------------------------------------------------------------------
// Identity-guard helper and master batching
// ---------------------------------------------------------------------------

#[test]
fn identity_matches_requested_guid_is_case_insensitive() {
    let identity = VerifiedCompanyIdentity::test_fixture(
        "BRIDGE REHEARSAL",
        "89B0CC46-E3B8-4809-8FC7-E29EB2AE547D",
    );
    assert!(identity_matches_requested_guid(
        &identity,
        "89b0cc46-e3b8-4809-8fc7-e29eb2ae547d"
    ));
    assert!(!identity_matches_requested_guid(
        &identity,
        "2864b4ac-e5a3-4efc-9d2b-7593928d8f8b"
    ));
}

#[test]
fn chunked_masters_splits_only_the_requested_kind() {
    let masters = BookMasters {
        ledgers: (0..5)
            .map(|i| BookLedger {
                name: format!("L{i}"),
                parent: None,
                opening_balance: None,
                is_billwise_on: None,
                party_gstin: None,
                tax_type: None,
                gst_duty_head: None,
                opening_bill_allocations: vec![],
            })
            .collect(),
        units: vec![BookUnit {
            name: "Nos".into(),
            is_simple_unit: None,
            decimal_places: None,
        }],
        ..Default::default()
    };
    let chunk = chunked_masters(&masters, MasterKind::Ledger, 2, 2);
    assert_eq!(
        chunk
            .ledgers
            .iter()
            .map(|l| l.name.clone())
            .collect::<Vec<_>>(),
        vec!["L2", "L3"]
    );
    assert!(
        chunk.units.is_empty(),
        "chunking one kind must not carry over another"
    );
}

#[test]
fn master_import_order_matches_the_plan() {
    assert_eq!(
        MasterKind::IMPORT_ORDER.map(MasterKind::tally_type),
        [
            "Unit",
            "Godown",
            "StockGroup",
            "Group",
            "Ledger",
            "StockItem"
        ]
    );
}

#[test]
fn amounts_equal_ignores_decimal_formatting_but_not_value() {
    assert!(amounts_equal("0.00", "0"));
    assert!(amounts_equal("100.00", "100"));
    assert!(!amounts_equal("100.00", "100.01"));
}

// ---------------------------------------------------------------------------
// Tally default masters: default skip, default opening alter, true collision
// still refused, reserved parent normalisation.
// ---------------------------------------------------------------------------

fn default_cash_ledger(opening: &str) -> BookLedger {
    BookLedger {
        name: "Cash".into(),
        parent: Some("Cash-in-Hand".into()),
        opening_balance: Some(opening.into()),
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    }
}

fn default_pl_ledger() -> BookLedger {
    BookLedger {
        name: "Profit & Loss A/c".into(),
        parent: None,
        opening_balance: Some("0.00".into()),
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    }
}

#[test]
fn is_default_ledger_recognises_cash_under_cash_in_hand() {
    assert!(is_default_ledger("Cash", "Cash-in-Hand"));
    // §9.4d fold applies to the parent comparison too.
    assert!(is_default_ledger("Cash", "cash in hand"));
}

#[test]
fn is_default_ledger_recognises_profit_and_loss_under_the_reserved_primary() {
    // The read-back reaches this through the agent parsers, which read
    // `&#4; Primary` as the marked form (`TALLY_PROTOCOL_REFERENCE.md`
    // §1.1(d)); that is the only observed spelling of the root.
    assert!(is_default_ledger(
        "Profit & Loss A/c",
        "\u{fffd}#4; Primary"
    ));
    // A bare `Primary` observed PARENT is a group a user named that, so a
    // same-name ledger under it is a collision, not Tally's default. A raw
    // U+0004 is text no Bridge decoder produces any longer.
    assert!(!is_default_ledger("Profit & Loss A/c", "Primary"));
    assert!(!is_default_ledger("Profit & Loss A/c", "\u{4} Primary"));
}

#[test]
fn is_default_ledger_rejects_a_same_name_ledger_under_a_different_parent() {
    // A "Cash" ledger moved (or created by a user) under some other group is
    // not Tally's own default -- it must remain a true collision, not be
    // silently treated as the default and skipped.
    assert!(!is_default_ledger("Cash", "Bank Accounts"));
    assert!(!is_default_ledger(
        "Profit & Loss A/c",
        "Current Liabilities"
    ));
}

#[test]
fn is_default_ledger_does_not_recognise_an_unrelated_name() {
    assert!(!is_default_ledger(
        "Sample Cables Private Limited",
        "Primary"
    ));
}

#[test]
fn a_requested_group_named_as_the_reserved_root_marker_is_recognised_as_such() {
    // The exact defect this pre-flight caught in the rehearsal book: a
    // requested Group literally named with Tally's sanitized U+0004 marker
    // (the self-referential root) must be recognised so the caller can
    // refuse it, rather than silently Creating a garbled-name group. The book
    // side accepts the bare word too, because that is how Bridge writes the
    // root; the shared read-side test does not.
    assert!(book_names_reserved_root("\u{fffd}#4; Primary"));
    assert!(book_names_reserved_root("Primary"));
    assert!(!book_names_reserved_root("Sundry Debtors"));
    assert!(is_tally_reserved_root("\u{fffd}#4; Primary"));
    assert!(!is_tally_reserved_root("Primary"));
}

#[test]
fn book_names_reserved_root_recognises_every_book_spelling() {
    // book.json is written by a separate codebase and has carried the root
    // as the raw control character, the sanitized placeholder, the undecoded
    // reference and the bare word -- four spellings, one root.
    assert!(book_names_reserved_root("\u{4} Primary")); // raw control character
    assert!(book_names_reserved_root("\u{fffd}#4; Primary")); // sanitized placeholder
    assert!(book_names_reserved_root("&#4; Primary")); // undecoded XML numeric reference
    assert!(book_names_reserved_root("Primary")); // bare word, as Bridge writes it
    assert!(!book_names_reserved_root("Sundry Debtors"));
    assert!(!book_names_reserved_root(""));
    assert!(!book_names_reserved_root("\u{fffd}#4; Resave"));
}

#[test]
fn book_names_reserved_root_is_wider_than_the_shared_function_never_narrower() {
    // Everything the shared read-side test recognises, the book test does
    // too; the bare word is the one book spelling the shared test refuses.
    for value in ["\u{fffd}#4; Primary", "  \u{fffd}#4;  primary  "] {
        assert!(is_tally_reserved_root(value), "{value:?}");
        assert!(book_names_reserved_root(value), "{value:?}");
    }
    for value in ["Primary", "primary", "  Primary  "] {
        assert!(!is_tally_reserved_root(value), "{value:?}");
        assert!(book_names_reserved_root(value), "{value:?}");
    }
}

#[test]
fn a_captured_top_level_group_read_back_matches_a_book_that_writes_the_root() {
    // The captured Group collection carries `&#4; Primary` in PARENT. Read
    // through the lab's own master-row reader, a top-level group created from
    // a book whose parent is the root must not report a parent mismatch. Read
    // as a raw U+0004, every such group reported one.
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-party-groups.utf16le.xml"
    );
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let rows = super::super::parse_lab_master_rows(&xml, "GROUP").expect("captured groups parse");
    let top_level = rows
        .iter()
        .filter(|row| {
            row.get("PARENT")
                .is_some_and(|parent| is_tally_reserved_root(parent))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        top_level.len(),
        xml.matches("<PARENT TYPE=\"String\">&#4; Primary</PARENT>")
            .count()
    );
    assert!(!top_level.is_empty());
    for row in top_level {
        assert_eq!(row["PARENT"], "\u{fffd}#4; Primary");
        for book_parent in [
            "Primary",
            "\u{fffd}#4; Primary",
            "\u{4} Primary",
            "&#4; Primary",
        ] {
            let item: BookNamedParent = book_with_parent(&row["NAME"], &json!(book_parent));
            assert!(
                diff_parented("group", &item, row).is_empty(),
                "{book_parent:?} against {:?}",
                row["PARENT"]
            );
        }
        // A book naming an ordinary group is still a mismatch.
        let item = BookNamedParent {
            name: row["NAME"].clone(),
            parent: BookParent::Named("Current Assets".to_string()),
        };
        assert!(!diff_parented("group", &item, row).is_empty());
    }
}

#[test]
fn a_read_back_group_named_primary_is_not_the_root() {
    // Only the marked root is the root on the read side. An observed bare
    // `Primary` is a group of that name, so a book asking for the root, in any
    // spelling (a book's own bare `Primary` is the root too, bridge#974), does
    // not match it.
    let observed = row(&[("PARENT", "Primary")]);
    for parent in root_spellings() {
        let item: BookNamedParent = book_with_parent("House", &parent);
        assert_eq!(
            diff_parented("group", &item, &observed).len(),
            1,
            "{parent}"
        );
    }
}

#[test]
fn is_default_group_reads_reserved_name_not_the_group_name() {
    assert!(is_default_group(&row(&[
        ("NAME", "Sundry Debtors"),
        ("RESERVEDNAME", "Sundry Debtors")
    ])));
    // A user-created group with the same displayed name as a reserved one
    // but an empty RESERVEDNAME is not a default.
    assert!(!is_default_group(&row(&[
        ("NAME", "Sundry Debtors"),
        ("RESERVEDNAME", "")
    ])));
    assert!(!is_default_group(&row(&[("NAME", "Custom Group")])));
}

#[test]
fn ledger_alter_fields_is_empty_when_the_default_already_matches_the_book() {
    // "default skip": no diff, no Alter is offered.
    let l = default_cash_ledger("0.00");
    let observed = row(&[
        ("PARENT", "Cash-in-Hand"),
        ("OPENINGBALANCE", "0.00"),
        ("ISBILLWISEON", "No"),
    ]);
    assert!(ledger_alter_fields(&l, &observed).is_empty());
}

#[test]
fn ledger_alter_fields_offers_only_the_changed_opening_balance() {
    // "default opening alter": book differs from target -> a partial Alter
    // carrying only OPENINGBALANCE, never a Create (which would overwrite).
    let l = default_cash_ledger("5000.00");
    let observed = row(&[
        ("PARENT", "Cash-in-Hand"),
        ("OPENINGBALANCE", "0.00"),
        ("ISBILLWISEON", "No"),
    ]);
    let fields = ledger_alter_fields(&l, &observed);
    assert_eq!(fields, vec![("OPENINGBALANCE", "5000.00".to_string())]);
}

#[test]
fn ledger_alter_fields_never_offers_gst_duty_head_9_4d() {
    // §8.3: GSTDUTYHEAD specifically is settable at Create but silently NOT
    // updated at Alter ("Measured both ways... the field stays empty") --
    // never offered here even when it differs from the target. TAXTYPE has
    // no equivalent citation and IS offered (see the function's doc
    // comment); the mandatory post-Alter read-back is what actually proves
    // whether it landed.
    let mut l = default_cash_ledger("0.00");
    l.parent = Some("Duties & Taxes".into()); // so the TAXTYPE gate admits it
    l.tax_type = Some("GST".into());
    l.gst_duty_head = Some("State Tax".into());
    let observed = row(&[
        ("PARENT", "Duties & Taxes"),
        ("OPENINGBALANCE", "0.00"),
        ("ISBILLWISEON", "No"),
        ("TAXTYPE", "Others"),
        ("GSTDUTYHEAD", "CGST"),
    ]);
    let fields = ledger_alter_fields(&l, &observed);
    assert!(
        fields
            .iter()
            .any(|(tag, value)| *tag == "TAXTYPE" && value == "GST"),
        "TAXTYPE should be offered: {fields:?}"
    );
    assert!(
        !fields.iter().any(|(tag, _)| *tag == "GSTDUTYHEAD"),
        "GSTDUTYHEAD must never be offered: {fields:?}"
    );
}

#[test]
fn ledger_alter_fields_offers_billwise_and_party_gstin_when_they_differ() {
    // Widened 2026-09-14 (coordinator instruction, second live rehearsal):
    // no citation establishes ISBILLWISEON or PARTYGSTIN as Alter-inert, so
    // an earlier, narrower version of this function excluding them anyway
    // was an unwarranted generalisation from the one measured field
    // (GSTDUTYHEAD). Both are offered here; the mandatory read-back proves
    // whether Tally actually applied them.
    let mut l = default_cash_ledger("0.00");
    l.is_billwise_on = Some(true);
    l.party_gstin = Some("27ZZZZZ0000Z1Z5".into());
    let observed = row(&[
        ("PARENT", "Cash-in-Hand"),
        ("OPENINGBALANCE", "0.00"),
        ("ISBILLWISEON", "No"),
        ("PARTYGSTIN", ""),
    ]);
    let fields = ledger_alter_fields(&l, &observed);
    assert!(fields.contains(&("ISBILLWISEON", "Yes".to_string())));
    assert!(fields.contains(&("PARTYGSTIN", "27ZZZZZ0000Z1Z5".to_string())));
}

#[test]
fn render_ledger_alter_xml_carries_only_the_given_fields() {
    let xml = render_ledger_alter_xml("Cash", &[("OPENINGBALANCE", "5000.00".to_string())]);
    assert_eq!(
        xml,
        "<TALLYMESSAGE><LEDGER NAME=\"Cash\" ACTION=\"Alter\">\
<OPENINGBALANCE>5000.00</OPENINGBALANCE></LEDGER></TALLYMESSAGE>"
    );
    // Never a Create, and never a field beyond what was asked for.
    assert!(!xml.contains("ACTION=\"Create\""));
    assert!(!xml.contains("PARENT"));
}

// ---------------------------------------------------------------------------
// Idempotent-resume precheck (coordinator instruction, 2026-09-14): the live
// rehearsal's ledgers were genuinely CREATED. Re-running `lab_import_masters`
// against the same book must not refuse them as collisions -- it must
// recognise them as already present and verified, and let the run proceed.
// ---------------------------------------------------------------------------

fn matching_book_ledger() -> BookLedger {
    BookLedger {
        name: "Bank Charges".into(),
        parent: Some("Indirect Expenses".into()),
        opening_balance: Some("0.00".into()),
        is_billwise_on: Some(false),
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    }
}

#[test]
fn already_present_verified_mismatches_is_empty_when_the_target_matches_the_book() {
    let l = matching_book_ledger();
    // Exactly what render_ledger_xml would have sent for this ledger, as
    // Tally would read it back: ISBILLWISEON explicit, no OPENINGBALANCE row
    // (zero), no TAXTYPE (Tally's own inert default aside).
    let observed = row(&[
        ("PARENT", "Indirect Expenses"),
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "0.00"),
        ("TAXTYPE", "Others"),
    ]);
    assert!(ledger_already_present_mismatches(&l, &observed).is_empty());
    let masters = BookMasters {
        ledgers: vec![l],
        ..Default::default()
    };
    assert!(already_present_verified_mismatches(
        MasterKind::Ledger,
        &masters,
        "Bank Charges",
        &observed
    )
    .is_empty());
}

#[test]
fn already_present_verified_mismatches_flags_a_bill_wise_flag_difference() {
    let mut l = matching_book_ledger();
    l.is_billwise_on = Some(true);
    let observed = row(&[
        ("PARENT", "Indirect Expenses"),
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "0.00"),
    ]);
    let mismatches = ledger_already_present_mismatches(&l, &observed);
    assert!(
        mismatches.iter().any(|m| m.contains("is_billwise_on")),
        "expected a bill-wise mismatch, got {mismatches:?}"
    );
}

#[test]
fn already_present_verified_mismatches_flags_a_wrong_opening_balance() {
    let l = matching_book_ledger();
    let observed = row(&[
        ("PARENT", "Indirect Expenses"),
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "500.00"),
    ]);
    let mismatches = ledger_already_present_mismatches(&l, &observed);
    assert!(
        mismatches.iter().any(|m| m.contains("opening_balance")),
        "expected an opening_balance mismatch, got {mismatches:?}"
    );
}

#[test]
fn already_present_verified_mismatches_flags_a_real_gst_duty_type_difference() {
    let mut l = matching_book_ledger();
    l.parent = Some("Duties & Taxes".into());
    l.tax_type = Some("GST".into());
    let observed = row(&[
        ("PARENT", "Duties & Taxes"),
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "0.00"),
        ("TAXTYPE", "VAT"), // wrong -- the target carries a different value
    ]);
    let mismatches = ledger_already_present_mismatches(&l, &observed);
    assert!(
        mismatches.iter().any(|m| m.contains("tax_type")),
        "expected a tax_type mismatch, got {mismatches:?}"
    );
}

#[test]
fn already_present_verified_mismatches_ignores_taxtype_others_outside_duties_and_taxes() {
    // The book never asked for a GST classification here (tax_type is
    // "Others"/absent and the parent is not Duties & Taxes), so Tally's own
    // default TAXTYPE on the observed row -- present on every ledger,
    // GST-relevant or not -- must never be treated as a mismatch.
    let l = matching_book_ledger();
    let observed = row(&[
        ("PARENT", "Indirect Expenses"),
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "0.00"),
        ("TAXTYPE", "Others"),
    ]);
    assert!(ledger_already_present_mismatches(&l, &observed).is_empty());
}

#[test]
fn already_present_verified_mismatches_covers_non_ledger_kinds_via_the_existing_diff_functions() {
    let masters = BookMasters {
        groups: vec![BookNamedParent {
            name: "Sundry Debtors (Retail)".into(),
            parent: BookParent::Named("Sundry Debtors".into()),
        }],
        ..Default::default()
    };
    let matching = row(&[("PARENT", "Sundry Debtors")]);
    assert!(already_present_verified_mismatches(
        MasterKind::Group,
        &masters,
        "Sundry Debtors (Retail)",
        &matching
    )
    .is_empty());
    let mismatching = row(&[("PARENT", "Sundry Creditors")]);
    assert!(!already_present_verified_mismatches(
        MasterKind::Group,
        &masters,
        "Sundry Debtors (Retail)",
        &mismatching
    )
    .is_empty());
}

#[test]
fn already_present_verified_classification_end_to_end() {
    // Mirrors `lab_import_masters`'s precheck loop for the case that matters
    // most after the 2026-09-14 rehearsal: an ordinary (non-default)
    // same-name ledger already in the target. If it matches the book on
    // every field this tool writes, resuming must skip it, not refuse it
    // (`already_present_verified`); if it differs, it must still fall
    // through to the ordinary `lab_master_already_exists` collision.
    let masters = BookMasters {
        ledgers: vec![matching_book_ledger()],
        ..Default::default()
    };
    // Not a Tally default, so the loop's default-ledger branch never fires
    // for it -- it reaches the idempotent-resume check either way.
    assert!(!is_default_ledger("Bank Charges", "Indirect Expenses"));

    let matching_row = row(&[
        ("NAME", "Bank Charges"),
        ("PARENT", "Indirect Expenses"),
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "0.00"),
    ]);
    assert!(already_present_verified_mismatches(
        MasterKind::Ledger,
        &masters,
        "Bank Charges",
        &matching_row
    )
    .is_empty());

    let mismatched_row = row(&[
        ("NAME", "Bank Charges"),
        ("PARENT", "Direct Expenses"), // wrong parent -- a real difference
        ("ISBILLWISEON", "No"),
        ("OPENINGBALANCE", "0.00"),
    ]);
    assert!(!already_present_verified_mismatches(
        MasterKind::Ledger,
        &masters,
        "Bank Charges",
        &mismatched_row
    )
    .is_empty());
}

// ---------------------------------------------------------------------------
// Ledger reconcile via partial Alter (coordinator instruction, 2026-09-14,
// second live rehearsal): a pre-existing ledger whose PARENT matches the
// book but some other writable field does not is reconciled, not refused;
// a PARENT (or otherwise unreconcilable) difference still refuses.
// ---------------------------------------------------------------------------

#[test]
fn ledger_parent_mismatch_is_none_when_the_book_specifies_no_parent() {
    // Nothing to compare, so nothing to refuse on.
    let l = BookLedger {
        parent: None,
        ..matching_book_ledger()
    };
    let row = row(&[("PARENT", "Anything At All")]);
    assert!(ledger_parent_mismatch(&l, &row).is_none());
}

#[test]
fn ledger_parent_mismatch_is_none_when_parents_match_under_the_9_4d_fold() {
    let l = matching_book_ledger();
    let row = row(&[("PARENT", "indirect-expenses")]); // hyphen/case fold
    assert!(ledger_parent_mismatch(&l, &row).is_none());
}

#[test]
fn ledger_parent_mismatch_flags_a_real_difference() {
    let l = matching_book_ledger();
    let row = row(&[("PARENT", "Direct Expenses")]);
    let mismatch = ledger_parent_mismatch(&l, &row);
    assert!(mismatch.is_some());
    assert!(mismatch.unwrap().contains("parent"));
}

#[test]
fn ordinary_ledger_reconcile_classification_end_to_end() {
    // Mirrors `lab_import_masters`'s precheck loop for the new reconcile
    // path: parent matches -> reconcile candidate with exactly the
    // differing writable field(s); parent differs -> still a collision,
    // never offered for Alter regardless of how many other fields match.
    let masters = BookMasters {
        ledgers: vec![matching_book_ledger()], // "Bank Charges", Indirect Expenses, No, 0.00
        ..Default::default()
    };
    let book_ledger = &masters.ledgers[0];

    // Parent matches, ISBILLWISEON differs -- a real live scenario: 17
    // ledgers CREATED bill-wise No, book now says two of them should be Yes.
    let billwise_only_diff = row(&[
        ("PARENT", "Indirect Expenses"),
        ("ISBILLWISEON", "Yes"),
        ("OPENINGBALANCE", "0.00"),
    ]);
    assert!(ledger_parent_mismatch(book_ledger, &billwise_only_diff).is_none());
    let fields = ledger_alter_fields(book_ledger, &billwise_only_diff);
    assert_eq!(fields, vec![("ISBILLWISEON", "No".to_string())]);

    // Parent differs -- still refuse, even though ISBILLWISEON also
    // happens to differ (never offered as a partial Alter for a ledger
    // whose group changed).
    let parent_and_billwise_diff = row(&[
        ("PARENT", "Direct Expenses"),
        ("ISBILLWISEON", "Yes"),
        ("OPENINGBALANCE", "0.00"),
    ]);
    assert!(ledger_parent_mismatch(book_ledger, &parent_and_billwise_diff).is_some());
    // (the precheck loop never calls `ledger_alter_fields` once
    // `ledger_parent_mismatch` is `Some` -- this is the gate that decides
    // reconcile vs. refuse, exercised directly here.)
}

#[test]
fn default_ledger_and_default_group_precheck_classification_end_to_end() {
    // A compact end-to-end check of the precheck classification a real
    // `lab_import_masters` call performs: for each requested master, decide
    // default-skip vs. true-collision the same way the tool body does.
    let requested_ledgers = [default_cash_ledger("5000.00"), default_pl_ledger()];
    let existing_ledger_rows = [
        row(&[
            ("NAME", "Cash"),
            ("PARENT", "Cash-in-Hand"),
            ("OPENINGBALANCE", "0.00"),
            ("ISBILLWISEON", "No"),
        ]),
        row(&[
            ("NAME", "Profit & Loss A/c"),
            ("PARENT", "\u{fffd}#4; Primary"),
            ("OPENINGBALANCE", "0.00"),
            ("ISBILLWISEON", "No"),
        ]),
    ];
    let mut collisions = Vec::new();
    let mut alters = Vec::new();
    for ledger in &requested_ledgers {
        let existing = find_readback_row(&existing_ledger_rows, &ledger.name).unwrap();
        let observed_parent = existing.get("PARENT").map(String::as_str).unwrap_or("");
        if is_default_ledger(&ledger.name, observed_parent) {
            alters.push((ledger.name.clone(), ledger_alter_fields(ledger, existing)));
        } else {
            collisions.push(ledger.name.clone());
        }
    }
    assert!(collisions.is_empty(), "both are real Tally defaults");
    assert_eq!(alters[0].0, "Cash");
    assert_eq!(alters[0].1, vec![("OPENINGBALANCE", "5000.00".to_string())]);
    assert_eq!(alters[1].0, "Profit & Loss A/c");
    assert!(
        alters[1].1.is_empty(),
        "Profit & Loss A/c already matches -> default skip, no Alter"
    );

    // "true collision still refused": a non-default same-name ledger.
    let existing_debtor_rows = vec![row(&[
        ("NAME", "Sample Cables Private Limited"),
        ("PARENT", "Sundry Debtors"),
    ])];
    let requested_debtor = BookLedger {
        name: "Sample Cables Private Limited".into(),
        parent: Some("Sundry Debtors".into()),
        opening_balance: None,
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    let existing = find_readback_row(&existing_debtor_rows, &requested_debtor.name).unwrap();
    let observed_parent = existing.get("PARENT").map(String::as_str).unwrap_or("");
    assert!(
        !is_default_ledger(&requested_debtor.name, observed_parent),
        "an ordinary pre-existing ledger is never treated as a default"
    );
    let _ = requested_debtor.parent; // constructed only to exercise the classification above
}

// ---------------------------------------------------------------------------
// Explicit Tally-rejection reporting (2026-09-14 rehearsal: 17 ledgers sent,
// Tally answered CREATED=0 ERRORS=0 EXCEPTIONS=17, no mutation).
// ---------------------------------------------------------------------------

/// The exact response Tally returned for the failing rehearsal (captured in
/// the request-evidence directory as this batch's `.response.xml`).
const REHEARSAL_REJECTION_RESPONSE: &str = "<RESPONSE>\
 <CREATED>0</CREATED>\
 <ALTERED>0</ALTERED>\
 <DELETED>0</DELETED>\
 <LASTVCHID>0</LASTVCHID>\
 <LASTMID>0</LASTMID>\
 <COMBINED>0</COMBINED>\
 <IGNORED>0</IGNORED>\
 <ERRORS>0</ERRORS>\
 <CANCELLED>0</CANCELLED>\
 <EXCEPTIONS>17</EXCEPTIONS>\
</RESPONSE>";

const CLEAN_RESPONSE: &str = "<RESPONSE>\
 <CREATED>17</CREATED>\
 <ALTERED>0</ALTERED>\
 <DELETED>0</DELETED>\
 <LASTVCHID>0</LASTVCHID>\
 <LASTMID>0</LASTMID>\
 <COMBINED>0</COMBINED>\
 <IGNORED>0</IGNORED>\
 <ERRORS>0</ERRORS>\
 <CANCELLED>0</CANCELLED>\
 <EXCEPTIONS>0</EXCEPTIONS>\
</RESPONSE>";

#[test]
fn tally_rejected_true_for_the_exact_rehearsal_response() {
    let outcome = bridge_tally_protocol::parse_import_outcome(REHEARSAL_REJECTION_RESPONSE)
        .expect("valid RESPONSE shape");
    assert!(tally_rejected(outcome.counters()));
    assert_eq!(outcome.counters().created, 0);
    assert_eq!(outcome.counters().exceptions, 17);
}

#[test]
fn tally_rejected_false_for_a_clean_response() {
    let outcome =
        bridge_tally_protocol::parse_import_outcome(CLEAN_RESPONSE).expect("valid RESPONSE shape");
    assert!(!tally_rejected(outcome.counters()));
}

#[test]
fn tally_rejected_true_when_errors_reported_even_with_zero_exceptions() {
    let response = "<RESPONSE><CREATED>0</CREATED><ALTERED>0</ALTERED><DELETED>0</DELETED>\
<LASTVCHID>0</LASTVCHID><LASTMID>0</LASTMID><COMBINED>0</COMBINED><IGNORED>0</IGNORED>\
<ERRORS>2</ERRORS><CANCELLED>0</CANCELLED><EXCEPTIONS>0</EXCEPTIONS></RESPONSE>";
    let outcome =
        bridge_tally_protocol::parse_import_outcome(response).expect("valid RESPONSE shape");
    assert!(tally_rejected(outcome.counters()));
}

#[test]
fn tally_rejection_message_reports_counters_and_no_line_errors_when_absent() {
    let outcome = bridge_tally_protocol::parse_import_outcome(REHEARSAL_REJECTION_RESPONSE)
        .expect("valid RESPONSE shape");
    assert!(
        outcome.tally_line_errors().is_empty(),
        "the captured rehearsal response carried no LINEERROR text"
    );
    let message = tally_rejection_message("Ledger", &outcome);
    assert_eq!(
        message,
        "Ledger rejected by Tally: CREATED=0 ALTERED=0 ERRORS=0 EXCEPTIONS=17"
    );
    assert!(!message.contains("LINEERROR"));
}

/// The rehearsal's counters with `lineerrors` appended: synthetic text in a
/// derived response, since no captured rejection carries a LINEERROR.
fn rejection_with_line_errors(lineerrors: &str) -> String {
    REHEARSAL_REJECTION_RESPONSE.replace("</RESPONSE>", &format!("{lineerrors}</RESPONSE>"))
}

#[test]
fn the_rejection_message_reads_every_lineerror_from_the_import_outcome() {
    let response = rejection_with_line_errors(
        "<LINEERROR>Could not set OPENINGBALANCE : Duplicate name</LINEERROR>\
<LINEERROR>Vch/Ledger deletion/alteration is not permitted</LINEERROR>",
    );
    let outcome =
        bridge_tally_protocol::parse_import_outcome(&response).expect("valid RESPONSE shape");
    let message = tally_rejection_message("Ledger", &outcome);
    assert_eq!(
        message,
        "Ledger rejected by Tally: CREATED=0 ALTERED=0 ERRORS=0 EXCEPTIONS=17 \
LINEERROR: Could not set OPENINGBALANCE : Duplicate name; \
Vch/Ledger deletion/alteration is not permitted"
    );
}

#[test]
fn an_empty_lineerror_adds_no_empty_entry_to_the_rejection_message() {
    let response = rejection_with_line_errors(
        "<LINEERROR>Could not set OPENINGBALANCE : Duplicate name</LINEERROR>\
<LINEERROR></LINEERROR>",
    );
    let outcome =
        bridge_tally_protocol::parse_import_outcome(&response).expect("valid RESPONSE shape");
    assert_eq!(outcome.tally_line_errors().len(), 2);
    assert!(tally_rejection_message("Ledger", &outcome)
        .ends_with(" LINEERROR: Could not set OPENINGBALANCE : Duplicate name"));
}

#[test]
fn a_lineerror_split_by_a_reference_stays_one_text() {
    // quick_xml delivers `&amp;` as its own `GeneralRef` event, separate from
    // the surrounding `Text`. The ledger name "RAM & SONS" is invented.
    let response = rejection_with_line_errors(
        "<LINEERROR>Ledger &quot;RAM &amp; SONS&quot; already exists</LINEERROR>",
    );
    let outcome =
        bridge_tally_protocol::parse_import_outcome(&response).expect("valid RESPONSE shape");
    let texts = outcome
        .tally_line_errors()
        .iter()
        .map(bridge_tally_protocol::TallyLineError::text)
        .collect::<Vec<_>>();
    assert_eq!(
        texts,
        vec!["Ledger \"RAM & SONS\" already exists"],
        "a reference-split message must stay one text, not several"
    );
}

/// The lab tools carry the import outcome's bounds (#696): at most
/// `MAX_TALLY_LINE_ERRORS` texts, each clipped and with control characters
/// replaced, and the rest counted, never a second, unbounded reading.
#[test]
fn the_rejection_message_is_bounded_as_the_import_outcome_bounds_it() {
    let clipped = "x".repeat(bridge_tally_protocol::MAX_TALLY_LINE_ERROR_CHARS + 1);
    let mut lineerrors = format!("<LINEERROR>{clipped}</LINEERROR><LINEERROR>a\u{7}b</LINEERROR>");
    for _ in 0..bridge_tally_protocol::MAX_TALLY_LINE_ERRORS {
        lineerrors.push_str("<LINEERROR>e</LINEERROR>");
    }
    let outcome =
        bridge_tally_protocol::parse_import_outcome(&rejection_with_line_errors(&lineerrors))
            .expect("valid RESPONSE shape");
    let kept = outcome.tally_line_errors();
    assert!(kept.len() <= bridge_tally_protocol::MAX_TALLY_LINE_ERRORS);
    assert!(outcome.tally_line_errors_omitted() >= 2);
    assert!(kept[0].truncated());
    assert_eq!(kept[1].text(), "a\u{fffd}b");
    let message = tally_rejection_message("Ledger", &outcome);
    assert!(!message.contains(&clipped));
    assert!(!message.contains('\u{7}'));
    assert!(message.ends_with(&format!(
        " ({} LINEERROR text(s) not kept)",
        outcome.tally_line_errors_omitted()
    )));
}

#[test]
fn tally_import_counters_json_surfaces_every_counter() {
    let outcome = bridge_tally_protocol::parse_import_outcome(REHEARSAL_REJECTION_RESPONSE)
        .expect("valid RESPONSE shape");
    let json = tally_import_counters_json(outcome.counters());
    assert_eq!(json["created"], 0);
    assert_eq!(json["errors"], 0);
    assert_eq!(json["exceptions"], 17);
}

#[test]
fn a_captured_forbidden_reference_in_voucher_read_back_reads_as_the_marker() {
    // No captured voucher carries `&#4;` in a field the read-back keeps; the
    // entry-wildcard capture has it on GST fields. The captured atom is moved
    // into the first captured NARRATION, and every other voucher must read
    // exactly as it did.
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-entry-wildcard-allocations.utf16le.xml"
    );
    let captured = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let atom = "&#4; Not Applicable";
    assert!(captured.contains(&format!(">{atom}</GSTCLASS>")));
    // The capture's first non-empty narration, whatever it says.
    let open = "<NARRATION TYPE=\"String\">";
    let start = captured
        .find(open)
        .expect("the capture carries a narration")
        + open.len();
    let narration = &captured[start..start + captured[start..].find('<').unwrap()];
    let derived = format!(
        "{}{}{}",
        &captured[..start],
        atom,
        &captured[start + narration.len()..]
    );
    assert_ne!(derived, captured);
    let before = parse_voucher_readback_nested(&captured).expect("capture parses");
    let after = parse_voucher_readback_nested(&derived).expect("derived capture parses");
    assert_eq!(before.len(), after.len());
    let changed = before
        .iter()
        .position(|voucher| voucher.narration.as_deref() == Some(narration))
        .expect("the capture's narration is read");
    assert_eq!(
        after[changed].narration.as_deref(),
        Some("\u{fffd}#4; Not Applicable")
    );
    for (index, (was, now)) in before.iter().zip(&after).enumerate() {
        if index != changed {
            assert_eq!(was.narration, now.narration);
        }
        assert_eq!(was.voucher_number, now.voucher_number);
        assert_eq!(was.ledger_entries, now.ledger_entries);
    }
}

fn book_start(yyyymmdd: &str) -> NativeLedgerExportPeriod {
    let date = bridge_tally_core::TallyDate::parse(yyyymmdd.to_string()).unwrap();
    NativeLedgerExportPeriod::new(DateBoundaryProfile::ModeAgnostic, date.clone(), date).unwrap()
}

#[test]
fn every_lab_write_master_read_loads_the_book_start_period() {
    for kind in MasterKind::IMPORT_ORDER {
        let request = render_master_collection_request(
            "BRIDGE SYNTHETIC BOOK",
            kind,
            &book_start("20240401"),
        )
        .unwrap();
        let statics = request
            .split_once("<STATICVARIABLES>")
            .and_then(|(_, rest)| rest.split_once("</STATICVARIABLES>"))
            .map(|(inner, _)| inner)
            .unwrap();
        assert_eq!(
            statics,
            "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>\
<SVCURRENTCOMPANY>BRIDGE SYNTHETIC BOOK</SVCURRENTCOMPANY>\
<SVFROMDATE TYPE=\"Date\">20240401</SVFROMDATE>\
<SVTODATE TYPE=\"Date\">20240401</SVTODATE>",
            "{}",
            kind.tally_type()
        );
    }
}

/// A simulated two-year book whose loaded display period is its second year.
/// Its ledger opened the first year at 1000.00 and the second at 1750.00.
/// Tally reports a master's `OPENINGBALANCE` for the period the request's
/// `SVFROMDATE` loads, and for the display period when it carries none
/// (protocol reference §5.5). The same model answers stock items with
/// quantities.
fn multi_year_book_answer(request: &str) -> String {
    let first_period = request.contains(r#"<SVFROMDATE TYPE="Date">20240401</SVFROMDATE>"#);
    let undated = !request.contains("<SVFROMDATE");
    assert!(
        first_period || undated,
        "the model knows only these two periods"
    );
    let (ledger_opening, stock_opening) = if first_period {
        ("1000.00", "10 Nos")
    } else {
        ("1750.00", "4 Nos")
    };
    if request.contains("<TYPE>Ledger</TYPE>") {
        format!(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<LEDGER NAME=\"Bridge Synthetic Supplier\"><PARENT>Sundry Creditors</PARENT>\
<OPENINGBALANCE>{ledger_opening}</OPENINGBALANCE></LEDGER>\
</COLLECTION></DATA></BODY></ENVELOPE>"
        )
    } else {
        assert!(request.contains("<TYPE>StockItem</TYPE>"));
        format!(
            "<ENVELOPE><HEADER><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>\
<STOCKITEM NAME=\"Bridge Synthetic Widget\"><PARENT>&#4; Primary</PARENT>\
<OPENINGBALANCE>{stock_opening}</OPENINGBALANCE></STOCKITEM>\
</COLLECTION></DATA></BODY></ENVELOPE>"
        )
    }
}

#[test]
fn a_correct_write_on_a_book_viewed_in_a_later_period_reads_back_as_written() {
    // bridge#568. The read-back sends the pre-check's own request builder to
    // a book whose display period is not its first. The book asks for the
    // first period's opening, which is what Tally holds.
    let supplier = BookLedger {
        name: "Bridge Synthetic Supplier".into(),
        parent: Some("Sundry Creditors".into()),
        opening_balance: Some("1000.00".into()),
        is_billwise_on: None,
        party_gstin: None,
        tax_type: None,
        gst_duty_head: None,
        opening_bill_allocations: vec![],
    };
    let period = book_start("20240401");
    let request =
        render_master_collection_request("BRIDGE SYNTHETIC BOOK", MasterKind::Ledger, &period)
            .unwrap();
    let rows = parse_lab_master_rows(&multi_year_book_answer(&request), "Ledger").unwrap();
    let row = find_readback_row(&rows, &supplier.name).expect("ledger read back");
    assert_eq!(diff_ledger(&supplier, row), Vec::<String>::new());

    // A wrong write (the second period's figure booked as the opening) must
    // not match.
    let wrong = BookLedger {
        opening_balance: Some("1750.00".into()),
        ..supplier.clone()
    };
    assert_eq!(diff_ledger(&wrong, row).len(), 1);

    let item: BookStockItem = serde_json::from_value(serde_json::json!({
        "name": "Bridge Synthetic Widget",
        "parent": "Primary",
        "opening_qty": "10 Nos"
    }))
    .unwrap();
    let request =
        render_master_collection_request("BRIDGE SYNTHETIC BOOK", MasterKind::StockItem, &period)
            .unwrap();
    let rows = parse_lab_master_rows(&multi_year_book_answer(&request), "StockItem").unwrap();
    let row = find_readback_row(&rows, &item.name).expect("stock item read back");
    assert_eq!(diff_stock_item(&item, row), Vec::<String>::new());
}

// ---------------------------------------------------------------------------
// Opening bills are refused before anything is sent (bridge#1500)
// ---------------------------------------------------------------------------

fn masters_with_opening_bills() -> BookMasters {
    serde_json::from_value(json!({"ledgers": [
        {"name": "Lab Party P1", "parent": "Sundry Debtors", "opening_balance": "-15000.00",
         "is_billwise_on": true, "opening_bill_allocations": [
            {"name": "OB-1", "bill_type": "New Ref", "amount": "-10000.00"},
            {"bill_type": "On Account", "amount": "-5000.00"}]},
        {"name": "Lab Bank", "parent": "Bank Accounts", "opening_balance": "-1000.00",
         "opening_bill_allocations": []},
        {"name": "Lab Party P2", "parent": "Sundry Creditors", "opening_balance": "700.00",
         "is_billwise_on": true, "opening_bill_allocations": [
            {"name": "OB-2", "bill_type": "New Ref", "amount": "700.00"}]}
    ]}))
    .unwrap()
}

#[test]
fn a_ledger_with_opening_bills_is_refused_naming_every_such_ledger() {
    assert_eq!(
        refuse_unsendable_masters(&masters_with_opening_bills()),
        Err(LabMastersRefusal::OpeningBillsUnsupported {
            ledgers: vec!["Lab Party P1".into(), "Lab Party P2".into()],
        })
    );
}

#[test]
fn a_book_without_opening_bills_is_not_refused() {
    let mut masters = masters_with_opening_bills();
    masters
        .ledgers
        .retain(|l| l.opening_bill_allocations.is_empty());
    assert_eq!(masters.ledgers.len(), 1);
    assert_eq!(refuse_unsendable_masters(&masters), Ok(()));
    let absent: BookMasters =
        serde_json::from_value(json!({"ledgers": [{"name": "Lab Cash"}]})).unwrap();
    assert_eq!(refuse_unsendable_masters(&absent), Ok(()));
}

/// The refusal costs Tally nothing: a gateway double that counts every request
/// it reads sees none. The same server then reaches the double with
/// `tally_status`, so the zero is a measurement and not an unreachable double.
#[tokio::test]
async fn the_opening_bills_refusal_runs_before_the_first_request() {
    use tally_protocol_simulator::{
        Fixture, ProductStatus, ScenarioPlan, SequenceSimulator, WireEncoding,
    };
    let raw = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
    );
    let captured = String::from_utf16(
        &raw.chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let simulator = SequenceSimulator::spawn(vec![
        ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime)),
        ScenarioPlan::new(Fixture::SyntheticXml(captured)).with_encoding(WireEncoding::Utf16Le),
    ])
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let args = json!({
        "masters": {"ledgers": [
            {"name": "Lab Party P1", "parent": "Sundry Debtors", "opening_balance": "-15000.00",
             "is_billwise_on": true, "opening_bill_allocations": [
                {"name": "OB-1", "bill_type": "New Ref", "amount": "-10000.00"}]}
        ]},
        "company_guid": "61c6de69-1748-461c-ad3f-162cb949df9f",
    });
    let refusal = match lab_import_masters(&server, &args).await {
        Ok(_) => panic!("a ledger with opening bills was not refused"),
        Err(failure) => failure,
    };
    let expected = LabMastersRefusal::OpeningBillsUnsupported {
        ledgers: vec!["Lab Party P1".into()],
    };
    assert_eq!(refusal.code, expected.code().as_str());
    assert_eq!(simulator.received(), 0);
    let log =
        fs::read_to_string(directory.path().join("lab/lab-precheck-collisions.jsonl")).unwrap();
    let records: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0]["collisions"], json!(expected.logged_entries()));
    assert_eq!(
        records[0]["collisions"],
        json!(["Ledger:Lab Party P1:opening_bills"])
    );

    let status = server.call_tool("tally_status", json!({})).await;
    assert_eq!(status["isError"], false, "{status}");
    assert_eq!(simulator.finish().unwrap().len(), 2);
}

/// Every field a read-back says it compared is one whose difference it
/// reports, so `compared` never claims more than the diff checks.
#[test]
fn each_ledger_field_listed_as_compared_is_a_field_the_read_back_reports() {
    let book: BookLedger = serde_json::from_value(json!({
        "name": "Lab Duty", "parent": "Duties & Taxes", "opening_balance": "-100.00",
        "is_billwise_on": false, "party_gstin": "27ZZZZZ0000Z1Z5",
        "tax_type": "GST", "gst_duty_head": "Central Tax"
    }))
    .unwrap();
    let matching = row(&[
        ("NAME", "Lab Duty"),
        ("PARENT", "Duties & Taxes"),
        ("OPENINGBALANCE", "-100.00"),
        ("ISBILLWISEON", "No"),
        ("PARTYGSTIN", "27ZZZZZ0000Z1Z5"),
        ("TAXTYPE", "GST"),
        ("GSTDUTYHEAD", "Central Tax"),
    ]);
    assert_eq!(
        ledger_already_present_mismatches(&book, &matching),
        Vec::<String>::new()
    );
    let column = |field: &str| match field {
        "parent" => "PARENT",
        "opening_balance" => "OPENINGBALANCE",
        "party_gstin" => "PARTYGSTIN",
        "is_billwise_on" => "ISBILLWISEON",
        "tax_type" => "TAXTYPE",
        "gst_duty_head" => "GSTDUTYHEAD",
        other => panic!("no read-back column for {other}"),
    };
    let differing = |field: &str| {
        let mut changed = matching.clone();
        changed.insert(column(field).to_string(), "Different 999".to_string());
        changed
    };
    for field in MasterKind::Ledger.created_compared() {
        assert_eq!(diff_ledger(&book, &differing(field)).len(), 1, "{field}");
    }
    for field in MasterKind::Ledger.present_compared() {
        assert_eq!(
            ledger_already_present_mismatches(&book, &differing(field)).len(),
            1,
            "{field}"
        );
    }
}

#[test]
fn the_compared_report_names_the_fields_of_each_requested_kind_only() {
    let masters: BookMasters = serde_json::from_value(json!({
        "units": [{"name": "Nos"}],
        "ledgers": [{"name": "Lab Cash"}]
    }))
    .unwrap();
    assert_eq!(
        compared_report(&masters),
        json!({
            "Unit": {"created": ["decimal_places"], "already_present_verified": ["decimal_places"]},
            "Ledger": {
                "created": ["parent", "opening_balance", "party_gstin"],
                "already_present_verified": ["parent", "opening_balance", "party_gstin",
                    "is_billwise_on", "tax_type", "gst_duty_head"],
                "altered_verified": ["parent", "opening_balance", "party_gstin",
                    "is_billwise_on", "tax_type", "gst_duty_head"]
            }
        })
    );
}

// ---------------------------------------------------------------------------
// A master directly under the root (bridge#974)
//
// TallyPrime 7.1 refused a bare `Primary` parent (godown: "Godown 'Primary'
// does not exist!"; stock item: "Stock Group 'Primary' does not exist!"), and a
// godown with no parent was refused the same way. The measured forms are in
// bridge#974: a stock item and a stock group with no `PARENT`, a godown with
// `&#4; Primary` (1-2 samples each, TallyPrime 7.1 Silver).
// ---------------------------------------------------------------------------

/// Every way a book can name the root, and the absence of a parent.
fn root_spellings() -> Vec<Value> {
    vec![
        Value::Null,
        json!("Primary"),
        json!("primary"),
        json!("\u{4} Primary"),
        json!("&#4; Primary"),
        json!("\u{fffd}#4; Primary"),
    ]
}

fn book_with_parent<T: for<'de> Deserialize<'de>>(name: &str, parent: &Value) -> T {
    let mut book = json!({"name": name});
    if !parent.is_null() {
        book["parent"] = parent.clone();
    }
    serde_json::from_value(book).expect("book parses")
}

fn captured_rows(bytes: &[u8], row_tag: &str) -> Vec<BTreeMap<String, String>> {
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    super::super::parse_lab_master_rows(&xml, row_tag).expect("captured rows parse")
}

#[test]
fn a_root_stock_item_is_sent_with_no_parent_element() {
    for parent in root_spellings() {
        let mut book = json!({"name": "Lab Widget A", "base_unit": "Nos"});
        if !parent.is_null() {
            book["parent"] = parent.clone();
        }
        let item: BookStockItem = serde_json::from_value(book).unwrap();
        assert_eq!(
            render_stock_item_xml(&item),
            "<TALLYMESSAGE><STOCKITEM NAME=\"Lab Widget A\" ACTION=\"Create\">\
<NAME>Lab Widget A</NAME><BASEUNITS>Nos</BASEUNITS></STOCKITEM></TALLYMESSAGE>",
            "book parent {parent}"
        );
    }
}

#[test]
fn a_root_stock_group_is_sent_with_no_parent_element() {
    for parent in root_spellings() {
        let group: BookNamedParent = book_with_parent("Lab Group A", &parent);
        assert_eq!(
            render_parented_xml(MasterKind::StockGroup, &group).unwrap(),
            "<TALLYMESSAGE><STOCKGROUP NAME=\"Lab Group A\" ACTION=\"Create\">\
<NAME>Lab Group A</NAME></STOCKGROUP></TALLYMESSAGE>",
            "book parent {parent}"
        );
    }
}

#[test]
fn a_root_godown_is_sent_with_the_reserved_root_reference() {
    // bridge#974, third measurement: the one form of a root godown that
    // TallyPrime 7.1 accepted. The reference is written as the literal text
    // `&#4;`, not through `xml_escape`, which would turn the `&` into `&amp;`.
    for parent in root_spellings() {
        let godown: BookNamedParent = book_with_parent("R3 Godown A", &parent);
        assert_eq!(
            render_parented_xml(MasterKind::Godown, &godown).unwrap(),
            "<TALLYMESSAGE><GODOWN NAME=\"R3 Godown A\" ACTION=\"Create\">\
<NAME>R3 Godown A</NAME><PARENT>&#4; Primary</PARENT></GODOWN></TALLYMESSAGE>",
            "book parent {parent}"
        );
    }
}

#[test]
fn a_godown_under_another_godown_still_names_its_parent_escaped() {
    let godown: BookNamedParent = book_with_parent("Bay 1", &json!("Wing A & B"));
    assert_eq!(
        render_parented_xml(MasterKind::Godown, &godown).unwrap(),
        "<TALLYMESSAGE><GODOWN NAME=\"Bay 1\" ACTION=\"Create\"><NAME>Bay 1</NAME>\
<PARENT>Wing A &amp; B</PARENT></GODOWN></TALLYMESSAGE>"
    );
}

#[test]
fn a_root_book_entry_reads_back_only_from_a_row_under_the_captured_root() {
    // Captured rows: every parent below is the `&#4; Primary` Tally sent.
    let godown_rows = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/masters_godowns_shape_lab_live.utf16le.xml"
        ),
        "GODOWN",
    );
    let group_rows = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/masters_stock_groups_shape_lab_live.utf16le.xml"
        ),
        "STOCKGROUP",
    );
    let item_rows = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/stock_items_negative_sale_lab_live.utf16le.xml"
        ),
        "STOCKITEM",
    );
    assert_eq!(
        (godown_rows.len(), group_rows.len(), item_rows.len()),
        (2, 3, 2)
    );
    for parent in root_spellings() {
        for row in &godown_rows {
            let book: BookNamedParent = book_with_parent(&row["NAME"], &parent);
            assert_eq!(
                diff_parented("godown", &book, row),
                Vec::<String>::new(),
                "{parent}"
            );
        }
        for row in &group_rows {
            let book: BookNamedParent = book_with_parent(&row["NAME"], &parent);
            assert_eq!(
                diff_parented("stock group", &book, row),
                Vec::<String>::new(),
                "{parent}"
            );
        }
        for row in &item_rows {
            let book: BookStockItem = book_with_parent(&row["NAME"], &parent);
            assert_eq!(
                diff_stock_item(&book, row),
                Vec::<String>::new(),
                "{parent}"
            );
        }
    }
}

#[test]
fn a_root_book_entry_does_not_read_back_from_a_row_under_a_named_parent() {
    // Captured: every stock item here sits under a named stock group. A book
    // that asks for the root, or leaves the parent out, must see the
    // difference; it did not, because an absent parent was never compared.
    let rows = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/stock_items_shape_lab_fy_live.utf16le.xml"
        ),
        "STOCKITEM",
    );
    assert!(!rows.is_empty());
    for parent in root_spellings() {
        for row in &rows {
            let book: BookStockItem = book_with_parent(&row["NAME"], &parent);
            assert_eq!(
                diff_stock_item(&book, row).len(),
                1,
                "{parent} against {:?}",
                row["PARENT"]
            );
        }
    }
    // A named parent that matches the captured row still reads back.
    let row = &rows[0];
    let book: BookStockItem = book_with_parent(&row["NAME"], &json!(row["PARENT"]));
    assert_eq!(diff_stock_item(&book, row), Vec::<String>::new());
}

#[test]
fn a_book_entry_with_no_parent_is_compared_for_every_parented_kind() {
    let named = row(&[("PARENT", "Factory Floor")]);
    let godown: BookNamedParent = book_with_parent("Bay 1", &Value::Null);
    assert_eq!(diff_parented("godown", &godown, &named).len(), 1);
    let group: BookNamedParent = book_with_parent("Bay 1", &Value::Null);
    assert_eq!(diff_parented("stock group", &group, &named).len(), 1);
    // No PARENT column at all is not the root either.
    assert_eq!(diff_parented("godown", &godown, &row(&[])).len(), 1);
}

#[test]
fn a_group_under_the_root_is_refused_before_anything_is_sent() {
    // bridge#974: no root form has been measured for a Group.
    for parent in root_spellings() {
        let masters = BookMasters {
            groups: vec![book_with_parent("Lab Group R", &parent)],
            ..Default::default()
        };
        let refusal = refuse_unsendable_masters(&masters)
            .expect_err("a root group is refused, whatever its spelling");
        assert_eq!(
            refusal.code().as_str(),
            "lab_root_parent_unmeasured",
            "{parent}"
        );
        assert_eq!(
            refusal.logged_entries(),
            vec!["Group:Lab Group R:root_parent"]
        );
    }
    let under_a_group = BookMasters {
        groups: vec![book_with_parent("Lab Group N", &json!("Current Assets"))],
        ..Default::default()
    };
    assert_eq!(refuse_unsendable_masters(&under_a_group), Ok(()));
}

#[test]
fn a_book_parent_is_parsed_once_into_the_root_or_a_name() {
    for parent in root_spellings() {
        let item: BookNamedParent = book_with_parent("X", &parent);
        assert_eq!(item.parent, BookParent::Root, "{parent}");
    }
    let null_parent: BookNamedParent =
        serde_json::from_value(json!({"name": "X", "parent": null})).unwrap();
    assert_eq!(null_parent.parent, BookParent::Root);
    let item: BookNamedParent = book_with_parent("X", &json!("Raw Chemicals"));
    assert_eq!(item.parent, BookParent::Named("Raw Chemicals".into()));
    // A blank parent is neither the root nor a name: the book is refused.
    for blank in ["", "   "] {
        assert!(
            serde_json::from_value::<BookNamedParent>(json!({"name": "X", "parent": blank}))
                .is_err(),
            "{blank:?}"
        );
        assert!(
            serde_json::from_value::<BookStockItem>(json!({"name": "X", "parent": blank})).is_err(),
            "{blank:?}"
        );
    }
}

#[test]
fn the_batch_renderer_does_not_render_a_root_group() {
    // The refusal before the first request is the guard; this is the renderer
    // saying the same if it is ever reached with one.
    let masters = BookMasters {
        groups: vec![book_with_parent("Lab Group R", &Value::Null)],
        ..Default::default()
    };
    assert_eq!(
        render_master_batch_xml(
            &crate::synthetic_company_name("BRIDGE SYNTHETIC BOOK"),
            MasterKind::Group,
            &masters
        ),
        Err(LabMastersRefusal::RootParentUnmeasured {
            groups: vec!["Lab Group R".into()]
        })
    );
    let named = BookMasters {
        godowns: vec![book_with_parent("Bay 1", &Value::Null)],
        ..Default::default()
    };
    let xml = render_master_batch_xml(
        &crate::synthetic_company_name("BRIDGE SYNTHETIC BOOK"),
        MasterKind::Godown,
        &named,
    )
    .unwrap();
    assert!(
        xml.ends_with("<PARENT>&#4; Primary</PARENT></GODOWN></TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"),
        "{xml}"
    );
}

#[test]
fn after_a_rejected_batch_the_read_lists_only_the_requested_names_it_shows() {
    // Captured stock items: `Lab Item NEG` and `Lab Item POS`.
    let rows = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/stock_items_negative_sale_lab_live.utf16le.xml"
        ),
        "STOCKITEM",
    );
    let chunk = |names: &[&str]| BookMasters {
        stock_items: names
            .iter()
            .map(|name| book_with_parent(name, &Value::Null))
            .collect(),
        ..Default::default()
    };
    let (report, present) = rejected_batch_readback(
        MasterKind::StockItem,
        &chunk(&["Lab Item NEG", "Lab Widget Z"]),
        &rows,
    );
    assert_eq!(present, vec!["Lab Item NEG".to_string()]);
    assert_eq!(
        report,
        json!({"state": "present", "present": ["Lab Item NEG"]})
    );

    let (report, present) =
        rejected_batch_readback(MasterKind::StockItem, &chunk(&["Lab Widget Z"]), &rows);
    assert!(present.is_empty());
    assert_eq!(report["state"], "not_shown");
    let note = report["note"].as_str().unwrap();
    assert_eq!(
        note,
        "the read did not show them; the pre-import backup is the way back if Tally holds them"
    );
    // The read is never described as showing that nothing was written, and
    // the note claims nothing about Tally's Import Exceptions report.
    assert!(!note.contains("not written") && !note.contains("nothing was"));
    assert!(!note.contains("Import Exceptions"));

    assert_eq!(
        read_after_rejection_failed("agent_read_protocol_invalid"),
        json!({"state": "read_failed", "code": "agent_read_protocol_invalid"})
    );
}

/// bridge#974, the order: a root Group is refused by `lab_import_masters`
/// before its first request. As in the opening-bills test, the lab guards are
/// not set, so a refusal placed after admission would answer
/// `lab_writes_disabled` and the code assertion fails; the zero alone would
/// not tell the two orders apart. The same server then reaches the double with
/// `tally_status`, so the zero is a measurement and not an unreachable double.
#[tokio::test]
async fn the_root_group_refusal_runs_before_the_first_request() {
    use tally_protocol_simulator::{
        Fixture, ProductStatus, ScenarioPlan, SequenceSimulator, WireEncoding,
    };
    let raw = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
    );
    let captured = String::from_utf16(
        &raw.chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let simulator = SequenceSimulator::spawn(vec![
        ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime)),
        ScenarioPlan::new(Fixture::SyntheticXml(captured)).with_encoding(WireEncoding::Utf16Le),
    ])
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let args = json!({
        "masters": {"groups": [
            {"name": "Lab Group R"},
            {"name": "Lab Group N", "parent": "Current Assets"},
            {"name": "Lab Group P", "parent": "Primary"}
        ]},
        "company_guid": "61c6de69-1748-461c-ad3f-162cb949df9f",
    });
    let refusal = match lab_import_masters(&server, &args).await {
        Ok(_) => panic!("a root group was not refused"),
        Err(failure) => failure,
    };
    assert_eq!(refusal.code, "lab_root_parent_unmeasured");
    assert_eq!(simulator.received(), 0);
    let log =
        fs::read_to_string(directory.path().join("lab/lab-precheck-collisions.jsonl")).unwrap();
    let records: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0]["collisions"],
        json!([
            "Group:Lab Group R:root_parent",
            "Group:Lab Group P:root_parent"
        ])
    );

    let status = server.call_tool("tally_status", json!({})).await;
    assert_eq!(status["isError"], false, "{status}");
    assert_eq!(simulator.finish().unwrap().len(), 2);
}

#[test]
fn a_create_batch_with_unclean_counters_is_not_ok_even_when_the_read_back_matches() {
    // bridge#974, third measurement: a root godown answered CREATED 0,
    // ALTERED 1 and read back as created. Nothing differed on the read-back,
    // so the batch contributed no mismatch and the result said `ok`.
    let reported = created_batch_mismatches("Godown", false, (0, 1), Vec::new());
    assert_eq!(
        reported,
        vec![
            "Godown: import counters are not a clean created-only success \
(CREATED=0 ALTERED=1); the counters are not taken as proof either way"
        ]
    );
    // The read-back's own differences are kept after it.
    let both = created_batch_mismatches("Godown", false, (1, 0), vec!["godown G: parent".into()]);
    assert_eq!(both.len(), 2);
    assert_eq!(both[1], "godown G: parent");
    // Clean counters add nothing of their own.
    assert_eq!(
        created_batch_mismatches("Godown", true, (1, 0), vec!["godown G: parent".into()]),
        vec!["godown G: parent"]
    );
}

/// The live refusal of bridge#974's neighbour: one import answered
/// `CREATED 0, ERRORS 0, EXCEPTIONS 1` with a `LINEERROR` (a committed
/// capture, a voucher naming a missing ledger). It is the only committed
/// refusal answer; no master refusal has been captured.
fn captured_refusal() -> bridge_tally_protocol::TallyImportOutcome {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/single-import-missing-ledger.utf16le.xml"
    );
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    bridge_tally_protocol::parse_import_outcome(&xml).expect("the captured answer parses")
}

fn captured_stock_item_rows() -> Vec<BTreeMap<String, String>> {
    captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/stock_items_negative_sale_lab_live.utf16le.xml"
        ),
        "STOCKITEM",
    )
}

fn stock_items(names: &[&str]) -> BookMasters {
    BookMasters {
        stock_items: names
            .iter()
            .map(|name| book_with_parent(name, &Value::Null))
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_rejected_batch_makes_the_result_not_ok_and_lists_the_names_the_read_showed() {
    // The loop hands `record_rejected` the read after the rejection and
    // reads nothing else of the batch. A requested name the read shows is a
    // mismatch of its own, beside the rejection.
    let chunk = stock_items(&["Lab Item NEG", "Lab Widget Z"]);
    let readback =
        rejected_batch_readback(MasterKind::StockItem, &chunk, &captured_stock_item_rows());
    let mut log = CreateBatchLog::default();
    log.record_rejected(MasterKind::StockItem, 2, &captured_refusal(), readback);

    assert_eq!(log.mismatches.len(), 2, "{:?}", log.mismatches);
    assert!(
        log.mismatches[0]
            .starts_with("StockItem rejected by Tally: CREATED=0 ALTERED=0 ERRORS=0 EXCEPTIONS=1"),
        "{}",
        log.mismatches[0]
    );
    assert_eq!(
        log.mismatches[1],
        "StockItem:Lab Item NEG is on the read-back although Tally rejected the batch"
    );
    assert!(log.created_masters.is_empty());
    assert_eq!(log.batches.len(), 1);
    let batch = &log.batches[0];
    assert_eq!(batch["state"], "tally_rejected");
    assert_eq!(batch["requested"], 2);
    assert_eq!(batch["ok"], false);
    assert_eq!(
        batch["readback_after_rejection"],
        json!({"state": "present", "present": ["Lab Item NEG"]})
    );
    assert_eq!(batch["counters"]["exceptions"], 1);
}

#[test]
fn a_rejected_batch_whose_names_the_read_did_not_show_is_one_mismatch() {
    let chunk = stock_items(&["Lab Widget Z"]);
    let readback =
        rejected_batch_readback(MasterKind::StockItem, &chunk, &captured_stock_item_rows());
    let mut log = CreateBatchLog::default();
    log.record_rejected(MasterKind::StockItem, 1, &captured_refusal(), readback);
    assert_eq!(log.mismatches.len(), 1, "{:?}", log.mismatches);
    assert_eq!(
        log.batches[0]["readback_after_rejection"]["state"],
        "not_shown"
    );

    // A read that failed is reported as failed, and is not "not shown".
    let mut failed = CreateBatchLog::default();
    failed.record_rejected(
        MasterKind::StockItem,
        1,
        &captured_refusal(),
        (
            read_after_rejection_failed("agent_read_protocol_invalid"),
            Vec::new(),
        ),
    );
    assert_eq!(
        failed.batches[0]["readback_after_rejection"]["state"],
        "read_failed"
    );
}

#[test]
fn a_batch_with_unclean_counters_and_a_matching_read_back_stops_the_call_and_is_not_ok() {
    // bridge#974: a root godown answered `CREATED 0, ALTERED 1` and read back
    // as created. The read-back has no difference to report, so the result
    // is not `ok` only because the batch itself adds a mismatch.
    let chunk = BookMasters {
        godowns: vec![book_with_parent("R3 Godown A", &Value::Null)],
        ..Default::default()
    };
    let mut log = CreateBatchLog::default();
    let goes_on = log.record_read_back(MasterKind::Godown, &chunk, false, (0, 1), Vec::new());
    assert!(!goes_on);
    assert_eq!(log.mismatches.len(), 1, "{:?}", log.mismatches);
    assert!(log.mismatches[0].contains("CREATED=0 ALTERED=1"));
    assert!(log.created_masters.is_empty());
    assert_eq!(log.batches[0]["ok"], false);
    assert_eq!(log.batches[0]["counters_clean"], false);
    assert_eq!(log.batches[0]["mismatches"], json!([]));
}

#[test]
fn a_batch_with_clean_counters_and_a_matching_read_back_goes_on_and_is_recorded_created() {
    let chunk = stock_items(&["Lab Item NEG", "Lab Item POS"]);
    let mut log = CreateBatchLog::default();
    assert!(log.record_read_back(MasterKind::StockItem, &chunk, true, (2, 0), Vec::new()));
    assert!(log.mismatches.is_empty());
    assert_eq!(
        log.created_masters,
        vec!["StockItem:Lab Item NEG", "StockItem:Lab Item POS"]
    );
    assert_eq!(log.batches[0]["ok"], true);
    assert_eq!(log.batches[0]["requested"], 2);
}

#[test]
fn a_batch_with_clean_counters_and_a_read_back_difference_stops_the_call_and_is_not_ok() {
    let chunk = stock_items(&["Lab Item NEG"]);
    let mut log = CreateBatchLog::default();
    let goes_on = log.record_read_back(
        MasterKind::StockItem,
        &chunk,
        true,
        (1, 0),
        vec![
            "stock item Lab Item NEG: parent expected the reserved root, observed \"Packaging\""
                .into(),
        ],
    );
    assert!(!goes_on);
    assert_eq!(log.mismatches.len(), 1);
    assert!(log.created_masters.is_empty());
    assert_eq!(log.batches[0]["ok"], false);
}

/// bridge#974, the dispatch: a root book entry reaches the right comparison
/// of its kind through `readback_mismatches` (the post-Create read-back) and
/// `already_present_verified_mismatches` (the idempotent-resume check). The
/// parent tests above call `diff_parented` and `diff_stock_item` directly, so a
/// kind routed to a comparison that ignores the parent would pass them.
///
/// The root rows are committed live captures. No named-parent godown or stock
/// group row has been captured, so for those two kinds the named-parent row is
/// SYNTHETIC: a captured root row with its `PARENT` replaced by a name. It is
/// not a statement that Tally returns a godown or stock group in that shape;
/// that is unmeasured, and the row only gives the comparison a `PARENT` that
/// is not the root. A captured named-parent godown and stock group would
/// replace it. The group and stock item named-parent rows are captured as
/// they are.
#[test]
fn a_root_book_entry_is_compared_by_the_read_back_and_the_resume_check_of_every_parented_kind() {
    let godowns = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/masters_godowns_shape_lab_live.utf16le.xml"
        ),
        "GODOWN",
    );
    let stock_groups = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/masters_stock_groups_shape_lab_live.utf16le.xml"
        ),
        "STOCKGROUP",
    );
    let groups = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/native-party-groups.utf16le.xml"
        ),
        "GROUP",
    );
    let root_items = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/stock_items_negative_sale_lab_live.utf16le.xml"
        ),
        "STOCKITEM",
    );
    let named_items = captured_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/stock_items_shape_lab_fy_live.utf16le.xml"
        ),
        "STOCKITEM",
    );
    let first_where = |rows: &[BTreeMap<String, String>], at_root: bool| {
        rows.iter()
            .find(|row| is_tally_reserved_root(&row["PARENT"]) == at_root)
            .unwrap_or_else(|| panic!("a captured row with at_root={at_root}"))
            .clone()
    };
    // SYNTHETIC (see above): the one element of a captured root row, replaced.
    let synthetic_named_parent_row = |mut row: BTreeMap<String, String>| {
        row.insert("PARENT".into(), "Packaging".into());
        row
    };

    // (kind, the label the kind's comparison reports under, root row, named row)
    let cases = [
        (
            MasterKind::Godown,
            "godown",
            first_where(&godowns, true),
            synthetic_named_parent_row(first_where(&godowns, true)),
        ),
        (
            MasterKind::StockGroup,
            "stock group",
            first_where(&stock_groups, true),
            synthetic_named_parent_row(first_where(&stock_groups, true)),
        ),
        (
            MasterKind::Group,
            "group",
            first_where(&groups, true),
            first_where(&groups, false),
        ),
        (
            MasterKind::StockItem,
            "stock item",
            first_where(&root_items, true),
            first_where(&named_items, false),
        ),
    ];
    for (kind, label, root_row, named_row) in cases {
        for parent in root_spellings() {
            for (row, matches) in [(&root_row, true), (&named_row, false)] {
                let name = row["NAME"].clone();
                let masters = match kind {
                    MasterKind::Godown => BookMasters {
                        godowns: vec![book_with_parent(&name, &parent)],
                        ..Default::default()
                    },
                    MasterKind::StockGroup => BookMasters {
                        stock_groups: vec![book_with_parent(&name, &parent)],
                        ..Default::default()
                    },
                    MasterKind::Group => BookMasters {
                        groups: vec![book_with_parent(&name, &parent)],
                        ..Default::default()
                    },
                    MasterKind::StockItem => BookMasters {
                        stock_items: vec![book_with_parent(&name, &parent)],
                        ..Default::default()
                    },
                    other => panic!("{other:?} has no parent"),
                };
                let read_back = readback_mismatches(kind, &masters, std::slice::from_ref(row));
                let resume = already_present_verified_mismatches(kind, &masters, &name, row);
                if matches {
                    assert_eq!(
                        read_back,
                        Vec::<String>::new(),
                        "read-back: {label} {parent}"
                    );
                    assert_eq!(resume, Vec::<String>::new(), "resume: {label} {parent}");
                } else {
                    let expected = format!(
                        "{label} {name}: parent expected the reserved root, observed {:?}",
                        row["PARENT"]
                    );
                    assert_eq!(
                        read_back,
                        vec![expected.clone()],
                        "read-back: {label} {parent}"
                    );
                    assert_eq!(resume, vec![expected], "resume: {label} {parent}");
                }
            }
        }
    }
}

/// UTF-16LE fixture bytes, with or without a byte-order mark, as text.
fn utf16le_text(raw: &[u8]) -> String {
    let raw = raw.strip_prefix(&[0xff, 0xfe]).unwrap_or(raw);
    String::from_utf16(
        &raw.chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// #2499 at the call site: after admission, a lab book naming a ledger one
/// comma, or one removed space, away from a target ledger is refused by the
/// pre-check with the declared `lab_master_name_shares_a_key`, its log entry
/// naming both spellings, and no request but exports is sent. The target's
/// ledgers are a captured collection answer (`masters-lab.PROVENANCE.md`,
/// baseline), which holds `MLab Space Target`; the shapes are row 2480-SK's.
/// The lab guards cannot be met in a test (they read the process environment
/// and need port 9001), so the test starts after them, at
/// `import_admitted_masters`, whose write batches each admit the target again.
#[tokio::test]
async fn the_pre_check_refuses_a_comma_or_a_removed_space_before_any_write() {
    use tally_protocol_simulator::{
        Fixture, ProductStatus, ScenarioPlan, SequenceSimulator, WireEncoding,
    };
    let companies = utf16le_text(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-licensed-release-companies.utf16le.xml"
    ));
    let ledgers = utf16le_text(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/masters-lab-ledger-index-baseline.utf16le.xml"
    ));
    let status = || ScenarioPlan::new(Fixture::ProductStatus(ProductStatus::TallyPrime));
    let company_list = || {
        ScenarioPlan::new(Fixture::SyntheticXml(companies.clone()))
            .with_encoding(WireEncoding::Utf16Le)
    };
    let ledger_list = || {
        ScenarioPlan::new(Fixture::SyntheticXml(ledgers.clone()))
            .with_encoding(WireEncoding::Utf16Le)
    };
    let mut plans = Vec::new();
    for _ in 0..2 {
        plans.extend([company_list(), status()]);
    }
    plans.extend([status(), company_list(), company_list()]);
    for _ in 0..2 {
        plans.extend([ledger_list(), status()]);
    }
    plans.extend([company_list(), status(), company_list()]);
    let expected = plans.len();
    let simulator = SequenceSimulator::spawn(plans).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let server = Server::new(Settings {
        endpoint: TallyEndpointConfig {
            host: simulator.address().ip().to_string(),
            port: simulator.address().port(),
        },
        data_dir: directory.path().to_path_buf(),
        max_rows: 500,
        max_bytes: 200_000,
        redaction: Redaction::None,
        import_enabled: false,
        posting: Posting::Off,
        master_writes_enabled: false,
        audit_enabled: false,
    });
    let guid = "61c6de69-1748-461c-ad3f-162cb949df9f";
    let run = async {
        let (_company, identity, evidence) = server.verified_company(guid).await?;
        let masters: BookMasters = serde_json::from_value(json!({"ledgers": [
            {"name": "MLab Space, Target", "parent": "Sundry Debtors"},
            {"name": "MLab SpaceTarget", "parent": "Sundry Debtors"}
        ]}))
        .unwrap();
        import_admitted_masters(&server, masters, guid, identity, evidence).await
    };
    let refusal = match run.await {
        Ok(_) => panic!("a name one comma or one space away from a target ledger was not refused"),
        Err(failure) => failure,
    };
    assert_eq!(refusal.code, LabMastersCode::NameSharesKey.as_str());
    let log =
        fs::read_to_string(directory.path().join("lab/lab-precheck-collisions.jsonl")).unwrap();
    let records: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(records.len(), 1);
    assert_eq!(
        records[0]["collisions"],
        json!([
            "Ledger:MLab Space, Target:shares_a_key_with:MLab Space Target",
            "Ledger:MLab SpaceTarget:shares_a_key_with:MLab Space Target"
        ])
    );
    // Every request that names a kind was an export: the identity's reads and
    // the pre-check's, and nothing after them. Each body is decoded as its
    // own content type says, and the pre-check's read is found in two of
    // them, so the check reads the bodies it means to.
    let requests = simulator.finish().unwrap();
    assert_eq!(requests.len(), expected);
    let bodies: Vec<String> = requests
        .iter()
        .map(|request| {
            if request.request_content_type_is_tally_xml_utf16 {
                utf16le_text(&request.request_body)
            } else {
                String::from_utf8(request.request_body.clone()).unwrap()
            }
        })
        .collect();
    for body in &bodies {
        if let Some((_, rest)) = body.split_once("<TALLYREQUEST>") {
            let (kind, _) = rest.split_once("</TALLYREQUEST>").unwrap();
            assert!(kind.trim().eq_ignore_ascii_case("export"), "{body}");
        }
    }
    assert_eq!(
        bodies
            .iter()
            .filter(|body| body.contains("<ID>Bridge Lab Write Ledgers</ID>"))
            .count(),
        2,
        "the pre-check's ledger read, sent as a pair"
    );
}

/// The SHA-256 of the request `render_master_batch_xml` builds for each master kind, from one
/// synthetic master each. It sits here because the builder is private to this module; the
/// request-byte tables of #2397 cannot reach it.
#[test]
fn request_bytes_of_every_master_batch_match_the_pinned_rows() {
    let masters: BookMasters = serde_json::from_value(json!({
        "units": [{"name": "Nos"}],
        "godowns": [{"name": "Synthetic Bay", "parent": null}],
        "stock_groups": [{"name": "Synthetic Stock", "parent": null}],
        "groups": [{"name": "Synthetic Assets", "parent": "Current Assets"}],
        "ledgers": [{"name": "Synthetic Cash", "parent": "Cash-in-Hand"}],
        "stock_items": [{"name": "Synthetic Item", "parent": "Synthetic Stock",
                         "base_unit": "Nos"}]
    }))
    .expect("a synthetic book");
    let pinned = [
        (
            MasterKind::Unit,
            "4cb5451de84be1bbad6621427ced55504c30fb40ba43a31de1243f99868892a5",
        ),
        (
            MasterKind::Godown,
            "e9911520c5f2c1032cf3fdc925ba9b44fe78eadb40be6ae26aa08c8277ef0bb1",
        ),
        (
            MasterKind::StockGroup,
            "c66f5e9eb0c158c213d5ea92b2a7ce5e23afe8dee96ec7faec212f2faf510167",
        ),
        (
            MasterKind::Group,
            "eb9f520678a6fda7ea01e085e6929949d120313d9c634e09d5e71211bbde82f8",
        ),
        (
            MasterKind::Ledger,
            "0cc76db01af24b7289877886e46efd032b1cb5206ddeaa1b34ffc2fddccbb8bc",
        ),
        (
            MasterKind::StockItem,
            "3c8a2b03ea8243caf7406351c527e758010c327f36115c81804a549e27775904",
        ),
    ];
    assert_eq!(
        pinned.map(|(kind, _)| kind),
        MasterKind::IMPORT_ORDER,
        "one row per master kind"
    );
    let differing: Vec<String> = pinned
        .iter()
        .filter_map(|(kind, expected)| {
            let xml = render_master_batch_xml(
                &crate::synthetic_company_name("Synthetic & Co <Lab> \"Q\" Ünïcode"),
                *kind,
                &masters,
            )
            .unwrap_or_else(|refusal| panic!("{kind:?} refused: {refusal:?}"));
            let actual = bridge_tally_protocol::sha256_hex(xml.as_bytes());
            (actual != *expected).then(|| format!("    (MasterKind::{kind:?}, {actual:?}),"))
        })
        .collect();
    assert!(
        differing.is_empty(),
        "request bytes changed (#2397). Rows as built now:\n{}",
        differing.join("\n")
    );
}
