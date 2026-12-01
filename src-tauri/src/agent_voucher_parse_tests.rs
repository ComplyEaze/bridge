//! Captured voucher boundary and accounting-state regressions.
use super::*;

const CAPTURED_VOUCHER_COMPANY_GUID: &str = "61c6de69-1748-461c-ad3f-162cb949df9f";
const CAPTURED_BILL_ALLOCATION_COMPANY_GUID: &str = "74d7e825-396a-4667-90b2-83f593f06a36";

fn captured_native_vouchers() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn captured_bill_allocation_vouchers() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/vouchers_agst_ref_reopen_live.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn captured_bill_allocations_preserve_raw_fields_and_empty_entries() {
    let captured = captured_bill_allocation_vouchers();
    let rows = parse_agent_rows(&captured, CAPTURED_BILL_ALLOCATION_COMPANY_GUID).unwrap();
    assert_eq!(
        rows[0]["amounts"][0]["bill_allocations"],
        json!([{
            "reference": {"kind": "named", "name": "SET-INV-001"},
            "bill_type": "New Ref",
            "amount": "-1137.50",
            "bill_date": "20250408",
            "credit_period": {"value": 30, "unit": "days"}
        }])
    );
    assert_eq!(rows[0]["amounts"][1]["bill_allocations"], json!([]));

    let padded_reference = captured.replacen(
        "<NAME>SET-INV-001</NAME>",
        "<NAME>  SET-INV-001  </NAME>",
        1,
    );
    let padded =
        parse_agent_rows(&padded_reference, CAPTURED_BILL_ALLOCATION_COMPANY_GUID).unwrap();
    assert_eq!(
        padded[0]["amounts"][0]["bill_allocations"][0]["reference"]["name"],
        "  SET-INV-001  "
    );
}

#[test]
fn on_account_bill_allocation_with_empty_name_is_explicitly_unnamed() {
    let captured = captured_bill_allocation_vouchers()
        .replacen("<NAME>SET-INV-001</NAME>", "<NAME></NAME>", 1)
        .replacen(
            "<BILLTYPE>New Ref</BILLTYPE>",
            "<BILLTYPE>On Account</BILLTYPE>",
            1,
        );
    let rows = parse_agent_rows(&captured, CAPTURED_BILL_ALLOCATION_COMPANY_GUID)
        .expect("an unnamed On Account allocation must not abort its voucher read");

    let allocation = &rows[0]["amounts"][0]["bill_allocations"][0];
    assert_eq!(allocation["reference"], json!({"kind": "on_account"}));
    assert!(
        allocation.get("name").is_none(),
        "On Account must not be represented by an empty or placeholder name"
    );
}

#[test]
fn reference_bearing_bill_allocation_with_empty_name_fails_closed() {
    let captured = captured_bill_allocation_vouchers().replacen(
        "<NAME>SET-INV-001</NAME>",
        "<NAME></NAME>",
        1,
    );
    assert_eq!(
        parse_agent_rows(&captured, CAPTURED_BILL_ALLOCATION_COMPANY_GUID),
        Err(VoucherReadCode::BillAllocationFieldMissing.into())
    );
}

const WILDCARD_ALLOCATION_COMPANY_GUID: &str = "ae1490be-52c5-4544-9ffc-4b7da85f9797";

fn captured_wildcard_allocation_vouchers() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-billallocations-wildcard.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn captured_entry_wildcard_vouchers() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-entry-wildcard-allocations.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn entry_wildcard_response_parses_with_its_twenty_seven_nested_lists() {
    // ALLLEDGERENTRIES.* returns 27 nested *.LIST types per entry, including
    // TAXBILLALLOCATIONS.LIST -- a DIFFERENT list that a loose scope match could
    // confuse with BILLALLOCATIONS.LIST. This is the shape the profile requests,
    // so the parser has to survive all of it and still report allocations exactly.
    let captured = captured_entry_wildcard_vouchers();
    let rows = parse_agent_rows(&captured, WILDCARD_ALLOCATION_COMPANY_GUID)
        .expect("the entry wildcard response must parse");

    let allocations: Vec<&serde_json::Value> = rows
        .iter()
        .flat_map(|row| row["amounts"].as_array().unwrap())
        .flat_map(|amount| amount["bill_allocations"].as_array().unwrap())
        .collect();
    assert!(
        allocations
            .iter()
            .any(|a| a["bill_type"] == "On Account"
                && a["reference"] == json!({"kind": "on_account"})),
        "On Account must arrive typed and explicitly unnamed"
    );
    assert!(
        allocations
            .iter()
            .any(|a| a["bill_type"] == "New Ref" && a["reference"]["kind"] == "named"),
        "a reference-bearing allocation must keep its name"
    );
}

#[test]
fn allocation_wildcard_response_parses_and_types_on_account() {
    // Captured live from TallyPrime 7.1 Silver with
    // ALLLEDGERENTRIES.BILLALLOCATIONS.* -- the shape this profile now requests.
    // Curating NAME/BILLTYPE/AMOUNT instead DROPS BILLTYPE on On Account
    // allocations, so they arrive as amount-only placeholders and are skipped,
    // losing real allocations silently. This fixture is the proof that the
    // wildcard restores the type, and that the extra sibling elements Tally
    // returns inside the allocation do not disturb the parse.
    let captured = captured_wildcard_allocation_vouchers();
    let rows = parse_agent_rows(&captured, WILDCARD_ALLOCATION_COMPANY_GUID)
        .expect("the allocation wildcard response must parse");

    let allocations: Vec<&serde_json::Value> = rows
        .iter()
        .flat_map(|row| row["amounts"].as_array().unwrap())
        .flat_map(|amount| amount["bill_allocations"].as_array().unwrap())
        .collect();

    assert!(
        allocations
            .iter()
            .any(|allocation| allocation["bill_type"] == "On Account"
                && allocation["reference"] == json!({"kind": "on_account"})),
        "On Account must arrive typed and explicitly unnamed, not as a placeholder"
    );
    assert!(
        allocations
            .iter()
            .any(|allocation| allocation["bill_type"] == "New Ref"
                && allocation["reference"]["kind"] == "named"),
        "a reference-bearing allocation must keep its name"
    );
}

#[test]
fn amount_only_bill_allocation_placeholder_is_ignored_not_refused() {
    // Tally emits an amount-only container for a ledger entry with no typed
    // allocation. It is not empty, so it reaches the field checks; requiring
    // BILLTYPE unconditionally aborted the ENTIRE vouchers read over a row that
    // carries no bill identity to record.
    let captured = captured_bill_allocation_vouchers();
    let start = captured.find("<BILLALLOCATIONS.LIST>").unwrap();
    let end = start
        + captured[start..].find("</BILLALLOCATIONS.LIST>").unwrap()
        + "</BILLALLOCATIONS.LIST>".len();
    let mut placeholder = captured.clone();
    placeholder.replace_range(
        start..end,
        "<BILLALLOCATIONS.LIST><AMOUNT>-1137.50</AMOUNT></BILLALLOCATIONS.LIST>",
    );

    let rows = parse_agent_rows(&placeholder, CAPTURED_BILL_ALLOCATION_COMPANY_GUID)
        .expect("an amount-only placeholder must not abort the voucher read");

    assert_eq!(
        rows[0]["amounts"][0]["bill_allocations"],
        json!([]),
        "the placeholder carries no allocation, so none is reported -- and it is \
         skipped rather than invented"
    );
    // The rest of the read must be intact: skipping the row has to fall through
    // to the scope bookkeeping, or every later element is mis-attributed.
    assert_eq!(
        rows.len(),
        parse_agent_rows(&captured, CAPTURED_BILL_ALLOCATION_COMPANY_GUID)
            .unwrap()
            .len()
    );
    assert_eq!(rows[0]["amounts"][1]["bill_allocations"], json!([]));
}

#[test]
fn on_account_carrying_a_name_is_refused_not_silently_unnamed() {
    // On Account cannot carry a bill identity. A NAME alongside it is a
    // contradiction, and dropping it loses a supplier reference that a malformed
    // response -- or a request-shape regression -- is trying to report. The typed
    // outstandings boundary refuses the same state; this one did not.
    let captured = captured_bill_allocation_vouchers().replacen(
        "<BILLTYPE>New Ref</BILLTYPE>",
        "<BILLTYPE>On Account</BILLTYPE>",
        1,
    );
    assert!(captured.contains("<NAME>SET-INV-001</NAME>"));
    assert_eq!(
        parse_agent_rows(&captured, CAPTURED_BILL_ALLOCATION_COMPANY_GUID),
        Err(VoucherReadCode::BillReferenceForbidden.into())
    );
}

#[test]
fn named_bill_allocation_without_a_type_still_fails_closed() {
    // The other half of the admission rule: a name without a type is partially
    // populated, not a placeholder. Guessing the type would invent an allocation
    // the book does not contain.
    let captured = captured_bill_allocation_vouchers();
    let start = captured.find("<BILLALLOCATIONS.LIST>").unwrap();
    let end = start
        + captured[start..].find("</BILLALLOCATIONS.LIST>").unwrap()
        + "</BILLALLOCATIONS.LIST>".len();
    let mut named_untyped = captured.clone();
    named_untyped.replace_range(
        start..end,
        "<BILLALLOCATIONS.LIST><NAME>SET-INV-001</NAME>\
         <AMOUNT>-1137.50</AMOUNT></BILLALLOCATIONS.LIST>",
    );
    assert_eq!(
        parse_agent_rows(&named_untyped, CAPTURED_BILL_ALLOCATION_COMPANY_GUID),
        Err(VoucherReadCode::BillAllocationFieldMissing.into())
    );
}

#[test]
fn incomplete_bill_allocations_are_refused_instead_of_becoming_empty() {
    let captured = captured_bill_allocation_vouchers();
    for field in ["NAME", "BILLTYPE", "AMOUNT"] {
        let start = captured.find("<BILLALLOCATIONS.LIST>").unwrap();
        let field_start = start + captured[start..].find(&format!("<{field}")).unwrap();
        let field_end = field_start
            + captured[field_start..]
                .find(&format!("</{field}>"))
                .unwrap()
            + field.len()
            + 3;
        for replacement in [String::new(), format!("<{field}></{field}>")] {
            let mut damaged = captured.clone();
            damaged.replace_range(field_start..field_end, &replacement);
            assert_eq!(
                parse_agent_rows(&damaged, CAPTURED_BILL_ALLOCATION_COMPANY_GUID),
                Err(VoucherReadCode::BillAllocationFieldMissing.into()),
                "{field}"
            );
        }
    }
}

#[test]
fn a_sign_the_polarity_flag_contradicts_is_reported_on_the_entry_not_refused() {
    // This read used to be refused. On a real book every disagreement was a
    // rounding ledger whose arithmetic was correct -- summing AMOUNT alone
    // reproduced Tally's own closing balance -- so refusing discarded the whole
    // window over entries that were right. The disagreement is recorded instead.
    let captured = captured_native_vouchers();
    for (original, replacement) in [("-101.01", "101.01"), ("101.01", "-101.01")] {
        let damaged = captured.replacen(
            &format!("<AMOUNT TYPE=\"Amount\">{original}</AMOUNT>"),
            &format!("<AMOUNT TYPE=\"Amount\">{replacement}</AMOUNT>"),
            1,
        );
        assert_ne!(damaged, captured);
        for accounting_state in [false, true] {
            let rows = parse_agent_rows_with_accounting_state(
                &damaged,
                accounting_state,
                CAPTURED_VOUCHER_COMPANY_GUID,
            )
            .expect("a contradicted sign must not refuse the read");
            let flagged = rows
                .iter()
                .flat_map(|row| row["amounts"].as_array().cloned().unwrap_or_default())
                .filter(|entry| entry["polarity_disagrees_with_amount"] == json!(true))
                .count();
            assert_eq!(flagged, 1, "the disagreement must be visible on the entry");
        }
    }

    // An entry whose observations agree carries no marker at all.
    let rows = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows
        .iter()
        .flat_map(|row| row["amounts"].as_array().cloned().unwrap_or_default())
        .all(|entry| entry.get("polarity_disagrees_with_amount").is_none()));

    // Zero has no sign to contradict, so either flag agrees with it.
    for zero in ["0", "0.00", "-0.000"] {
        for polarity in [false, true] {
            assert!(tally_entry_polarity_agrees(
                &bridge_tally_core::ExactDecimal::parse(zero.to_string()).unwrap(),
                polarity
            ));
        }
    }
}

#[test]
fn an_empty_ledger_entry_list_is_an_empty_list_not_a_malformed_entry() {
    // A Stock Journal moves inventory and has no accounting effect, so Tally
    // returns ALLLEDGERENTRIES.LIST with no children. Refusing it lost the whole
    // window. A partially populated entry must still be refused: that is what a
    // truncated response or a request-shape regression looks like.
    let captured = captured_native_vouchers();
    let entry_start = captured.find("<ALLLEDGERENTRIES.LIST>").unwrap();
    let entry_end =
        captured.find("</ALLLEDGERENTRIES.LIST>").unwrap() + "</ALLLEDGERENTRIES.LIST>".len();
    let before = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    let entries_before: usize = before
        .iter()
        .map(|row| row["amounts"].as_array().map_or(0, Vec::len))
        .sum();

    let mut emptied = captured.clone();
    emptied.replace_range(
        entry_start..entry_end,
        "<ALLLEDGERENTRIES.LIST></ALLLEDGERENTRIES.LIST>",
    );
    let after = parse_agent_rows(&emptied, CAPTURED_VOUCHER_COMPANY_GUID)
        .expect("an empty entry list must not refuse the read");
    let entries_after: usize = after
        .iter()
        .map(|row| row["amounts"].as_array().map_or(0, Vec::len))
        .sum();
    assert_eq!(
        entries_after,
        entries_before - 1,
        "the empty list contributes no entry, and no other entry is lost"
    );
    assert_eq!(
        after.len(),
        before.len(),
        "the voucher itself is still returned"
    );

    // Whitespace-only is still empty; a single populated field is not.
    let mut spaced = captured.clone();
    spaced.replace_range(
        entry_start..entry_end,
        "<ALLLEDGERENTRIES.LIST>\r\n     </ALLLEDGERENTRIES.LIST>",
    );
    assert!(parse_agent_rows(&spaced, CAPTURED_VOUCHER_COMPANY_GUID).is_ok());

    let mut partial = captured.clone();
    partial.replace_range(
        entry_start..entry_end,
        "<ALLLEDGERENTRIES.LIST><LEDGERNAME>Partial</LEDGERNAME></ALLLEDGERENTRIES.LIST>",
    );
    assert_eq!(
        parse_agent_rows(&partial, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into()),
        "a partially populated entry must stay refused"
    );
}

#[test]
fn numeric_voucher_ids_distinguish_absence_from_invalid_observations() {
    let captured = captured_native_vouchers();
    for (field, code) in [
        (
            "ALTERID",
            FailureCode::from(VoucherReadCode::AlterIdInvalid),
        ),
        (
            "MASTERID",
            FailureCode::from(VoucherReadCode::MasterIdInvalid),
        ),
    ] {
        let original = format!("<{field} TYPE=\"Number\"> 1</{field}>");
        assert!(captured.contains(&original));
        for invalid in ["Maybe", "-1", "+1", "1.1", "18446744073709551616", " "] {
            let damaged = captured.replacen(&original, &format!("<{field}>{invalid}</{field}>"), 1);
            assert_eq!(
                parse_agent_rows(&damaged, CAPTURED_VOUCHER_COMPANY_GUID),
                Err(code)
            );
        }
        for replacement in [format!("<{field}/>"), format!("<{field}></{field}>")] {
            let damaged = captured.replacen(&original, &replacement, 1);
            assert_eq!(
                parse_agent_rows(&damaged, CAPTURED_VOUCHER_COMPANY_GUID),
                Err(code)
            );
        }
        let absent = captured.replacen(&original, "", 1);
        let rows = parse_agent_rows(&absent, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
        let output = if field == "ALTERID" {
            "alter_id"
        } else {
            "master_id"
        };
        assert!(rows[0][output].is_null());
    }
    let rows = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["alter_id"], 1);
    // The capture carries Tally's padded `<MASTERID TYPE="Number"> 1</MASTERID>`;
    // the row carries the plain number text (#989).
    assert!(captured.contains("> 1</MASTERID>"));
    assert_eq!(rows[0]["master_id"], "1");
    let invalid = VoucherReadCode::MasterIdInvalid.into();
    assert_eq!(parse_optional_tally_u64(None, invalid), Ok(None));
    assert_eq!(
        parse_optional_tally_u64(Some(" 0001 "), invalid),
        Ok(Some(1))
    );
    assert_eq!(
        parse_optional_tally_u64(Some(u64::MAX.to_string().as_str()), invalid),
        Ok(Some(u64::MAX))
    );
}

#[test]
fn ordinary_vouchers_preserve_captured_nonposting_state_and_reject_unknown_flags() {
    let optional_capture = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/unit_a_optional_voucher_live.xml"
    );
    let ordinary =
        parse_agent_rows(optional_capture, "bb8ad19e-6aef-4239-a917-87fec0c6215e").unwrap();
    let mut accounting =
        parse_agent_changed_rows(optional_capture, "bb8ad19e-6aef-4239-a917-87fec0c6215e").unwrap();
    for row in &mut accounting {
        row.as_object_mut().unwrap().remove("remote_id");
    }
    assert_eq!(ordinary, accounting);
    assert!(ordinary.iter().any(|row| row["optional"] == true));
    assert!(ordinary
        .iter()
        .all(|row| row["cancelled"].is_boolean() && row["optional"].is_boolean()));

    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let captured = String::from_utf16(&words).unwrap();
    for field in ["ISCANCELLED", "ISOPTIONAL"] {
        let original = format!("<{field} TYPE=\"Logical\">No</{field}>");
        for replacement in [
            String::new(),
            format!("<{field}/>"),
            format!("<{field}>Maybe</{field}>"),
        ] {
            let damaged = captured.replacen(&original, &replacement, 1);
            assert_ne!(damaged, captured);
            assert_eq!(
                parse_agent_rows(&damaged, CAPTURED_VOUCHER_COMPANY_GUID),
                Err(VoucherReadCode::AccountingStateNotObserved.into())
            );
        }
        // Simulate a flag transition in captured bytes; neither path may
        // drop the row or conceal its non-posting state.
        let changed = captured.replacen(&original, &format!("<{field}>Yes</{field}>"), 1);
        let ordinary = parse_agent_rows(&changed, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
        let mut accounting =
            parse_agent_changed_rows(&changed, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
        for row in &mut accounting {
            row.as_object_mut().unwrap().remove("remote_id");
        }
        assert_eq!(ordinary, accounting);
        assert_eq!(ordinary.len(), 3);
        let flag = if field == "ISCANCELLED" {
            "cancelled"
        } else {
            "optional"
        };
        assert_eq!(ordinary[0][flag], true);
    }
}

#[test]
fn invalid_calendar_dates_in_captured_vouchers_are_refused_before_filtering() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let captured = String::from_utf16(&words).unwrap();
    for invalid in ["2026080A", "20260230", "20261301"] {
        let damaged = captured.replacen("20260801", invalid, 1);
        assert_ne!(damaged, captured);
        for accounting_state in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &damaged,
                    accounting_state,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(VoucherReadCode::DateInvalid.into())
            );
        }
    }
}

#[test]
fn malformed_polarity_in_captured_voucher_is_refused_at_the_parse_boundary() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let captured = String::from_utf16(&words).unwrap();
    let rows = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["amounts"][0]["is_deemed_positive"], "Yes");
    assert_eq!(rows[0]["amounts"][1]["is_deemed_positive"], "No");
    // Tally logical values may carry surrounding presentation whitespace. The
    // parser admits that observed representation, then emits its canonical
    // protocol value so desktop debit/credit labeling never compares raw text.
    for (raw, padded, entry_index, canonical) in
        [("Yes", " Yes ", 0, "Yes"), ("No", " No ", 1, "No")]
    {
        let whitespace = captured.replacen(
            &format!("\n      <ISDEEMEDPOSITIVE TYPE=\"Logical\">{raw}</ISDEEMEDPOSITIVE>"),
            &format!("\n      <ISDEEMEDPOSITIVE TYPE=\"Logical\">{padded}</ISDEEMEDPOSITIVE>"),
            1,
        );
        assert_ne!(whitespace, captured, "captured {raw} mutation must apply");
        for accounting_state in [false, true] {
            let rows = parse_agent_rows_with_accounting_state(
                &whitespace,
                accounting_state,
                CAPTURED_VOUCHER_COMPANY_GUID,
            )
            .expect("whitespace around an observed logical value remains admissible");
            assert_eq!(
                rows[0]["amounts"][entry_index]["is_deemed_positive"],
                canonical
            );
        }
    }
    for invalid in ["Maybe", "true", "1"] {
        // Mutate only the captured ledger-entry polarity for negative testing.
        let damaged = captured.replacen(
            "\n      <ISDEEMEDPOSITIVE TYPE=\"Logical\">Yes</ISDEEMEDPOSITIVE>",
            &format!("\n      <ISDEEMEDPOSITIVE TYPE=\"Logical\">{invalid}</ISDEEMEDPOSITIVE>"),
            1,
        );
        assert_ne!(damaged, captured);
        for accounting_state in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &damaged,
                    accounting_state,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(VoucherReadCode::AccountingStateNotObserved.into())
            );
        }
    }
}

#[test]
fn malformed_amount_in_captured_voucher_is_refused_at_the_parse_boundary() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-three-vouchers.utf16le.xml"
    );
    let words = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let captured = String::from_utf16(&words).unwrap();
    let rows = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["amounts"][0]["amount"], "-101.01");
    for invalid in ["not-observed", "NaN", "101.01 INR", "1.2.3"] {
        // Negative fault injection into a captured response, not a new
        // fixture or evidence of a live Tally response shape.
        let damaged = captured.replacen(
            "<AMOUNT TYPE=\"Amount\">-101.01</AMOUNT>",
            &format!("<AMOUNT TYPE=\"Amount\">{invalid}</AMOUNT>"),
            1,
        );
        assert_ne!(damaged, captured);
        for accounting_state in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &damaged,
                    accounting_state,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(ReadCode::VoucherAmountInvalid.into()),
                "{invalid} must not be released as complete accounting evidence"
            );
        }
    }
}

#[test]
fn repeated_scalar_elements_cannot_be_concatenated_into_valid_observations() {
    let captured = captured_native_vouchers();
    for (field, entry) in [
        ("DATE", false),
        ("VOUCHERTYPENAME", false),
        ("VOUCHERNUMBER", false),
        ("PARTYLEDGERNAME", false),
        ("NARRATION", false),
        ("GUID", false),
        ("ALTERID", false),
        ("MASTERID", false),
        ("ISCANCELLED", false),
        ("ISOPTIONAL", false),
        ("LEDGERNAME", true),
        ("AMOUNT", true),
        ("ISDEEMEDPOSITIVE", true),
    ] {
        let offset = if entry {
            captured.find("<ALLLEDGERENTRIES.LIST>").unwrap()
        } else {
            captured.find("<VOUCHER ").unwrap()
        };
        let start = offset
            + [format!("<{field} "), format!("<{field}>")]
                .iter()
                .filter_map(|tag| captured[offset..].find(tag))
                .min()
                .unwrap();
        let end = start + captured[start..].find(&format!("</{field}>")).unwrap() + field.len() + 3;
        let original = &captured[start..end];
        for replacement in [
            format!("{original}{original}"),
            format!("<{field}/>{original}"),
        ] {
            let mut damaged = captured.clone();
            damaged.replace_range(start..end, &replacement);
            for accounting_state in [false, true] {
                assert_eq!(
                    parse_agent_rows_with_accounting_state(
                        &damaged,
                        accounting_state,
                        CAPTURED_VOUCHER_COMPANY_GUID
                    ),
                    Err(ReadCode::ReadProtocolInvalid.into()),
                    "{field}"
                );
            }
        }
    }
    // Multiple events inside one element are still a single observation.
    let fragmented = captured.replacen(
        "<AMOUNT TYPE=\"Amount\">-101.01</AMOUNT>",
        "<AMOUNT TYPE=\"Amount\">-101&#46;01</AMOUNT>",
        1,
    );
    assert_ne!(fragmented, captured);
    assert_eq!(
        parse_agent_rows(&fragmented, CAPTURED_VOUCHER_COMPANY_GUID),
        parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID)
    );
}

#[test]
fn multiple_native_collections_are_refused_instead_of_merged() {
    let captured = captured_native_vouchers();
    let start = captured.find("<COLLECTION").unwrap();
    let end = captured.find("</COLLECTION>").unwrap() + "</COLLECTION>".len();
    let repeated = format!(
        "{}{}{}",
        &captured[..end],
        &captured[start..end],
        &captured[end..]
    );
    for accounting_state in [false, true] {
        assert_eq!(
            parse_agent_rows_with_accounting_state(
                &repeated,
                accounting_state,
                CAPTURED_VOUCHER_COMPANY_GUID
            ),
            Err(ReadCode::ReadProtocolInvalid.into())
        );
    }
}

#[test]
fn scalar_content_preserves_cdata_and_rejects_nested_markup() {
    let captured = captured_native_vouchers();
    let original = "<AMOUNT TYPE=\"Amount\">-101.01</AMOUNT>";
    for value in ["-101<![CDATA[.]]>01", "<![CDATA[-101.01]]>"] {
        let fragmented = captured.replacen(original, &format!("<AMOUNT>{value}</AMOUNT>"), 1);
        assert_eq!(
            parse_agent_rows(&fragmented, CAPTURED_VOUCHER_COMPANY_GUID),
            parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID)
        );
    }
    let malformed = captured.replacen(original, "<AMOUNT>-101<![CDATA[.99]]>.01</AMOUNT>", 1);
    assert_eq!(
        parse_agent_rows(&malformed, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(ReadCode::VoucherAmountInvalid.into())
    );
    for value in ["-101<NESTED>99</NESTED>.01", "-101<NESTED/>.01"] {
        let nested = captured.replacen(original, &format!("<AMOUNT>{value}</AMOUNT>"), 1);
        assert_eq!(
            parse_agent_rows(&nested, CAPTURED_VOUCHER_COMPANY_GUID),
            Err(ReadCode::ReadProtocolInvalid.into())
        );
    }
}

#[test]
fn captured_remote_id_is_validated_once_and_exposed_only_to_changed_rows() {
    let captured = captured_native_vouchers();
    let ordinary = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    let changed = parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(ordinary.iter().all(|row| row.get("remote_id").is_none()));
    assert!(changed.iter().all(|row| row["remote_id"]
        .as_str()
        .is_some_and(|value| !value.is_empty())));
    for replacement in [
        "REMOTEID=\"duplicate\" REMOTEID=\"",
        "remoteid=\"duplicate\" REMOTEID=\"",
        "REMOTEID=\"&invalid;\" OTHER=\"",
    ] {
        let invalid = captured.replacen("REMOTEID=\"", replacement, 1);
        assert_ne!(invalid, captured);
        for require_identity in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &invalid,
                    require_identity,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(ReadCode::ReadProtocolInvalid.into())
            );
        }
    }
}

#[test]
fn repeated_captured_voucher_identities_are_refused_before_selection_or_movement() {
    let captured = captured_native_vouchers();
    let original = parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    let first_start = captured.find("<VOUCHER ").unwrap();
    let first_end =
        first_start + captured[first_start..].find("</VOUCHER>").unwrap() + "</VOUCHER>".len();
    let first = &captured[first_start..first_end];
    let guid = original[0]["guid"].as_str().unwrap();
    // The first voucher's master ID as the capture spells it, padded. The row's
    // `master_id` is the trimmed "1" (#989), which would match nothing here.
    let master = "> 1</MASTERID>";
    assert_eq!(original[0]["master_id"], "1");
    assert!(first.contains(master), "{first}");
    for duplicate in [
        first.to_string(),
        first
            .replace(guid, &guid.to_ascii_uppercase())
            .replace(master, ">999</MASTERID>"),
        first
            .replace(guid, &format!("{CAPTURED_VOUCHER_COMPANY_GUID}-distinct"))
            .replace(master, ">0001</MASTERID>"),
    ] {
        let repeated = captured.replacen("</COLLECTION>", &format!("{duplicate}</COLLECTION>"), 1);
        for require_identity in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &repeated,
                    require_identity,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(VoucherReadCode::SourceIdentityInvalid.into())
            );
        }
    }
    // Distinct accounting contents are not an identity; preserve distinct rows.
    assert_eq!(
        parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID)
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn unexpected_direct_collection_rows_are_not_empty_voucher_reads() {
    let captured = captured_native_vouchers();
    for row_type in ["LEDGER", "GROUP", "UNEXPECTED"] {
        let mismatched = captured
            .replace("<VOUCHER ", &format!("<{row_type} "))
            .replace("</VOUCHER>", &format!("</{row_type}>"));
        assert_ne!(mismatched, captured);
        for require_identity in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &mismatched,
                    require_identity,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(ReadCode::ReadProtocolInvalid.into())
            );
        }
    }
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/native-empty-collection.utf16le.xml"
    );
    let empty = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(parse_agent_rows(&empty, CAPTURED_VOUCHER_COMPANY_GUID)
        .unwrap()
        .is_empty());
    for row in [
        "<LEDGER/>",
        "<GROUP/>",
        "<UNEXPECTED/>",
        "<LEDGER></LEDGER>",
    ] {
        let mismatched = empty.replace("</COLLECTION>", &format!("{row}</COLLECTION>"));
        assert_ne!(mismatched, empty);
        for require_identity in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &mismatched,
                    require_identity,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(ReadCode::ReadProtocolInvalid.into())
            );
        }
    }
}

#[test]
fn captured_voucher_guids_must_bind_every_row_to_the_selected_company() {
    let captured = captured_native_vouchers();
    let rows = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(
        parse_agent_rows(
            &captured,
            &CAPTURED_VOUCHER_COMPANY_GUID.to_ascii_uppercase()
        )
        .unwrap(),
        rows
    );
    let guid = rows[0]["guid"].as_str().unwrap();
    let field = format!("<GUID>{guid}</GUID>");
    assert!(captured.contains(&field));
    for replacement in [
        String::new(),
        "<GUID/>".to_string(),
        format!("<GUID>{CAPTURED_VOUCHER_COMPANY_GUID}</GUID>"),
        format!("<GUID>{CAPTURED_VOUCHER_COMPANY_GUID}-</GUID>"),
        format!("<GUID>{CAPTURED_VOUCHER_COMPANY_GUID}suffix</GUID>"),
        "<GUID>71c6de69-1748-461c-ad3f-162cb949df9f-00000001</GUID>".to_string(),
    ] {
        let damaged = captured.replacen(&field, &replacement, 1);
        for changed in [false, true] {
            assert_eq!(
                parse_agent_rows_with_accounting_state(
                    &damaged,
                    changed,
                    CAPTURED_VOUCHER_COMPANY_GUID
                ),
                Err(VoucherReadCode::CompanyIdentityInvalid.into())
            );
        }
        assert_eq!(
            parse_movement_vouchers(
                &damaged,
                "20260801",
                "20260801",
                CAPTURED_VOUCHER_COMPANY_GUID
            )
            .err()
            .map(|failure| failure.code)
            .as_deref(),
            Some("voucher_company_identity_invalid")
        );
    }
}

/// The captured three-voucher response with the first voucher's EFFECTIVEDATE
/// element replaced by `element`.
fn with_effective_date(element: &str) -> String {
    captured_native_vouchers().replacen(
        "<EFFECTIVEDATE TYPE=\"Date\">20260801</EFFECTIVEDATE>",
        element,
        1,
    )
}

#[test]
fn effective_date_is_read_for_import_verification_only() {
    // The capture returns EFFECTIVEDATE on its first two vouchers and not on the third.
    let captured = captured_native_vouchers();
    let rows = parse_import_verification_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["effective_date"], "20260801");
    assert_eq!(rows[1]["effective_date"], "20260801");
    // not returned for a voucher is not invented for it
    assert!(rows[2].get("effective_date").is_none());
    // the public voucher tools do not surface it
    for public in [
        parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
        parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
    ] {
        assert!(public.iter().all(|row| row.get("effective_date").is_none()));
    }

    // an empty element is not observed, like an absent one
    let empty = with_effective_date("<EFFECTIVEDATE TYPE=\"Date\"></EFFECTIVEDATE>");
    let rows = parse_import_verification_rows(&empty, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("effective_date").is_none());

    // surrounding whitespace is not part of the date
    let padded = with_effective_date("<EFFECTIVEDATE TYPE=\"Date\"> 20260802\n</EFFECTIVEDATE>");
    let rows = parse_import_verification_rows(&padded, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["effective_date"], "20260802");

    let invalid = with_effective_date("<EFFECTIVEDATE TYPE=\"Date\">20261345</EFFECTIVEDATE>");
    assert_eq!(
        parse_import_verification_rows(&invalid, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(VoucherReadCode::EffectiveDateInvalid.into())
    );
    // two effective dates on one voucher cannot be compared with one written value
    let repeated = with_effective_date(
        "<EFFECTIVEDATE TYPE=\"Date\">20260801</EFFECTIVEDATE><EFFECTIVEDATE TYPE=\"Date\">20260802</EFFECTIVEDATE>",
    );
    assert_eq!(
        parse_import_verification_rows(&repeated, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
}

/// The captured three-voucher response with the first voucher's ISCANCELLED
/// element immediately followed by one injected `element`. This is fault
/// injection into a captured response, used both for a field the capture
/// never carried at all (ISPOSTDATED; see the absent case below) and for a
/// value not observed live (a populated PARTYGSTIN; protocol reference
/// §8.2c only ever observed that tag empty) — not a new fixture or evidence
/// of a live Tally response shape either way.
fn with_injected_voucher_element(element: &str) -> String {
    captured_native_vouchers().replacen(
        "<ISCANCELLED TYPE=\"Logical\">No</ISCANCELLED>",
        &format!("<ISCANCELLED TYPE=\"Logical\">No</ISCANCELLED>{element}"),
        1,
    )
}

#[test]
fn post_dated_is_optional_unlike_cancelled_and_optional() {
    // The unmodified capture never asserts ISPOSTDATED on any of its three
    // vouchers — this is real captured Tally output, not a synthetic gap.
    // Unlike a missing ISCANCELLED/ISOPTIONAL (which required_tally_bool
    // refuses the whole read over), an absent ISPOSTDATED must not fail the
    // read and must not be invented as `false`: the key is omitted so a
    // caller can tell "Tally did not say" from "Tally said no".
    let captured = captured_native_vouchers();
    for rows in [
        parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
        parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
        parse_import_verification_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
    ] {
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter().all(|row| row.get("post_dated").is_none()),
            "an absent ISPOSTDATED must not be invented as false or true"
        );
        // cancelled/optional are unaffected and still always booleans.
        assert!(rows
            .iter()
            .all(|row| row["cancelled"].is_boolean() && row["optional"].is_boolean()));
    }

    // ISPOSTDATED=Yes on voucher 1 only.
    let yes = with_injected_voucher_element("<ISPOSTDATED TYPE=\"Logical\">Yes</ISPOSTDATED>");
    let rows = parse_agent_rows(&yes, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["post_dated"], true);
    assert!(rows[1].get("post_dated").is_none());
    assert!(rows[2].get("post_dated").is_none());

    // ISPOSTDATED=No is observed and distinct from absent.
    let no = with_injected_voucher_element("<ISPOSTDATED TYPE=\"Logical\">No</ISPOSTDATED>");
    let rows = parse_agent_rows(&no, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["post_dated"], false);

    // An empty element is not observed, exactly like an absent one.
    let empty = with_injected_voucher_element("<ISPOSTDATED TYPE=\"Logical\"></ISPOSTDATED>");
    let rows = parse_agent_rows(&empty, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("post_dated").is_none());

    // A present but unrecognised value refuses the read rather than guessing.
    let invalid =
        with_injected_voucher_element("<ISPOSTDATED TYPE=\"Logical\">Maybe</ISPOSTDATED>");
    assert_eq!(
        parse_agent_rows(&invalid, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(VoucherReadCode::PostDatedInvalid.into())
    );

    // Two ISPOSTDATED elements on one voucher cannot be reconciled into one
    // written value; the wire admission layer refuses the duplicate scalar.
    let repeated = with_injected_voucher_element(
        "<ISPOSTDATED TYPE=\"Logical\">Yes</ISPOSTDATED><ISPOSTDATED TYPE=\"Logical\">No</ISPOSTDATED>",
    );
    assert_eq!(
        parse_agent_rows(&repeated, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
}

/// `reference`, `is_invoice` and `party_gstin` (protocol reference §8.2c),
/// checked against the same captured three-voucher fixture the ISPOSTDATED
/// test above uses. The unmodified capture never asserts REFERENCE or
/// PARTYGSTIN on any of its three vouchers -- real captured Tally output,
/// not a synthetic gap. It already carries `<ISINVOICE>No</ISINVOICE>` on
/// all three, immediately after each voucher's ISCANCELLED element, from
/// whatever broader FETCH originally captured it: this was inert dead data
/// until ISINVOICE was allow-listed, and its baseline below is real
/// evidence too, not injection.
#[test]
fn reference_is_invoice_and_party_gstin_are_optional_and_non_conflated() {
    let captured = captured_native_vouchers();
    for rows in [
        parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
        parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
        parse_import_verification_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
    ] {
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .all(|row| row.get("reference").is_none() && row.get("party_gstin").is_none()),
            "reference/party_gstin must not be invented when Tally did not report them"
        );
        // ISINVOICE is genuinely present as "No" on all three real captured
        // vouchers already -- not absent, and not injected.
        assert!(
            rows.iter().all(|row| row["is_invoice"] == false),
            "the captured fixture already asserts ISINVOICE=No on every voucher"
        );
    }

    // REFERENCE populated on voucher 1 only -- protocol reference §8.2c
    // observed exactly this literal value live on 9 of 67 captured vouchers.
    let referenced =
        with_injected_voucher_element("<REFERENCE TYPE=\"String\">SHAPELAB-MANUAL-1</REFERENCE>");
    let rows = parse_agent_rows(&referenced, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["reference"], "SHAPELAB-MANUAL-1");
    assert!(rows[1].get("reference").is_none());
    assert!(rows[2].get("reference").is_none());

    // An empty REFERENCE is not observed, exactly like an absent one -- this
    // is the shape §8.2c actually observed on 58 of 67 vouchers, not a guess.
    let empty_reference = with_injected_voucher_element("<REFERENCE TYPE=\"String\"></REFERENCE>");
    let rows = parse_agent_rows(&empty_reference, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("reference").is_none());

    // ISINVOICE already exists once per voucher in this fixture, so these
    // cases mutate the real captured element in place (voucher 1 only, via
    // the first-occurrence replacement) instead of appending a second one,
    // which would just be a duplicate-scalar rejection instead of a value.
    const CAPTURED_INVOICE_NO: &str = "<ISINVOICE>No</ISINVOICE>";

    // ISINVOICE=Yes on voucher 1 only. §8.2c observed both values live (16
    // Yes, 51 No of 67), so this is a real observed shape, not a guess --
    // just not one this particular committed fixture happens to carry.
    let invoice_yes = captured.replacen(CAPTURED_INVOICE_NO, "<ISINVOICE>Yes</ISINVOICE>", 1);
    let rows = parse_agent_rows(&invoice_yes, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["is_invoice"], true);
    assert_eq!(rows[1]["is_invoice"], false);
    assert_eq!(rows[2]["is_invoice"], false);

    // An empty ISINVOICE is not observed, exactly like an absent one. Never
    // observed live (§8.2c's capture asserted Yes/No on every voucher), so
    // this defends the optional-field contract rather than reproducing a
    // seen shape.
    let invoice_empty = captured.replacen(CAPTURED_INVOICE_NO, "<ISINVOICE></ISINVOICE>", 1);
    let rows = parse_agent_rows(&invoice_empty, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("is_invoice").is_none());

    // Removing the element outright is the same "not observed" case as
    // empty; ISPOSTDATED's absence handling is exercised via a tag that
    // never appears at all, so this proves ISINVOICE's absence path
    // independently rather than only its empty-element path.
    let invoice_absent = captured.replacen(CAPTURED_INVOICE_NO, "", 1);
    let rows = parse_agent_rows(&invoice_absent, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("is_invoice").is_none());
    assert_eq!(rows[1]["is_invoice"], false);

    // A present but unrecognised ISINVOICE value refuses the read rather
    // than guessing, exactly like a malformed ISPOSTDATED.
    let invoice_invalid = captured.replacen(CAPTURED_INVOICE_NO, "<ISINVOICE>Maybe</ISINVOICE>", 1);
    assert_eq!(
        parse_agent_rows(&invoice_invalid, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(VoucherReadCode::IsInvoiceInvalid.into())
    );

    // Two ISINVOICE elements on one voucher cannot be reconciled into one
    // written value; the wire admission layer refuses the duplicate scalar.
    let invoice_repeated = captured.replacen(
        CAPTURED_INVOICE_NO,
        "<ISINVOICE>Yes</ISINVOICE><ISINVOICE>No</ISINVOICE>",
        1,
    );
    assert_eq!(
        parse_agent_rows(&invoice_repeated, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );

    // A populated PARTYGSTIN was never observed live -- §8.2c's capture found
    // the tag present but empty on all 67 vouchers, so this value is
    // synthetic, proving only that the parser round-trips a non-empty string
    // when Tally does report one; it is not evidence Tally has been observed
    // to populate it.
    let gstin =
        with_injected_voucher_element("<PARTYGSTIN TYPE=\"String\">27AAAAA0000A1Z5</PARTYGSTIN>");
    let rows = parse_agent_rows(&gstin, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["party_gstin"], "27AAAAA0000A1Z5");
    assert!(rows[1].get("party_gstin").is_none());
    assert!(rows[2].get("party_gstin").is_none());

    // An empty PARTYGSTIN is not observed, exactly like an absent one -- this
    // is the shape §8.2c actually observed live on every one of 67 vouchers.
    let empty_gstin = with_injected_voucher_element("<PARTYGSTIN TYPE=\"String\"></PARTYGSTIN>");
    let rows = parse_agent_rows(&empty_gstin, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("party_gstin").is_none());
}

/// `reference_date` (#1257), checked on injected shapes: the captured three-voucher fixture was taken before
/// the request named REFERENCEDATE, so these elements are derived. The shapes Tally sent under this request
/// (`TYPE="Date"`, empty or `YYYYMMDD`) are tested on captured rows in
/// `the_captured_rows_give_a_reference_date_only_where_tally_sent_one`; the forms injected here that no capture
/// shows (no `TYPE` attribute, a self-closing element, a padded value) are accepted by the parse but not
/// observed. The test also pins the refusal of a value that is not a date.
#[test]
fn reference_date_is_optional_a_date_when_present_and_refused_otherwise() {
    let captured = captured_native_vouchers();
    for rows in [
        parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
        parse_agent_changed_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap(),
    ] {
        assert!(
            rows.iter().all(|row| row.get("reference_date").is_none()),
            "reference_date must not be invented when Tally did not report it"
        );
    }
    // Populated on voucher 1 only, with and without the `TYPE="Date"` attribute.
    for element in [
        "<REFERENCEDATE>20260415</REFERENCEDATE>",
        "<REFERENCEDATE TYPE=\"Date\">20260415</REFERENCEDATE>",
    ] {
        let populated = with_injected_voucher_element(element);
        let rows = parse_agent_rows(&populated, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
        assert_eq!(rows[0]["reference_date"], "20260415", "{element}");
        assert!(rows[1].get("reference_date").is_none(), "{element}");
        assert!(rows[2].get("reference_date").is_none(), "{element}");
    }
    // An empty element, closed or self-closing, is not observed, exactly like an absent one.
    for element in [
        "<REFERENCEDATE TYPE=\"Date\"></REFERENCEDATE>",
        "<REFERENCEDATE/>",
    ] {
        let empty = with_injected_voucher_element(element);
        let rows = parse_agent_rows(&empty, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
        assert!(rows[0].get("reference_date").is_none(), "{element}");
    }
    // A padded value is read as the date it holds, and returned trimmed.
    let padded = with_injected_voucher_element("<REFERENCEDATE>  20260415 </REFERENCEDATE>");
    let rows = parse_agent_rows(&padded, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows[0]["reference_date"], "20260415");
    // A value that is not a date refuses the read rather than passing as unobserved.
    for bad in ["15-Apr-2026", "20261340", "20260230", "2026"] {
        let malformed =
            with_injected_voucher_element(&format!("<REFERENCEDATE>{bad}</REFERENCEDATE>"));
        assert_eq!(
            parse_agent_rows(&malformed, CAPTURED_VOUCHER_COMPANY_GUID),
            Err(VoucherReadCode::ReferenceDateInvalid.into()),
            "{bad}"
        );
    }
    // The change feed reads the same rows: a value that is not a date refuses it, as it refuses the window read.
    let malformed = with_injected_voucher_element("<REFERENCEDATE>15-Apr-2026</REFERENCEDATE>");
    assert_eq!(
        parse_agent_changed_rows(&malformed, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(VoucherReadCode::ReferenceDateInvalid.into())
    );
    // A repeated element is the scalar rule's refusal, as for every other scalar.
    let twice = with_injected_voucher_element(
        "<REFERENCEDATE>20260415</REFERENCEDATE><REFERENCEDATE>20260416</REFERENCEDATE>",
    );
    assert_eq!(
        parse_agent_rows(&twice, CAPTURED_VOUCHER_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
}

#[test]
fn a_captured_forbidden_reference_in_voucher_text_reads_as_the_marker() {
    // No captured voucher carries `&#4;` in a field this reader keeps; it
    // appears on GST fields the reader skips. The captured atom is moved into
    // the first captured NARRATION, and the rest of the capture must read
    // exactly as it did.
    let captured = captured_entry_wildcard_vouchers();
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
    let before = parse_agent_rows(&captured, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
    let mut after = parse_agent_rows(&derived, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
    let changed = after
        .iter()
        .position(|row| {
            row["narration"] != json!(narration)
                && row["narration"]
                    .as_str()
                    .is_some_and(|n| n.contains("Not Applicable"))
        })
        .expect("the moved atom is read");
    assert_eq!(
        after[changed]["narration"],
        json!("\u{fffd}#4; Not Applicable")
    );
    after[changed]["narration"] = json!(narration);
    assert_eq!(after, before);
    // The import-verification reader is the same reader with one more field.
    let verification =
        parse_import_verification_rows(&derived, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
    assert_eq!(
        verification[changed]["narration"],
        json!("\u{fffd}#4; Not Applicable")
    );
}

#[test]
fn a_literal_replacement_character_that_looks_like_a_marker_reads_back_escaped() {
    // The rule keeps its rewrite reversible by escaping a literal U+FFFD that
    // is followed by `#`, digits and `;`. A voucher Bridge posted with such
    // text would read back as other text: `validate_payload` refuses it in a
    // voucher number or ledger name, and the build and a native post refuse it
    // in a narration.
    let captured = captured_entry_wildcard_vouchers();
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
        "A\u{fffd}#5;",
        &captured[start + narration.len()..]
    );
    let rows = parse_import_verification_rows(&derived, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
    assert!(rows
        .iter()
        .any(|row| row["narration"] == json!("A\u{fffd}#65533;#5;")));
}

// -- #674: a foreign-currency composite withholds its voucher ------------------

const FOREX_COMPANY_GUID: &str = "b14e9b2d-8a63-4779-804d-25d59eb787eb";

/// A live `vouchers` read of the synthetic several-currency book: one Sales
/// voucher whose party entry, bill allocation and sales entry each hold a
/// composite (fixtures/agent/vouchers-forex-composite-20260915.PROVENANCE.md).
fn captured_forex_composite_vouchers() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/vouchers-forex-composite-20260915.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

fn withheld_view(row: &VoucherRow) -> Value {
    match row {
        VoucherRow::Withheld(withheld) => withheld.filter_view(),
        VoucherRow::Read(read) => panic!("expected a withheld voucher, read {read}"),
    }
}

#[test]
fn a_captured_composite_voucher_is_withheld_with_its_identity_and_no_amount() {
    let rows =
        parse_agent_rows_withholding(&captured_forex_composite_vouchers(), FOREX_COMPANY_GUID)
            .unwrap();
    assert_eq!(rows.len(), 1);
    let view = withheld_view(&rows[0]);
    assert_eq!(view[WITHHELD_MARKER], WITHHELD_FOREIGN_CURRENCY);
    assert_eq!(view["date"], "20260915");
    assert_eq!(view["voucher_type"], "Sales");
    assert_eq!(view["voucher_number"], "1");
    assert_eq!(view["alter_id"], 18);
    assert!(view["guid"]
        .as_str()
        .unwrap()
        .starts_with(FOREX_COMPANY_GUID));
    // Its entries keep their ledgers, for the ledger filter, and nothing else.
    let entries = view["amounts"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        assert_eq!(
            entry.as_object().unwrap().keys().collect::<Vec<_>>(),
            vec!["ledger"]
        );
        assert!(entry["ledger"].is_string());
    }
    assert!(!view.to_string().contains(" @ "), "{view}");
}

/// The second capture of the same day (#674): the first capture's Sales
/// voucher and a Receipt against its bill, the receipt's party entry, bill
/// allocation and cash entry each a composite
/// (fixtures/agent/vouchers-forex-bill-allocation-20260915.PROVENANCE.md).
fn captured_forex_bill_allocation_vouchers() -> String {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/vouchers-forex-bill-allocation-20260915.utf16le.xml"
    );
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

#[test]
fn a_captured_receipt_against_a_foreign_bill_is_withheld_beside_the_sale() {
    let rows = parse_agent_rows_withholding(
        &captured_forex_bill_allocation_vouchers(),
        FOREX_COMPANY_GUID,
    )
    .unwrap();
    assert_eq!(rows.len(), 2);
    let views: Vec<Value> = rows.iter().map(withheld_view).collect();
    for (view, (voucher_type, alter_id)) in views.iter().zip([("Sales", 18), ("Receipt", 19)]) {
        assert_eq!(view[WITHHELD_MARKER], WITHHELD_FOREIGN_CURRENCY);
        assert_eq!(view["date"], "20260915");
        assert_eq!(view["voucher_type"], voucher_type);
        assert_eq!(view["voucher_number"], "1");
        assert_eq!(view["alter_id"], alter_id);
        assert!(view["guid"]
            .as_str()
            .unwrap()
            .starts_with(FOREX_COMPANY_GUID));
        let entries = view["amounts"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        for entry in entries {
            assert_eq!(
                entry.as_object().unwrap().keys().collect::<Vec<_>>(),
                vec!["ledger"]
            );
        }
        assert!(!view.to_string().contains(" @ "), "{view}");
    }
    // The sale's withheld view is the first capture's, unchanged.
    let first =
        parse_agent_rows_withholding(&captured_forex_composite_vouchers(), FOREX_COMPANY_GUID)
            .unwrap();
    assert_eq!(views[0], withheld_view(&first[0]));
    // The receipt's entries name the party and the cash ledger.
    let receipt_ledgers: Vec<&str> = views[1]["amounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["ledger"].as_str().unwrap())
        .collect();
    assert_eq!(receipt_ledgers, vec!["FX Party 01", "Cash"]);
}

#[test]
fn every_amount_consuming_parse_still_refuses_the_composite_window() {
    let captured = captured_forex_composite_vouchers();
    // The bill allocation closes before its entry, so it is refused first.
    assert_eq!(
        parse_agent_rows(&captured, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(VoucherReadCode::BillAllocationAmountInvalid)
    );
    assert_eq!(
        parse_agent_changed_rows(&captured, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(VoucherReadCode::BillAllocationAmountInvalid)
    );
    assert_eq!(
        parse_import_verification_rows(&captured, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(VoucherReadCode::BillAllocationAmountInvalid)
    );
}

/// The 7.2 layout of a composite (the foreign symbol against its digits) on a voucher entry is
/// withheld at the parse as the 7.1 layout is, until the book's base can read it (#683, #2071).
#[test]
fn a_72_layout_composite_on_a_voucher_entry_withholds_its_voucher() {
    let captured = captured_forex_composite_vouchers();
    let composite = "-$ 100.00 @ I\u{20b9} 86/$  = -I\u{20b9} 8600.00";
    let at = captured.find(composite).unwrap();
    let unspaced = format!(
        "{}-$100.00 @ \u{20b9} 86/$ = -\u{20b9} 8600.00{}",
        &captured[..at],
        &captured[at + composite.len()..]
    );
    assert!(
        bridge_tally_protocol::currency_composite::is_balance_composite(
            "-$100.00 @ \u{20b9} 86/$ = -\u{20b9} 8600.00"
        )
    );
    let rows = parse_agent_rows_withholding(&unspaced, FOREX_COMPANY_GUID).unwrap();
    assert!(rows.iter().all(VoucherRow::is_withheld));
}

use bridge_tally_protocol::native_outstandings::parse_currency_master_list;

fn read_under_the_72_book(xml: &str) -> Vec<VoucherRow> {
    parse_agent_rows_withholding(xml, FOREX_72_COMPANY_GUID)
        .unwrap()
        .into_iter()
        .map(|row| row.read_under(&captured_72_book()))
        .collect()
}

#[test]
fn a_captured_72_window_is_read_as_rupee_amounts_with_the_foreign_amount_apart() {
    let captured = captured_72_vouchers();
    let withheld = parse_agent_rows_withholding(&captured, FOREX_72_COMPANY_GUID).unwrap();
    assert_eq!(withheld.iter().filter(|row| row.is_withheld()).count(), 8);
    assert_eq!(withheld.len(), 11);

    let rows = read_under_the_72_book(&captured)
        .into_iter()
        .map(|row| match row {
            VoucherRow::Read(row) => row,
            VoucherRow::Withheld(_) => panic!("every composite here is readable"),
        })
        .collect::<Vec<_>>();
    let with_rate = |rate: &str| {
        rows.iter()
            .flat_map(|row| row["amounts"].as_array().unwrap())
            .filter(|entry| entry["foreign"]["rate"] == rate)
            .collect::<Vec<_>>()
    };
    let decimal_rate = with_rate("86.4125");
    assert_eq!(decimal_rate.len(), 2);
    for (entry, (amount, foreign)) in decimal_rate
        .into_iter()
        .zip([("-8641.25", "-100.00"), ("8641.25", "100.00")])
    {
        assert_eq!(entry["amount"], amount);
        assert_eq!(
            entry["foreign"],
            json!({"currency": "$", "amount": foreign, "rate": "86.4125"})
        );
    }
    let allocations = rows
        .iter()
        .flat_map(|row| row["amounts"].as_array().unwrap())
        .flat_map(|entry| entry["bill_allocations"].as_array().unwrap())
        .collect::<Vec<_>>();
    assert!(allocations
        .iter()
        .any(|allocation| allocation["foreign"]["currency"] == "$"));
    for allocation in allocations {
        let amount = allocation["amount"].as_str().unwrap();
        assert!(ExactDecimal::parse(amount.to_string()).is_ok(), "{amount}");
    }
    // A plain voucher of the same window comes through as it was.
    let plain = rows
        .iter()
        .filter(|row| {
            row["amounts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|entry| entry.get("foreign").is_none())
        })
        .count();
    assert_eq!(plain, 3);
}

#[test]
fn a_captured_71_voucher_is_read_under_its_own_base_symbol() {
    let masters = parse_currency_master_list(&decoded_utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/currency_originalname_forex_live.utf16le.xml"
    )))
    .unwrap();
    let book = masters.identify_base(Some("\u{20b9}")).unwrap();
    let rows =
        parse_agent_rows_withholding(&captured_forex_composite_vouchers(), FOREX_COMPANY_GUID)
            .unwrap();
    assert_eq!(rows.len(), 1);
    let row = match rows.into_iter().next().unwrap().read_under(&book) {
        VoucherRow::Read(row) => row,
        VoucherRow::Withheld(_) => panic!("the captured composite is readable"),
    };
    assert_eq!(row["amounts"][0]["amount"], "-8600.00");
    assert_eq!(row["amounts"][0]["foreign"]["rate"], "86");
    // The same voucher in the 7.2 book's terms: its base symbol is not this book's.
    let other =
        parse_agent_rows_withholding(&captured_forex_composite_vouchers(), FOREX_COMPANY_GUID)
            .unwrap();
    assert!(other
        .into_iter()
        .all(|row| row.read_under(&captured_72_book()).is_withheld()));
}

/// A read composite carries the polarity flag a plain entry does, whichever way it disagrees.
#[test]
fn a_read_composite_says_when_its_polarity_disagrees_with_its_amount() {
    let entries = |xml: &str| {
        read_under_the_72_book(xml)
            .into_iter()
            .flat_map(|row| match row {
                VoucherRow::Read(row) => row["amounts"].as_array().unwrap().clone(),
                VoucherRow::Withheld(_) => panic!("every composite here is readable"),
            })
            .filter(|entry| entry.get("foreign").is_some())
            .collect::<Vec<_>>()
    };
    let captured = captured_72_vouchers();
    assert!(entries(&captured)
        .iter()
        .all(|entry| entry.get("polarity_disagrees_with_amount").is_none()));

    let flipped = captured
        .replace(">Yes</ISDEEMEDPOSITIVE>", ">Was</ISDEEMEDPOSITIVE>")
        .replace(">No</ISDEEMEDPOSITIVE>", ">Yes</ISDEEMEDPOSITIVE>")
        .replace(">Was</ISDEEMEDPOSITIVE>", ">No</ISDEEMEDPOSITIVE>");
    let entries = entries(&flipped);
    for negative in [true, false] {
        let side = entries
            .iter()
            .filter(|entry| entry["amount"].as_str().unwrap().starts_with('-') == negative)
            .collect::<Vec<_>>();
        assert!(!side.is_empty());
        assert!(side
            .iter()
            .all(|entry| entry["polarity_disagrees_with_amount"] == true));
    }
}

/// Plain and composite entries on one voucher read side by side, and net in rupees.
#[test]
fn a_voucher_mixing_plain_and_composite_entries_is_read() {
    let mixed = captured_72_vouchers().replace(
        "-$100.00 @ \u{20b9} 86.4125/$ = -\u{20b9} 8641.25",
        "-8641.25",
    );
    let rows = read_under_the_72_book(&mixed);
    assert!(rows.iter().all(|row| !row.is_withheld()));
    let voucher = rows
        .iter()
        .map(|row| match row {
            VoucherRow::Read(row) => row,
            VoucherRow::Withheld(_) => unreachable!("none is withheld"),
        })
        .find(|row| {
            row["amounts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["foreign"]["rate"] == "86.4125")
        })
        .unwrap();
    let amounts = voucher["amounts"].as_array().unwrap();
    assert_eq!(amounts.len(), 2);
    let plain = amounts
        .iter()
        .find(|entry| entry.get("foreign").is_none())
        .unwrap();
    assert_eq!(plain["amount"], "-8641.25");
    let composite = amounts
        .iter()
        .find(|entry| entry.get("foreign").is_some())
        .unwrap();
    assert_eq!(composite["amount"], "8641.25");
}

/// The first bill allocation that holds a composite, its amount changed. Its entry still reads.
fn with_first_composite_allocation(captured: &str, amount: &str) -> String {
    let (mut from, open) = (0, "<BILLALLOCATIONS.LIST>");
    loop {
        let list = from + captured[from..].find(open).unwrap();
        let start = list + captured[list..].find("<AMOUNT>").unwrap() + "<AMOUNT>".len();
        let end = start + captured[start..].find("</AMOUNT>").unwrap();
        if captured[start..end].contains(" @ ") {
            return format!("{}{amount}{}", &captured[..start], &captured[end..]);
        }
        from = end;
    }
}

#[test]
fn a_bill_allocation_that_will_not_read_withholds_its_voucher() {
    let captured = captured_72_vouchers();
    for (name, amount) in [
        (
            "unknown",
            "-\u{20ac}100.00 @ \u{20b9} 86/\u{20ac} = -\u{20b9} 8600.00",
        ),
        ("zero", "$0.00 @ \u{20b9} /$ = \u{20b9} 0.00"),
    ] {
        let rows = read_under_the_72_book(&with_first_composite_allocation(&captured, amount));
        assert_eq!(
            rows.iter().filter(|row| row.is_withheld()).count(),
            1,
            "{name}"
        );
    }
}

#[test]
fn a_voucher_that_will_not_read_stays_withheld_and_shows_no_amount() {
    let captured = captured_72_vouchers();
    // One side's base moved a paisa, so the entries no longer net to zero.
    let unbalanced = captured.replace("= -\u{20b9} 8641.25", "= -\u{20b9} 8641.26");
    // A symbol that is no master of this book.
    let unknown = captured.replace(
        "-$100.00 @ \u{20b9} 86.4125/$",
        "-\u{20ac}100.00 @ \u{20b9} 86.4125/\u{20ac}",
    );
    // A shape the parse refuses, which the withholding classifier still admits.
    let empty_rate = captured.replace("\u{20b9} 86.4125/$", "\u{20b9} /$");
    for (name, xml) in [
        ("unbalanced", unbalanced),
        ("unknown", unknown),
        ("empty_rate", empty_rate),
    ] {
        assert_ne!(xml, captured, "{name}");
        let rows = read_under_the_72_book(&xml);
        assert_eq!(
            rows.iter().filter(|row| row.is_withheld()).count(),
            1,
            "{name}"
        );
        let view = withheld_view(rows.iter().find(|row| row.is_withheld()).unwrap());
        assert!(view["amounts"][0].get("amount").is_none(), "{name}");
    }
}

#[test]
fn only_a_whole_composite_withholds_anything_else_still_refuses() {
    let captured = captured_forex_composite_vouchers();
    let composite = "-$ 100.00 @ I\u{20b9} 86/$  = -I\u{20b9} 8600.00";
    assert!(captured.contains(composite));
    // The party entry's amount comes first in the text, its bill allocation's
    // second. Cut either short and it is no composite, so its window refuses.
    let at = captured.find(composite).unwrap();
    let cut_entry = format!(
        "{}-$ 100.00 @ I\u{20b9} 86/${}",
        &captured[..at],
        &captured[at + composite.len()..]
    );
    assert_eq!(
        parse_agent_rows_withholding(&cut_entry, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(ReadCode::VoucherAmountInvalid)
    );
    // Not the next occurrence: a VATEXPAMOUNT between them carries one too.
    let allocations = captured.find("<BILLALLOCATIONS.LIST").unwrap();
    let second = allocations + captured[allocations..].find(composite).unwrap();
    let cut_allocation = format!(
        "{}-$ 100.00 @ I\u{20b9} 86/${}",
        &captured[..second],
        &captured[second + composite.len()..]
    );
    assert_eq!(
        parse_agent_rows_withholding(&cut_allocation, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(VoucherReadCode::BillAllocationAmountInvalid)
    );
    // A plain garbled amount on an ordinary voucher still refuses.
    let garbled = captured_native_vouchers().replacen(
        "<AMOUNT TYPE=\"Amount\">-101.01</AMOUNT>",
        "<AMOUNT TYPE=\"Amount\">Maybe</AMOUNT>",
        1,
    );
    assert_eq!(
        parse_agent_rows_withholding(&garbled, CAPTURED_VOUCHER_COMPANY_GUID).unwrap_err(),
        FailureCode::from(ReadCode::VoucherAmountInvalid)
    );
    // A structural fault in a withheld voucher still refuses: an entry with
    // no ledger name is refused as in any other voucher.
    let unnamed = captured.replacen(
        "<LEDGERNAME>FX Party 01</LEDGERNAME>",
        "<LEDGERNAME></LEDGERNAME>",
        1,
    );
    assert_ne!(unnamed, captured);
    assert_eq!(
        parse_agent_rows_withholding(&unnamed, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(ReadCode::ReadProtocolInvalid)
    );
}

#[test]
fn a_rupee_voucher_beside_a_composite_one_is_read_whole() {
    let captured = captured_native_vouchers();
    let mutated = window_with_composite_vouchers(1);
    let rows = parse_agent_rows_withholding(&mutated, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    let ordinary = parse_agent_rows(&captured, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(withheld_view(&rows[0])["voucher_number"], "1");
    for (row, expected) in rows[1..].iter().zip(&ordinary[1..]) {
        match row {
            VoucherRow::Read(read) => assert_eq!(read, expected),
            VoucherRow::Withheld(_) => panic!("a rupee voucher was withheld"),
        }
    }
}

#[test]
fn the_captured_empty_rate_composite_withholds_too() {
    // Synthetic mutation: the sales entry's amount replaced by the empty-rate
    // composite captured in the several-currency Trial Balance.
    let captured = captured_forex_composite_vouchers();
    let sales = "$ 100.00 @ I\u{20b9} 86/$  = I\u{20b9} 8600.00";
    assert!(captured.contains(sales));
    let trial_balance = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/trial_balance_currency_forex_live.utf16le.xml"
    );
    let trial_balance = String::from_utf16(
        &trial_balance
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let empty_rate = trial_balance
        .split('>')
        .filter_map(|tail| tail.split('<').next())
        .find(|text| text.contains(" /$") && text.contains(" @ "))
        .expect("the captured empty-rate composite");
    assert!(bridge_tally_protocol::currency_composite::is_currency_composite(empty_rate));
    let mutated = captured.replacen(sales, empty_rate, 1);
    let rows = parse_agent_rows_withholding(&mutated, FOREX_COMPANY_GUID).unwrap();
    assert_eq!(
        withheld_view(&rows[0])[WITHHELD_MARKER],
        WITHHELD_FOREIGN_CURRENCY
    );
}

#[test]
fn the_captured_request_is_what_vouchers_renders_today() {
    // The forex capture was taken before the read named REFERENCEDATE; the one word the read has
    // added since is captured in `vouchers-reference-date-20260420.request.xml` (tested below).
    let request = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/vouchers-forex-composite-20260915.request.xml"
    )
    .replacen("PARTYGSTIN</FETCH>", "PARTYGSTIN,REFERENCEDATE</FETCH>", 1);
    assert_eq!(
        render_agent_vouchers(
            &ValidatedCompanyName::new("BRIDGE CORPUS FOREX").unwrap(),
            &tally_date("20260915"),
            &tally_date("20260915"),
            None
        ),
        request
    );
}

const SHAPE_LAB_COMPANY_GUID: &str = "3a6bd6e1-b835-4bff-89dd-8a6af138c346";

/// The request the read sends with `REFERENCEDATE` named, as a live read sent it (#1257): captured, not
/// rendered by hand. Fail-first: the read without the word renders another request.
#[test]
fn the_captured_reference_date_request_is_what_vouchers_renders_today() {
    let request = include_str!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/vouchers-reference-date-20260420.request.xml"
    );
    assert_eq!(
        render_agent_vouchers(
            &ValidatedCompanyName::new("BRIDGE SHAPE LAB").unwrap(),
            &tally_date("20260420"),
            &tally_date("20260420"),
            None
        ),
        request
    );
    assert!(request.contains("PARTYGSTIN,REFERENCEDATE</FETCH>"));
}

/// Two voucher rows of a live read of a synthetic book with `REFERENCEDATE` named (#1257): the first has the
/// element empty (`TYPE="Date"`), the second has it populated with the voucher's own date. Fail-first: before
/// the element was allow-listed and parsed, neither row carried `reference_date`.
#[test]
fn the_captured_rows_give_a_reference_date_only_where_tally_sent_one() {
    let bytes = include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/vouchers-reference-date-year-rows.utf16le.xml"
    );
    let xml = String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(xml.contains("<REFERENCEDATE TYPE=\"Date\"></REFERENCEDATE>"));
    assert!(xml.contains("<REFERENCEDATE TYPE=\"Date\">20250401</REFERENCEDATE>"));
    let rows = parse_agent_rows(&xml, SHAPE_LAB_COMPANY_GUID).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].get("reference_date").is_none());
    assert!(rows[0].get("reference").is_none());
    assert_eq!(rows[1]["reference_date"], "20250401");
    assert_eq!(rows[1]["reference"], "SHAPELAB-MANUAL-1");
    assert_eq!(rows[1]["date"], "20250401");
}

/// Synthetic mutation: the captured forex voucher with the party entry's own
/// AMOUNT (its first composite in the text) replaced by `amount`.
fn forex_with_party_entry_amount(amount: &str) -> String {
    let captured = captured_forex_composite_vouchers();
    let composite = "-$ 100.00 @ I\u{20b9} 86/$  = -I\u{20b9} 8600.00";
    let at = captured
        .find(&format!("<AMOUNT>{composite}</AMOUNT>"))
        .unwrap()
        + "<AMOUNT>".len();
    format!(
        "{}{amount}{}",
        &captured[..at],
        &captured[at + composite.len()..]
    )
}

#[test]
fn a_voucher_composite_whose_amounts_differ_in_sign_still_refuses() {
    // A balance can pair opposite signs, so the shape passes; a voucher entry
    // cannot, so its window refuses by the entry's amount code.
    let opposite = "-$ 100.00 @ I\u{20b9} 86/$  = I\u{20b9} 8600.00";
    assert!(bridge_tally_protocol::currency_composite::is_currency_composite(opposite));
    let mutated = forex_with_party_entry_amount(opposite);
    assert_eq!(
        parse_agent_rows_withholding(&mutated, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(ReadCode::VoucherAmountInvalid)
    );
}

#[test]
fn a_zero_foreign_amount_withholds_whatever_the_base_sign() {
    // A base-only adjustment: no foreign amount, so no sign to disagree with.
    for zero in [
        "$ 0.00 @ I\u{20b9} /$  = -I\u{20b9} 8600.00",
        "$ 0.00 @ I\u{20b9} /$  = I\u{20b9} 8600.00",
    ] {
        let mutated = forex_with_party_entry_amount(zero);
        let rows = parse_agent_rows_withholding(&mutated, FOREX_COMPANY_GUID).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(withheld_view(&rows[0])["voucher_number"], "1", "{zero}");
    }
}

#[test]
fn a_composite_on_an_entry_with_no_bill_allocation_withholds_or_refuses_by_its_own_code() {
    // Synthetic mutation: the party entry's bill allocation removed, so the
    // entry's own AMOUNT is the first composite the parser meets.
    let captured = captured_forex_composite_vouchers();
    let start = captured.find("<BILLALLOCATIONS.LIST>\r\n").unwrap();
    let end = start
        + captured[start..].find("</BILLALLOCATIONS.LIST>").unwrap()
        + "</BILLALLOCATIONS.LIST>".len();
    let entry_only = format!("{}{}", &captured[..start], &captured[end..]);
    assert!(captured[start..end].contains(" @ "));
    assert_eq!(entry_only.matches("<BILLALLOCATIONS.LIST").count(), 1);
    assert_eq!(
        parse_agent_rows(&entry_only, FOREX_COMPANY_GUID).unwrap_err(),
        FailureCode::from(ReadCode::VoucherAmountInvalid)
    );
    let rows = parse_agent_rows_withholding(&entry_only, FOREX_COMPANY_GUID).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(withheld_view(&rows[0])["voucher_number"], "1");
}

// ---- the bill's own date and credit period on an allocation -------------------

const GST_CREDIT_PERIODS_COMPANY_GUID: &str = "46faa869-1208-4119-8961-f28db4df3b8e";
const REOPEN_COMPANY_GUID: &str = "ec4454ae-5c4c-4bfa-b3b0-68182a749689";

fn utf16_fixture(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// Live capture, TallyPrime 7.1 Silver: 40 New Ref allocations, 34 of them with a
/// credit period in five serialisations, and 100 untyped placeholder containers.
fn gst_credit_period_vouchers() -> String {
    utf16_fixture(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/vouchers_gst_credit_periods_live.utf16le.xml"
    ))
}

/// Live capture: bills settled and reopened, so Agst Ref allocations sit on
/// vouchers dated after the bill.
fn reopen_vouchers() -> String {
    utf16_fixture(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/vouchers_settle_then_reopen_live.utf16le.xml"
    ))
}

fn allocations_of(rows: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    rows.iter()
        .flat_map(|row| row["amounts"].as_array().unwrap())
        .flat_map(|amount| amount["bill_allocations"].as_array().unwrap())
        .collect()
}

#[test]
fn an_allocation_carries_its_bill_date_and_typed_credit_period_from_a_live_capture() {
    let rows = parse_agent_rows(
        &gst_credit_period_vouchers(),
        GST_CREDIT_PERIODS_COMPANY_GUID,
    )
    .expect("the capture parses");
    let allocations = allocations_of(&rows);
    // The expected counts are read off the wire bytes of the capture, not from
    // the parser: 40 New Ref allocations, each with a BILLDATE, and 34 of them
    // with a non-empty BILLCREDITPERIOD (15 Days x7, 30 Days x7, 2 Weeks x7,
    // 1 Months x7, 2 Months x6).
    assert_eq!(
        allocations.len(),
        40,
        "untyped placeholders are still skipped"
    );
    for allocation in &allocations {
        let date = allocation["bill_date"]
            .as_str()
            .expect("every New Ref has a BILLDATE");
        assert_eq!(date.len(), 8);
        assert!(date.bytes().all(|byte| byte.is_ascii_digit()));
    }
    let mut periods = std::collections::BTreeMap::<String, usize>::new();
    for allocation in &allocations {
        if let Some(period) = allocation.get("credit_period") {
            *periods.entry(period.to_string()).or_default() += 1;
        }
    }
    let expected = [
        (r#"{"unit":"days","value":15}"#, 7),
        (r#"{"unit":"days","value":30}"#, 7),
        (r#"{"unit":"weeks","value":2}"#, 7),
        (r#"{"unit":"months","value":1}"#, 7),
        (r#"{"unit":"months","value":2}"#, 6),
    ]
    .into_iter()
    .map(|(text, count)| (text.to_string(), count))
    .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(periods, expected);
    assert_eq!(
        allocations
            .iter()
            .filter(|allocation| allocation.get("credit_period").is_none())
            .count(),
        6,
        "an allocation whose credit period element is empty or absent carries no credit_period key"
    );
}

#[test]
fn a_reopening_allocation_carries_the_original_bill_date_not_its_vouchers() {
    let rows =
        parse_agent_rows(&reopen_vouchers(), REOPEN_COMPANY_GUID).expect("the capture parses");
    let mut agst_with_a_later_voucher = 0;
    for row in &rows {
        let voucher_date = row["date"].as_str().unwrap();
        for amount in row["amounts"].as_array().unwrap() {
            for allocation in amount["bill_allocations"].as_array().unwrap() {
                if allocation["bill_type"] == "Agst Ref" {
                    assert_eq!(allocation["bill_date"], "20260810", "{allocation}");
                    assert!(
                        allocation["credit_period"]["value"].is_u64(),
                        "{allocation}"
                    );
                    if voucher_date != "20260810" {
                        agst_with_a_later_voucher += 1;
                    }
                }
            }
        }
    }
    assert!(
        agst_with_a_later_voucher > 0,
        "the capture has Agst Ref allocations on vouchers after the bill date"
    );
}

#[test]
fn on_account_and_an_empty_credit_period_carry_no_bill_fields() {
    let rows = parse_agent_rows(
        &captured_entry_wildcard_vouchers(),
        WILDCARD_ALLOCATION_COMPANY_GUID,
    )
    .expect("the capture parses");
    let allocations = allocations_of(&rows);
    let on_account = allocations
        .iter()
        .find(|allocation| allocation["bill_type"] == "On Account")
        .expect("the capture has an On Account allocation");
    assert!(on_account.get("bill_date").is_none(), "{on_account}");
    assert!(on_account.get("credit_period").is_none(), "{on_account}");
    let new_ref = allocations
        .iter()
        .find(|allocation| allocation["bill_type"] == "New Ref")
        .expect("the capture has a New Ref allocation");
    assert_eq!(new_ref["bill_date"], "20250627");
    assert!(
        new_ref.get("credit_period").is_none(),
        "an empty BILLCREDITPERIOD is not observed, and is not a zero period: {new_ref}"
    );
}

#[test]
fn a_malformed_bill_date_refuses_the_read_and_an_empty_one_is_absent() {
    let captured = captured_entry_wildcard_vouchers();
    let needle = "<BILLDATE TYPE=\"Date\">20250627</BILLDATE>";
    assert_eq!(captured.matches(needle).count(), 1, "fault injection point");
    for malformed in ["20250230", "not-a-date", "2025-06-27", "0"] {
        let invalid = captured.replace(
            needle,
            &format!("<BILLDATE TYPE=\"Date\">{malformed}</BILLDATE>"),
        );
        assert_eq!(
            parse_agent_rows(&invalid, WILDCARD_ALLOCATION_COMPANY_GUID),
            Err(VoucherReadCode::BillAllocationDateInvalid.into()),
            "{malformed}"
        );
    }
    let emptied = captured.replace(needle, "<BILLDATE TYPE=\"Date\"></BILLDATE>");
    let rows = parse_agent_rows(&emptied, WILDCARD_ALLOCATION_COMPANY_GUID)
        .expect("an empty date is not observed");
    assert!(allocations_of(&rows)
        .iter()
        .all(|allocation| allocation.get("bill_date").is_none()));
}

#[test]
fn an_unrecognised_credit_period_is_carried_as_such_and_does_not_refuse_the_window() {
    let captured = gst_credit_period_vouchers();
    let needle = "<BILLCREDITPERIOD JD=\"45747\" P=\"15 Days\">15 Days</BILLCREDITPERIOD>";
    assert!(
        captured.matches(needle).count() >= 1,
        "fault injection point"
    );
    let baseline = parse_agent_rows(&captured, GST_CREDIT_PERIODS_COMPANY_GUID).unwrap();
    for (wire, text) in [
        ("1 Years", "1 Years"),
        ("10000 Days", "10000 Days"),
        ("soon", "soon"),
    ] {
        let injected = captured.replacen(
            needle,
            &format!("<BILLCREDITPERIOD>{wire}</BILLCREDITPERIOD>"),
            1,
        );
        let rows = parse_agent_rows(&injected, GST_CREDIT_PERIODS_COMPANY_GUID)
            .expect("a credit period label does not refuse the window");
        let unrecognised = allocations_of(&rows)
            .into_iter()
            .filter(|allocation| allocation["credit_period"]["unit"] == "unrecognised")
            .collect::<Vec<_>>();
        assert_eq!(unrecognised.len(), 1, "{wire}");
        assert_eq!(unrecognised[0]["credit_period"]["text"], text);
        assert!(unrecognised[0]["credit_period"].get("value").is_none());
        // Every other allocation reads exactly as in the uninjected capture.
        assert_eq!(allocations_of(&rows).len(), allocations_of(&baseline).len());
    }
}

#[test]
fn an_unrecognised_credit_period_text_is_capped_and_says_so() {
    let captured = gst_credit_period_vouchers();
    let needle = "<BILLCREDITPERIOD JD=\"45747\" P=\"15 Days\">15 Days</BILLCREDITPERIOD>";
    let long = "x".repeat(41) + "TAIL";
    let injected = captured.replacen(
        needle,
        &format!("<BILLCREDITPERIOD>{long}</BILLCREDITPERIOD>"),
        1,
    );
    let rows = parse_agent_rows(&injected, GST_CREDIT_PERIODS_COMPANY_GUID).unwrap();
    let period = allocations_of(&rows)
        .into_iter()
        .map(|allocation| &allocation["credit_period"])
        .find(|period| period["unit"] == "unrecognised")
        .expect("the injected text is carried")
        .clone();
    assert_eq!(period["text"].as_str().unwrap(), "x".repeat(40));
    assert_eq!(period["truncated"], true);
    // A text at the cap is carried whole and is not marked.
    let at_cap = "y".repeat(40);
    let injected = captured.replacen(
        needle,
        &format!("<BILLCREDITPERIOD>{at_cap}</BILLCREDITPERIOD>"),
        1,
    );
    let rows = parse_agent_rows(&injected, GST_CREDIT_PERIODS_COMPANY_GUID).unwrap();
    let period = allocations_of(&rows)
        .into_iter()
        .map(|allocation| &allocation["credit_period"])
        .find(|period| period["unit"] == "unrecognised")
        .unwrap()
        .clone();
    assert_eq!(period["text"].as_str().unwrap(), at_cap);
    assert!(period.get("truncated").is_none());
}

#[test]
fn a_bill_date_on_an_on_account_allocation_is_carried_like_any_other() {
    // The live On Account allocation has no BILLDATE, so the capture alone cannot
    // show what the parser does with one. Inject one and pin it.
    let captured = captured_entry_wildcard_vouchers();
    let on_account = "<BILLTYPE>On Account</BILLTYPE>";
    assert_eq!(
        captured.matches(on_account).count(),
        1,
        "fault injection point"
    );
    let injected = captured.replace(
        on_account,
        "<BILLDATE TYPE=\"Date\">20250701</BILLDATE><BILLTYPE>On Account</BILLTYPE>",
    );
    let rows = parse_agent_rows(&injected, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
    let allocation = allocations_of(&rows)
        .into_iter()
        .find(|allocation| allocation["bill_type"] == "On Account")
        .unwrap()
        .clone();
    assert_eq!(allocation["bill_date"], "20250701");
    assert_eq!(allocation["reference"], json!({"kind": "on_account"}));
}

#[test]
fn a_repeated_or_nested_bill_date_is_a_protocol_error() {
    let captured = captured_entry_wildcard_vouchers();
    let needle = "<BILLDATE TYPE=\"Date\">20250627</BILLDATE>";
    assert_eq!(captured.matches(needle).count(), 1, "fault injection point");
    let repeated = captured.replace(needle, &format!("{needle}{needle}"));
    assert_eq!(
        parse_agent_rows(&repeated, WILDCARD_ALLOCATION_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
    let nested = captured.replace(
        needle,
        "<BILLDATE TYPE=\"Date\">20250627<X>1</X></BILLDATE>",
    );
    assert_eq!(
        parse_agent_rows(&nested, WILDCARD_ALLOCATION_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
    // The same for the credit period.
    let gst = gst_credit_period_vouchers();
    let period = "<BILLCREDITPERIOD JD=\"45747\" P=\"15 Days\">15 Days</BILLCREDITPERIOD>";
    let repeated = gst.replacen(period, &format!("{period}{period}"), 1);
    assert_eq!(
        parse_agent_rows(&repeated, GST_CREDIT_PERIODS_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
    let nested = gst.replacen(
        period,
        "<BILLCREDITPERIOD>15 Days<X>1</X></BILLCREDITPERIOD>",
        1,
    );
    assert_eq!(
        parse_agent_rows(&nested, GST_CREDIT_PERIODS_COMPANY_GUID),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
}

/// The one allocation of the GST capture whose credit period text is replaced.
fn carried_credit_period(text: &str) -> serde_json::Value {
    let captured = gst_credit_period_vouchers();
    let needle = "<BILLCREDITPERIOD JD=\"45747\" P=\"15 Days\">15 Days</BILLCREDITPERIOD>";
    let injected = captured.replacen(
        needle,
        &format!("<BILLCREDITPERIOD>{text}</BILLCREDITPERIOD>"),
        1,
    );
    let rows = parse_agent_rows(&injected, GST_CREDIT_PERIODS_COMPANY_GUID).unwrap();
    allocations_of(&rows)
        .into_iter()
        .map(|allocation| allocation["credit_period"].clone())
        .find(|period| period["unit"] == "unrecognised")
        .expect("the injected text is carried")
}

#[test]
fn the_credit_period_text_cap_counts_characters_and_never_splits_one() {
    // 41 ASCII characters: one over the cap, so cut and marked.
    let period = carried_credit_period(&"a".repeat(41));
    assert_eq!(period["text"].as_str().unwrap(), "a".repeat(40));
    assert_eq!(period["truncated"], true);
    // 40 Devanagari characters are 120 bytes: at the cap by characters, so carried
    // whole and not marked (a byte count would cut and mark it).
    let at_cap = "\u{0915}".repeat(40);
    assert_eq!(at_cap.len(), 120);
    let period = carried_credit_period(&at_cap);
    assert_eq!(period["text"].as_str().unwrap(), at_cap);
    assert!(period.get("truncated").is_none());
    // 41 Devanagari characters: cut to 40 whole characters, never mid-code-point.
    let over = "\u{0915}".repeat(41);
    let period = carried_credit_period(&over);
    assert_eq!(period["text"].as_str().unwrap(), at_cap);
    assert_eq!(period["truncated"], true);
    // A combining sequence counts by scalar value: 40 of them, cut at the 40th.
    let mixed = "e\u{0301}".repeat(21);
    let period = carried_credit_period(&mixed);
    assert_eq!(period["text"].as_str().unwrap().chars().count(), 40);
    assert_eq!(period["truncated"], true);
}

#[test]
fn a_whitespace_only_or_self_closing_bill_date_is_not_observed() {
    let captured = captured_entry_wildcard_vouchers();
    let needle = "<BILLDATE TYPE=\"Date\">20250627</BILLDATE>";
    for replacement in [
        "<BILLDATE TYPE=\"Date\">   </BILLDATE>",
        "<BILLDATE TYPE=\"Date\"/>",
    ] {
        let injected = captured.replace(needle, replacement);
        let rows = parse_agent_rows(&injected, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
        assert!(allocations_of(&rows)
            .iter()
            .all(|allocation| allocation.get("bill_date").is_none()));
    }
    // A padded date is carried trimmed.
    let padded = captured.replace(needle, "<BILLDATE TYPE=\"Date\"> 20250627 </BILLDATE>");
    let rows = parse_agent_rows(&padded, WILDCARD_ALLOCATION_COMPANY_GUID).unwrap();
    assert!(allocations_of(&rows)
        .iter()
        .any(|allocation| allocation["bill_date"] == "20250627"));
}

/// The first captured voucher with `elements` added as a labelled edit and made an invoice. Tally's
/// answers for these three are the lab's (protocol reference §8.2j).
fn invoice_with(elements: &str) -> String {
    with_injected_voucher_element(elements).replacen(
        "<ISINVOICE>No</ISINVOICE>",
        "<ISINVOICE>Yes</ISINVOICE>",
        1,
    )
}

const ASKING_E_INVOICE: NamedVoucherFields = NamedVoucherFields {
    e_invoice: EInvoiceFields::Asked,
    ..NamedVoucherFields::NOT_ASKED
};

fn e_invoice_of(xml: &str) -> Value {
    let rows = parse_agent_rows_reading_gst(
        xml,
        CAPTURED_VOUCHER_COMPANY_GUID,
        GstDetailsShown::Withheld,
        ASKING_E_INVOICE,
        StockLines::NotAsked,
    )
    .unwrap();
    rows[0]["e_invoice"].clone()
}

const CARRIED: &str = "<IRN TYPE=\"String\">a1b2</IRN>\
<IRNACKNO TYPE=\"String\">112233</IRNACKNO><IRNACKDATE TYPE=\"Date\">20250403</IRNACKDATE>";

#[test]
fn an_invoice_says_each_e_invoice_detail_present_absent_or_not_reported() {
    assert_eq!(
        e_invoice_of(&invoice_with(CARRIED)),
        json!({"irn": {"state": "present", "value": "a1b2"},
            "ack_no": {"state": "present", "value": "112233"},
            "ack_date": {"state": "present", "value": "20250403"}})
    );
    // Tally's answer for the invoice with none: each element there, empty.
    let none = "<IRN TYPE=\"String\"></IRN><IRNACKNO TYPE=\"String\"/>\
<IRNACKDATE TYPE=\"Date\"></IRNACKDATE>";
    let absent = json!({"state": "absent"});
    assert_eq!(
        e_invoice_of(&invoice_with(none)),
        json!({"irn": absent, "ack_no": absent, "ack_date": absent})
    );
    // An element not sent is not said to be empty.
    let said = e_invoice_of(&invoice_with("<IRN>a1b2</IRN>"));
    assert_eq!(said["irn"]["state"], "present");
    assert_eq!(said["ack_no"]["state"], "not_reported");
    assert_eq!(said["ack_date"]["state"], "not_reported");
}

#[test]
fn a_voucher_that_is_no_invoice_says_nothing_unless_it_carries_a_detail() {
    assert!(e_invoice_of(&with_injected_voucher_element("<IRN></IRN>")).is_null());
    assert!(e_invoice_of(&captured_native_vouchers()).is_null());
    let said = e_invoice_of(&with_injected_voucher_element("<IRN>a1b2</IRN>"));
    assert_eq!(said["irn"]["value"], "a1b2");
    assert_eq!(said["ack_no"]["state"], "not_reported");
}

#[test]
fn an_acknowledgement_date_that_is_no_date_refuses_the_read() {
    let xml = with_injected_voucher_element("<IRNACKDATE>3-Apr-25</IRNACKDATE>");
    assert_eq!(
        parse_agent_rows_reading_gst(
            &xml,
            CAPTURED_VOUCHER_COMPANY_GUID,
            GstDetailsShown::Withheld,
            ASKING_E_INVOICE,
            StockLines::NotAsked,
        ),
        Err(VoucherReadCode::IrnAckDateInvalid.into())
    );
}

/// A read that did not name the three says nothing about them, whatever the voucher holds.
#[test]
fn a_read_that_did_not_ask_returns_no_e_invoice_key() {
    let xml = invoice_with(CARRIED);
    let rows = parse_agent_rows(&xml, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("e_invoice").is_none());
    let rows = parse_agent_changed_rows(&xml, CAPTURED_VOUCHER_COMPANY_GUID).unwrap();
    assert!(rows[0].get("e_invoice").is_none());
    let rows = parse_agent_rows_reading_gst(
        &xml,
        CAPTURED_VOUCHER_COMPANY_GUID,
        GstDetailsShown::Withheld,
        NamedVoucherFields::NOT_ASKED,
        StockLines::NotAsked,
    )
    .unwrap();
    assert!(rows[0].get("e_invoice").is_none());
}

const NOTES_LAB_COMPANY_GUID: &str = "d0b6b9e8-9f2e-4863-b0f1-feac353fd9b0";

const ASKING_VOUCHER_GST: NamedVoucherFields = NamedVoucherFields {
    gst: VoucherGstFields::Asked,
    ..NamedVoucherFields::NOT_ASKED
};

fn captured_notes_lab(bytes: &[u8]) -> String {
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

/// The native read of the four vouchers (`fixtures/agent/gst-note-fields-lab/PROVENANCE.md`): the
/// elements as Tally writes them, in an answer to another request than the one `vouchers` sends.
fn notes_lab_native_answer() -> String {
    captured_notes_lab(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/gst-note-fields-lab/native-four-vouchers.utf16le.xml"
    ))
}

/// The answer on the same book to the request `vouchers` sends without the six words.
fn notes_lab_shipped_answer() -> String {
    captured_notes_lab(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/gst-note-fields-lab/shipped-read-credit-note.utf16le.xml"
    ))
}

/// The answers to the window request with the six words (the 30 Oct captures of that file).
fn notes_lab_window_answer(capture: &[u8]) -> Vec<Value> {
    voucher_gst_of(&captured_notes_lab(capture)).unwrap()
}

fn voucher_gst_of(xml: &str) -> Result<Vec<Value>, FailureCode> {
    Ok(parse_agent_rows_reading_gst(
        xml,
        NOTES_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        ASKING_VOUCHER_GST,
        StockLines::NotAsked,
    )?
    .into_iter()
    .map(|mut row| row["voucher_gst"].take())
    .collect())
}

fn present(value: &str) -> Value {
    json!({"state": "present", "value": value})
}

/// What the lab's four vouchers say: a note its reason and the party's own note number and date,
/// and the Sales and the Purchase that those are absent.
fn four_vouchers_details() -> Vec<Value> {
    let details = |reason: Value, number: Value, date: Value| {
        json!({
            "place_of_supply": present("Maharashtra"),
            "party_state": present("Maharashtra"),
            "registration_type": present("Regular"),
            "note_reason": reason,
            "party_note_number": number,
            "party_note_date": date,
        })
    };
    let absent = || json!({"state": "absent"});
    vec![
        details(absent(), absent(), absent()),
        details(
            present("01-Sales Return"),
            present("SYN-NOTE-1"),
            present("20250513"),
        ),
        details(
            present("04-Correction in Invoice"),
            present("SYN-NOTE-2"),
            present("20250515"),
        ),
        details(absent(), absent(), absent()),
    ]
}

/// #2027, measured on the lab's four vouchers by a native read.
#[test]
fn each_captured_voucher_says_its_gst_and_note_details() {
    assert_eq!(
        voucher_gst_of(&notes_lab_native_answer()).unwrap(),
        four_vouchers_details()
    );
}

/// The window request's own answers: the build's read of the four vouchers says what the native
/// read does, with each unset note field an empty element that says absent; a keyed place of supply
/// reads apart from the party's state, and a party in another state reads as that state.
#[test]
fn each_window_answer_says_its_details_and_an_empty_note_field_says_absent() {
    assert_eq!(
        notes_lab_window_answer(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/gst-note-fields-lab/build-read-four-vouchers.utf16le.xml"
        )),
        four_vouchers_details()
    );
    let absent = json!({"state": "absent"});
    assert_eq!(
        notes_lab_window_answer(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/gst-note-fields-lab/build-read-class-party-in-karnataka.utf16le.xml"
        )),
        vec![json!({
            "place_of_supply": present("Karnataka"),
            "party_state": present("Karnataka"),
            "registration_type": present("Regular"),
            "note_reason": absent,
            "party_note_number": absent,
            "party_note_date": absent,
        })]
    );
    assert_eq!(
        notes_lab_window_answer(include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/gst-note-fields-lab/window-read-inter-state-sale.utf16le.xml"
        )),
        vec![json!({
            "place_of_supply": present("Karnataka"),
            "party_state": present("Maharashtra"),
            "registration_type": present("Regular"),
            "note_reason": absent,
            "party_note_number": absent,
            "party_note_date": absent,
        })]
    );
}

/// A read whose answer holds none of the six says so, and never that the voucher lacks them.
#[test]
fn an_answer_without_the_elements_says_not_reported() {
    let said = voucher_gst_of(&notes_lab_shipped_answer()).unwrap();
    let not_reported = json!({"state": "not_reported"});
    assert_eq!(
        said,
        vec![json!({
            "place_of_supply": not_reported,
            "party_state": not_reported,
            "registration_type": not_reported,
            "note_reason": not_reported,
            "party_note_number": not_reported,
            "party_note_date": not_reported,
        })]
    );
}

#[test]
fn a_read_that_did_not_ask_returns_no_voucher_gst_key() {
    let xml = notes_lab_native_answer();
    let rows = parse_agent_rows_reading_gst(
        &xml,
        NOTES_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        NamedVoucherFields::NOT_ASKED,
        StockLines::NotAsked,
    )
    .unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row.get("voucher_gst").is_none()));
}

#[test]
fn a_voucher_that_is_no_invoice_says_voucher_gst_only_when_it_carries_a_detail() {
    let said = |xml: &str| {
        let rows = parse_agent_rows_reading_gst(
            xml,
            CAPTURED_VOUCHER_COMPANY_GUID,
            GstDetailsShown::Withheld,
            ASKING_VOUCHER_GST,
            StockLines::NotAsked,
        )
        .unwrap();
        rows[0]["voucher_gst"].clone()
    };
    assert!(said(&captured_native_vouchers()).is_null());
    assert!(said(&with_injected_voucher_element("<PLACEOFSUPPLY/>")).is_null());
    let carried = said(&with_injected_voucher_element(
        "<PLACEOFSUPPLY>Maharashtra</PLACEOFSUPPLY>",
    ));
    assert_eq!(carried["place_of_supply"], present("Maharashtra"));
    assert_eq!(carried["party_state"]["state"], "not_reported");
}

#[test]
fn a_party_note_date_that_is_no_date_refuses_the_read() {
    let xml = notes_lab_native_answer().replacen(
        "<VATPARTYTRANSRETURNDATE>20250513<",
        "<VATPARTYTRANSRETURNDATE>13-May-25<",
        1,
    );
    assert_eq!(
        voucher_gst_of(&xml),
        Err(VoucherReadCode::PartyNoteDateInvalid.into())
    );
}

fn dispatch_of(xml: &str) -> Result<Vec<Value>, FailureCode> {
    Ok(parse_agent_rows_reading_gst(
        xml,
        NOTES_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        ASKING_VOUCHER_GST,
        StockLines::NotAsked,
    )?
    .into_iter()
    .map(|mut row| row["dispatch"].take())
    .collect())
}

fn every_dispatch_detail(state: Value) -> Value {
    json!({
        "doc_no": state,
        "dispatched_through": state,
        "destination": state,
        "carrier": state,
        "lading_no": state,
        "lading_date": state,
        "vehicle_no": state,
        "delivery_notes": state,
    })
}

/// What an answer to the request before the Delivery Note list says: each detail `state`, and the
/// notes not reported.
fn dispatch_answered_without_the_list(state: Value) -> Value {
    let mut dispatch = every_dispatch_detail(state);
    dispatch["delivery_notes"] = json!({"state": "not_reported"});
    dispatch
}

/// #2027: the lab's four invoices carry each dispatch element empty and one empty Delivery Note
/// entry, so each says them absent; an answer that holds none of them says not reported.
#[test]
fn each_captured_invoice_says_its_dispatch_details_absent_and_a_read_without_them_not_reported() {
    assert_eq!(
        dispatch_of(&notes_lab_native_answer()).unwrap(),
        vec![every_dispatch_detail(json!({"state": "absent"})); 4]
    );
    assert_eq!(
        dispatch_of(&notes_lab_shipped_answer()).unwrap(),
        vec![every_dispatch_detail(json!({"state": "not_reported"}))]
    );
}

#[test]
fn a_read_that_did_not_ask_returns_no_dispatch_key() {
    let rows = parse_agent_rows_reading_gst(
        &notes_lab_native_answer(),
        NOTES_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        NamedVoucherFields::NOT_ASKED,
        StockLines::NotAsked,
    )
    .unwrap();
    assert!(rows.iter().all(|row| row.get("dispatch").is_none()));
}

#[test]
fn a_voucher_that_is_no_invoice_says_dispatch_only_when_it_carries_a_detail() {
    let said = |xml: &str| {
        parse_agent_rows_reading_gst(
            xml,
            CAPTURED_VOUCHER_COMPANY_GUID,
            GstDetailsShown::Withheld,
            ASKING_VOUCHER_GST,
            StockLines::NotAsked,
        )
        .unwrap()[0]["dispatch"]
            .clone()
    };
    assert!(said(&captured_native_vouchers()).is_null());
    assert!(said(&with_injected_voucher_element("<BASICSHIPPEDBY/>")).is_null());
    let carried = said(&with_injected_voucher_element(
        "<BASICSHIPPEDBY>ROADWAY</BASICSHIPPEDBY>",
    ));
    assert_eq!(carried["dispatched_through"], present("ROADWAY"));
    assert_eq!(carried["doc_no"]["state"], "not_reported");
    assert_eq!(carried["delivery_notes"]["state"], "not_reported");
    assert!(said(&with_injected_voucher_element(
        "<INVOICEDELNOTES.LIST>     </INVOICEDELNOTES.LIST>"
    ))
    .is_null());
    let noted = said(&with_injected_voucher_element(
        "<INVOICEDELNOTES.LIST><BASICSHIPDELIVERYNOTE>DN-9</BASICSHIPDELIVERYNOTE></INVOICEDELNOTES.LIST>",
    ));
    assert_eq!(
        noted["delivery_notes"],
        json!({"state": "present", "value": [
            {"number": present("DN-9"), "date": {"state": "not_reported"}},
        ]})
    );
    assert_eq!(noted["doc_no"]["state"], "not_reported");
}

/// #2027: under `mask_parties` the transporter, the carrier and the vehicle number are masked as a
/// party name is; the other dispatch details, and these three without the setting, stay as the book
/// has them.
#[test]
fn under_mask_parties_the_transporter_carrier_and_vehicle_number_are_masked_and_the_rest_stay() {
    let xml = with_injected_voucher_element(
        "<BASICSHIPDOCUMENTNO>DSP-7</BASICSHIPDOCUMENTNO><BASICSHIPPEDBY>SYN ROADLINES</BASICSHIPPEDBY>\
         <BASICFINALDESTINATION>PUNE</BASICFINALDESTINATION><EICHECKPOST>SYN CARRIERS</EICHECKPOST>\
         <BILLOFLADINGNO>LR-41</BILLOFLADINGNO><BASICSHIPVESSELNO>KA01AB1234</BASICSHIPVESSELNO>",
    );
    let marked: Vec<Value> = parse_agent_rows_reading_gst(
        &xml,
        CAPTURED_VOUCHER_COMPANY_GUID,
        GstDetailsShown::Withheld,
        ASKING_VOUCHER_GST,
        StockLines::NotAsked,
    )
    .unwrap()
    .into_iter()
    .map(mark_voucher_party_names)
    .collect();
    let masked = redact_value(Value::Array(marked.clone()), Redaction::MaskParties);
    let dispatch = &masked[0]["dispatch"];
    for field in ["dispatched_through", "carrier", "vehicle_no"] {
        assert_eq!(dispatch[field]["state"], "present");
        assert_ne!(
            dispatch[field]["value"],
            marked[0]["dispatch"][field]["value"]
        );
    }
    let text = masked.to_string();
    assert!(
        !text.contains("SYN ROADLINES")
            && !text.contains("SYN CARRIERS")
            && !text.contains("KA01AB1234"),
        "{text}"
    );
    for (field, value) in [
        ("doc_no", "DSP-7"),
        ("destination", "PUNE"),
        ("lading_no", "LR-41"),
    ] {
        assert_eq!(dispatch[field], present(value));
    }
    let plain = redact_value(Value::Array(marked), Redaction::None);
    assert_eq!(
        plain[0]["dispatch"]["dispatched_through"],
        present("SYN ROADLINES")
    );
    assert_eq!(plain[0]["dispatch"]["carrier"], present("SYN CARRIERS"));
    assert_eq!(plain[0]["dispatch"]["vehicle_no"], present("KA01AB1234"));
}

const EINVOICE_LAB_COMPANY_GUID: &str = "eb2f5190-292e-4ed8-bfd3-eace839fe699";

const ASKING_E_INVOICE_AND_VOUCHER_GST: NamedVoucherFields = NamedVoucherFields {
    e_invoice: EInvoiceFields::Asked,
    gst: VoucherGstFields::Asked,
};

/// An answer of `fixtures/agent/einvoice-lab-dispatch/PROVENANCE.md`, read as `vouchers` reads it.
fn einvoice_lab_rows(capture: &[u8], fields: NamedVoucherFields) -> Vec<Value> {
    parse_agent_rows_reading_gst(
        &captured_notes_lab(capture),
        EINVOICE_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        fields,
        StockLines::NotAsked,
    )
    .unwrap()
}

fn einvoice_lab_keyed_rows() -> Vec<Value> {
    einvoice_lab_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-dispatch/window-read-dispatch-keyed.utf16le.xml"
        ),
        ASKING_VOUCHER_GST,
    )
}

fn voucher<'a>(rows: &'a [Value], voucher_type: &str, number: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["voucher_type"] == voucher_type && row["voucher_number"] == number)
        .unwrap_or_else(|| panic!("no {voucher_type} {number}"))
}

/// #2027: the window request's own answer, with dispatch details keyed on a Sales invoice and a
/// Credit Note: each says them present with its value, the book's earlier invoices say each absent,
/// and its Payment says none.
#[test]
fn the_captured_keyed_invoice_and_note_say_each_dispatch_detail() {
    let rows = einvoice_lab_keyed_rows();
    assert_eq!(rows.len(), 5);
    let keyed = json!({
        "doc_no": present("DD-72"),
        "dispatched_through": present("ROADWAY"),
        "destination": present("Mysuru"),
        "carrier": present("CARRIER-73"),
        "lading_no": present("LR-74"),
        "lading_date": present("20250403"),
        "vehicle_no": present("KA-75"),
        "delivery_notes": {"state": "not_reported"},
    });
    for (voucher_type, number) in [("Sales", "3"), ("Credit Note", "1")] {
        assert_eq!(voucher(&rows, voucher_type, number)["dispatch"], keyed);
    }
    for number in ["1", "2"] {
        assert_eq!(
            voucher(&rows, "Sales", number)["dispatch"],
            dispatch_answered_without_the_list(json!({"state": "absent"}))
        );
    }
    assert!(voucher(&rows, "Payment", "1").get("dispatch").is_none());
}

/// #2027: in the captured answer, `mask_parties` masks the keyed transporter, carrier and vehicle
/// number and leaves the other details as the book has them.
#[test]
fn under_mask_parties_the_captured_transporter_carrier_and_vehicle_number_are_masked() {
    let marked: Vec<Value> = einvoice_lab_keyed_rows()
        .into_iter()
        .map(mark_voucher_party_names)
        .collect();
    let masked = redact_value(Value::Array(marked), Redaction::MaskParties);
    let text = masked.to_string();
    assert!(
        !text.contains("ROADWAY") && !text.contains("CARRIER-73") && !text.contains("KA-75"),
        "{text}"
    );
    let rows = masked.as_array().unwrap();
    for (voucher_type, number) in [("Sales", "3"), ("Credit Note", "1")] {
        let dispatch = &voucher(rows, voucher_type, number)["dispatch"];
        for field in ["dispatched_through", "carrier", "vehicle_no"] {
            assert_eq!(dispatch[field]["state"], "present");
        }
        assert_eq!(dispatch["doc_no"], present("DD-72"));
        assert_eq!(dispatch["destination"], present("Mysuru"));
        assert_eq!(dispatch["lading_no"], present("LR-74"));
    }
}

/// #2027: the widest read `vouchers` sends with these words, a voucher type with the e-invoice and
/// GST words, captured: both invoices say each dispatch detail absent beside their e-invoice and
/// GST details, and the Payment says none.
#[test]
fn the_captured_class_read_with_e_invoice_says_dispatch_beside_both() {
    let rows = einvoice_lab_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-dispatch/window-read-class-e-invoice-dispatch.utf16le.xml"
        ),
        ASKING_E_INVOICE_AND_VOUCHER_GST,
    );
    assert_eq!(rows.len(), 3);
    for number in ["1", "2"] {
        let sale = voucher(&rows, "Sales", number);
        assert_eq!(
            sale["dispatch"],
            dispatch_answered_without_the_list(json!({"state": "absent"}))
        );
        assert_eq!(sale["voucher_gst"]["place_of_supply"], present("Karnataka"));
    }
    assert_eq!(
        voucher(&rows, "Sales", "1")["e_invoice"]["irn"]["state"],
        "present"
    );
    assert_eq!(
        voucher(&rows, "Sales", "2")["e_invoice"]["irn"]["state"],
        "absent"
    );
    assert!(voucher(&rows, "Payment", "1").get("dispatch").is_none());
}

const EINVOICE_LAB_DELIVERY_NOTES: &[u8] = include_bytes!(
    "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-dispatch/window-read-delivery-notes.utf16le.xml"
);

fn einvoice_lab_delivery_note_answer() -> String {
    captured_notes_lab(EINVOICE_LAB_DELIVERY_NOTES)
}

fn delivery_notes_of(xml: &str) -> Result<Vec<Value>, FailureCode> {
    Ok(parse_agent_rows_reading_gst(
        xml,
        EINVOICE_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        ASKING_VOUCHER_GST,
        StockLines::NotAsked,
    )?
    .into_iter()
    .map(|mut row| row["dispatch"]["delivery_notes"].take())
    .collect())
}

fn delivery_note(number: &str, date: &str) -> Value {
    json!({"number": present(number), "date": present(date)})
}

/// #2027: the window request's own answer, with one Delivery Note keyed on Sales 3 and two on
/// Sales 4: each note is its number and date, in the order keyed; the earlier invoices say their
/// notes and every other detail absent, and the Payment says none.
#[test]
fn the_captured_delivery_notes_come_with_their_dates_in_the_order_keyed() {
    let rows = einvoice_lab_rows(EINVOICE_LAB_DELIVERY_NOTES, ASKING_VOUCHER_GST);
    assert_eq!(rows.len(), 5);
    let notes =
        |number: &str| voucher(&rows, "Sales", number)["dispatch"]["delivery_notes"].clone();
    assert_eq!(
        notes("3"),
        json!({"state": "present", "value": [delivery_note("DN-81", "20250401")]})
    );
    assert_eq!(
        notes("4"),
        json!({"state": "present", "value": [
            delivery_note("DN-82", "20250402"),
            delivery_note("DN-83", "20250401"),
        ]})
    );
    for number in ["1", "2"] {
        assert_eq!(
            voucher(&rows, "Sales", number)["dispatch"],
            every_dispatch_detail(json!({"state": "absent"}))
        );
    }
    assert!(voucher(&rows, "Payment", "1").get("dispatch").is_none());
}

/// #2027: the widest read `vouchers` sends with these words, captured with the same Delivery Notes
/// keyed: each voucher's dispatch details, its notes among them, are the plain read's, beside the
/// e-invoice details.
#[test]
fn the_captured_class_read_with_e_invoice_carries_the_plain_reads_delivery_notes() {
    let widest = einvoice_lab_rows(
        include_bytes!(
            "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-dispatch/window-read-class-e-invoice-delivery-notes.utf16le.xml"
        ),
        ASKING_E_INVOICE_AND_VOUCHER_GST,
    );
    let plain = einvoice_lab_rows(EINVOICE_LAB_DELIVERY_NOTES, ASKING_VOUCHER_GST);
    assert_eq!(widest.len(), 5);
    for (voucher_type, number) in [
        ("Sales", "1"),
        ("Sales", "2"),
        ("Sales", "3"),
        ("Sales", "4"),
        ("Payment", "1"),
    ] {
        assert_eq!(
            voucher(&widest, voucher_type, number)["dispatch"],
            voucher(&plain, voucher_type, number)["dispatch"]
        );
    }
    assert_eq!(
        voucher(&widest, "Sales", "4")["dispatch"]["delivery_notes"]["value"],
        json!([
            delivery_note("DN-82", "20250402"),
            delivery_note("DN-83", "20250401"),
        ])
    );
    assert_eq!(
        voucher(&widest, "Sales", "1")["e_invoice"]["irn"]["state"],
        "present"
    );
}

/// #2027: a Delivery Note's number and date are the book's own, sent as they are under every
/// setting, as `doc_no` is.
#[test]
fn under_mask_parties_the_captured_delivery_notes_stay() {
    let rows = einvoice_lab_rows(EINVOICE_LAB_DELIVERY_NOTES, ASKING_VOUCHER_GST);
    let marked: Vec<Value> = rows.into_iter().map(mark_voucher_party_names).collect();
    let notes = |rows: Value| -> Vec<Value> {
        rows.as_array()
            .unwrap()
            .iter()
            .map(|row| row["dispatch"]["delivery_notes"].clone())
            .collect()
    };
    let masked = notes(redact_value(
        Value::Array(marked.clone()),
        Redaction::MaskParties,
    ));
    assert_eq!(
        masked,
        notes(redact_value(Value::Array(marked), Redaction::None))
    );
    let text = Value::Array(masked).to_string();
    assert!(
        ["DN-81", "DN-82", "DN-83", "20250401", "20250402"]
            .iter()
            .all(|value| text.contains(value)),
        "{text}"
    );
}

#[test]
fn a_read_that_did_not_ask_reads_no_delivery_note() {
    let bad = einvoice_lab_delivery_note_answer().replacen(
        "<BASICSHIPPINGDATE>20250401</BASICSHIPPINGDATE>",
        "<BASICSHIPPINGDATE>1-Apr-25</BASICSHIPPINGDATE>",
        1,
    );
    let rows = parse_agent_rows_reading_gst(
        &bad,
        EINVOICE_LAB_COMPANY_GUID,
        GstDetailsShown::Shown,
        NamedVoucherFields::NOT_ASKED,
        StockLines::NotAsked,
    )
    .unwrap();
    assert!(rows.iter().all(|row| row.get("dispatch").is_none()));
}

#[test]
fn a_delivery_note_date_that_is_no_date_refuses_the_read() {
    let xml = einvoice_lab_delivery_note_answer().replacen(
        "<BASICSHIPPINGDATE>20250401</BASICSHIPPINGDATE>",
        "<BASICSHIPPINGDATE>1-Apr-25</BASICSHIPPINGDATE>",
        1,
    );
    assert_eq!(
        delivery_notes_of(&xml),
        Err(VoucherReadCode::DeliveryNoteDateInvalid.into())
    );
}

/// An entry holds only the number and the date: a note under any other element is refused, not
/// read as no note.
#[test]
fn a_delivery_note_entry_with_an_unmeasured_child_refuses_the_read() {
    let xml = einvoice_lab_delivery_note_answer().replacen(
        "<BASICSHIPDELIVERYNOTE>DN-81</BASICSHIPDELIVERYNOTE>",
        "<DELIVERYNOTENO>DN-81</DELIVERYNOTENO>",
        1,
    );
    assert_eq!(
        delivery_notes_of(&xml),
        Err(VoucherReadCode::DeliveryNoteInvalid.into())
    );
}

/// An entry's number and date are each read once, and hold text only.
#[test]
fn a_repeated_or_nested_delivery_note_element_refuses_the_read() {
    let number = "<BASICSHIPDELIVERYNOTE>DN-81</BASICSHIPDELIVERYNOTE>";
    for changed in [
        format!("{number}{number}"),
        "<BASICSHIPDELIVERYNOTE><NUMBER>DN-81</NUMBER></BASICSHIPDELIVERYNOTE>".to_string(),
    ] {
        let xml = einvoice_lab_delivery_note_answer().replacen(number, &changed, 1);
        assert_eq!(
            delivery_notes_of(&xml),
            Err(VoucherReadCode::DeliveryNoteInvalid.into())
        );
    }
}

#[test]
fn a_lading_date_that_is_no_date_refuses_the_read() {
    let xml = notes_lab_native_answer().replacen(
        "<BILLOFLADINGDATE/>",
        "<BILLOFLADINGDATE>3-Apr-25</BILLOFLADINGDATE>",
        1,
    );
    assert_eq!(
        dispatch_of(&xml),
        Err(VoucherReadCode::LadingDateInvalid.into())
    );
    let dated = notes_lab_native_answer().replacen(
        "<BILLOFLADINGDATE/>",
        "<BILLOFLADINGDATE TYPE=\"Date\">20250403</BILLOFLADINGDATE>",
        1,
    );
    assert_eq!(
        dispatch_of(&dated).unwrap()[0]["lading_date"],
        present("20250403")
    );
}

/// The six are read at the voucher's own level only, and once: the captured siblings that end in
/// the same words stay unread, and a repeated element is refused as any voucher field is.
#[test]
fn voucher_gst_elements_are_read_once_at_the_voucher_level() {
    let xml = notes_lab_native_answer();
    assert!(xml.contains("<CONSIGNEESTATENAME>") && xml.contains("<PLACEOFSUPPLYSTATE"));
    let nested = xml.replacen(
        "<PLACEOFSUPPLY>Maharashtra</PLACEOFSUPPLY>",
        "<PLACEOFSUPPLY/><SOMEWHERE.LIST><PLACEOFSUPPLY>Elsewhere</PLACEOFSUPPLY></SOMEWHERE.LIST>",
        1,
    );
    assert_eq!(
        voucher_gst_of(&nested).unwrap()[0]["place_of_supply"],
        json!({"state": "absent"})
    );
    let repeated = xml.replacen(
        "<PLACEOFSUPPLY>Maharashtra</PLACEOFSUPPLY>",
        "<PLACEOFSUPPLY>Maharashtra</PLACEOFSUPPLY><PLACEOFSUPPLY>Goa</PLACEOFSUPPLY>",
        1,
    );
    assert_eq!(
        voucher_gst_of(&repeated),
        Err(ReadCode::ReadProtocolInvalid.into())
    );
}
