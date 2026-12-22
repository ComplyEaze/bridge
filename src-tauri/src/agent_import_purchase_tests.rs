//! A GST Purchase through the invoice core (#628): its input checks, its
//! classification under its own groups and codes, its render and its
//! read-back. The fixture is the Sales invoice of these tests turned round
//! (every side mirrored, the ledgers renamed and regrouped), so every amount
//! and rate is one the Sales tests already hold.
use super::*;

/// The supplier's bill the fixture records: dated five days before the
/// Purchase, in its financial year.
const BILL: &str = "SB/77";
const BILL_DATE: &str = "20260305";

/// The Sales fixture's ledger names and the Purchase's in their place.
const RENAMED: [(&str, &str); 4] = [
    ("Customer A", "Supplier A"),
    ("Sales", "Purchase"),
    ("Output CGST", "Input CGST"),
    ("Output SGST", "Input SGST"),
];

fn renamed(name: &str) -> String {
    RENAMED
        .iter()
        .find(|(from, _)| *from == name)
        .map_or(name, |(_, to)| to)
        .to_string()
}

/// The fixture invoice as a Purchase: the supplier's leg a credit, the
/// purchase and both tax legs debits (section 9.19), its own number 278, the
/// supplier's bill `SB/77` of 5 March 2026 as its reference.
fn purchase() -> ImportVoucher {
    let mut v = voucher();
    v.voucher_type = VoucherType::Purchase;
    v.reference = Some(BILL.to_string());
    for entry in &mut v.entries {
        entry.side = flip(&entry.side);
        entry.ledger = renamed(&entry.ledger);
    }
    let detail = v.invoice.as_mut().unwrap();
    detail.voucher_type_name = "Purchase".to_string();
    detail.supplier_bill_date = Some(TallyDate::parse(BILL_DATE).unwrap());
    v
}

/// `good_facts` for the Purchase: the same rates and registration, the
/// supplier under Sundry Creditors and the purchase ledger under Purchase
/// Accounts.
fn purchase_facts() -> BTreeMap<String, LedgerFacts> {
    let mut facts: BTreeMap<String, LedgerFacts> = good_facts()
        .into_iter()
        .map(|(name, fact)| (renamed(&name), fact))
        .collect();
    let regroup = |fact: &mut LedgerFacts, groups: &[&str]| {
        fact.reserved_groups = groups.iter().map(|g| g.to_string()).collect();
        fact.group_names = fact.reserved_groups.clone();
    };
    regroup(
        facts.get_mut("Supplier A").unwrap(),
        &["Sundry Creditors", "Current Liabilities"],
    );
    regroup(facts.get_mut("Purchase").unwrap(), &["Purchase Accounts"]);
    facts
}

fn observed_purchase() -> ImportVoucher {
    let mut v = purchase();
    let mut seen = observed();
    seen.party_bill_wise = false;
    seen.sales_ledgers = vec!["Purchase".to_string()];
    v.invoice.as_mut().unwrap().observed = Some(seen);
    v
}

fn classify(v: &ImportVoucher, facts: &BTreeMap<String, LedgerFacts>) -> Vec<&'static str> {
    match classify_sales_invoice(v, facts, RAJ, AS_OF) {
        Ok(_) => Vec::new(),
        Err(refusals) => refusals.into_iter().map(|r| r.code.as_str()).collect(),
    }
}

/// A Purchase is its own class: the reserved Purchase class, the supplier on
/// the credit side, the supplier's bill as its reference. It is on the live
/// list, so the gate admits it there, and refuses it as unqualified under the
/// list as it stood before Purchase qualified.
#[test]
fn a_purchase_is_its_own_class_and_is_on_the_live_list() {
    use crate::agent::agent_import::{
        refuse_unqualified_types, InvoiceReference, LIVE_QUALIFIED_VOUCHER_TYPES,
        PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES,
    };
    use crate::agent::failure_code::ImportPayloadCode;
    use crate::agent::voucher_type_class::ReservedVoucherClass;
    let class = VoucherType::Purchase.invoice_class().unwrap();
    assert_eq!(class, InvoiceClass::Purchase);
    assert_eq!(class.reserved(), ReservedVoucherClass::Purchase);
    assert_eq!(class.party_side(), EntrySide::Cr);
    assert_eq!(class.reference(), InvoiceReference::SupplierBill);
    assert_eq!(class.label(), "Purchase invoice");
    assert!(VoucherType::Purchase.bank_shape().is_none());
    assert_eq!(
        VoucherType::Purchase.as_str(),
        ReservedVoucherClass::Purchase.name()
    );
    assert_eq!(
        serde_json::from_value::<VoucherType>(json!("Purchase")).unwrap(),
        VoucherType::Purchase
    );
    assert!(LIVE_QUALIFIED_VOUCHER_TYPES.contains(&VoucherType::Purchase));
    assert_eq!(
        refuse_unqualified_types(&[purchase()], LIVE_QUALIFIED_VOUCHER_TYPES),
        Ok(())
    );
    assert_eq!(
        refuse_unqualified_types(&[purchase()], PRE_PURCHASE_QUALIFIED_VOUCHER_TYPES),
        Err(ImportPayloadCode::VoucherTypeUnqualified)
    );
}

/// A Purchase carries the supplier's bill: its number in `reference`, its date
/// in `supplier_bill_date`, on or before the Purchase and in its financial
/// year. No original invoice and no e-invoice details. A Sales invoice or a
/// note carries no bill date. Each is refused under its own code, before any
/// read.
#[test]
fn a_purchases_supplier_bill_is_required_dated_on_or_before_it_in_its_year() {
    let judged = |edit: &dyn Fn(&mut ImportVoucher)| {
        let mut v = purchase();
        edit(&mut v);
        validate_invoice_voucher(&v)
    };
    let dated = |date: &'static str| {
        move |v: &mut ImportVoucher| {
            v.invoice.as_mut().unwrap().supplier_bill_date = Some(TallyDate::parse(date).unwrap());
        }
    };
    assert_eq!(judged(&|_| {}), Ok(()));
    // The Purchase is dated 10 March 2026, in the year from 1 April 2025.
    for (date, expected) in [
        ("20260310", Ok(())),
        ("20250401", Ok(())),
        ("20260311", Err(InvoiceInputCode::PurchaseBillAfterVoucher)),
        ("20250331", Err(InvoiceInputCode::PurchaseBillOtherYear)),
    ] {
        assert_eq!(judged(&dated(date)), expected, "{date}");
    }
    // A Purchase on the year's first day: a bill of the day before is of the
    // year before, and a bill of the same day is of its year.
    let first_day = |v: &mut ImportVoucher| v.date = TallyDate::parse("20260401").unwrap();
    for (date, expected) in [
        ("20260331", Err(InvoiceInputCode::PurchaseBillOtherYear)),
        ("20260401", Ok(())),
    ] {
        let both = |v: &mut ImportVoucher| {
            first_day(v);
            dated(date)(v);
        };
        assert_eq!(judged(&both), expected, "1 April, bill {date}");
    }
    assert_eq!(
        judged(&|v| v.reference = None),
        Err(InvoiceInputCode::PurchaseBillRequired)
    );
    for bad in ["-/-", " SB/77", "SB/77 ", "SB/\u{200B}77"] {
        assert_eq!(
            judged(&|v| v.reference = Some(bad.to_string())),
            Err(InvoiceInputCode::PurchaseBillInvalid),
            "{bad:?}"
        );
    }
    assert_eq!(
        judged(&|v| v.invoice.as_mut().unwrap().supplier_bill_date = None),
        Err(InvoiceInputCode::PurchaseBillDateRequired)
    );
    assert_eq!(
        judged(
            &|v| v.invoice.as_mut().unwrap().original_invoice = Some(OriginalInvoice {
                number: InvoiceNumber::parse("270").unwrap(),
                date: TallyDate::parse("20260301").unwrap(),
            })
        ),
        Err(InvoiceInputCode::PurchaseOriginalInvoiceNotSupported)
    );
    assert_eq!(
        judged(&|v| v.invoice.as_mut().unwrap().e_invoice = Some(irn9_e_invoice())),
        Err(InvoiceInputCode::PurchaseEInvoiceNotSupported)
    );
    assert_eq!(
        judged(&|v| v.voucher_number = None),
        Err(InvoiceInputCode::NumberRequired)
    );
    // The Sales invoice's sides on a Purchase are refused.
    assert_eq!(
        judged(&|v| {
            for entry in &mut v.entries {
                entry.side = flip(&entry.side);
            }
        }),
        Err(InvoiceInputCode::EntryShapeInvalid)
    );
    // A Sales invoice and a note carry no supplier's bill date.
    let mut sales = voucher();
    sales.invoice.as_mut().unwrap().supplier_bill_date = Some(TallyDate::parse(BILL_DATE).unwrap());
    assert_eq!(
        validate_invoice_voucher(&sales),
        Err(InvoiceInputCode::SupplierBillDateNotForSales)
    );
    for kind in [VoucherType::CreditNote, VoucherType::DebitNote] {
        let mut dated_note = note(kind.clone());
        dated_note.invoice.as_mut().unwrap().supplier_bill_date =
            Some(TallyDate::parse(BILL_DATE).unwrap());
        assert_eq!(
            validate_invoice_voucher(&dated_note),
            Err(InvoiceInputCode::SupplierBillDateNotForSales),
            "{kind:?}"
        );
    }
    // The field is read at the edge as a voucher's date is.
    let read: InvoiceDetail = serde_json::from_value(json!({
        "voucher_type_name": "Purchase",
        "place_of_supply": RAJ,
        "supplier_bill_date": "2026-03-05"
    }))
    .unwrap();
    assert_eq!(read.supplier_bill_date.unwrap().as_str(), BILL_DATE);
    assert!(serde_json::from_value::<InvoiceDetail>(json!({
        "voucher_type_name": "Purchase",
        "place_of_supply": RAJ,
        "supplier_bill_date": "2026-02-30"
    }))
    .is_err());
}

/// A Purchase classifies to the roles of the Sales invoice it mirrors, read
/// from its own groups: the supplier under Sundry Creditors, its lines under
/// Purchase Accounts, CGST and state tax under Duties & Taxes, all debits.
/// Every refusal is under the Purchase's own code where the Sales code speaks
/// of a customer or a sale, and the Sales invoice keeps its codes.
#[test]
fn a_purchase_is_classified_by_its_own_groups_under_its_own_codes() {
    let facts = purchase_facts();
    let roles = classify_sales_invoice(&voucher(), &good_facts(), RAJ, AS_OF).unwrap();
    assert_eq!(
        classify_sales_invoice(&purchase(), &facts, RAJ, AS_OF),
        Ok(roles)
    );
    // Each leg on the Sales invoice's side.
    for (index, code) in [
        "purchase_party_must_be_credit",
        "purchase_line_must_be_debit",
        "purchase_tax_must_be_debit",
    ]
    .into_iter()
    .enumerate()
    {
        let mut v = purchase();
        v.entries[index].side = flip(&v.entries[index].side);
        assert_eq!(classify(&v, &facts), vec![code], "{index}");
    }
    let edited = |edit: &dyn Fn(&mut BTreeMap<String, LedgerFacts>)| {
        let mut facts = purchase_facts();
        edit(&mut facts);
        classify(&purchase(), &facts)
    };
    let regroup = |name: &'static str, groups: &'static [&'static str]| {
        move |facts: &mut BTreeMap<String, LedgerFacts>| {
            let fact = facts.get_mut(name).unwrap();
            fact.reserved_groups = groups.iter().map(|g| g.to_string()).collect();
        }
    };
    // A supplier under Sundry Debtors is no supplier; a line under Sales
    // Accounts is no purchase line.
    assert_eq!(
        edited(&regroup(
            "Supplier A",
            &["Sundry Debtors", "Current Assets"]
        )),
        vec!["invoice_ledger_role_unknown", "purchase_supplier_missing"]
    );
    assert_eq!(
        edited(&regroup("Purchase", &["Sales Accounts"])),
        vec![
            "invoice_ledger_role_unknown",
            "purchase_needs_a_purchase_ledger"
        ]
    );
    // A supplier registered in another state charges IGST, which is not built.
    assert_eq!(
        edited(&|facts| {
            facts.get_mut("Supplier A").unwrap().gstin =
                GstinEvidence::InForce(GSTIN_MH.to_string());
        }),
        vec!["purchase_supplier_other_state"]
    );
    // An unregistered supplier (reverse charge) and a composition one.
    for kind in ["Unregistered", "Unregistered/Consumer"] {
        assert_eq!(
            edited(&|facts| {
                let supplier = facts.get_mut("Supplier A").unwrap();
                supplier.gstin = GstinEvidence::NoneInForce;
                supplier.registration_type = Some(kind.to_string());
            }),
            vec!["purchase_supplier_unregistered"],
            "{kind}"
        );
    }
    assert_eq!(
        edited(&|facts| {
            facts.get_mut("Supplier A").unwrap().registration_type =
                Some("Composition".to_string());
        }),
        vec!["purchase_supplier_not_regular"]
    );
    // An IGST ledger stays refused.
    let igst = edited(&|facts| {
        facts.get_mut("Input SGST").unwrap().duty_head = DutyHead::Igst;
    });
    assert!(igst.contains(&"invoice_igst_not_supported"), "{igst:?}");
    // A bill-wise supplier is refused, as a bill-wise customer is.
    assert_eq!(
        edited(&|facts| facts.get_mut("Supplier A").unwrap().bill_wise = Some(true)),
        vec!["purchase_supplier_bill_wise_not_supported"]
    );
    // The place of supply is the company's state.
    let mut elsewhere = purchase();
    elsewhere.invoice.as_mut().unwrap().place_of_supply = "Maharashtra".to_string();
    assert_eq!(
        classify(&elsewhere, &facts),
        vec!["invoice_place_of_supply_not_company_state"]
    );
    // A supplier in Maharashtra with Maharashtra as the place of supply, for
    // a company in Rajasthan: both are refused, neither standing for the
    // other.
    let mut supplier_elsewhere = facts.clone();
    supplier_elsewhere.get_mut("Supplier A").unwrap().gstin =
        GstinEvidence::InForce(GSTIN_MH.to_string());
    assert_eq!(
        classify(&elsewhere, &supplier_elsewhere),
        vec![
            "invoice_place_of_supply_not_company_state",
            "purchase_supplier_other_state"
        ]
    );
    // The Sales invoice keeps its own codes.
    let mut customer_as_creditor = good_facts();
    customer_as_creditor
        .get_mut("Customer A")
        .unwrap()
        .reserved_groups = vec!["Sundry Creditors".to_string()];
    assert_eq!(
        classify(&voucher(), &customer_as_creditor),
        vec!["invoice_ledger_role_unknown", "invoice_party_missing"]
    );
}

/// The re-read before a post and the endpoint queue both name the month a supplier's bill could
/// not be checked in, and neither carries another refusal's detail as if it were that month.
#[test]
fn only_the_supplier_bill_refusal_names_its_month_at_the_post() {
    let month = "20260401 to 20260430: supplier_bills_month_too_large";
    let bills = || refuse_value(PurchaseRefusalCode::SupplierBillsNotChecked, month);
    let other = || refuse_value(InvoiceRefusalCode::NumberAlreadyUsed, month);
    let recheck = |refusals: &[InvoiceRefusal]| {
        let failure = recheck_refusal(refusals);
        let named = failure
            .read_detail
            .and_then(|detail| detail.supplier_bills.clone());
        (failure.code, named)
    };
    assert_eq!(
        recheck(&[bills(), other()]),
        (
            "purchase_supplier_bills_not_checked".to_string(),
            Some(month.to_string())
        )
    );
    assert_eq!(
        recheck(&[other(), bills()]),
        ("invoice_number_already_used".to_string(), None)
    );
    let queued = |refusal| queued_refusal(Verdict::Refused(vec![refusal]));
    assert!(matches!(
        queued(bills()),
        ApprovedImportAdmissionError::SupplierBillsNotChecked { detail } if detail == month
    ));
    assert!(matches!(
        queued(other()),
        ApprovedImportAdmissionError::InvoiceRefused { code } if code == "invoice_number_already_used"
    ));
}

/// The pairs of `PURCHASE_CODES` as text: a pair that moved to another code, which the table
/// alone cannot show, fails here.
#[test]
fn the_purchase_table_pairs_these_texts() {
    let pairs = PURCHASE_CODES
        .iter()
        .map(|(sales, purchase)| (sales.as_str(), purchase.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        pairs,
        [
            ("invoice_party_missing", "purchase_supplier_missing"),
            (
                "invoice_needs_a_sales_ledger",
                "purchase_needs_a_purchase_ledger"
            ),
            (
                "invoice_too_many_sales_lines",
                "purchase_too_many_purchase_lines"
            ),
            ("invoice_party_not_regular", "purchase_supplier_not_regular"),
            (
                "invoice_party_bill_wise_not_supported",
                "purchase_supplier_bill_wise_not_supported"
            ),
            (
                "invoice_party_bill_wise_unknown",
                "purchase_supplier_bill_wise_unknown"
            ),
            (
                "invoice_party_gstin_is_company_own",
                "purchase_supplier_gstin_is_company_own"
            ),
            (
                "invoice_party_registration_not_in_force",
                "purchase_supplier_registration_not_in_force"
            ),
            (
                "invoice_party_registration_type_not_reported",
                "purchase_supplier_registration_type_not_reported"
            ),
            ("invoice_company_gst_off", "purchase_company_gst_off"),
            (
                "invoice_number_already_used",
                "purchase_number_already_used"
            ),
            (
                "invoice_number_already_used_with_irn",
                "purchase_number_already_used_with_irn"
            ),
            (
                "invoice_number_control_missing",
                "purchase_number_control_missing"
            ),
            (
                "invoice_sales_ledger_rate_unknown",
                "purchase_ledger_rate_unknown"
            ),
            (
                "invoice_sales_ledger_rate_history_unmeasured",
                "purchase_ledger_rate_history_unmeasured"
            ),
            (
                "invoice_sales_ledger_rate_not_in_force",
                "purchase_ledger_rate_not_in_force"
            ),
            (
                "invoice_sales_ledger_rate_shape_unmeasured",
                "purchase_ledger_rate_shape_unmeasured"
            ),
            (
                "invoice_sales_ledger_not_taxable",
                "purchase_ledger_not_taxable"
            ),
            (
                "invoice_sales_ledger_rate_not_ledger_specified",
                "purchase_ledger_rate_not_ledger_specified"
            ),
            (
                "invoice_sales_ledger_rate_state_wise_unmeasured",
                "purchase_ledger_rate_state_wise_unmeasured"
            ),
            (
                "invoice_sales_ledger_rate_heads_unreadable",
                "purchase_ledger_rate_heads_unreadable"
            ),
            (
                "invoice_sales_ledger_rate_heads_unequal",
                "purchase_ledger_rate_heads_unequal"
            ),
            (
                "invoice_sales_ledger_rate_igst_not_twice_state",
                "purchase_ledger_rate_igst_not_twice_state"
            ),
            (
                "invoice_sales_ledger_rate_not_a_slab",
                "purchase_ledger_rate_not_a_slab"
            ),
            (
                "invoice_sales_ledger_rate_not_measured",
                "purchase_ledger_rate_not_measured"
            ),
            (
                "invoice_sales_ledgers_rates_differ",
                "purchase_ledgers_rates_differ"
            ),
            (
                "invoice_sales_ledger_hsn_unresolved",
                "purchase_ledger_hsn_unresolved"
            ),
            (
                "invoice_sales_ledger_hsn_source_not_measured",
                "purchase_ledger_hsn_source_not_measured"
            ),
        ]
    );
}

/// The Purchase codes are one table keyed by the Sales code (`PURCHASE_CODES`):
/// a Purchase gets the table's code and every other class its own; no code is
/// listed twice, every Purchase code is new, and a Sales code with a next step
/// keeps one under its Purchase spelling.
#[test]
fn each_purchase_code_is_the_tables_and_says_what_to_do_where_the_sales_code_does() {
    let mut seen = std::collections::BTreeSet::new();
    let class_code = |class, text| code_for_class(class, declared(text)).as_str();
    assert_eq!(PURCHASE_CODES.len(), 28);
    for (sales, purchase) in PURCHASE_CODES {
        let (sales, purchase) = (sales.as_str(), purchase.as_str());
        assert!(sales.starts_with("invoice_"), "{sales}");
        assert!(purchase.starts_with("purchase_"), "{purchase}");
        assert!(seen.insert(sales) && seen.insert(purchase), "{sales}");
        assert_eq!(class_code(InvoiceClass::Purchase, sales), purchase);
        for class in [
            InvoiceClass::Sales,
            InvoiceClass::CreditNote,
            InvoiceClass::DebitNote,
        ] {
            assert_eq!(class_code(class, sales), sales);
        }
        if crate::agent::refusal_remediation(sales).is_some() {
            assert!(
                crate::agent::refusal_remediation(purchase).is_some(),
                "{purchase}"
            );
        }
        if let Some(step) = crate::agent::refusal_remediation(purchase) {
            assert_names_no_sale(purchase, step);
        }
    }
    // A Purchase's own codes, and the codes it shares with every invoice,
    // name no customer or sale either.
    for code in [
        "purchase_supplier_bill_required",
        "purchase_supplier_bill_invalid",
        "purchase_supplier_bill_date_required",
        "purchase_supplier_bill_after_voucher",
        "purchase_supplier_bill_other_year",
        "purchase_original_invoice_not_supported",
        "purchase_e_invoice_not_supported",
        "purchase_review_too_large",
        "invoice_review_layout_text",
        "invoice_review_format_text",
        "import_invoice_masters_changed",
    ] {
        let step = crate::agent::refusal_remediation(code).expect(code);
        assert_names_no_sale(code, step);
    }
    assert_eq!(
        class_code(InvoiceClass::Purchase, "invoice_igst_not_supported"),
        "invoice_igst_not_supported"
    );
}

/// `step`, the next step of `code`, which a Purchase can reach, names no
/// customer or sale in any case.
fn assert_names_no_sale(code: &str, step: &str) {
    let step = step.to_lowercase();
    for word in ["customer", "sales", "a sale"] {
        assert!(!step.contains(word), "{code}: {word}");
    }
}

/// The next steps a Purchase shares with every invoice name its party and
/// ledgers for either side: the text a Purchase cannot show names the party,
/// and a change since the build names the party and the ledgers of its lines.
/// The Purchase's text too large keeps the supplier's bill number as the bill
/// shows it; the other invoices' asks to shorten the narration or reference.
#[test]
fn the_next_steps_a_purchase_shares_name_either_side() {
    let step = |code: &str| crate::agent::refusal_remediation(code).expect(code);
    for code in ["invoice_review_layout_text", "invoice_review_format_text"] {
        assert!(
            step(code).contains("(the company, a ledger, the party, the narration"),
            "{code}"
        );
    }
    let changed = step("import_invoice_masters_changed");
    for needed in ["the party's GSTIN", "the ledgers of its lines"] {
        assert!(changed.contains(needed), "{needed}");
    }
    let purchase = step("purchase_review_too_large");
    assert!(purchase.contains("do not ask the user to shorten or change it"));
    assert!(!purchase.contains("narration or reference"));
    assert!(step("invoice_review_too_large").contains("shorten the narration or reference"));
}

/// A Purchase renders as the invoice view the core writes for every class,
/// with its own sides and reference (section 9.19): the supplier's leg a
/// credit (`ISDEEMEDPOSITIVE` No, a positive amount), the purchase and tax
/// legs debits, the supplier's bill as `REFERENCE` and `REFERENCEDATE`, the
/// supplier's GSTIN and state, the company's state as the place of supply.
/// No New Ref, no buyer or consignee block, no e-invoice details. These are
/// this build's own bytes: no Purchase import has been captured.
#[test]
fn the_rendered_purchase_is_pinned_byte_for_byte() {
    let v = observed_purchase();
    let id = sentinel_uuid(0x1a);
    let render = |v: &ImportVoucher| {
        render_sales_invoice_xml(
            v,
            id,
            "20260310",
            "<NARRATION>Invoice 278</NARRATION>",
            VoucherAction::Create,
        )
    };
    let expected = "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER REMOTEID=\"@ID@\" VCHTYPE=\"Purchase\" ACTION=\"Create\" OBJVIEW=\"Invoice Voucher View\"><DATE>20260310</DATE><EFFECTIVEDATE>20260310</EFFECTIVEDATE><REFERENCEDATE>20260305</REFERENCEDATE><REFERENCE>SB/77</REFERENCE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME><VOUCHERNUMBER>278</VOUCHERNUMBER><PARTYLEDGERNAME>Supplier A</PARTYLEDGERNAME><PARTYNAME>Supplier A</PARTYNAME><BASICBASEPARTYNAME>Supplier A</BASICBASEPARTYNAME><PARTYMAILINGNAME>Supplier A</PARTYMAILINGNAME><PARTYGSTIN>@GSTIN@</PARTYGSTIN><STATENAME>Rajasthan</STATENAME><PLACEOFSUPPLY>Rajasthan</PLACEOFSUPPLY><GSTREGISTRATIONTYPE>Regular</GSTREGISTRATIONTYPE><VATDEALERTYPE>Regular</VATDEALERTYPE><COUNTRYOFRESIDENCE>India</COUNTRYOFRESIDENCE><PERSISTEDVIEW>Invoice Voucher View</PERSISTEDVIEW><VCHENTRYMODE>Accounting Invoice</VCHENTRYMODE><ISINVOICE>Yes</ISINVOICE><NARRATION>Invoice 278</NARRATION><LEDGERENTRIES.LIST><LEDGERNAME>Supplier A</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>11800.00</AMOUNT></LEDGERENTRIES.LIST><LEDGERENTRIES.LIST><LEDGERNAME>Purchase</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-10000.00</AMOUNT></LEDGERENTRIES.LIST><LEDGERENTRIES.LIST><LEDGERNAME>Input CGST</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-900.00</AMOUNT></LEDGERENTRIES.LIST><LEDGERENTRIES.LIST><LEDGERNAME>Input SGST</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-900.00</AMOUNT></LEDGERENTRIES.LIST></VOUCHER></TALLYMESSAGE>";
    assert_eq!(
        render(&v).unwrap(),
        expected
            .replace("@GSTIN@", GSTIN_RJ)
            .replace("@ID@", &id.to_string())
    );
    assert_eq!(new_ref_party(&v), None);
    // A Purchase saved with a bill-wise supplier, e-invoice details, no bill
    // date or no bill number renders nothing.
    let edits: [&dyn Fn(&mut ImportVoucher); 4] = [
        &|v| {
            v.invoice
                .as_mut()
                .unwrap()
                .observed
                .as_mut()
                .unwrap()
                .party_bill_wise = true
        },
        &|v| v.invoice.as_mut().unwrap().e_invoice = Some(irn9_e_invoice()),
        &|v| v.invoice.as_mut().unwrap().supplier_bill_date = None,
        &|v| v.reference = None,
    ];
    for (index, edit) in edits.into_iter().enumerate() {
        let mut saved = v.clone();
        edit(&mut saved);
        assert_eq!(render(&saved), None, "{index}");
    }
}

/// The read-back of a Purchase compares the supplier's bill: the answer
/// DERIVED from the rendered Purchase (`readback_xml`, not Tally's bytes)
/// reads back with no difference, and a bill number or bill date other than
/// the saved one differs by name.
#[test]
fn a_purchases_read_back_compares_the_suppliers_bill() {
    let v = observed_purchase();
    let xml = readback_xml(&v);
    assert_eq!(differences(&v, &xml), Vec::<String>::new());
    let mut other_bill = v.clone();
    other_bill.reference = Some("SB/78".to_string());
    assert_eq!(differences(&other_bill, &xml), vec!["REFERENCE"]);
    let mut other_date = v.clone();
    other_date.invoice.as_mut().unwrap().supplier_bill_date =
        Some(TallyDate::parse("20260304").unwrap());
    assert_eq!(differences(&other_date, &xml), vec!["REFERENCEDATE"]);
    // The Sales invoice of the same figures does not pass as this Purchase.
    let mut sales = observed_voucher();
    sales
        .invoice
        .as_mut()
        .unwrap()
        .observed
        .as_mut()
        .unwrap()
        .party_bill_wise = false;
    assert!(!differences(&v, &readback_xml(&sales)).is_empty());
}
