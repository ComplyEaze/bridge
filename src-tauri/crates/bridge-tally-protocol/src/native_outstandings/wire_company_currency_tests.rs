use super::currency_tests::decode_utf16le;
use super::*;
use crate::native_outstandings::{
    parse_currency_master_list, parse_native_ledger_snapshot_classified,
    render_company_base_currency_request, render_company_currency_request,
    render_company_currency_request_with_originalname,
};
use crate::xml_read_profiles::ValidatedCompanyName;

const COMPANY_CURRENCY_LIVE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/company_currencyname_live.utf16le.xml"
));
const CURRENCY_ORIGINALNAME_FOREX: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/currency_originalname_forex_live.utf16le.xml"
));
const LEDGERS_CURRENCY_FOREX: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/ledgers_currency_forex_live.utf16le.xml"
));
const FOREX_GUID: &str = "b14e9b2d-8a63-4779-804d-25d59eb787eb";
const SHAPE_GUID: &str = "3a6bd6e1-b835-4bff-89dd-8a6af138c346";
const BILLWISE_GUID: &str = "75f7566d-7a4f-431a-9642-e93a9d06d57d";
const VALIDATION_GUID: &str = "c6afd306-00e1-4f51-802a-babe44daddd3";
const FOREX_ROW_GUID: &str = "<GUID TYPE=\"String\">b14e9b2d-8a63-4779-804d-25d59eb787eb</GUID>";
const FOREX_ROW_CURRENCY: &str = "<CURRENCYNAME TYPE=\"String\">\u{20b9}</CURRENCYNAME>";

fn captured() -> String {
    assert_eq!(
        sha256_hex(COMPANY_CURRENCY_LIVE),
        "83ad785d1d7d6f0e42c930ea8585461aeb217f6269987dd700d87c3fe5805def",
        "captured wire bytes changed"
    );
    decode_utf16le(COMPANY_CURRENCY_LIVE)
}

/// The FOREX row of the edited capture, from its opening tag through its
/// closing tag.
fn forex_row(xml: &str) -> &str {
    let start = xml.find("<COMPANY NAME=\"BRIDGE CORPUS FOREX\"").unwrap();
    let end = start + xml[start..].find("</COMPANY>").unwrap() + "</COMPANY>".len();
    &xml[start..end]
}

/// bridge#551: the requests. The currency request every monetary read sends
/// is unchanged; only the classified outstandings read sends the one with
/// `ORIGINALNAME`, and the Company collection is a plain export
/// (TALLY_PROTOCOL_REFERENCE §9.10a.2).
#[test]
fn only_the_classified_read_fetches_originalname() {
    let plain =
        render_company_currency_request(&ValidatedCompanyName::new("Synthetic Company").unwrap());
    assert!(plain.contains("<FETCH>NAME, MAILINGNAME, DECIMALPLACES</FETCH>"));
    assert!(!plain.contains("ORIGINALNAME"));
    assert_eq!(
        render_company_currency_request_with_originalname(
            &ValidatedCompanyName::new("Synthetic Company").unwrap()
        ),
        plain.replace(
            "DECIMALPLACES</FETCH>",
            "DECIMALPLACES, ORIGINALNAME</FETCH>"
        )
    );
    let company =
        render_company_base_currency_request(&ValidatedCompanyName::new("Synthetic & Co").unwrap());
    assert!(company.contains("<TYPE>Company</TYPE><FETCH>NAME, GUID, CURRENCYNAME</FETCH>"));
    assert!(company.contains("<SVCURRENTCOMPANY>Synthetic &amp; Co</SVCURRENTCOMPANY>"));
    assert!(!company.contains("FILTER") && !company.contains("FORMULA"));
}

/// bridge#551: the company's `CURRENCYNAME` is picked by GUID from a
/// collection that lists every loaded company (four synthetic books here), and `CMPINFO`'s
/// `<COMPANY>0</COMPANY>` counter is not a row.
#[test]
fn the_company_currency_name_is_picked_by_guid() {
    let xml = captured();
    assert_eq!(xml.matches("<COMPANY>0</COMPANY>").count(), 1);
    assert_eq!(xml.matches("<COMPANY NAME=").count(), 4);
    for (guid, name) in [
        (FOREX_GUID, "\u{20b9}"),
        (&FOREX_GUID.to_uppercase(), "\u{20b9}"),
        (SHAPE_GUID, "\u{20b9}"),
        (BILLWISE_GUID, "Rs."),
        (VALIDATION_GUID, "\u{20b9}"),
    ] {
        assert_eq!(
            parse_company_currency_name(&xml, guid).as_deref(),
            Ok(name),
            "{guid}"
        );
    }
    assert_eq!(
        parse_company_currency_name(&xml, "00000000-0000-0000-0000-000000000000"),
        Err(NativeOutstandingsError::InvalidResponse(
            "company_currency_row_missing"
        ))
    );
}

/// bridge#551: labelled edits of the captured collection. The value is kept
/// untrimmed; a blank, absent or duplicated value, a GUID answered twice, and a
/// failed `STATUS` are refused.
#[test]
fn the_company_currency_name_fails_closed() {
    let xml = captured();
    let row = forex_row(&xml);
    assert_eq!(row.matches(FOREX_ROW_CURRENCY).count(), 1);
    assert_eq!(row.matches(FOREX_ROW_GUID).count(), 1);
    let with_row = |new_row: &str| xml.replacen(row, new_row, 1);
    let with_currency = |currency: &str| with_row(&row.replace(FOREX_ROW_CURRENCY, currency));

    let padded = with_currency("<CURRENCYNAME TYPE=\"String\"> \u{20b9}</CURRENCYNAME>");
    assert_eq!(
        parse_company_currency_name(&padded, FOREX_GUID).as_deref(),
        Ok(" \u{20b9}")
    );
    for (edit, code) in [
        (
            with_currency("<CURRENCYNAME TYPE=\"String\"></CURRENCYNAME>"),
            "company_currency_name_missing",
        ),
        (
            with_currency("<CURRENCYNAME TYPE=\"String\"> </CURRENCYNAME>"),
            "company_currency_name_missing",
        ),
        (
            with_currency("<CURRENCYNAME/>"),
            "company_currency_name_missing",
        ),
        (with_currency(""), "company_currency_name_missing"),
        (
            with_currency(&format!("{FOREX_ROW_CURRENCY}{FOREX_ROW_CURRENCY}")),
            "company_currency_duplicate_name",
        ),
        (
            with_currency(&format!("{FOREX_ROW_CURRENCY}<CURRENCYNAME/>")),
            "company_currency_duplicate_name",
        ),
        (
            with_row(&format!("{row}\r\n    {row}")),
            "company_currency_row_ambiguous",
        ),
        (
            with_row(&row.replace(FOREX_ROW_GUID, "")),
            "company_currency_guid_missing",
        ),
        (
            with_row(&row.replace(FOREX_ROW_GUID, &format!("{FOREX_ROW_GUID}{FOREX_ROW_GUID}"))),
            "company_currency_duplicate_guid",
        ),
        (
            with_row(&row.replacen(
                "RESERVEDNAME=\"\"",
                "RESERVEDNAME=\"\" RESERVEDNAME=\"\"",
                1,
            )),
            "company_currency_row_malformed_attributes",
        ),
    ] {
        assert_ne!(edit, xml);
        assert_eq!(
            parse_company_currency_name(&edit, FOREX_GUID),
            Err(NativeOutstandingsError::InvalidResponse(code)),
            "{code}"
        );
    }
    assert_eq!(
        parse_company_currency_name(
            &xml.replacen("<STATUS>1</STATUS>", "<STATUS>0</STATUS>", 1),
            FOREX_GUID
        ),
        Err(NativeOutstandingsError::TallyReportedFailure)
    );
    // A missing, self-closing or empty STATUS is no answer (bridge#717).
    for absent in ["", "<STATUS/>", "<STATUS></STATUS>", "<STATUS> </STATUS>"] {
        let silent = xml.replacen("<STATUS>1</STATUS>", absent, 1);
        assert_ne!(silent, xml);
        assert_eq!(
            parse_company_currency_name(&silent, FOREX_GUID),
            Err(NativeOutstandingsError::StatusAbsent),
            "{absent:?}"
        );
        // Cut off after it, the response is unterminated, not absent.
        let cut = xml.find("<STATUS>1</STATUS>").unwrap() + absent.len();
        assert_eq!(
            parse_company_currency_name(&silent[..cut], FOREX_GUID),
            Err(NativeOutstandingsError::InvalidResponse(
                "company_currency_envelope_unterminated"
            )),
            "{absent:?} cut off"
        );
    }
    // An empty body is no envelope at all, not one without a STATUS.
    for empty in ["", " \r\n"] {
        assert_eq!(
            parse_company_currency_name(empty, FOREX_GUID),
            Err(NativeOutstandingsError::InvalidResponse(
                "company_currency_envelope_missing"
            )),
            "{empty:?}"
        );
    }
    // A second STATUS, empty or not and in either order, is refused.
    for repeated in [
        "<STATUS></STATUS><STATUS>1</STATUS>",
        "<STATUS/><STATUS>1</STATUS>",
        "<STATUS>1</STATUS><STATUS/>",
        "<STATUS>1</STATUS><STATUS>1</STATUS>",
    ] {
        let doubled = xml.replacen("<STATUS>1</STATUS>", repeated, 1);
        assert_eq!(
            parse_company_currency_name(&doubled, FOREX_GUID),
            Err(NativeOutstandingsError::InvalidResponse(
                "company_currency_status_repeated"
            )),
            "{repeated:?}"
        );
    }
}

/// bridge#551, from captures only: FOREX's currency read with `ORIGINALNAME`
/// and its company's `CURRENCYNAME` identify the `I₹` master as the base, INR
/// by its mailing name; against it the captured ledger snapshot sets the
/// three `$` ledgers aside. Without the company's name nothing is identified.
#[test]
fn forex_identifies_its_rupee_base_and_sets_its_dollar_ledgers_aside() {
    let currency = decode_utf16le(CURRENCY_ORIGINALNAME_FOREX);
    let masters = parse_currency_master_list(&currency).unwrap();
    assert_eq!(masters.count(), 2);
    assert!(!parse_company_currency(&currency).unwrap().is_inr);
    assert_eq!(masters.identify_base(None), None);

    let name = parse_company_currency_name(&captured(), FOREX_GUID).unwrap();
    let base = masters.identify_base(Some(&name)).unwrap();
    assert_eq!(base.base().name(), "I\u{20b9}");
    assert!(base.is_inr());
    assert_eq!(base.decimal_places(), 2);

    let snapshot = parse_native_ledger_snapshot_classified(
        &decode_utf16le(LEDGERS_CURRENCY_FOREX),
        base.base(),
    )
    .unwrap();
    let foreign = snapshot
        .foreign
        .iter()
        .map(|ledger| (ledger.ledger.as_str(), ledger.currency.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        foreign,
        [
            ("BRIDGE FX DEBTOR A", "$"),
            ("FX USD Debtor 01", "$"),
            ("FX USD Debtor 02", "$")
        ]
    );
    assert_eq!(snapshot.base.len(), 7);
}

/// bridge#551, from captures of two one-master books read with `ORIGINALNAME`
/// in the same session as the Company collection: each company's
/// `CURRENCYNAME` is its master's `ORIGINALNAME` (`Rs.` on Billwise, `₹` on
/// Validation, whose NAME is `I₹`). So the rupee symbol is not the same across
/// INR books, and both are INR by their mailing names.
#[test]
fn one_master_books_name_their_master_by_originalname_and_the_symbol_varies() {
    let company = captured();
    for (bytes, sha256, guid, name, original_name, mailing_name) in [
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/currency_originalname_billwise_live.utf16le.xml"
            ))
            .as_slice(),
            "ce61be9696b678432297c1a5ae676503ce16edac00f2426b68822ddb8c84e254",
            BILLWISE_GUID,
            "Rs.",
            "Rs.",
            "Indian Rupees",
        ),
        (
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/currency_originalname_validation_live.utf16le.xml"
            ))
            .as_slice(),
            "84bb7761903bbc95ce69a9ef6ea3b8b105079f7f57b1d1df2cd768e228f40642",
            VALIDATION_GUID,
            "I\u{20b9}",
            "\u{20b9}",
            "INR",
        ),
    ] {
        assert_eq!(sha256_hex(bytes), sha256, "captured wire bytes changed");
        let xml = decode_utf16le(bytes);
        let masters = crate::native_outstandings::wire::parse_currency_masters(&xml).unwrap();
        let [master] = masters.as_slice() else {
            panic!("{guid}: {masters:?}");
        };
        assert_eq!(
            (
                master.name.as_str(),
                master.original_name.as_deref(),
                master.mailing_name.as_str()
            ),
            (name, Some(original_name), mailing_name)
        );
        assert_eq!(
            parse_company_currency_name(&company, guid).as_deref(),
            Ok(original_name)
        );
        let base = parse_currency_master_list(&xml)
            .unwrap()
            .identify_base(None)
            .unwrap();
        assert_eq!(base.base().name(), name);
        assert!(base.is_inr());
    }
}

/// The `currencies` listing of FOREX, from captures only: both masters in read
/// order, their text as Tally sent it, and the `I₹` master marked as the base
/// its company's `CURRENCYNAME` names. Without that name none is marked.
#[test]
fn forex_lists_both_masters_verbatim_and_marks_the_identified_base() {
    let masters = parse_currency_master_list(&decode_utf16le(CURRENCY_ORIGINALNAME_FOREX)).unwrap();
    let name = parse_company_currency_name(&captured(), FOREX_GUID).unwrap();
    let base = masters.identify_base(Some(&name)).unwrap();
    let listed = masters.listing(Some(&base)).unwrap();
    let rows = listed
        .iter()
        .map(|currency| {
            (
                currency.name(),
                currency.mailing_name(),
                currency.original_name(),
                currency.decimal_places(),
                currency.is_base(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            ("$", Some("USD"), Some("$"), 2, false),
            ("I\u{20b9}", Some("INR"), Some("\u{20b9}"), 2, true),
        ]
    );
    assert!(masters
        .listing(None)
        .unwrap()
        .iter()
        .all(|currency| !currency.is_base()));
}

/// A book with one master lists it as the base; the plain read fetches no
/// `ORIGINALNAME`, so none is listed. From the captured `Rs.` book.
#[test]
fn a_single_master_book_lists_its_master_as_the_base_without_an_original_name() {
    let masters = parse_currency_master_list(&decode_utf16le(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/currency_inr_legacy_live.utf16le.xml"
    ))))
    .unwrap();
    let base = masters.identify_base(None);
    let listed = masters.listing(base.as_ref()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name(), "Rs.");
    assert_eq!(listed[0].mailing_name(), Some("Indian Rupees"));
    assert_eq!(listed[0].original_name(), None);
    assert!(listed[0].is_base());
}

/// CONSTRUCTED from the FOREX capture, one substitution each: text Tally may
/// have lost, or text that hides, is refused with a code naming the field,
/// never listed. `&#4;` is the reference Tally sends that XML forbids
/// (TALLY_PROTOCOL_REFERENCE_ENVIRONMENT_AND_REQUESTS §(a)); the tolerant
/// reader marks it with `U+FFFD`. `?` is how Tally exported a lost `₹`
/// (§(c)).
#[test]
fn lost_or_hidden_text_refuses_the_listing_with_a_code_naming_its_field() {
    let live = decode_utf16le(CURRENCY_ORIGINALNAME_FOREX);
    for (from, to, code) in [
        (
            "<ORIGINALNAME TYPE=\"String\">\u{20b9}</ORIGINALNAME>",
            "<ORIGINALNAME TYPE=\"String\">?</ORIGINALNAME>",
            "currency_original_name_lossy",
        ),
        (
            "<MAILINGNAME TYPE=\"String\">USD</MAILINGNAME>",
            "<MAILINGNAME TYPE=\"String\">U&#4;SD</MAILINGNAME>",
            "currency_mailing_name_lossy",
        ),
        ("NAME=\"I\u{20b9}\"", "NAME=\"I?\"", "currency_name_lossy"),
        (
            "NAME=\"$\"",
            "NAME=\"$\u{202e}\"",
            "currency_name_hidden_text",
        ),
        (
            "<MAILINGNAME TYPE=\"String\">INR</MAILINGNAME>",
            "<MAILINGNAME TYPE=\"String\">IN\u{200b}R</MAILINGNAME>",
            "currency_mailing_name_hidden_text",
        ),
        (
            "<ORIGINALNAME TYPE=\"String\">$</ORIGINALNAME>",
            "<ORIGINALNAME TYPE=\"String\">$\u{2066}</ORIGINALNAME>",
            "currency_original_name_hidden_text",
        ),
    ] {
        assert_eq!(live.matches(from).count(), 1, "{from}");
        let masters = parse_currency_master_list(&live.replace(from, to)).unwrap();
        assert_eq!(
            masters.listing(None),
            Err(NativeOutstandingsError::InvalidResponse(code)),
            "{to}"
        );
    }
}

/// CONSTRUCTED from the FOREX capture with both `CURRENCY` rows removed: a
/// read that lists no master is refused, not shown as an empty list.
#[test]
fn a_read_with_no_master_refuses_the_listing() {
    let live = decode_utf16le(CURRENCY_ORIGINALNAME_FOREX);
    let start = live.find("<CURRENCY ").unwrap();
    let end = live.rfind("</CURRENCY>").unwrap() + "</CURRENCY>".len();
    let none = format!("{}{}", &live[..start], &live[end..]);
    let masters = parse_currency_master_list(&none).unwrap();
    assert_eq!(masters.count(), 0);
    assert_eq!(
        masters.listing(None),
        Err(NativeOutstandingsError::InvalidResponse(
            "currency_masters_none"
        ))
    );
}
