use super::EInvoiceDetails;
use serde_json::{json, Value};

/// The details row 2162-IRN9 imported with invoice `3` on `BRIDGE EINVOICE LAB`, which Tally stored
/// as sent (`lab/2162-irn-import-sheet` at 463fbea9, `I-3.xml`; answers `lab/2162-irn-import-answers`
/// at 9cb3ebd0, `s3r`).
const IRN9_IRN: &str = "c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0c3d4e5f6a7b8c9d0";

/// The lab book's name, as the identity read admits it.
fn lab_company() -> bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName {
    bridge_tally_protocol::xml_read_profiles::ValidatedCompanyName::new("BRIDGE EINVOICE LAB")
        .expect("the lab book's name is one a request can carry")
}

fn irn9() -> EInvoiceDetails {
    serde_json::from_value(json!({"irn": IRN9_IRN, "ack_no": "445566", "ack_date": "2025-04-03"}))
        .expect("IRN9's details parse")
}

fn parsed(value: Value) -> Result<EInvoiceDetails, serde_json::Error> {
    serde_json::from_value(value)
}

/// The three elements are written exactly as row 2162-IRN9's `I-3.xml` carried them after
/// `<ISINVOICE>Yes</ISINVOICE>`, the request Tally stored as sent.
#[test]
fn the_details_render_as_irn9_imported_them() {
    assert_eq!(
        irn9().render(),
        format!(
            "<IRN>{IRN9_IRN}</IRN><IRNACKNO>445566</IRNACKNO><IRNACKDATE>20250403</IRNACKDATE>"
        )
    );
}

/// A saved invoice keeps the details in the form they were given, so the post re-renders the
/// same bytes from the saved batch alone.
#[test]
fn the_details_round_trip_in_the_form_given() {
    let details = irn9();
    let saved = serde_json::to_value(&details).expect("serialises");
    assert_eq!(
        saved,
        json!({"irn": IRN9_IRN, "ack_no": "445566", "ack_date": "2025-04-03"})
    );
    assert_eq!(parsed(saved).expect("reads back"), details);
}

/// Each value is admitted only in its closed form, so nothing a caller types can end the element it
/// is written into; all three are required and nothing else is accepted.
#[test]
fn each_value_outside_its_form_is_refused() {
    let with = |key: &str, value: Value| {
        let mut details = json!({"irn": IRN9_IRN, "ack_no": "445566", "ack_date": "2025-04-03"});
        details[key] = value;
        parsed(details)
    };
    for irn in [
        IRN9_IRN.to_uppercase(),
        IRN9_IRN[..63].to_string(),
        format!("{IRN9_IRN}0"),
        format!("{}g", &IRN9_IRN[..63]),
        format!("{}<", &IRN9_IRN[..63]),
        String::new(),
    ] {
        assert!(with("irn", json!(irn)).is_err(), "{irn}");
    }
    // Twenty digits are the longest accepted; twenty-one are refused.
    let (twenty, twenty_one) = ("1".repeat(20), "1".repeat(21));
    for ack_no in ["", "12a", twenty_one.as_str(), " 445566", "4455-66"] {
        assert!(with("ack_no", json!(ack_no)).is_err(), "{ack_no}");
    }
    assert!(with("ack_no", json!(twenty)).is_ok());
    for ack_date in [
        "20250403",
        "2025-4-3",
        "2025-02-30",
        "2025-13-01",
        "2025/04/03",
        "2025-04-03 10:00",
    ] {
        assert!(with("ack_date", json!(ack_date)).is_err(), "{ack_date}");
    }
    assert!(with("ack_no", json!(445_566)).is_err());
    assert!(parsed(json!({"irn": IRN9_IRN, "ack_no": "445566"})).is_err());
    assert!(parsed(json!({
        "irn": IRN9_IRN, "ack_no": "445566", "ack_date": "2025-04-03", "qr_code": "x"
    }))
    .is_err());
}

/// The approval text shows every detail as it goes into the invoice, inside the dialog's width.
#[test]
fn the_review_lines_show_every_detail() {
    let lines = irn9().review_lines();
    assert_eq!(lines[0], format!("E-invoice IRN: {IRN9_IRN}"));
    assert_eq!(lines[1], "E-invoice ack: 445566 of 2025-04-03");
    assert_eq!(lines[0].chars().count(), 79);
    // The longest acknowledgement, a 20-digit number, is 49 characters: with the longer bill
    // allocation (46) and two spaces, the dialog's line is 97, inside its 100.
    let longest = parsed(json!({
        "irn": IRN9_IRN, "ack_no": "1".repeat(20), "ack_date": "2025-04-03"
    }))
    .expect("parses")
    .review_lines();
    assert_eq!(longest[1].chars().count(), 49);
}

/// The e-invoice read is byte for byte the window request the `vouchers` planner renders for a
/// day with `include_e_invoice` and no voucher type (§8.2j), over the invoice's one date: no new
/// request shape.
#[test]
fn the_e_invoice_read_is_the_measured_vouchers_read_over_one_date() {
    let date = bridge_tally_core::TallyDate::parse("20250403".to_string()).expect("date");
    let company = lab_company();
    let request = crate::agent::invoice_e_invoice_read(&company, &date);
    let asked = crate::agent::NamedVoucherFields {
        e_invoice: crate::agent::EInvoiceFields::Asked,
        gst: crate::agent::VoucherGstFields::NotAsked,
    };
    let shape = crate::agent::VoucherReadShape::EntryWildcard.asking(asked);
    assert_eq!(shape.named_fields(), asked);
    let vouchers_call = shape.render(&company, &date, &date, None);
    assert_eq!(request.as_str(), vouchers_call);
    assert!(vouchers_call.contains(",IRN,IRNACKNO,IRNACKDATE</FETCH>"));
    assert!(vouchers_call.contains("<SVFROMDATE TYPE=\"Date\">20250403</SVFROMDATE>"));
}

/// A captured fixture's text: UTF-16LE, with its byte order mark dropped if it has one.
fn utf16le(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xff, 0xfe]).unwrap_or(bytes);
    String::from_utf16(
        &bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .expect("UTF-16LE")
}

/// The request row 2440-ED sent to `BRIDGE EINVOICE LAB` for 3 April 2025 is byte for byte the
/// e-invoice read this build renders for that book and day, so the answer below is the answer to
/// this read (`einvoice-lab-readback/PROVENANCE.md`).
#[test]
fn the_captured_request_is_the_e_invoice_read() {
    let date = bridge_tally_core::TallyDate::parse("20250403".to_string()).expect("date");
    let company = lab_company();
    let request = crate::agent::invoice_e_invoice_read(&company, &date);
    let sent = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-readback/einvoice-day-read.request.utf16le.xml"
    ));
    assert_eq!(request.as_str(), sent);
}

/// The rows of Tally's answer to that request on `BRIDGE EINVOICE LAB` (row 2440-ED, captured):
/// Sales `1` keyed with details, Sales `2` with the three elements empty, and a Payment, read by
/// the e-invoice read's own parse.
fn captured_rows() -> Vec<Value> {
    let xml = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-readback/einvoice-day-read.utf16le.xml"
    ));
    super::read_rows(&xml, "eb2f5190-292e-4ed8-bfd3-eace839fe699")
        .expect("the captured answer parses")
}

/// Sales `1`'s details as that answer carries them, typed on Tally's screen.
fn keyed() -> EInvoiceDetails {
    parsed(json!({
        "irn": "a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8",
        "ack_no": "112233",
        "ack_date": "2025-04-03"
    }))
    .expect("the keyed details parse")
}

const SALES_1: &str = "eb2f5190-292e-4ed8-bfd3-eace839fe699-00000001";
const SALES_2: &str = "eb2f5190-292e-4ed8-bfd3-eace839fe699-00000002";

/// The invoice whose details the answer holds, found by its GUID in any case, has no difference.
#[test]
fn details_read_back_as_sent_have_no_difference() {
    let rows = captured_rows();
    assert!(keyed().readback_differences(&rows, SALES_1).is_empty());
    assert!(keyed()
        .readback_differences(&rows, &SALES_1.to_uppercase())
        .is_empty());
}

/// Each element whose text is not the one sent is named, and only that one.
#[test]
fn each_element_read_back_otherwise_is_a_difference() {
    let rows = captured_rows();
    let changed = |key: &str, value: &str| {
        let mut details = serde_json::to_value(keyed()).expect("serialises");
        details[key] = json!(value);
        parsed(details).expect("parses")
    };
    assert_eq!(
        changed("irn", IRN9_IRN).readback_differences(&rows, SALES_1),
        ["IRN"]
    );
    assert_eq!(
        changed("ack_no", "445566").readback_differences(&rows, SALES_1),
        ["IRNACKNO"]
    );
    assert_eq!(
        changed("ack_date", "2025-04-04").readback_differences(&rows, SALES_1),
        ["IRNACKDATE"]
    );
}

/// Sales `1`'s three details as the captured answer holds them: element, row key, text.
const KEYED_TEXT: [(&str, &str, &str); 3] = [
    (
        "IRN",
        "irn",
        "a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8a1b2c3d4e5f6a7b8",
    ),
    ("IRNACKNO", "ack_no", "112233"),
    ("IRNACKDATE", "ack_date", "20250403"),
];

/// The captured answer with one space put before and one after the text of one element of
/// Sales `1`. Tally's own answer holds no such spaces; this is the case the comparison must not
/// pass.
fn captured_answer_padding(element: &str, text: &str) -> String {
    let xml = utf16le(include_bytes!(
        "../crates/bridge-tally-protocol/tests/fixtures/agent/einvoice-lab-readback/einvoice-day-read.utf16le.xml"
    ));
    let plain = format!(">{text}</{element}>");
    assert_eq!(xml.matches(&plain).count(), 1);
    xml.replacen(&plain, &format!("> {text} </{element}>"), 1)
}

/// Spaces returned around any of the three values are part of the value the read-back compares.
#[test]
fn spaces_around_each_returned_detail_are_a_difference() {
    let differences = KEYED_TEXT.map(|(element, _, text)| {
        let padded = captured_answer_padding(element, text);
        let rows = super::read_rows(&padded, "eb2f5190-292e-4ed8-bfd3-eace839fe699")
            .expect("the padded answer parses");
        keyed().readback_differences(&rows, SALES_1)
    });
    assert_eq!(
        differences,
        [
            vec!["IRN".to_string()],
            vec!["IRNACKNO".to_string()],
            vec!["IRNACKDATE".to_string()]
        ]
    );
}

/// The `vouchers` tool's parse of the same padded answers is unchanged: it returns each value
/// without the spaces, as it did before the read-back kept them.
#[test]
fn the_vouchers_tool_still_returns_each_padded_detail_without_its_spaces() {
    for (element, key, text) in KEYED_TEXT {
        let padded = captured_answer_padding(element, text);
        let rows = crate::agent::parse_agent_rows_withholding_reading_gst(
            &padded,
            "eb2f5190-292e-4ed8-bfd3-eace839fe699",
            crate::agent::GstDetailsShown::Withheld,
            crate::agent::NamedVoucherFields::E_INVOICE_ONLY,
            crate::agent::StockLines::NotAsked,
        )
        .expect("the padded answer parses");
        let sales_1 = rows
            .iter()
            .map(|row| row.row())
            .find(|row| row["guid"] == SALES_1)
            .expect("Sales 1");
        assert_eq!(
            sales_1["e_invoice"][key],
            json!({"state": "present", "value": text}),
            "{element}"
        );
    }
}

/// An element Tally sent empty, as on the invoice without details, is never equal to a value sent.
#[test]
fn an_empty_element_is_a_difference() {
    assert_eq!(
        keyed().readback_differences(&captured_rows(), SALES_2),
        ["IRN", "IRNACKNO", "IRNACKDATE"]
    );
}

/// A row that says nothing of the three (a read that did not name them) is never equal either.
#[test]
fn a_row_without_the_details_is_a_difference() {
    let rows = captured_rows()
        .into_iter()
        .map(|mut row| {
            row.as_object_mut().expect("object").remove("e_invoice");
            row
        })
        .collect::<Vec<_>>();
    assert_eq!(
        keyed().readback_differences(&rows, SALES_1),
        ["IRN", "IRNACKNO", "IRNACKDATE"]
    );
}

/// No row with the GUID, or more than one, is a difference of its own, never a pass.
#[test]
fn a_missing_or_repeated_voucher_is_a_difference() {
    let rows = captured_rows();
    assert_eq!(
        keyed().readback_differences(&rows, "eb2f5190-292e-4ed8-bfd3-eace839fe699-00000009"),
        ["e_invoice_not_found"]
    );
    assert_eq!(
        keyed().readback_differences(&[], SALES_1),
        ["e_invoice_not_found"]
    );
    let twice = rows.iter().chain(rows.iter()).cloned().collect::<Vec<_>>();
    assert_eq!(
        keyed().readback_differences(&twice, SALES_1),
        ["e_invoice_not_unique"]
    );
}
