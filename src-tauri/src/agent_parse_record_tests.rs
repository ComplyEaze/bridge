//! bridge#1198, slice 2: a record of what this crate's own XML parsers return today for the
//! response fixtures they read, so that a change of XML library must reproduce it exactly. The
//! protocol crate's record (`crates/bridge-tally-protocol/tests/captured_parse_record.rs`) leaves
//! these fixtures to this one. How the records are made and read: `tests/parse_record/README.md`.
//!
//! One row per (fixture, parser). Each row decodes its fixture as the protocol crate's record
//! does, parses it with fixed arguments copied from the tests that read it, renders the whole
//! result, and compares the rendering with its committed record. A rendering up to
//! [`FULL_RECORD_CAP`] bytes is committed in full; a longer one as its SHA-256 and length. A
//! mismatch names the fixture, the parser and the first differing line, and no more (AGENTS.md
//! P5).
#![allow(
    clippy::disallowed_methods,
    reason = "the test reads and, in its recording mode, writes its own record files"
)]

use std::collections::BTreeSet;
use std::fmt::Debug;
use std::fs;
use std::path::PathBuf;

use bridge_tally_protocol::{decode_tally_xml_response_bytes_limited, ExpectedTallyTextEncoding};
use chrono::NaiveDate;
use sha2::{Digest, Sha256};

use super::failure_code::FailureCode;

use super::{
    parse_agent_changed_rows, parse_agent_rows, parse_agent_rows_withholding,
    parse_all_company_marks, parse_company_high_water, parse_company_marks,
    parse_company_marks_as_answered, parse_import_verification_rows, parse_voucher_census,
    AlterIdSpan,
};
use crate::source_draft_xml::parse_source_xml;

/// A rendering longer than this is recorded as its SHA-256 and length, not in full: the
/// protocol crate's record's cap, as the maintainers chose it on bridge#1404.
const FULL_RECORD_CAP: usize = 128 * 1024;
/// Writes every record from today's parsers. Refused where `CI` is set.
const RECORD_VAR: &str = "BRIDGE_RECORD_PARSES";
/// Writes every full rendering into this directory (outside the repository).
const DUMP_VAR: &str = "BRIDGE_PARSE_RECORD_DUMP";
/// Mismatches listed before the rest are only counted.
const MISMATCHES_SHOWN: usize = 20;

/// The companies the reading tests name, each the GUID its capture carries.
const WR2_LAB: &str = "61c6de69-1748-461c-ad3f-162cb949df9f";
const REGISTER_LAB: &str = "ae1490be-52c5-4544-9ffc-4b7da85f9797";
const NOTES_LAB: &str = "d0b6b9e8-9f2e-4863-b0f1-feac353fd9b0";
const EINVOICE_LAB: &str = "eb2f5190-292e-4ed8-bfd3-eace839fe699";
const GST_LEDGER_LAB: &str = "aae372c5-a894-491c-8843-5532e43d2d2f";
const SHAPE_LAB: &str = "3a6bd6e1-b835-4bff-89dd-8a6af138c346";
/// Row 1381-R1's book, BRIDGE STOCK CREATE LAB (`stock-create-lab/PROVENANCE.md`).
const STOCK_CREATE_LAB: &str = "bac2b5e9-ada9-43c0-b8f8-a2812a813fa1";
const BANKREF_LAB: &str = "8fb5f4db-478d-4084-b1e5-5b8f5d3fef60";
const COST_KEY_LAB: &str = "ddf3a557-704c-4f61-ae8d-46a3380062a1";
const CORPUS_DENSE: &str = "d45bc1b0-e5e3-4261-b3b2-cce3915f42d3";
const BILLTRAIL_LAB: &str = "9ab5002c-e910-4242-83e4-a27cc490600b";
const OUTSTANDINGS_LAB: &str = "49f1fbda-ee59-4a4b-aacf-b45fe32402d7";
const STOCK_LAB: &str = "1edb9b05-8d35-4c0c-9959-dce655730463";
const PILOT_LAB: &str = "6b43e498-430c-4d5c-bfef-d32e2ab93c85";
/// The empty book of the marks capture in `COMPANY_MARKS_EMPTY_CAPTURE_PROVENANCE.md`.
const HANDIMPORT_LAB: &str = "9b5b6d54-4cdb-4b90-9600-cab45ee70c3a";
const READS_LAB: &str = "de2e15f2-6d42-4715-b6e7-b7a95a68abe8";
/// The import lab of the D3, L1, WA1 and post-span captures (`agent_import_ack_tests.rs`'
/// `D3_GUID`, `agent_import_span_identity_tests.rs`' `COMPANY_GUID`).
const IMPORT_LAB: &str = "17a10910-773c-42c6-bd66-7bba9a392536";
/// The line-break ledger capture's company (`agent_import_span_identity_tests.rs`'
/// `LINE_BREAK_COMPANY_GUID`).
const LINE_BREAK_LAB: &str = "224e7f8c-a0aa-45ce-889a-ad4b7fdbe852";
/// The census row's company (`agent_import_ack_tests.rs`' `REVIEW_GUID`).
const REVIEW_LAB: &str = "63292d7c-d541-42e5-aa9d-2ab5f8b993ff";
const FOREX_LAB: &str = "b14e9b2d-8a63-4779-804d-25d59eb787eb";
const FX_72_LAB: &str = "1bb48be5-baba-45b2-90d8-7593244915a9";
const AARAV: &str = "bb8ad19e-6aef-4239-a917-87fec0c6215e";
const BILL_ALLOCATION_LAB: &str = "74d7e825-396a-4667-90b2-83f593f06a36";
const GST_CREDIT_PERIODS_LAB: &str = "46faa869-1208-4119-8961-f28db4df3b8e";
const REOPEN_LAB: &str = "ec4454ae-5c4c-4bfa-b3b0-68182a749689";
/// The class purchase capture's company (`agent_voucher_goods_lines_tests.rs`' `CLASS_PURCHASE_LAB`).
const CLASS_PURCHASE_LAB: &str = "92a7ef97-dd28-4286-b02c-c059fcb8690e";

/// Whether a fixture is evidence of what Tally sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Source {
    Captured,
    /// Authored or derived: recorded because an unusual shape is exactly what a parser change
    /// must be heard on, never as evidence of Tally's behaviour.
    Synthetic,
}

struct Row {
    /// Path from the protocol crate's `tests/fixtures/`.
    fixture: &'static str,
    source: Source,
    /// The parser and a short name for its fixed arguments.
    parser: &'static str,
    parse: fn(&[u8], &str) -> String,
}

fn app_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixtures_dir() -> PathBuf {
    app_dir().join("crates/bridge-tally-protocol/tests/fixtures")
}

fn records_dir() -> PathBuf {
    app_dir().join("tests").join("parse_record")
}

/// The fixture's text, decoded as the protocol crate decodes a response (and as its record does):
/// UTF-16LE when its second byte is zero (with or without a BOM), UTF-8 otherwise.
fn decoded(bytes: &[u8]) -> String {
    let utf16 = bytes.len() >= 2 && (bytes[1] == 0 || bytes.starts_with(&[0xff, 0xfe]));
    let (content_type, expected) = if utf16 {
        (
            "text/xml; charset=utf-16",
            ExpectedTallyTextEncoding::Utf16Le,
        )
    } else {
        ("text/xml; charset=utf-8", ExpectedTallyTextEncoding::Utf8)
    };
    decode_tally_xml_response_bytes_limited(bytes, content_type, expected, bytes.len())
        .expect("every recorded fixture decodes")
        .text
}

/// Whether an error string is one of this crate's codes (`agent_read_protocol_invalid`, ...). A
/// few parser paths pass an error's own text on; that text may be the XML library's, which a new
/// version rewords, so it is recorded as one stable class instead.
fn is_code(error: &str) -> bool {
    error.starts_with(|c: char| c.is_ascii_lowercase())
        && error
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A result whose error is a string: the value's pretty `Debug`, the error's code, or the stable
/// class for any other error text.
fn coded<T: Debug>(result: Result<T, String>) -> String {
    match result {
        Ok(value) => format!("Ok({value:#?})"),
        Err(code) if is_code(&code) => format!("Err({code:?})"),
        Err(_) => "Err(xml library error)".to_string(),
    }
}

/// [`coded`] for a parser whose error is a declared code: the code is recorded as its text, as it
/// was while the parser returned the text itself.
fn coded_failure<T: Debug>(result: Result<T, FailureCode>) -> String {
    coded(result.map_err(|code| code.as_str().to_string()))
}

fn day(yyyymmdd: &str) -> NaiveDate {
    NaiveDate::parse_from_str(yyyymmdd, "%Y%m%d").expect("a date copied from a capture")
}

fn agent_rows(text: &str, guid: &str) -> String {
    coded_failure(parse_agent_rows(text, guid))
}

fn stock_line_rows(text: &str, guid: &str) -> String {
    use super::voucher_parse::{parse_agent_rows_reading_gst, NamedVoucherFields, StockLines};
    coded_failure(parse_agent_rows_reading_gst(
        text,
        guid,
        super::GstDetailsShown::Withheld,
        NamedVoucherFields::NOT_ASKED,
        StockLines::Asked,
    ))
}

/// The `vouchers` rows as a window read that names the three e-invoice words parses them
/// (`include_e_invoice`, §8.2j): composites withheld, each row's `IRN`, `IRNACKNO` and
/// `IRNACKDATE` read.
fn e_invoice_rows(text: &str, guid: &str) -> String {
    use super::voucher_parse::{
        parse_agent_rows_withholding_reading_gst, EInvoiceFields, NamedVoucherFields, StockLines,
        VoucherGstFields,
    };
    coded_failure(parse_agent_rows_withholding_reading_gst(
        text,
        guid,
        super::GstDetailsShown::Withheld,
        NamedVoucherFields {
            e_invoice: EInvoiceFields::Asked,
            gst: VoucherGstFields::NotAsked,
        },
        StockLines::NotAsked,
    ))
}

fn withholding(text: &str, guid: &str) -> String {
    coded_failure(parse_agent_rows_withholding(text, guid))
}

fn verification(text: &str, guid: &str) -> String {
    coded_failure(parse_import_verification_rows(text, guid))
}

/// A one-day census, as the window and census reads ask for it, with no ALTERID span.
fn census(text: &str, on: &str) -> String {
    coded_failure(parse_voucher_census(text, (day(on), day(on)), None).map_err(FailureCode::from))
}

/// A census over a window and one AlterID span, as every census read asks for it (#2145).
fn census_span(text: &str, (from, to): (&str, &str), (after, through): (u64, u64)) -> String {
    coded_failure(
        parse_voucher_census(
            text,
            (day(from), day(to)),
            Some(AlterIdSpan { after, through }),
        )
        .map_err(FailureCode::from),
    )
}

fn high_water(text: &str, guid: &str) -> String {
    coded_failure(parse_company_high_water(text, guid))
}

fn marks(text: &str, guid: &str) -> String {
    coded_failure(parse_company_marks(text, guid))
}

fn all_marks(text: &str) -> String {
    coded_failure(parse_all_company_marks(text))
}

/// A company high-water capture: its three parsers, with the company its test reads.
macro_rules! high_water_rows {
    ($fixture:literal, $guid:ident) => {
        [
            Row {
                fixture: $fixture,
                source: Source::Captured,
                parser: concat!("parse_company_high_water(", stringify!($guid), ")"),
                parse: |_, t| high_water(t, $guid),
            },
            Row {
                fixture: $fixture,
                source: Source::Captured,
                parser: concat!("parse_company_marks(", stringify!($guid), ")"),
                parse: |_, t| marks(t, $guid),
            },
            Row {
                fixture: $fixture,
                source: Source::Captured,
                parser: "parse_all_company_marks",
                parse: |_, t| all_marks(t),
            },
        ]
    };
}

macro_rules! row {
    ($fixture:literal, $parser:literal, $parse:expr) => {
        Row {
            fixture: $fixture,
            source: Source::Captured,
            parser: $parser,
            parse: $parse,
        }
    };
}

fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    // Company high water and marks (`agent_import_ack_tests.rs`,
    // `agent_import_span_identity_tests.rs`, `agent_register_server_tests.rs`; the outstandings,
    // note-day, stock-lab and empty-book captures by the company each carries).
    rows.extend(high_water_rows!(
        "agent/d3-batch-company-high-water.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/stock-create-lab/stock-create-lab-marks.utf16le.xml",
        STOCK_CREATE_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/partial-landing-rows/partial-landing-r0-marks-before.utf16le.xml",
        STOCK_CREATE_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/partial-landing-rows/partial-landing-r0-marks-after.utf16le.xml",
        STOCK_CREATE_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/partial-landing-rows/partial-landing-r1-r2-marks-before.utf16le.xml",
        STOCK_CREATE_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/partial-landing-rows/partial-landing-r1-r2-marks-after.utf16le.xml",
        STOCK_CREATE_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/d3-cancelled-company-high-water.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/l1-reentry-company-high-water.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/wa1-payment-company-high-water.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/amend-now-company-high-water.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/review-lab-company-high-water.utf16le.xml",
        REVIEW_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/review-hand-company-high-water.utf16le.xml",
        REVIEW_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/post-span-company-high-water-after.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/post-span-company-high-water-before.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/post-span-journal-company-high-water-after.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/post-span-journal-company-high-water-before.utf16le.xml",
        IMPORT_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/native-outstandings-detail-high-water.utf16le.xml",
        OUTSTANDINGS_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/register-e2e/native-register-e2e-marks.utf16le.xml",
        REGISTER_LAB
    ));
    rows.extend(high_water_rows!(
        "agent/gst-ledger-l1/s6-03nov-m-1.utf16le.xml",
        GST_LEDGER_LAB
    ));
    rows.extend(high_water_rows!(
        "note-days/shape_lab_company_marks_response.utf16le.xml",
        SHAPE_LAB
    ));
    rows.extend(high_water_rows!(
        "stock-lab-day/stock_lab_taxed_day_company_marks_response.utf16le.xml",
        STOCK_LAB
    ));
    rows.extend(high_water_rows!(
        "company_marks_empty_company_no_voucher_mark_live.utf16le.xml",
        HANDIMPORT_LAB
    ));
    // The same capture as the window reads parse it: the voucher mark kept as answered, so a
    // mark Tally omitted (`None`) is recorded apart from one it sent as 0.
    rows.push(row!(
        "company_marks_empty_company_no_voucher_mark_live.utf16le.xml",
        "parse_company_marks_as_answered(HANDIMPORT_LAB)",
        |_, t| coded_failure(parse_company_marks_as_answered(t, HANDIMPORT_LAB))
    ));
    // Every loaded company's marks (`agent_import_post_location_tests.rs`).
    rows.push(row!(
        "agent/native-company-book-extents.utf16le.xml",
        "parse_all_company_marks",
        |_, t| all_marks(t)
    ));
    // The masters lab's marks after each ledger Create
    // (`agent_master_verdict_tests.rs`).
    for fixture in [
        "agent/masters-m1-marks/marks-00-baseline.utf16le.xml",
        "agent/masters-m1-marks/marks-01-n-0a.utf16le.xml",
        "agent/masters-m1-marks/marks-02-n-0b.utf16le.xml",
        "agent/masters-m1-marks/marks-03-n-a.utf16le.xml",
        "agent/masters-m1-marks/marks-04-n-b.utf16le.xml",
        "agent/masters-m1-marks/marks-05-n-c.utf16le.xml",
        "agent/masters-m1-marks/marks-06-n-d.utf16le.xml",
        "agent/masters-m1-marks/marks-07-n-f.utf16le.xml",
        "agent/masters-m1-marks/marks-08-n-e.utf16le.xml",
        "agent/masters-m1-marks/marks-09-m1-party.utf16le.xml",
        "agent/masters-m1-marks/marks-10-m1-susp.utf16le.xml",
        "agent/masters-m1-marks/marks-11-m1-duty-cgst.utf16le.xml",
        "agent/masters-m1-marks/marks-12-m1-duty-igst.utf16le.xml",
        "agent/masters-m1-marks/marks-13-m1-duty-state.utf16le.xml",
        "agent/masters-m1-marks/marks-14-m1-duty-sgstutgst.utf16le.xml",
        "agent/masters-m1-marks/marks-15-m1-duty-ut.utf16le.xml",
        "agent/masters-m1-marks/marks-16-m1-duty-cess.utf16le.xml",
        "agent/masters-m1-marks/marks-17-q-0.utf16le.xml",
        "agent/masters-m1-marks/marks-18-q-r.utf16le.xml",
        "agent/masters-m1-marks/marks-19-q-a.utf16le.xml",
        "agent/masters-m1-marks/marks-20-q-c0.utf16le.xml",
        "agent/masters-m1-marks/marks-21-q-c.utf16le.xml",
    ] {
        rows.push(Row {
            fixture,
            source: Source::Captured,
            parser: "parse_all_company_marks",
            parse: |_, t| all_marks(t),
        });
    }
    // Voucher censuses, each over the day its capture asked for: the voucher day its provenance
    // gives (D3, L1, WA1, the register end-to-end read), or its paired request's
    // SVFROMDATE/SVTODATE (the note days).
    // The ledger-scoped censuses (#485): the window and span each lab request asked for.
    rows.push(row!(
        "ledger-scoped-vouchers/census-dn-sales-day-span1.answer.utf16le.xml",
        "parse_voucher_census(20250515, span 0 to 8192)",
        |_, t| census_span(t, ("20250515", "20250515"), (0, 8192))
    ));
    rows.push(row!(
        "ledger-scoped-vouchers/census-dn-sales-day-span2.answer.utf16le.xml",
        "parse_voucher_census(20250515, span 8192 to 16384)",
        |_, t| census_span(t, ("20250515", "20250515"), (8192, 16384))
    ));
    rows.push(row!(
        "ledger-scoped-vouchers/census-dn-party-year-span1.answer.utf16le.xml",
        "parse_voucher_census(20250401 to 20260331, span 0 to 8192)",
        |_, t| census_span(t, ("20250401", "20260331"), (0, 8192))
    ));
    rows.push(row!(
        "ledger-scoped-vouchers/movement-dn-party-month.answer.utf16le.xml",
        "parse_agent_rows(CORPUS_DENSE)",
        |_, t| agent_rows(t, CORPUS_DENSE)
    ));
    // The party detail's ledger-scoped read (#1356): the last two census spans of the dense day,
    // the read of that day, and the read of a party's year with the book-wide read it equals.
    rows.push(row!(
        "ledger-filtered-allocations/dense-census-dn-sales-20250515-span3.answer.utf16le.xml",
        "parse_voucher_census(20250515, span 16384 to 24576)",
        |_, t| census_span(t, ("20250515", "20250515"), (16384, 24576))
    ));
    rows.push(row!(
        "ledger-filtered-allocations/dense-census-dn-sales-20250515-span4.answer.utf16le.xml",
        "parse_voucher_census(20250515, span 24576 to 29900)",
        |_, t| census_span(t, ("20250515", "20250515"), (24576, 29900))
    ));
    rows.push(row!(
        "ledger-filtered-allocations/dense-ledger-dn-sales-20250515-entries.answer.utf16le.xml",
        "parse_agent_rows(CORPUS_DENSE)",
        |_, t| agent_rows(t, CORPUS_DENSE)
    ));
    rows.push(row!(
        "ledger-filtered-allocations/billtrail-ledger-p1-fy-entries.answer.utf16le.xml",
        "parse_agent_rows(BILLTRAIL_LAB)",
        |_, t| agent_rows(t, BILLTRAIL_LAB)
    ));
    rows.push(row!(
        "ledger-filtered-allocations/billtrail-window-fy.answer.utf16le.xml",
        "parse_agent_rows(BILLTRAIL_LAB)",
        |_, t| agent_rows(t, BILLTRAIL_LAB)
    ));
    rows.push(row!(
        "agent/d3-batch-voucher-census.utf16le.xml",
        "parse_voucher_census(20260401)",
        |_, t| census(t, "20260401")
    ));
    rows.push(row!(
        "agent/d3-cancelled-voucher-census.utf16le.xml",
        "parse_voucher_census(20260401)",
        |_, t| census(t, "20260401")
    ));
    rows.push(row!(
        "agent/l1-reentry-voucher-census.utf16le.xml",
        "parse_voucher_census(20260617)",
        |_, t| census(t, "20260617")
    ));
    rows.push(row!(
        "agent/wa1-payment-voucher-census.utf16le.xml",
        "parse_voucher_census(20260403)",
        |_, t| census(t, "20260403")
    ));
    rows.push(row!(
        "agent/amend-now-d3-voucher-census.utf16le.xml",
        "parse_voucher_census(20260401, (0, 1829])",
        |_, t| census_span(t, ("20260401", "20260401"), (0, 1829))
    ));
    rows.push(row!(
        "agent/amend-now-wa1-voucher-census.utf16le.xml",
        "parse_voucher_census(20260403, (0, 1829])",
        |_, t| census_span(t, ("20260403", "20260403"), (0, 1829))
    ));
    rows.push(row!(
        "agent/review-lab-batch-voucher-census.utf16le.xml",
        "parse_voucher_census(20260402, (0, 251])",
        |_, t| census_span(t, ("20260402", "20260402"), (0, 251))
    ));
    rows.push(row!(
        "agent/review-lab-payment-voucher-census.utf16le.xml",
        "parse_voucher_census(20260404, (0, 251])",
        |_, t| census_span(t, ("20260404", "20260404"), (0, 251))
    ));
    rows.push(row!(
        "agent/review-hand-voucher-census.utf16le.xml",
        "parse_voucher_census(20260406, (0, 302])",
        |_, t| census_span(t, ("20260406", "20260406"), (0, 302))
    ));
    rows.push(row!(
        "agent/pilot-lab-register/pilot-lab-register-census.utf16le.xml",
        "parse_voucher_census(20260804 to 20260805, (0, 68])",
        |_, t| census_span(t, ("20260804", "20260805"), (0, 68))
    ));
    rows.push(row!(
        "agent/register-e2e/native-register-e2e-census.utf16le.xml",
        "parse_voucher_census(20250903)",
        |_, t| census(t, "20250903")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-03nov-n-1.utf16le.xml",
        "parse_voucher_census(20251103)",
        |_, t| census(t, "20251103")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-04nov-n-1.utf16le.xml",
        "parse_voucher_census(20251104)",
        |_, t| census(t, "20251104")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-05nov-n-1.utf16le.xml",
        "parse_voucher_census(20251105)",
        |_, t| census(t, "20251105")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-06nov-n-1.utf16le.xml",
        "parse_voucher_census(20251106)",
        |_, t| census(t, "20251106")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-07nov-n-1.utf16le.xml",
        "parse_voucher_census(20251107)",
        |_, t| census(t, "20251107")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-08nov-n-1.utf16le.xml",
        "parse_voucher_census(20251108)",
        |_, t| census(t, "20251108")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-10nov-n-1.utf16le.xml",
        "parse_voucher_census(20251110)",
        |_, t| census(t, "20251110")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-11nov-n-1.utf16le.xml",
        "parse_voucher_census(20251111)",
        |_, t| census(t, "20251111")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-12nov-n-1.utf16le.xml",
        "parse_voucher_census(20251112)",
        |_, t| census(t, "20251112")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-13nov-n-1.utf16le.xml",
        "parse_voucher_census(20251113)",
        |_, t| census(t, "20251113")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-14nov-n-1.utf16le.xml",
        "parse_voucher_census(20251114)",
        |_, t| census(t, "20251114")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-15nov-n-1.utf16le.xml",
        "parse_voucher_census(20251115)",
        |_, t| census(t, "20251115")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-16nov-n-1.utf16le.xml",
        "parse_voucher_census(20251116)",
        |_, t| census(t, "20251116")
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-17nov-n-1.utf16le.xml",
        "parse_voucher_census(20251117)",
        |_, t| census(t, "20251117")
    ));
    rows.push(row!(
        "note-days/cancelled_purchase_day_voucher_census_response.utf16le.xml",
        "parse_voucher_census(20250703)",
        |_, t| census(t, "20250703")
    ));
    rows.push(row!(
        "note-days/credit_note_day_voucher_census_response.utf16le.xml",
        "parse_voucher_census(20250429)",
        |_, t| census(t, "20250429")
    ));
    rows.push(row!(
        "note-days/debit_note_day_voucher_census_response.utf16le.xml",
        "parse_voucher_census(20250428)",
        |_, t| census(t, "20250428")
    ));
    rows.push(row!(
        "stock-lab-day/stock_lab_taxed_day_voucher_census_response.utf16le.xml",
        "parse_voucher_census(20250421, span 0 to 3)",
        |_, t| census_span(t, ("20250421", "20250421"), (0, 3))
    ));
    // Import verification and span reads (`agent_import_ack_tests.rs`,
    // `agent_import_index_tests.rs`, `agent_import_span_identity_tests.rs`).
    rows.push(row!(
        "agent/d3-batch-import-verification.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/d3-cancelled-import-verification.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/l1-reentry-import-verification.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/wa1-payment-import-verification.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/amend-now-d3-import-verification.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/amend-now-wa1-import-verification.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/partial-landing-rows/partial-landing-r0-verification-before.utf16le.xml",
        "parse_import_verification_rows(STOCK_CREATE_LAB)",
        |_, t| verification(t, STOCK_CREATE_LAB)
    ));
    rows.push(row!(
        "agent/partial-landing-rows/partial-landing-r0-verification-after.utf16le.xml",
        "parse_import_verification_rows(STOCK_CREATE_LAB)",
        |_, t| verification(t, STOCK_CREATE_LAB)
    ));
    rows.push(row!(
        "agent/partial-landing-rows/partial-landing-r1-r2-verification-before.utf16le.xml",
        "parse_import_verification_rows(STOCK_CREATE_LAB)",
        |_, t| verification(t, STOCK_CREATE_LAB)
    ));
    rows.push(row!(
        "agent/partial-landing-rows/partial-landing-r1-r2-verification-after.utf16le.xml",
        "parse_import_verification_rows(STOCK_CREATE_LAB)",
        |_, t| verification(t, STOCK_CREATE_LAB)
    ));
    rows.push(row!(
        "agent/review-lab-batch-import-verification.utf16le.xml",
        "parse_import_verification_rows(REVIEW_LAB)",
        |_, t| verification(t, REVIEW_LAB)
    ));
    rows.push(row!(
        "agent/review-lab-payment-import-verification.utf16le.xml",
        "parse_import_verification_rows(REVIEW_LAB)",
        |_, t| verification(t, REVIEW_LAB)
    ));
    rows.push(row!(
        "agent/review-hand-import-verification.utf16le.xml",
        "parse_import_verification_rows(REVIEW_LAB)",
        |_, t| verification(t, REVIEW_LAB)
    ));
    rows.push(row!(
        "agent/post-span-alterid-span-read.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/post-span-journal-alterid-span-read.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/post-line-break-ledger-readback.utf16le.xml",
        "parse_import_verification_rows(LINE_BREAK_LAB)",
        |_, t| verification(t, LINE_BREAK_LAB)
    ));
    rows.push(row!(
        "agent/post-span-guid-absent.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    rows.push(row!(
        "agent/post-span-guid-present.utf16le.xml",
        "parse_import_verification_rows(IMPORT_LAB)",
        |_, t| verification(t, IMPORT_LAB)
    ));
    // Agent voucher reads (`agent_voucher_parse_tests.rs`, `agent_register_tests.rs`,
    // `agent_voucher_window_tests.rs`, `agent_bill_trail_tests.rs` and the others that read them).
    rows.push(row!(
        "agent/native-billallocations-wildcard.utf16le.xml",
        "parse_agent_rows(REGISTER_LAB)",
        |_, t| agent_rows(t, REGISTER_LAB)
    ));
    rows.push(row!(
        "agent/native-entry-wildcard-allocations.utf16le.xml",
        "parse_agent_rows(REGISTER_LAB)",
        |_, t| agent_rows(t, REGISTER_LAB)
    ));
    rows.push(row!(
        "agent/native-education-empty-movement-part.utf16le.xml",
        "parse_agent_rows(WR2_LAB)",
        |_, t| agent_rows(t, WR2_LAB)
    ));
    rows.push(row!(
        "agent/native-namespaced-journal.utf16le.xml",
        "parse_agent_rows(WR2_LAB)",
        |_, t| agent_rows(t, WR2_LAB)
    ));
    rows.push(row!(
        "agent/gst-note-fields-lab/native-four-vouchers.utf16le.xml",
        "parse_agent_rows(NOTES_LAB)",
        |_, t| agent_rows(t, NOTES_LAB)
    ));
    rows.push(row!(
        "agent/gst-note-fields-lab/shipped-read-credit-note.utf16le.xml",
        "parse_agent_rows(NOTES_LAB)",
        |_, t| agent_rows(t, NOTES_LAB)
    ));
    rows.push(row!(
        "agent/gst-note-fields-lab/build-read-four-vouchers.utf16le.xml",
        "parse_agent_rows(NOTES_LAB)",
        |_, t| agent_rows(t, NOTES_LAB)
    ));
    rows.push(row!(
        "agent/gst-note-fields-lab/window-read-inter-state-sale.utf16le.xml",
        "parse_agent_rows(NOTES_LAB)",
        |_, t| agent_rows(t, NOTES_LAB)
    ));
    rows.push(row!(
        "agent/gst-note-fields-lab/build-read-class-party-in-karnataka.utf16le.xml",
        "parse_agent_rows(NOTES_LAB)",
        |_, t| agent_rows(t, NOTES_LAB)
    ));
    rows.push(row!(
        "agent/einvoice-lab-dispatch/window-read-dispatch-keyed.utf16le.xml",
        "parse_agent_rows(EINVOICE_LAB)",
        |_, t| agent_rows(t, EINVOICE_LAB)
    ));
    rows.push(row!(
        "agent/einvoice-lab-dispatch/window-read-class-e-invoice-delivery-notes.utf16le.xml",
        "parse_agent_rows(EINVOICE_LAB)",
        |_, t| agent_rows(t, EINVOICE_LAB)
    ));
    rows.push(row!(
        "agent/einvoice-lab-dispatch/window-read-class-e-invoice-dispatch.utf16le.xml",
        "parse_agent_rows(EINVOICE_LAB)",
        |_, t| agent_rows(t, EINVOICE_LAB)
    ));
    rows.push(row!(
        "agent/einvoice-lab-dispatch/window-read-delivery-notes.utf16le.xml",
        "parse_agent_rows(EINVOICE_LAB)",
        |_, t| agent_rows(t, EINVOICE_LAB)
    ));
    rows.push(row!(
        "agent/einvoice-lab-readback/einvoice-day-read.utf16le.xml",
        "parse_agent_rows(EINVOICE_LAB)",
        |_, t| agent_rows(t, EINVOICE_LAB)
    ));
    rows.push(row!(
        "agent/einvoice-lab-readback/einvoice-day-read.utf16le.xml",
        "parse_agent_rows_withholding_reading_gst(EINVOICE_LAB, e-invoice asked)",
        |_, t| e_invoice_rows(t, EINVOICE_LAB)
    ));
    rows.push(row!(
        "agent/class-purchase-lab/item-purchase-common-ledger-off-stock-lines.utf16le.xml",
        "parse_agent_rows_reading_gst(CLASS_PURCHASE_LAB, StockLines::Asked)",
        |_, t| stock_line_rows(t, CLASS_PURCHASE_LAB)
    ));
    rows.push(row!(
        "agent/class-purchase-lab/item-purchase-common-ledger-off.utf16le.xml",
        "parse_agent_rows(CLASS_PURCHASE_LAB)",
        |_, t| agent_rows(t, CLASS_PURCHASE_LAB)
    ));
    rows.push(row!(
        "agent/class-purchase-lab/item-purchase-through-class.utf16le.xml",
        "parse_agent_rows(CLASS_PURCHASE_LAB)",
        |_, t| agent_rows(t, CLASS_PURCHASE_LAB)
    ));
    rows.push(row!(
        "agent/native-three-vouchers.utf16le.xml",
        "parse_agent_rows(WR2_LAB)",
        |_, t| agent_rows(t, WR2_LAB)
    ));
    rows.push(row!(
        "agent/native-register-lab-vouchers-class.utf16le.xml",
        "parse_agent_rows(REGISTER_LAB)",
        |_, t| agent_rows(t, REGISTER_LAB)
    ));
    rows.push(row!(
        "agent/native-vouchers-renamed-purchase-class.utf16le.xml",
        "parse_agent_rows(READS_LAB)",
        |_, t| agent_rows(t, READS_LAB)
    ));
    rows.push(row!(
        "agent/vouchers-reference-date-year-rows.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "agent/native-outstandings-detail-vouchers-window-from-20250420.utf16le.xml",
        "parse_agent_rows(OUTSTANDINGS_LAB)",
        |_, t| agent_rows(t, OUTSTANDINGS_LAB)
    ));
    rows.push(row!(
        "agent/native-outstandings-lab-vouchers-window.utf16le.xml",
        "parse_agent_rows(OUTSTANDINGS_LAB)",
        |_, t| agent_rows(t, OUTSTANDINGS_LAB)
    ));
    rows.push(row!(
        "agent/register-e2e/native-register-e2e-window.utf16le.xml",
        "parse_agent_rows(REGISTER_LAB)",
        |_, t| agent_rows(t, REGISTER_LAB)
    ));
    rows.push(row!(
        "agent/pilot-lab-register/pilot-lab-register-window.utf16le.xml",
        "parse_agent_rows(PILOT_LAB)",
        |_, t| agent_rows(t, PILOT_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-03nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-04nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-05nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-06nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-07nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-08nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-10nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-11nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-12nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-13nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-14nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-15nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-16nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l1/s6-17nov-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "agent/gst-ledger-l3/l3-dec-w-1.utf16le.xml",
        "parse_agent_rows(GST_LEDGER_LAB)",
        |_, t| agent_rows(t, GST_LEDGER_LAB)
    ));
    rows.push(row!(
        "note-days/cancelled_purchase_day_voucher_window_response.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "note-days/credit_note_day_voucher_window_response.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "note-days/debit_note_day_voucher_window_response.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "sales-day/register_window_sales_day_live.utf16le.xml",
        "parse_agent_rows(STOCK_LAB)",
        |_, t| agent_rows(t, STOCK_LAB)
    ));
    rows.push(row!(
        "sales-day/register_window_taxed_sales_day_live.utf16le.xml",
        "parse_agent_rows(STOCK_LAB)",
        |_, t| agent_rows(t, STOCK_LAB)
    ));
    rows.push(row!(
        "stock-lab-day/stock_lab_taxed_day_voucher_window_response.utf16le.xml",
        "parse_agent_rows(STOCK_LAB)",
        |_, t| agent_rows(t, STOCK_LAB)
    ));
    rows.push(row!(
        "unit_a_optional_voucher_live.xml",
        "parse_agent_rows(AARAV)",
        |_, t| agent_rows(t, AARAV)
    ));
    rows.push(row!(
        "voucher_cost_centre_allocations_shape_lab_live.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "voucher_cost_centre_allocations_keyed_payment_live.utf16le.xml",
        "parse_agent_rows(COST_KEY_LAB)",
        |_, t| agent_rows(t, COST_KEY_LAB)
    ));
    rows.push(row!(
        "voucher_cost_centre_allocations_keyed_journal_live.utf16le.xml",
        "parse_agent_rows(COST_KEY_LAB)",
        |_, t| agent_rows(t, COST_KEY_LAB)
    ));
    rows.push(row!(
        "voucher_goods_lines_two_godowns_shape_lab_live.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_credit_note_vouchers_shape_lab_live.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_delivery_note_vouchers_shape_lab_live.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_receipt_note_vouchers_shape_lab_live.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_stock_journal_vouchers_shape_lab_live.utf16le.xml",
        "parse_agent_rows(SHAPE_LAB)",
        |_, t| agent_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_credit_note_inventory_shape_lab_live.utf16le.xml",
        "parse_agent_rows_reading_gst(SHAPE_LAB, StockLines::Asked)",
        |_, t| stock_line_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_delivery_note_inventory_shape_lab_live.utf16le.xml",
        "parse_agent_rows_reading_gst(SHAPE_LAB, StockLines::Asked)",
        |_, t| stock_line_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_receipt_note_inventory_shape_lab_live.utf16le.xml",
        "parse_agent_rows_reading_gst(SHAPE_LAB, StockLines::Asked)",
        |_, t| stock_line_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_stock_journal_inventory_shape_lab_live.utf16le.xml",
        "parse_agent_rows_reading_gst(SHAPE_LAB, StockLines::Asked)",
        |_, t| stock_line_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "stock_movement_mixed_window_stock_lines_shape_lab_live.utf16le.xml",
        "parse_agent_rows_reading_gst(SHAPE_LAB, StockLines::Asked)",
        |_, t| stock_line_rows(t, SHAPE_LAB)
    ));
    rows.push(row!(
        "voucher_contra_hand_keyed_bankref_lab_live.utf16le.xml",
        "parse_agent_rows(BANKREF_LAB)",
        |_, t| agent_rows(t, BANKREF_LAB)
    ));
    rows.push(row!(
        "vouchers_agst_ref_reopen_live.utf16le.xml",
        "parse_agent_rows(BILL_ALLOCATION_LAB)",
        |_, t| agent_rows(t, BILL_ALLOCATION_LAB)
    ));
    rows.push(row!(
        "vouchers_gst_credit_periods_live.utf16le.xml",
        "parse_agent_rows(GST_CREDIT_PERIODS_LAB)",
        |_, t| agent_rows(t, GST_CREDIT_PERIODS_LAB)
    ));
    rows.push(row!(
        "vouchers_settle_then_reopen_live.utf16le.xml",
        "parse_agent_rows(REOPEN_LAB)",
        |_, t| agent_rows(t, REOPEN_LAB)
    ));
    // Foreign-currency reads, which withhold what they cannot read (`agent_voucher_parse_tests.rs`).
    rows.push(row!(
        "agent/vouchers-forex-bill-allocation-20260915.utf16le.xml",
        "parse_agent_rows_withholding(FOREX_LAB)",
        |_, t| withholding(t, FOREX_LAB)
    ));
    rows.push(row!(
        "agent/vouchers-forex-composite-20260915.utf16le.xml",
        "parse_agent_rows_withholding(FOREX_LAB)",
        |_, t| withholding(t, FOREX_LAB)
    ));
    rows.push(row!(
        "agent/vouchers-forex-unspaced-20250401.utf16le.xml",
        "parse_agent_rows_withholding(FX_72_LAB)",
        |_, t| withholding(t, FX_72_LAB)
    ));
    // `ledger_movement` from a several-currency book's first day (#683): its window answers, read
    // by the change feed's parse, which refuses a composite. The movement's own parse, which names
    // each composite entry's ledger, has no row: its rendering would hold the book's rupee amounts,
    // which the merge gate's privacy scan reads as an identifier shape.
    // `the_first_day_windows_parse_each_entry_as_tally_sent_it` in
    // `agent_movement_currency_tests.rs` pins every field of each row it returns for both answers.
    rows.push(row!(
        "agent/movement-forexgroup-book-20250401.utf16le.xml",
        "parse_agent_changed_rows(FX_72_LAB)",
        |_, t| coded_failure(parse_agent_changed_rows(t, FX_72_LAB))
    ));
    rows.push(row!(
        "agent/movement-forexgroup-usd-customer-20250401.utf16le.xml",
        "parse_agent_changed_rows(FX_72_LAB)",
        |_, t| coded_failure(parse_agent_changed_rows(t, FX_72_LAB))
    ));
    // A synthetic voucher-import file, read as bytes (`source_draft_xml_tests.rs`).
    rows.push(Row {
        fixture: "voucher_import_candidate_structure_derived.xml",
        source: Source::Synthetic,
        parser: "parse_source_xml",
        parse: |bytes, _| match parse_source_xml(bytes, "voucher-import-candidate.xml".into()) {
            Ok(value) => format!("Ok({value:#?})"),
            Err(error) => format!("Err({error:?})"),
        },
    });
    rows
}

fn record_stem(row: &Row) -> String {
    let fixture = row.fixture.replace('/', "__");
    let parser: String = row
        .parser
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{fixture}.{parser}")
}

fn render(row: &Row) -> String {
    let bytes = fs::read(fixtures_dir().join(row.fixture))
        .unwrap_or_else(|error| panic!("{}: unreadable: {error}", row.fixture));
    let text = decoded(&bytes);
    let rendering = (row.parse)(&bytes, &text);
    let source = match row.source {
        Source::Captured => "captured",
        Source::Synthetic => "synthetic: not evidence of what Tally sends",
    };
    format!(
        "# fixture: {}\n# parser: {}\n# source: {source}\n{rendering}\n",
        row.fixture, row.parser
    )
}

/// What is committed for a rendering: the rendering itself, or its header lines (the fixture, the
/// parser and the source, which the protocol crate's record check reads) with the SHA-256 and
/// length of the whole rendering.
fn committed_form(rendering: &str) -> (&'static str, String) {
    if rendering.len() <= FULL_RECORD_CAP {
        ("txt", rendering.to_string())
    } else {
        let digest: String = Sha256::digest(rendering.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let header: String = rendering
            .lines()
            .take(3)
            .take_while(|line| line.starts_with("# "))
            .map(|line| format!("{line}\n"))
            .collect();
        (
            "sha256",
            format!("{header}sha256 {digest}\nlength {}\n", rendering.len()),
        )
    }
}

/// The first line at which `want` and `got` differ, each side cut to 160 characters.
fn first_difference(want: &str, got: &str) -> String {
    let cut = |line: Option<&str>| -> String {
        line.map_or_else(
            || "(end)".to_string(),
            |line| line.chars().take(160).collect(),
        )
    };
    let (mut want_lines, mut got_lines) = (want.lines(), got.lines());
    for number in 1.. {
        let (w, g) = (want_lines.next(), got_lines.next());
        if w != g {
            return format!("line {number}: want {:?} / got {:?}", cut(w), cut(g));
        }
        if w.is_none() {
            break;
        }
    }
    "the files differ only in their final newline".to_string()
}

/// A dump directory outside the repository, or none.
fn dump_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os(DUMP_VAR)?);
    let repository = app_dir()
        .join("..")
        .canonicalize()
        .expect("repository root");
    assert!(
        dir.is_absolute() && !dir.starts_with(&repository),
        "{DUMP_VAR} must be an absolute path outside the repository"
    );
    Some(dir)
}

#[test]
fn every_parse_matches_its_record() {
    let recording = std::env::var_os(RECORD_VAR).is_some();
    assert!(
        !(recording && std::env::var_os("CI").is_some()),
        "{RECORD_VAR} writes the records and must not run in CI"
    );
    let dump = dump_dir();
    if let Some(dir) = &dump {
        fs::create_dir_all(dir).expect("dump directory");
    }
    let dir = records_dir();
    let mut stems = BTreeSet::new();
    let mut written = BTreeSet::from(["README.md".to_string()]);
    let mut mismatches = Vec::new();
    for row in &rows() {
        let stem = record_stem(row);
        assert!(
            stems.insert(stem.clone()),
            "two rows share the record {stem}"
        );
        let rendering = render(row);
        if let Some(dump) = &dump {
            fs::write(dump.join(format!("{stem}.txt")), &rendering).expect("dump written");
        }
        let (extension, committed) = committed_form(&rendering);
        let file = format!("{stem}.{extension}");
        let path = dir.join(&file);
        written.insert(file);
        if recording {
            fs::create_dir_all(&dir).expect("records directory");
            fs::write(&path, &committed).expect("record written");
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(want) if want == committed => {}
            Ok(want) => mismatches.push(format!(
                "{} / {}: {}",
                row.fixture,
                row.parser,
                if extension == "txt" {
                    first_difference(&want, &committed)
                } else {
                    format!("hash differs (set {DUMP_VAR} to compare full renderings)")
                }
            )),
            Err(_) => mismatches.push(format!(
                "{} / {}: no record {}",
                row.fixture,
                row.parser,
                path.display()
            )),
        }
    }
    // The directory is exactly the table: a file no row writes is removed when recording and
    // reported otherwise.
    for entry in fs::read_dir(&dir).expect("records directory") {
        let path = entry.expect("entry").path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        if written.contains(&name) {
            continue;
        }
        if recording {
            fs::remove_file(&path).expect("stale record removed");
        } else {
            mismatches.push(format!("{name}: a record no row writes"));
        }
    }
    if recording {
        return;
    }
    let shown: Vec<&String> = mismatches.iter().take(MISMATCHES_SHOWN).collect();
    assert!(
        mismatches.is_empty(),
        "{} parse(s) differ from their records:\n{}{}",
        mismatches.len(),
        shown
            .iter()
            .map(|line| format!("  {line}\n"))
            .collect::<String>(),
        if mismatches.len() > MISMATCHES_SHOWN {
            format!("  … and {} more\n", mismatches.len() - MISMATCHES_SHOWN)
        } else {
            String::new()
        }
    );
}

/// An error string is a code only when it is a lower-case snake-case word; any other text, which
/// a library may have written, is the stable class. A rendering of exactly the cap is kept in
/// full and one byte more is hashed.
#[test]
fn codes_the_class_and_the_cap_are_exact() {
    assert_eq!(
        coded::<()>(Err("agent_read_protocol_invalid".to_string())),
        "Err(\"agent_read_protocol_invalid\")"
    );
    for text in [
        "ill-formed document",
        "Agent",
        "agent_Read",
        "agent read",
        "",
    ] {
        assert_eq!(
            coded::<()>(Err(text.to_string())),
            "Err(xml library error)",
            "{text:?}"
        );
    }
    let at_cap = "x".repeat(FULL_RECORD_CAP);
    assert_eq!(committed_form(&at_cap), ("txt", at_cap.clone()));
    let over = "x".repeat(FULL_RECORD_CAP + 1);
    let (extension, committed) = committed_form(&over);
    assert_eq!(extension, "sha256");
    assert_eq!(
        committed.lines().nth(1),
        Some(format!("length {}", FULL_RECORD_CAP + 1).as_str())
    );
    assert_eq!(
        first_difference("a\nb\nc\n", "a\nB\nc\n"),
        r#"line 2: want "b" / got "B""#
    );
    assert_eq!(
        first_difference(&"y".repeat(200), "z"),
        format!(r#"line 1: want "{}" / got "z""#, "y".repeat(160))
    );
}

/// The partial-landing captures keep the marks and the two created vouchers literal.
#[test]
fn partial_landing_rows_parse_their_captured_marks_and_vouchers() {
    let read = |name: &str| {
        decoded(
            &fs::read(fixtures_dir().join("agent/partial-landing-rows").join(name))
                .expect("captured partial-landing fixture"),
        )
    };
    for name in [
        "partial-landing-r0-marks-before.utf16le.xml",
        "partial-landing-r1-r2-marks-before.utf16le.xml",
    ] {
        let text = read(name);
        assert_eq!(
            parse_company_marks(&text, STOCK_CREATE_LAB),
            Ok((1, 213)),
            "{name}"
        );
        assert_eq!(
            parse_company_high_water(&text, STOCK_CREATE_LAB),
            Ok(serde_json::json!({"altvchid": 1, "altmstid": 213})),
            "{name}"
        );
    }
    for name in [
        "partial-landing-r0-marks-after.utf16le.xml",
        "partial-landing-r1-r2-marks-after.utf16le.xml",
    ] {
        let text = read(name);
        assert_eq!(
            parse_company_marks(&text, STOCK_CREATE_LAB),
            Ok((3, 213)),
            "{name}"
        );
        assert_eq!(
            parse_company_high_water(&text, STOCK_CREATE_LAB),
            Ok(serde_json::json!({"altvchid": 3, "altmstid": 213})),
            "{name}"
        );
    }
    for name in [
        "partial-landing-r0-verification-before.utf16le.xml",
        "partial-landing-r1-r2-verification-before.utf16le.xml",
    ] {
        assert_eq!(
            parse_import_verification_rows(&read(name), STOCK_CREATE_LAB),
            Ok(Vec::new()),
            "{name}"
        );
    }
    for name in [
        "partial-landing-r0-verification-after.utf16le.xml",
        "partial-landing-r1-r2-verification-after.utf16le.xml",
    ] {
        let rows = parse_import_verification_rows(&read(name), STOCK_CREATE_LAB)
            .expect("captured verification parses");
        assert_eq!(rows.len(), 2, "{name}");
        let expected = [
            ("2", 2, "2", "Row 1108-P2 first"),
            ("3", 3, "3", "Row 1108-P2 third"),
        ];
        for (row, (master_id, alter_id, voucher_number, narration)) in rows.iter().zip(expected) {
            assert_eq!(row["master_id"], master_id, "{name}");
            assert_eq!(row["alter_id"], alter_id, "{name}");
            assert_eq!(row["voucher_number"], voucher_number, "{name}");
            assert_eq!(row["voucher_type"], "Journal", "{name}");
            assert_eq!(row["date"], "20250414", "{name}");
            assert_eq!(row["narration"], narration, "{name}");
        }
    }
}
