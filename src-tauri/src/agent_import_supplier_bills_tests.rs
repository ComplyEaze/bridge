//! The supplier-bill judgement of one month's answer (#628), on answers DERIVED from the lab's
//! December answer to row 628-C0b R1 (`supplier_bill_answers`: the capture is not committed).
use super::*;
use crate::agent::agent_import::tests::sentinel_uuid;
use crate::agent::agent_import::tests::supplier_bill_answers::{
    answer_of, c0b_december, c0b_december_rows, BillRow, Leg,
};

fn company() -> String {
    sentinel_uuid(0x628).to_string()
}

fn date(text: &str) -> TallyDate {
    TallyDate::parse(text.to_string()).unwrap()
}

fn december() -> CalendarMonth {
    CalendarMonth::holding(&date("20251201")).unwrap()
}

/// The supplier of the lab book: `SYN GS1 Supplier B`, Regular, `08ZZZZZ0000Z2ZP`.
fn supplier_b() -> Supplier<'static> {
    Supplier {
        ledger: "SYN GS1 Supplier B",
        gstin: Some("08ZZZZZ0000Z2ZP"),
    }
}

/// A Purchase of bill `number` dated `bill_date`, of 11,800.00.
fn bill(number: &str, bill_date: &str) -> IncomingInvoice {
    IncomingInvoice {
        reference: SupplierInvoiceRef::parse(number).unwrap(),
        invoice_date: date(bill_date),
        document: SupplierDocument::Invoice,
        value: Some(ExactDecimal::parse("11800.00".to_string()).unwrap()),
    }
}

/// The judgement of `xml` beside a number read of December that holds no Purchase.
fn judged(
    xml: &str,
    supplier: &Supplier<'_>,
    incoming: &IncomingInvoice,
) -> Result<Option<BookedCopy>, NotChecked> {
    copy_in_month(xml, &company(), &december(), supplier, incoming, &[])
}

/// The GUID the answers give the row of `serial`.
fn guid(serial: u32) -> String {
    format!("{}-{serial:08x}", company())
}

fn holder(number: &str, date: &str) -> Holder {
    Holder {
        number: Some(number.to_string()),
        date: date.to_string(),
    }
}

/// On December's answer, bill GS1/P/0001 of 1 December is booked: C0 (No. 57, New Ref) and K1
/// (No. 58, saved as Agst Ref) both carry it, and the refusal names the first, C0. GS1/P/0004
/// passes: only K4, a Journal, names a bill ending 0004 (GS1/J/0004). The cancelled K3
/// (GS1/P/0003) is no booking. The optional K2 (GS1/P/0002) is a booking that may yet be made
/// real, so it is possibly booked, naming No. 60.
#[test]
fn december_holds_c0_and_k1_and_an_optional_k2_and_a_cancelled_k3() {
    let xml = c0b_december(&company());
    let supplier = supplier_b();
    assert_eq!(
        judged(&xml, &supplier, &bill("GS1/P/0001", "20251201")),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
    assert_eq!(
        holder("57", "20251202").named(),
        "Purchase No. 57 dated 20251202"
    );
    assert_eq!(
        judged(&xml, &supplier, &bill("GS1/P/0004", "20251201")),
        Ok(None)
    );
    assert_eq!(
        judged(&xml, &supplier, &bill("GS1/P/0003", "20251201")),
        Ok(None)
    );
    assert_eq!(
        judged(&xml, &supplier, &bill("GS1/P/0002", "20251202")),
        Ok(Some(BookedCopy::PossiblyBooked(holder("60", "20251204"))))
    );
}

/// K1 alone, the copy Tally saved as an Agst Ref of C0's bill, is found as booked on its own
/// reference. Keyed with the bill number only as its bill name (no REFERENCE, no REFERENCEDATE),
/// it is still found, as possibly booked: a bill name carries no supplier's date.
#[test]
fn an_agst_ref_copy_is_found_on_its_reference_and_on_its_bill_name_alone() {
    let rows = c0b_december_rows();
    let k1 = rows[1].clone();
    let supplier = supplier_b();
    let incoming = bill("GS1/P/0001", "20251201");
    assert_eq!(
        judged(
            &answer_of(&company(), std::slice::from_ref(&k1)),
            &supplier,
            &incoming
        ),
        Ok(Some(BookedCopy::Booked(holder("58", "20251203"))))
    );
    // DERIVED: K1 with its REFERENCE and REFERENCEDATE emptied.
    let named_only = BillRow {
        reference: "",
        reference_date: "",
        ..k1
    };
    assert_eq!(
        judged(&answer_of(&company(), &[named_only]), &supplier, &incoming),
        Ok(Some(BookedCopy::PossiblyBooked(holder("58", "20251203"))))
    );
}

/// A row is the supplier's by its GSTIN as well as by its ledger: C0 under another ledger name
/// with the supplier's GSTIN is booked. A different supplier (another ledger and GSTIN) with the
/// same bill number passes, and so does the supplier's bill against a supplier with no GSTIN in
/// force when the row is under another ledger. A ledger name differing only in case is the
/// supplier's own, as Tally holds names.
#[test]
fn a_row_is_the_suppliers_by_ledger_or_gstin_and_another_suppliers_bill_passes() {
    let c0 = c0b_december_rows()[0].clone();
    let incoming = bill("GS1/P/0001", "20251201");
    // DERIVED: C0 under another ledger, its party leg renamed with it.
    let renamed = |party: &'static str, gstin: &'static str| BillRow {
        party,
        gstin,
        legs: c0
            .legs
            .iter()
            .map(|leg| Leg {
                ledger: if leg.ledger == "SYN GS1 Supplier B" {
                    party
                } else {
                    leg.ledger
                },
                ..leg.clone()
            })
            .collect(),
        ..c0.clone()
    };
    let other_ledger = answer_of(
        &company(),
        &[renamed("SYN GS1 Supplier B Old", "08ZZZZZ0000Z2ZP")],
    );
    assert_eq!(
        judged(&other_ledger, &supplier_b(), &incoming),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
    assert_eq!(
        judged(
            &other_ledger,
            &Supplier {
                ledger: "SYN GS1 Supplier B",
                gstin: None,
            },
            &incoming
        ),
        Ok(None)
    );
    let other_supplier = answer_of(
        &company(),
        &[renamed("SYN GS1 Supplier C", "08ZZZZZ0000Z3ZO")],
    );
    assert_eq!(judged(&other_supplier, &supplier_b(), &incoming), Ok(None));
    assert_eq!(
        judged(
            &c0b_december(&company()),
            &Supplier {
                ledger: "syn gs1 supplier b",
                gstin: None,
            },
            &incoming
        ),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
}

/// A month with no voucher holds no copy only when the number read of the month holds no Purchase
/// either. An answer that leaves out a Purchase the number read returned, an empty one included,
/// is not checked, whatever else it holds. The control counts a cancelled Purchase (K3) and an
/// optional one (K2), and its GUIDs are compared without regard to case; a Journal or Payment of
/// the month is no part of it.
#[test]
fn an_empty_month_holds_no_copy_only_beside_a_number_read_with_no_purchase() {
    let incoming = bill("GS1/P/0004", "20251201");
    let beside = |xml: &str, control: &[String]| {
        copy_in_month(
            xml,
            &company(),
            &december(),
            &supplier_b(),
            &incoming,
            control,
        )
    };
    let empty = answer_of(&company(), &[]);
    assert_eq!(beside(&empty, &[]), Ok(None));
    assert_eq!(
        beside(&empty, &[guid(0x41)]),
        Err("supplier_bills_control_missing")
    );
    let whole = c0b_december(&company());
    let purchases = [0x41, 0x42, 0x43, 0x44].map(guid);
    assert_eq!(beside(&whole, &purchases), Ok(None));
    let shouted = purchases.clone().map(|guid| guid.to_uppercase());
    assert_eq!(beside(&whole, &shouted), Ok(None));
    // DERIVED: a fifth Purchase the number read returned and this answer does not hold.
    let mut more = purchases.to_vec();
    more.push(guid(0x47));
    assert_eq!(beside(&whole, &more), Err("supplier_bills_control_missing"));
    // Without K3, the cancelled Purchase the control names.
    let rows = c0b_december_rows();
    let without_k3 = answer_of(
        &company(),
        &[rows[0].clone(), rows[1].clone(), rows[2].clone()],
    );
    assert_eq!(
        beside(&without_k3, &purchases),
        Err("supplier_bills_control_missing")
    );
}

/// A Purchase saved with a blank party (no `PARTYLEDGERNAME`, no `PARTYGSTIN`) is the supplier's
/// when one of its legs is the supplier's ledger, and that leg's bill allocations are read: C0 so
/// saved is booked on its reference, and on its bill name alone is possibly booked.
#[test]
fn a_blank_party_row_is_the_suppliers_by_its_leg() {
    let c0 = c0b_december_rows()[0].clone();
    let incoming = bill("GS1/P/0001", "20251201");
    // DERIVED: C0 with its party and GSTIN emptied.
    let blank = BillRow {
        party: "",
        gstin: "",
        ..c0
    };
    assert_eq!(
        judged(
            &answer_of(&company(), std::slice::from_ref(&blank)),
            &supplier_b(),
            &incoming
        ),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
    let named_only = BillRow {
        reference: "",
        reference_date: "",
        ..blank
    };
    assert_eq!(
        judged(
            &answer_of(&company(), &[named_only]),
            &supplier_b(),
            &incoming
        ),
        Ok(Some(BookedCopy::PossiblyBooked(holder("57", "20251202"))))
    );
}

/// A ledger name is one ledger whatever its case and surrounding spaces, on the party, on a leg
/// and on the supplier alike: K1 keyed on its bill name alone, its party and its leg written in
/// other cases, is found for a supplier whose ledger is given with spaces around it.
#[test]
fn ledger_names_compare_trimmed_and_without_case_on_every_side() {
    let k1 = c0b_december_rows()[1].clone();
    // DERIVED: K1 with no REFERENCE, its party upper-cased and its party leg lower-cased.
    let recased = BillRow {
        reference: "",
        reference_date: "",
        party: "SYN GS1 SUPPLIER B",
        gstin: "",
        legs: k1
            .legs
            .iter()
            .map(|leg| Leg {
                ledger: if leg.ledger == "SYN GS1 Supplier B" {
                    "syn gs1 supplier b"
                } else {
                    leg.ledger
                },
                ..leg.clone()
            })
            .collect(),
        ..k1
    };
    assert_eq!(
        judged(
            &answer_of(&company(), &[recased]),
            &Supplier {
                ledger: "  SYN GS1 Supplier B ",
                gstin: None,
            },
            &bill("GS1/P/0001", "20251201")
        ),
        Ok(Some(BookedCopy::PossiblyBooked(holder("58", "20251203"))))
    );
}

/// An answer that cannot be judged is never "no copy": a truncated answer, a failed answer, a row
/// of another company or with no GUID, a row dated outside the month, and a row without the class
/// computes are each refused, for a bill that a whole answer would pass.
#[test]
fn an_answer_that_cannot_be_judged_is_not_checked() {
    let whole = c0b_december(&company());
    let incoming = bill("GS1/P/0004", "20251201");
    let supplier = supplier_b();
    assert_eq!(judged(&whole, &supplier, &incoming), Ok(None));
    let cut = &whole[..whole.len() / 2];
    let failed = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA><LINEERROR>Could not find Report</LINEERROR></DATA></BODY></ENVELOPE>";
    let other_company = c0b_december(&sentinel_uuid(0x629).to_string());
    let rows = c0b_december_rows();
    let no_guid = whole.replacen(
        &format!("<GUID>{}-00000041</GUID>", company()),
        "<GUID></GUID>",
        1,
    );
    assert_ne!(no_guid, whole);
    let november = answer_of(
        &company(),
        &[BillRow {
            date: "20251130",
            ..rows[2].clone()
        }],
    );
    let no_class = whole
        .lines()
        .filter(|line| !line.contains("<BRIDGEVCH"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_ne!(no_class, whole);
    for (case, xml) in [
        ("truncated", cut.to_string()),
        ("failed", failed.to_string()),
        ("another company", other_company),
        ("no GUID", no_guid),
        ("outside the month", november),
        ("no class computes", no_class),
    ] {
        assert!(
            judged(&xml, &supplier, &incoming).is_err(),
            "{case}: {:?}",
            judged(&xml, &supplier, &incoming)
        );
    }
    assert_eq!(
        judged(
            &answer_of(
                &company(),
                &[BillRow {
                    date: "20251130",
                    ..rows[2].clone()
                }]
            ),
            &supplier,
            &incoming
        ),
        Err("supplier_bills_window_not_honoured")
    );
}

/// A month read that fails over the transport's response cap or past its per-leg deadline holds
/// more than one read can carry: the Purchase is refused as not checked, naming the month and the
/// limit. Any other failure of the read stays the read's own failure.
#[test]
fn a_month_too_large_to_read_refuses_as_not_checked_and_another_failure_stays_a_failure() {
    use super::super::{supplier_bill_read_failed, InvoiceAdmission, RefusalDetail};
    for code in ["response_size_limit_exceeded", "request_deadline_exceeded"] {
        match supplier_bill_read_failed(
            &december(),
            crate::agent::ToolFailure::from(code.to_string()),
        ) {
            InvoiceAdmission::Refused(refusals) => {
                assert_eq!(refusals.len(), 1, "{code}");
                assert_eq!(refusals[0].code, "purchase_supplier_bills_not_checked");
                assert_eq!(
                    refusals[0].detail,
                    RefusalDetail::Value(format!(
                        "20251201 to 20251231: supplier_bills_month_too_large ({code})"
                    ))
                );
            }
            InvoiceAdmission::Failed(failure) => panic!("{code}: failed {}", failure.code),
        }
    }
    match supplier_bill_read_failed(
        &december(),
        crate::agent::ToolFailure::from("agent_runtime_read_failed".to_string()),
    ) {
        InvoiceAdmission::Failed(failure) => assert_eq!(failure.code, "agent_runtime_read_failed"),
        InvoiceAdmission::Refused(refusals) => panic!("refused {refusals:?}"),
    }
}
