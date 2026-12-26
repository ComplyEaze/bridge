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

/// K1 keyed on its bill name alone (no REFERENCE, no REFERENCEDATE), so only its party leg's bill
/// allocation can find it, with `party` as its party ledger and `leg` as that leg's ledger.
fn k1_named_only(party: &'static str, leg: &'static str) -> String {
    let k1 = c0b_december_rows()[1].clone();
    // DERIVED: K1 with no REFERENCE, its party and its party leg renamed.
    let row = BillRow {
        reference: "",
        reference_date: "",
        party,
        gstin: "",
        legs: k1
            .legs
            .iter()
            .map(|entry| Leg {
                ledger: if entry.ledger == "SYN GS1 Supplier B" {
                    leg
                } else {
                    entry.ledger
                },
                ..entry.clone()
            })
            .collect(),
        ..k1
    };
    answer_of(&company(), &[row])
}

/// A ledger name is one ledger whatever its case and surrounding spaces, on the party, on a leg
/// and on the supplier alike. The leg's comparison is shown alone: with the party written exactly
/// as the supplier's ledger, K1 keyed on its bill name alone is found only when its leg, written in
/// another case, is taken as the party's; with the leg written exactly and the party in another
/// case, the party's comparison is shown alone. A supplier ledger given with spaces around it is
/// the same ledger.
#[test]
fn ledger_names_compare_trimmed_and_without_case_on_every_side() {
    let found = Ok(Some(BookedCopy::PossiblyBooked(holder("58", "20251203"))));
    let incoming = bill("GS1/P/0001", "20251201");
    let exact = Supplier {
        ledger: "SYN GS1 Supplier B",
        gstin: None,
    };
    // The leg alone differs in case: the party matches exactly, so only the leg's comparison can
    // read the bill name.
    assert_eq!(
        judged(
            &k1_named_only("SYN GS1 Supplier B", " syn gs1 SUPPLIER b "),
            &exact,
            &incoming
        ),
        found
    );
    // The party alone differs in case: the leg is written exactly.
    assert_eq!(
        judged(
            &k1_named_only(" syn gs1 supplier B", "SYN GS1 Supplier B"),
            &exact,
            &incoming
        ),
        found
    );
    // The supplier alone carries spaces.
    assert_eq!(
        judged(
            &k1_named_only("SYN GS1 Supplier B", "SYN GS1 Supplier B"),
            &Supplier {
                ledger: "  SYN GS1 Supplier B ",
                gstin: None,
            },
            &incoming
        ),
        found
    );
    // Another ledger on the leg is not the party's leg: nothing names the bill.
    assert_eq!(
        judged(
            &k1_named_only("SYN GS1 Supplier B", "SYN GS1 Supplier B Old"),
            &exact,
            &incoming
        ),
        Ok(None)
    );
}

/// A blank name is no ledger, on either side (`same_ledger`): a blank leg is not a blank party's
/// leg, a blank party is not a blank supplier's, and a blank supplier ledger ties no row by its
/// party or its legs. In an answer a leg with a blank ledger is refused by the parse before any
/// comparison.
#[test]
fn a_blank_ledger_name_is_never_the_same_ledger() {
    use super::same_ledger;
    assert!(!same_ledger("", ""));
    assert!(!same_ledger("  ", " "));
    assert!(!same_ledger("", "SYN GS1 Supplier B"));
    assert!(!same_ledger("SYN GS1 Supplier B", ""));
    assert!(same_ledger(" syn gs1 supplier b", "SYN GS1 Supplier B "));
    let incoming = bill("GS1/P/0001", "20251201");
    let blank_supplier = Supplier {
        ledger: " ",
        gstin: None,
    };
    // A leg with a blank ledger never reaches a comparison: the answer's parse refuses it, so the
    // month is not checked, under a blank party and the supplier's own party alike.
    assert_eq!(
        judged(&k1_named_only("", ""), &blank_supplier, &incoming),
        Err("agent_read_protocol_invalid")
    );
    assert_eq!(
        judged(
            &k1_named_only("SYN GS1 Supplier B", ""),
            &supplier_b(),
            &incoming
        ),
        Err("agent_read_protocol_invalid")
    );
    // C0 with its reference and a blank party, against a blank supplier: not the supplier's.
    let c0 = c0b_december_rows()[0].clone();
    assert_eq!(
        judged(
            &answer_of(
                &company(),
                &[BillRow {
                    party: "",
                    gstin: "",
                    ..c0
                }]
            ),
            &blank_supplier,
            &incoming
        ),
        Ok(None)
    );
}

/// A Purchase with a blank party that holds the supplier's GSTIN is tied by the GSTIN, and its
/// bill names are read on the supplier's legs, as it has no party leg: C0 so saved, with no
/// REFERENCE, is found on its New Ref alone, as possibly booked.
#[test]
fn a_blank_party_row_tied_by_gstin_is_read_on_the_suppliers_legs() {
    let c0 = c0b_december_rows()[0].clone();
    // DERIVED: C0 with a blank party, its GSTIN kept, and no REFERENCE or REFERENCEDATE.
    let row = BillRow {
        party: "",
        reference: "",
        reference_date: "",
        ..c0
    };
    assert_eq!(row.gstin, "08ZZZZZ0000Z2ZP");
    assert_eq!(
        judged(
            &answer_of(&company(), &[row]),
            &supplier_b(),
            &bill("GS1/P/0001", "20251201")
        ),
        Ok(Some(BookedCopy::PossiblyBooked(holder("57", "20251202"))))
    );
}

/// A Purchase of another supplier that carries a leg to this one (freight, say) is not this
/// supplier's: its REFERENCE, equal to this supplier's bill, and its bill names are the other
/// supplier's. The leg ties a row only when its party is blank.
#[test]
fn a_leg_to_the_supplier_on_another_suppliers_purchase_does_not_tie_it() {
    let c0 = c0b_december_rows()[0].clone();
    // DERIVED: C0 as a Purchase of SYN GS1 Supplier C (its party, GSTIN and party leg), carrying
    // a freight leg to SYN GS1 Supplier B with a New Ref of the same bill name.
    let mut legs = c0
        .legs
        .iter()
        .map(|leg| Leg {
            ledger: if leg.ledger == "SYN GS1 Supplier B" {
                "SYN GS1 Supplier C"
            } else {
                leg.ledger
            },
            ..leg.clone()
        })
        .collect::<Vec<_>>();
    legs.push(Leg {
        ledger: "SYN GS1 Supplier B",
        positive: false,
        amount: "500.00",
        bill: Some(("20251202", "GS1/P/0001", "New Ref")),
    });
    let other = BillRow {
        party: "SYN GS1 Supplier C",
        gstin: "08ZZZZZ0000Z3ZO",
        legs,
        ..c0
    };
    assert_eq!(
        judged(
            &answer_of(&company(), std::slice::from_ref(&other)),
            &supplier_b(),
            &bill("GS1/P/0001", "20251201")
        ),
        Ok(None)
    );
    // The same row with its party blank is tied by the leg.
    let blank = BillRow {
        party: "",
        gstin: "",
        ..other
    };
    assert_eq!(
        judged(
            &answer_of(&company(), &[blank]),
            &supplier_b(),
            &bill("GS1/P/0001", "20251201")
        ),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
}

/// A number read's minimal row: its GUID (none when `guid` is empty), whether it is cancelled,
/// and whether its voucher type is of the Purchase class.
fn number_row(guid: &str, cancelled: bool, purchase: bool, optional: bool) -> String {
    let yes = |value: bool| if value { "Yes" } else { "No" };
    let guid = if guid.is_empty() {
        String::new()
    } else {
        format!("<GUID>{guid}</GUID>")
    };
    format!(
        "<VOUCHER><DATE TYPE=\"Date\">20251202</DATE>{guid}<VOUCHERNUMBER>1</VOUCHERNUMBER><ISCANCELLED TYPE=\"Logical\">{}</ISCANCELLED><ISOPTIONAL TYPE=\"Logical\">{}</ISOPTIONAL><BRIDGEVCHISPURCHASE TYPE=\"Logical\">{}</BRIDGEVCHISPURCHASE></VOUCHER>",
        yes(cancelled),
        yes(optional),
        yes(purchase),
    )
}

fn number_answer(rows: &[String]) -> String {
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>{}</COLLECTION></DATA></BODY></ENVELOPE>",
        rows.concat()
    )
}

/// The control a number read gives: the GUID of each Purchase-class row, a cancelled and an
/// optional one included, and no row of another class (a Sales, Journal or Payment voucher
/// answers No to the Purchase compute). A Purchase-class row with no GUID is an error.
#[test]
fn the_control_is_every_purchase_class_guid_of_the_number_read() {
    use super::super::wire::class_guids;
    use crate::agent::agent_import::InvoiceClass;
    let answer = number_answer(&[
        number_row(&guid(1), false, true, false),
        number_row(&guid(2), true, true, false),
        number_row(&guid(3), false, true, true),
        // A Sales, a Journal and a Payment voucher: each answers No to the Purchase compute.
        number_row(&guid(4), false, false, false),
        number_row(&guid(5), false, false, false),
        number_row(&guid(6), true, false, false),
    ]);
    assert_eq!(
        class_guids(&answer, InvoiceClass::Purchase),
        Ok(vec![guid(1), guid(2), guid(3)])
    );
    assert_eq!(
        class_guids(&number_answer(&[]), InvoiceClass::Purchase),
        Ok(vec![])
    );
    assert_eq!(
        class_guids(
            &number_answer(&[
                number_row(&guid(1), false, true, false),
                number_row("", false, true, false),
            ]),
            InvoiceClass::Purchase
        ),
        Err(crate::agent::failure_code::InvoiceReadCode::NumberRowGuidMissing)
    );
    // A row of another class needs no GUID: it is no part of the control.
    assert_eq!(
        class_guids(
            &number_answer(&[number_row("", false, false, false)]),
            InvoiceClass::Purchase
        ),
        Ok(vec![])
    );
}

/// On a captured number read (the pilot lab's August, row 2162-M1, `lab_number_months`), the
/// control is the GUID of each of its 34 Sales-class rows, the cancelled one included, and none
/// of its six rows of other classes. The capture answers the Sales compute only, so asked for the
/// Purchase class it cannot be read: a class element missing is never a No.
#[test]
fn the_control_of_a_captured_number_read_is_its_class_rows_guids() {
    use super::super::wire::class_guids;
    use crate::agent::agent_import::InvoiceClass;
    let bytes = crate::agent::agent_import::tests::lab_number_months()[4].3;
    let units = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let xml = String::from_utf16(&units).unwrap();
    let xml = xml.trim_start_matches('\u{feff}');
    let pilot = crate::agent::agent_import::tests::pilot_lab_guid();
    let suffixes = [
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x10, 0x11, 0x12, 0x13,
        0x14, 0x15, 0x16, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x28,
        0x29, 0x2a, 0x2b, 0x2c,
    ];
    assert_eq!(
        class_guids(xml, InvoiceClass::Sales),
        Ok(suffixes
            .iter()
            .map(|suffix| format!("{pilot}-{suffix:08x}"))
            .collect::<Vec<_>>())
    );
    assert_eq!(
        class_guids(xml, InvoiceClass::Purchase),
        Err(crate::agent::failure_code::InvoiceReadCode::NumberClassUnread)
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

/// A month read that fails over the transport's response cap is too large to check, and one past
/// its per-leg deadline too slow this time: either refuses the Purchase as not checked, naming the
/// month, the reason and the limit. Any other failure of the read stays the read's own failure.
#[test]
fn a_month_too_large_or_too_slow_refuses_as_not_checked_and_another_failure_stays_a_failure() {
    use super::super::{supplier_bill_read_failed, InvoiceAdmission, RefusalDetail};
    use bridge_tally_transport::TallyTransportError;
    // The two codes as the transport names them: the deadline is told apart by its own.
    assert_eq!(
        TallyTransportError::RequestTimedOut.safe_code(),
        "request_deadline_exceeded"
    );
    assert!(crate::agent::is_window_too_large_code(
        "request_deadline_exceeded"
    ));
    assert!(crate::agent::is_window_too_large_code(
        "response_size_limit_exceeded"
    ));
    use crate::tally::approved_import::SupplierBillSend;
    for (sent, read) in [
        (SupplierBillSend::Month, ""),
        (SupplierBillSend::SupplierLedger, "supplier's ledger read: "),
    ] {
        for (code, reason) in [
            (
                "response_size_limit_exceeded",
                "supplier_bills_month_too_large",
            ),
            ("request_deadline_exceeded", "supplier_bills_month_too_slow"),
        ] {
            match supplier_bill_read_failed(
                &december(),
                sent,
                crate::agent::ToolFailure::from(code.to_string()),
            ) {
                InvoiceAdmission::Refused(refusals) => {
                    assert_eq!(refusals.len(), 1, "{code}");
                    assert_eq!(
                        refusals[0].code.as_str(),
                        "purchase_supplier_bills_not_checked"
                    );
                    assert_eq!(
                        refusals[0].detail,
                        RefusalDetail::Value(format!(
                            "20251201 to 20251231: {reason} ({read}{code})"
                        ))
                    );
                }
                InvoiceAdmission::Failed(failure) => panic!("{code}: failed {}", failure.code),
            }
        }
        match supplier_bill_read_failed(
            &december(),
            sent,
            crate::agent::ToolFailure::from("agent_runtime_read_failed".to_string()),
        ) {
            InvoiceAdmission::Failed(failure) => {
                assert_eq!(failure.code, "agent_runtime_read_failed")
            }
            InvoiceAdmission::Refused(refusals) => panic!("refused {refusals:?}"),
        }
    }
}

/// A number answer of December holding `count` vouchers, the first `purchases` of the Purchase
/// class (`with_vouchers`, DERIVED), in R1's envelope.
fn number_month(count: usize, purchases: usize) -> String {
    use crate::agent::agent_import::tests::supplier_bill_answers::with_vouchers;
    with_vouchers(
        &answer_of(&company(), &[]),
        (&company(), "BRIDGEVCHISPURCHASE", "20251201"),
        count,
        purchases,
    )
}

/// How many vouchers a month may hold and still be read: the window read budget at the
/// supplier-bill read's cost per voucher, which divides it exactly.
fn vouchers_at_budget() -> usize {
    use crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER as COST;
    use crate::agent::voucher_window::WINDOW_READ_BUDGET_BYTES as BUDGET;
    assert_eq!(BUDGET % COST, 0);
    usize::try_from(BUDGET / COST).unwrap()
}

/// What `count` vouchers are predicted to cost on the wire.
fn predicted(count: usize) -> MonthBound {
    let vouchers = u64::try_from(count).unwrap();
    MonthBound::TooLarge {
        vouchers,
        bytes: vouchers * crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER,
    }
}

/// A month whose number read predicts exactly the budget is read; one voucher more is not, and
/// its refusal names the count and the predicted size in MiB, rounded.
#[test]
fn a_month_at_the_budget_is_read_and_one_voucher_over_is_refused_naming_the_count() {
    let at = vouchers_at_budget();
    assert_eq!(month_bound(Some(&number_month(at, 1))), MonthBound::Within);
    let over = month_bound(Some(&number_month(at + 1, 1)));
    assert_eq!(over, predicted(at + 1));
    assert_eq!(
        over.refused().as_deref(),
        Some("supplier_bills_month_too_large (predicted: 1025 vouchers, about 16 MiB)")
    );
    assert_eq!(
        month_bound(Some(&number_month(1200, 0)))
            .refused()
            .as_deref(),
        Some("supplier_bills_month_too_large (predicted: 1200 vouchers, about 19 MiB)")
    );
    assert_eq!(MonthBound::Within.refused(), None);
}

/// A month whose number read holds no voucher is read.
#[test]
fn an_empty_month_is_read() {
    assert_eq!(
        month_bound(Some(&answer_of(&company(), &[]))),
        MonthBound::Within
    );
}

/// A month whose number answer is missing, does not parse, or is not Tally's success is never
/// taken as small: it is not read, and its refusal names why.
#[test]
fn a_missing_or_unparseable_number_answer_is_refused_never_taken_as_small() {
    let whole = number_month(2, 1);
    let cut = &whole[..whole.find("</COLLECTION>").unwrap()];
    for (answer, code) in [
        (None, "supplier_bills_number_month_missing"),
        (Some(cut.to_string()), "invoice_read_malformed"),
        (
            Some(whole.replacen("<STATUS>1</STATUS>", "<STATUS>0</STATUS>", 1)),
            "invoice_read_status_not_success",
        ),
        (
            Some(whole.replace("COLLECTION", "LIST")),
            "invoice_read_collection_absent",
        ),
    ] {
        let bound = month_bound(answer.as_deref());
        assert_eq!(bound, MonthBound::Unpredicted(code), "{code}");
        assert_eq!(bound.refused().as_deref(), Some(code));
    }
}

/// Every voucher of the month counts, whatever its class: a month over the budget is refused
/// whether none, some or all of its vouchers are Purchases, though its Purchases alone may fit.
#[test]
fn vouchers_of_every_class_count_not_only_purchases() {
    let over = vouchers_at_budget() + 1;
    for purchases in [0, 1, over / 2, over] {
        assert_eq!(
            month_bound(Some(&number_month(over, purchases))),
            predicted(over),
            "{purchases}"
        );
    }
}

/// The queue's rule is the build's: before a month is sent, its number answer's prediction names
/// the read to send (the whole month within the budget, the supplier's ledger over it) or refuses
/// it; after the read it sent failed in transport, the two limits refuse naming the month and that
/// read, and any other failure is left as it was.
#[test]
fn the_queue_refuses_a_month_as_the_build_does_and_leaves_any_other_failure() {
    use crate::tally::approved_import::{
        ApprovedImportAdmissionError, SupplierBillRead, SupplierBillSend, SupplierBillStep,
    };
    let month = december();
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("SYN Book").unwrap();
    let parse = |xml| crate::tally::agent_read_request::AgentReadRequest::parse(xml).unwrap();
    let ledger =
        bridge_tally_protocol::ledger_scope::LedgerScopeName::new("SYN GS1 Supplier B").unwrap();
    let read = |supplier_ledger| SupplierBillRead {
        first: month.first().clone(),
        last: month.last().clone(),
        request: parse(crate::agent::read_profiles::render_supplier_bill_vouchers(
            &company, &month,
        )),
        supplier_ledger,
    };
    let narrowable = read(Ok(parse(
        crate::agent::read_profiles::supplier_ledger_month_read(&company, &ledger, &month)
            .into_xml(),
    )));
    let unnamed = read(Err("ledger_scope_name_character"));
    let queued =
        |read: &SupplierBillRead, step| match super::super::queued_supplier_bill(read, step) {
            Ok(sent) => Ok(sent),
            Err(ApprovedImportAdmissionError::SupplierBillsNotChecked { detail }) => Err(detail),
            Err(other) => panic!("{other:?}"),
        };
    let small = number_month(3, 1);
    let large = number_month(vouchers_at_budget() + 1, 0);
    let in_december = |detail: &str| Err(format!("20251201 to 20251231: {detail}"));
    for read in [&narrowable, &unnamed] {
        assert_eq!(
            queued(read, SupplierBillStep::Unsent(Some(&small))),
            Ok(SupplierBillSend::Month)
        );
        assert_eq!(
            queued(read, SupplierBillStep::Unsent(None)),
            in_december("supplier_bills_number_month_missing")
        );
    }
    assert_eq!(
        queued(&narrowable, SupplierBillStep::Unsent(Some(&large))),
        Ok(SupplierBillSend::SupplierLedger)
    );
    assert_eq!(
        queued(&unnamed, SupplierBillStep::Unsent(Some(&large))),
        in_december(
            "supplier_bills_month_too_large (predicted: 1025 vouchers, about 16 MiB; \
             supplier's ledger not read alone: ledger_scope_name_character)"
        )
    );
    for (sent, code, detail) in [
        (
            SupplierBillSend::Month,
            "response_size_limit_exceeded",
            "supplier_bills_month_too_large (response_size_limit_exceeded)",
        ),
        (
            SupplierBillSend::Month,
            "request_deadline_exceeded",
            "supplier_bills_month_too_slow (request_deadline_exceeded)",
        ),
        (
            SupplierBillSend::SupplierLedger,
            "response_size_limit_exceeded",
            "supplier_bills_month_too_large (supplier's ledger read: response_size_limit_exceeded)",
        ),
        (
            SupplierBillSend::SupplierLedger,
            "request_deadline_exceeded",
            "supplier_bills_month_too_slow (supplier's ledger read: request_deadline_exceeded)",
        ),
    ] {
        assert_eq!(
            queued(&narrowable, SupplierBillStep::Failed { sent, code }),
            in_december(detail)
        );
    }
    for sent in [SupplierBillSend::Month, SupplierBillSend::SupplierLedger] {
        for code in ["tally_connection_failed", "response_truncated"] {
            assert_eq!(
                queued(&narrowable, SupplierBillStep::Failed { sent, code }),
                Ok(sent),
                "{code}"
            );
        }
    }
}

/// Which read checks a month: within the budget the whole month, whether or not the supplier's
/// ledger could be read alone; over it the supplier's ledger when it can be, else a refusal as too
/// large naming why; a month nothing is predicted of is refused, never read narrower.
#[test]
fn a_month_over_the_budget_is_read_for_the_suppliers_ledger_only_when_its_name_can_be_sent() {
    use crate::tally::approved_import::SupplierBillSend;
    let over = predicted(vouchers_at_budget() + 1);
    assert_eq!(MonthBound::Within.send(Ok(())), Ok(SupplierBillSend::Month));
    assert_eq!(
        MonthBound::Within.send(Err("ledger_scope_name_character")),
        Ok(SupplierBillSend::Month)
    );
    assert_eq!(over.send(Ok(())), Ok(SupplierBillSend::SupplierLedger));
    assert_eq!(
        over.send(Err("ledger_scope_name_formula_word"))
            .map_err(MonthNotRead::detail),
        Err(
            "supplier_bills_month_too_large (predicted: 1025 vouchers, about 16 MiB; \
             supplier's ledger not read alone: ledger_scope_name_formula_word)"
                .to_string()
        )
    );
    assert_eq!(
        MonthBound::Unpredicted("supplier_bills_number_month_missing")
            .send(Ok(()))
            .map_err(MonthNotRead::detail),
        Err("supplier_bills_number_month_missing".to_string())
    );
}

/// The supplier-ledger read is the `outstandings` party detail's request for the same ledger and
/// dates, byte for byte: the window fields, no span, no class computes and no `REFERENCEDATE`. The
/// lab's request `t04` (`ledger-filtered-allocations`) is that request for a year of another
/// ledger, so the shape sent is one a real Tally has answered.
#[test]
fn the_supplier_ledger_read_is_the_party_details_request() {
    let company =
        bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("BRIDGE BILLTRAIL LAB")
            .unwrap();
    let ledger = bridge_tally_protocol::ledger_scope::LedgerScopeName::new("Lab Party P1").unwrap();
    let month = CalendarMonth::holding(&date("20250410")).unwrap();
    let ours = crate::agent::read_profiles::supplier_ledger_month_read(&company, &ledger, &month)
        .into_xml();
    let detail = crate::agent::read_profiles::ledger_part_read(
        crate::agent::voucher_window::VoucherReadShape::EntryWildcard,
        &company,
        &ledger,
        month.first(),
        month.last(),
        None,
    )
    .unwrap()
    .into_xml();
    assert_eq!(ours, detail);
    for absent in ["REFERENCEDATE", "<COMPUTE>"] {
        assert!(!ours.contains(absent), "{absent}");
    }
    // The captured request, its year narrowed to the month: the same bytes.
    let captured = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/ledger-filtered-allocations/billtrail-ledger-p1-fy-entries.request.utf16le.xml"
    );
    let units = captured[2..]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let captured = String::from_utf16(&units).unwrap();
    assert_eq!(captured.replace("20260331", "20250430"), ours);
}

/// December's rows as the supplier-ledger read returns them: every row of R1's answer touches
/// `SYN GS1 Supplier B` except K3, the cancelled Purchase with no entries.
fn december_ledger_rows() -> Vec<BillRow> {
    c0b_december_rows()
}

/// December's classes as its number read gives them: each row of R1's answer by its GUID, with
/// whether its kind is the Purchase class.
fn december_classes(rows: &[BillRow]) -> std::collections::BTreeMap<String, bool> {
    use crate::agent::agent_import::tests::supplier_bill_answers::Kind;
    rows.iter()
        .map(|row| (guid(row.serial), matches!(row.kind, Kind::Purchase)))
        .collect()
}

/// The judgement of `rows` as the supplier-ledger read of December answers them, classed by
/// `classes`.
fn judged_by_ledger(
    rows: &[BillRow],
    supplier: &Supplier<'_>,
    incoming: &IncomingInvoice,
    classes: &std::collections::BTreeMap<String, bool>,
) -> Result<Option<BookedCopy>, NotChecked> {
    use crate::agent::agent_import::tests::supplier_bill_answers::ledger_answer_of;
    copy_in_supplier_ledger_month(
        &ledger_answer_of(&company(), rows),
        &company(),
        &december(),
        supplier,
        incoming,
        classes,
    )
}

/// The lab's captured answer to the ledger-scoped read parses whole through the supplier-ledger
/// judgement: cut to May 2025 (a Receipt whose party is the bank and whose one leg is Lab Party P1)
/// and classed by its GUID as no Purchase, it holds no copy. A row the classes do not hold refuses,
/// never taken as of another class; judged for another ledger, the row that ledger does not touch
/// refuses as the ledger not honoured.
#[test]
fn the_captured_ledger_answer_is_judged_and_a_row_outside_the_number_read_refuses() {
    use crate::agent::agent_import::tests::supplier_bill_answers::captured_ledger_answer;
    let capture = captured_ledger_answer();
    // DERIVED: the capture with every row but May's removed.
    let mut may = capture.clone();
    let mut kept = 0;
    let rows = capture
        .split("<VOUCHER ")
        .skip(1)
        .map(|block| {
            let end = block.find("</VOUCHER>").unwrap() + "</VOUCHER>".len();
            format!("<VOUCHER {}", &block[..end])
        })
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 7);
    for row in &rows {
        if row.contains("<DATE TYPE=\"Date\">202505") {
            kept += 1;
        } else {
            may = may.replacen(row.as_str(), "", 1);
        }
    }
    assert_eq!(kept, 1);
    let first_guid = capture
        .split("<GUID>")
        .nth(1)
        .and_then(|rest| rest.split("</GUID>").next())
        .unwrap()
        .to_string();
    // The company's GUID is the voucher GUID less its serial suffix.
    let book = first_guid[..first_guid.rfind('-').unwrap()].to_string();
    let may_guid = may
        .split("<GUID>")
        .nth(1)
        .and_then(|rest| rest.split("</GUID>").next())
        .unwrap()
        .to_lowercase();
    let month = CalendarMonth::holding(&date("20250501")).unwrap();
    let party = Supplier {
        ledger: "Lab Party P1",
        gstin: None,
    };
    let incoming = bill("INV-1", "20250501");
    let classes = std::collections::BTreeMap::from([(may_guid.clone(), false)]);
    assert_eq!(
        copy_in_supplier_ledger_month(&may, &book, &month, &party, &incoming, &classes),
        Ok(None)
    );
    assert_eq!(
        copy_in_supplier_ledger_month(
            &may,
            &book,
            &month,
            &party,
            &incoming,
            &std::collections::BTreeMap::new()
        ),
        Err("supplier_bills_ledger_row_not_in_month")
    );
    let other = Supplier {
        ledger: "Lab Party P2",
        gstin: None,
    };
    assert_eq!(
        copy_in_supplier_ledger_month(&may, &book, &month, &other, &incoming, &classes),
        Err("supplier_bills_ledger_not_honoured")
    );
    // The whole capture is a year: judged as May, its other months are outside the window.
    assert_eq!(
        copy_in_supplier_ledger_month(&capture, &book, &month, &party, &incoming, &classes),
        Err("supplier_bills_window_not_honoured")
    );
}

/// Over the budget, the supplier-ledger read finds C0's copy of GS1/P/0001, as possibly booked
/// where the whole month's read finds it booked: the ledger read carries no `REFERENCEDATE`, so
/// the bill's own year is not shown. A bill no row holds passes.
#[test]
fn the_supplier_ledger_read_finds_a_copy_as_possibly_booked_and_passes_a_clean_month() {
    let rows = december_ledger_rows();
    let classes = december_classes(&rows);
    let supplier = supplier_b();
    assert_eq!(
        judged(
            &c0b_december(&company()),
            &supplier,
            &bill("GS1/P/0001", "20251201")
        ),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
    assert_eq!(
        judged_by_ledger(&rows, &supplier, &bill("GS1/P/0001", "20251201"), &classes),
        Ok(Some(BookedCopy::PossiblyBooked(holder("57", "20251202"))))
    );
    // GS1/P/0004 is named only by K4, a Journal by the number read: never a Purchase's bill.
    // The cancelled K3 (GS1/P/0003) is no booking.
    for clean in ["GS1/P/0004", "GS1/P/0003", "GS1/P/0099"] {
        assert_eq!(
            judged_by_ledger(&rows, &supplier, &bill(clean, "20251201"), &classes),
            Ok(None),
            "{clean}"
        );
    }
    // K2, optional, is possibly booked by either read.
    assert_eq!(
        judged_by_ledger(&rows, &supplier, &bill("GS1/P/0002", "20251202"), &classes),
        Ok(Some(BookedCopy::PossiblyBooked(holder("60", "20251204"))))
    );
}

/// The copies the supplier-ledger read can miss, against the whole month's read of the same
/// rows. A Purchase under another ledger that carries only the supplier's GSTIN is booked by the
/// whole month's read; the ledger read never returns it (no leg to the supplier's ledger), so the
/// month it reads holds no copy. A bill whose number matches only loosely and whose one second
/// signal is the supplier's bill date is possibly booked by the whole month's read and not found by
/// the ledger read, which carries no bill date.
#[test]
fn the_supplier_ledger_read_misses_a_gstin_only_copy_and_a_loose_number_shown_by_the_date_alone() {
    let c0 = c0b_december_rows()[0].clone();
    let supplier = supplier_b();
    // DERIVED: C0 under another ledger and its party leg renamed with it, the GSTIN kept.
    let elsewhere = BillRow {
        party: "SYN Other Ledger",
        legs: c0
            .legs
            .iter()
            .map(|leg| Leg {
                ledger: if leg.ledger == "SYN GS1 Supplier B" {
                    "SYN Other Ledger"
                } else {
                    leg.ledger
                },
                ..leg.clone()
            })
            .collect(),
        ..c0.clone()
    };
    let incoming = bill("GS1/P/0001", "20251201");
    assert_eq!(
        judged(
            &answer_of(&company(), std::slice::from_ref(&elsewhere)),
            &supplier,
            &incoming
        ),
        Ok(Some(BookedCopy::Booked(holder("57", "20251202"))))
    );
    // The ledger read of December holds every other row, not this one.
    let others = december_ledger_rows()
        .into_iter()
        .skip(1)
        .filter(|row| row.reference != "GS1/P/0001")
        .collect::<Vec<_>>();
    let mut classes = december_classes(&others);
    classes.insert(guid(elsewhere.serial), true);
    assert_eq!(
        judged_by_ledger(&others, &supplier, &incoming, &classes),
        Ok(None)
    );
    // Were Tally to return it, the ledger read refuses it as not the supplier's ledger's.
    assert_eq!(
        judged_by_ledger(
            std::slice::from_ref(&elsewhere),
            &supplier,
            &incoming,
            &classes
        ),
        Err("supplier_bills_ledger_not_honoured")
    );
    // DERIVED: C0 with its bill keyed `GS1/P/1` (the same number without its zeros) and a
    // value other than the incoming bill's, so the bill date is the one second signal; no bill
    // allocation names it.
    let loose = BillRow {
        reference: "GS1/P/1",
        legs: c0
            .legs
            .iter()
            .map(|leg| Leg {
                bill: None,
                amount: if leg.ledger == "SYN GS1 Supplier B" {
                    "11900.00"
                } else {
                    leg.amount
                },
                ..leg.clone()
            })
            .collect(),
        ..c0.clone()
    };
    assert_eq!(
        judged(
            &answer_of(&company(), std::slice::from_ref(&loose)),
            &supplier,
            &incoming
        ),
        Ok(Some(BookedCopy::PossiblyBooked(holder("57", "20251202"))))
    );
    assert_eq!(
        judged_by_ledger(
            std::slice::from_ref(&loose),
            &supplier,
            &incoming,
            &december_classes(std::slice::from_ref(&loose))
        ),
        Ok(None)
    );
}

/// A supplier-ledger answer that is a failed answer, is cut short, holds a row dated outside the
/// month or a row whose GUID the number read does not hold is refused under its code, never read
/// as holding no copy.
#[test]
fn a_failed_truncated_or_unclassed_supplier_ledger_answer_is_refused_never_clean() {
    use crate::agent::agent_import::tests::supplier_bill_answers::ledger_answer_of;
    let rows = december_ledger_rows();
    let classes = december_classes(&rows);
    let supplier = supplier_b();
    let incoming = bill("GS1/P/0099", "20251201");
    let whole = ledger_answer_of(&company(), &rows);
    let by_ledger = |xml: &str, classes| {
        copy_in_supplier_ledger_month(xml, &company(), &december(), &supplier, &incoming, classes)
    };
    assert_eq!(by_ledger(&whole, &classes), Ok(None));
    let failed = "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>0</STATUS></HEADER><BODY><DATA><LINEERROR>Could not find Report</LINEERROR></DATA></BODY></ENVELOPE>";
    let truncated = &whole[..whole.len() / 2];
    for (case, xml) in [("failed", failed), ("truncated", truncated)] {
        let seen = by_ledger(xml, &classes);
        assert_eq!(seen, Err("agent_read_protocol_invalid"), "{case}");
    }
    let mut short = classes.clone();
    short.remove(&guid(rows[0].serial));
    assert_eq!(
        by_ledger(&whole, &short),
        Err("supplier_bills_ledger_row_not_in_month")
    );
    // DERIVED: K4 dated in January.
    let late = BillRow {
        date: "20260105",
        ..rows[4].clone()
    };
    assert_eq!(
        by_ledger(&ledger_answer_of(&company(), &[late]), &classes),
        Err("supplier_bills_window_not_honoured")
    );
}

/// A saved Purchase whose supplier-bill check read a month for the supplier's ledger only is
/// built with that month listed and the warning saying what that read can miss and that it is not
/// measured on a real Tally, and its verification result lists the same month. A Purchase checked
/// whole carries neither.
#[test]
fn a_purchase_read_by_its_suppliers_ledger_only_is_built_with_the_month_and_the_warning() {
    use crate::agent::agent_import::{
        supplier_ledger_months_of, with_supplier_ledger_months, ImportVoucher,
        PURCHASE_SUPPLIER_LEDGER_ONLY_WARNING,
    };
    let purchase = |months: serde_json::Value| -> ImportVoucher {
        serde_json::from_value(serde_json::json!({
            "bridge_txn_id":"purchase-test","date":"20260901","voucher_type":"Purchase",
            "reference":"SB/77","voucher_number":"P-1",
            "invoice":{"voucher_type_name":"Purchase Acc","place_of_supply":"Rajasthan",
                "round_off_ledger":"Round Off","supplier_bill_date":"20260828",
                "observed":{"voucher_type_guid":"g-type","party_gstin":"08ZZZZZ0000Z1ZQ",
                    "party_state":"Rajasthan","party_registration_type":"Regular",
                    "party_bill_wise":false,"company_state":"Rajasthan",
                    "supplier_ledger_months":months}},
            "entries":[
                {"ledger":"Supplier A","amount":"11200.00","side":"Cr"},
                {"ledger":"Purchase","amount":"10000.00","side":"Dr"},
                {"ledger":"Input CGST","amount":"600.00","side":"Dr"},
                {"ledger":"Input SGST","amount":"600.00","side":"Dr"}
            ]
        }))
        .unwrap()
    };
    let busy = vec![purchase(serde_json::json!(["20260601"]))];
    let mut warnings = serde_json::json!([]);
    assert_eq!(
        supplier_ledger_months_of(&busy, &mut warnings),
        vec![serde_json::json!("20260601")]
    );
    assert_eq!(
        warnings,
        serde_json::json!([PURCHASE_SUPPLIER_LEDGER_ONLY_WARNING])
    );
    for said in [
        "so a copy of this bill there may be missed",
        "under another ledger, tied to the supplier only by its GSTIN, is not found",
        "another ledger of the same supplier that carries no GSTIN",
        "an earlier one since renamed",
        "possibly booked, never as booked",
        "Whether that read returned every voucher of the ledger is not checked",
        "measured in one lab run, on one synthetic book",
    ] {
        assert!(
            PURCHASE_SUPPLIER_LEDGER_ONLY_WARNING.contains(said),
            "{said}"
        );
    }
    let mut proof = serde_json::json!({});
    with_supplier_ledger_months(&mut proof, &busy);
    assert_eq!(
        proof,
        serde_json::json!({"supplier_bill_ledger_only_months": ["20260601"]})
    );
    let whole = vec![purchase(serde_json::json!([]))];
    let mut warnings = serde_json::json!([]);
    assert!(supplier_ledger_months_of(&whole, &mut warnings).is_empty());
    assert_eq!(warnings, serde_json::json!([]));
    let mut proof = serde_json::json!({});
    with_supplier_ledger_months(&mut proof, &whole);
    assert_eq!(proof, serde_json::json!({}));
}
