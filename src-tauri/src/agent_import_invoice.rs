//! GST invoices on the import path. Sales first; Purchase takes the same core.
//!
//! An invoice is not a Journal with a name: it is an invoice view whose party
//! leg carries a bill allocation, and Tally files it into the sales register
//! and the GST returns by what the voucher and its ledgers say. Everything
//! here is parsed at the edge into one of two states: the input a caller may
//! send (`InvoiceDetail` without `observed`) and the state the build saved
//! (`observed` filled from Tally). A caller can never supply `observed`.
//!
//! The pure parts live here and touch no Tally: structural validation, the
//! GSTIN check, the classification of each leg from what the masters say
//! (never from a ledger's name: duty heads, reserved groups), the arithmetic,
//! and the rendering. The reads that fill `LedgerFacts` belong to the build.

use super::super::failure_code::FailureCode;
use super::super::failure_code::ImportBuildCode;
use super::super::failure_code::InvoiceInputCode;
use super::super::failure_code::InvoiceItemLineCode;
use super::super::failure_code::InvoiceJudgeCode;
use super::super::failure_code::InvoiceMastersCode;
use super::super::failure_code::InvoiceReadCode;
use super::super::failure_code::InvoiceReadbackCode;
use super::super::failure_code::InvoiceRefusalCode;
use super::super::failure_code::InvoiceRegistrationCode;
use super::super::failure_code::PurchaseRefusalCode;
use super::super::failure_code::ReadCode;
use super::{xml_escape, EntrySide, ImportEntry, ImportVoucher, InvoiceClass, InvoiceReference};
use crate::tally::approved_import::{
    ApprovedImportAdmissionError, InvoiceAnswers, InvoicePrecheckInput, InvoiceReadPlan,
    SupplierBillAnswer, SupplierBillSend,
};
use bridge_tally_core::TallyDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[path = "agent_import_invoice_e_invoice.rs"]
mod e_invoice;
#[path = "agent_import_invoice_scope.rs"]
mod scope;
#[path = "agent_import_supplier_bills.rs"]
mod supplier_bills;
#[path = "agent_import_invoice_wire.rs"]
mod wire;

pub(in crate::agent) use e_invoice::EInvoiceDetails;

#[cfg(test)]
pub(super) use wire::HsnWarning;
/// The request builders the sealed read profiles wrap.
pub(in crate::agent) use wire::{
    render_company_registration_request, render_group_hsn_request, render_invoice_readback_request,
    render_invoice_window_numbers_request, render_ledger_rates_request_for_ledgers,
    render_voucher_types_request, VoucherTypeGuid,
};
// Retired from the build (#2162 item 11), and kept for the tests that pin its
// bytes: the request-byte table of #2417 imports it from here. Until that
// table lands nothing on this path uses it, hence the allow.
#[cfg(test)]
#[allow(unused_imports)]
pub(in crate::agent) use wire::render_invoice_number_request;

/// What an invoice voucher carries besides its entries.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct InvoiceDetail {
    /// The voucher type the invoice is filed under, by its display name in
    /// this book. A book can hold several types of one class (a Sales type
    /// and another Sales-class type, for one), so Bridge never picks one: the
    /// caller names it and the build checks the name against Tally.
    pub(super) voucher_type_name: String,
    /// The state the supply is made in, as Tally names it.
    pub(super) place_of_supply: String,
    /// The ledger carrying a round off, when the invoice total is rounded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) round_off_ledger: Option<String>,
    /// The e-invoice details the portal already registered for this invoice, written into the
    /// import as given; absent for an invoice that has none. A saved invoice without them
    /// serialises exactly as before they existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) e_invoice: Option<EInvoiceDetails>,
    /// The Sales invoice a Credit Note or Debit Note adjusts: required on a
    /// note and refused on a Sales invoice. A saved Sales invoice has none and
    /// serialises exactly as before it existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) original_invoice: Option<OriginalInvoice>,
    /// The date of the supplier's bill a Purchase records, whose number is the
    /// voucher's `reference` (section 9.19: `REFERENCEDATE`): required on a
    /// Purchase and refused on every other invoice. Taken as a voucher's own
    /// date is and kept as `YYYYMMDD`. An invoice without one serialises
    /// exactly as before it existed (#628).
    #[serde(
        default,
        deserialize_with = "caller_date_opt",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) supplier_bill_date: Option<TallyDate>,
    /// Filled by the build from what Tally returned; refused when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) observed: Option<InvoiceObserved>,
}

/// The Sales invoice a note adjusts, by its number and date: what the note's
/// `REFERENCE` and `REFERENCEDATE` carry (rows 2346-CD and 2346-N134 sent
/// exactly these and read them back as sent). Both are parsed at the edge: a
/// number outside GST rule 46(b)'s alphabet, or a date that is not a calendar
/// date, is input that does not match the schema. The date is taken as a
/// voucher's own date is, `YYYY-MM-DD` or `YYYYMMDD`, and kept as `YYYYMMDD`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct OriginalInvoice {
    pub(super) number: InvoiceNumber,
    #[serde(deserialize_with = "caller_date")]
    pub(super) date: TallyDate,
}

/// A date as a caller writes a voucher's date (`normalized_date`).
fn caller_date<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<TallyDate, D::Error> {
    let text = String::deserialize(deserializer)?;
    super::super::normalized_date(&text)
        .map_err(|_| serde::de::Error::custom("the original invoice's date is not a date"))
}

/// A date as a caller writes a voucher's date, when the field is present.
fn caller_date_opt<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<TallyDate>, D::Error> {
    let text = String::deserialize(deserializer)?;
    super::super::normalized_date(&text)
        .map(Some)
        .map_err(|_| serde::de::Error::custom("the supplier's bill date is not a date"))
}

/// What the build observed in Tally for this invoice, saved so a post
/// re-renders and re-checks from the saved batch alone.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct InvoiceObserved {
    /// The GUID of the named voucher type, as the build read it.
    pub(super) voucher_type_guid: String,
    /// The party's GSTIN in force on the invoice date; none for an
    /// unregistered customer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) party_gstin: Option<String>,
    /// The state written on the voucher: the GSTIN's state for a registered
    /// customer, the place of supply for an unregistered one.
    pub(super) party_state: String,
    /// What the voucher says of the party's registration: `Regular` or
    /// `Unregistered/Consumer`.
    pub(super) party_registration_type: String,
    /// Whether the party ledger is bill-wise; a New Ref is written only then.
    pub(super) party_bill_wise: bool,
    /// The company's own state, which the supply must be made in (v0 posts
    /// only the intra-state CGST plus state-tax shape).
    pub(super) company_state: String,
    /// The ledgers the build classified as the invoice's sales lines, in entry
    /// order: the read-back judges the HSN/SAC Tally used on these legs only.
    /// A batch saved before they were recorded has none, which the read-back
    /// reports as `invoice_not_observed`.
    #[serde(default)]
    pub(super) sales_ledgers: Vec<String>,
    /// What looks unusual about the HSN/SAC each sales ledger resolved to,
    /// by ledger name then rule: shown to the person approving and returned
    /// with the build and the post. Never a refusal. Not written when there
    /// is none, so a build without this field still reads such a batch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) hsn_warnings: Vec<wire::HsnWarning>,
    /// The months of a Purchase's supplier-bill check that were too large to
    /// read whole and were read only for the vouchers touching the supplier's
    /// ledger (#628), each by its first day (YYYYMMDD), in order: shown to the
    /// person approving and returned with the build and the post. Not written
    /// when there is none, so a batch without this field still reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) supplier_ledger_months: Vec<String>,
}

/// The tax head a ledger carries, as the compliance read reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DutyHead {
    Cgst,
    /// `state_tax` and `sgst_utgst` are two spellings of the state head.
    State,
    Igst,
    Cess,
    /// Any head this build does not take (a union territory tax, say).
    Other,
    NotTax,
}

/// What the ledger's dated GST registration says on the invoice date. Each
/// state is positive evidence of one kind; absence of an answer is its own
/// state and never reads as "unregistered".
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum GstinEvidence {
    /// A GSTIN in force on the date.
    InForce(String),
    /// A registration entry in force on the date that names no GSTIN.
    NoneInForce,
    /// The ledger has dated registration entries and none applies on the date
    /// (the first starts later): nothing is known of that day.
    NoEntryInForce,
    /// Only the flat field names a GSTIN: no dated entry says what kind of
    /// registration it is.
    FlatFieldOnly,
    /// The history was unreadable, or the flat field and the history name
    /// different GSTINs: neither is chosen.
    Unsettled,
    /// Tally returned nothing about registration (no history, no flat field).
    NotReported,
}

/// What the masters say about one ledger an invoice names.
#[derive(Clone, Debug)]
pub(super) struct LedgerFacts {
    /// Reserved names of the ledger's groups, nearest first, only when the
    /// chain resolved to the root. Empty when it did not.
    pub(super) reserved_groups: Vec<String>,
    /// The same groups' own names, nearest first, under the same rule: the
    /// chain the HSN/SAC check walks.
    pub(super) group_names: Vec<String>,
    pub(super) duty_head: DutyHead,
    pub(super) gstin: GstinEvidence,
    pub(super) registration_type: Option<String>,
    /// `None` when the bill-wise read did not return this ledger.
    pub(super) bill_wise: Option<bool>,
    /// What the rate listing says of this ledger; `None` when it did not
    /// return the ledger.
    pub(super) rates: Option<wire::LedgerRateRow>,
}

impl LedgerFacts {
    fn under(&self, group: &str) -> bool {
        self.reserved_groups
            .iter()
            .any(|reserved| normalize(reserved) == normalize(group))
    }
}

fn normalize(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// How each entry of a Sales invoice was classified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct InvoiceRoles {
    pub(super) party: usize,
    pub(super) sales: Vec<usize>,
    pub(super) cgst: usize,
    pub(super) state_tax: usize,
    pub(super) round_off: Option<usize>,
}

/// Why an invoice was refused: one stable code, and the ledger or value it
/// concerns, so a caller fixes every defect at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct InvoiceRefusal {
    pub(super) code: FailureCode,
    pub(super) detail: RefusalDetail,
}

/// What a refusal concerns. A ledger's name identifies a party, so it is its
/// own case and is written through the party marker: refusal details follow
/// the masking setting like every other ledger name this tool returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RefusalDetail {
    Nothing,
    Ledger(String),
    /// A count, a state, a voucher type, an invoice number or a batch id:
    /// never a ledger.
    Value(String),
    /// `invoice_number_control_missing`: the control's batch (the detail a
    /// caller reads), and what the answer that should have shown it held
    /// instead (#2162 item 13), so the cause stays measurable.
    ControlMissing(Box<ControlMissing>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ControlMissing {
    pub(super) batch_id: String,
    pub(super) number: String,
    pub(super) date: String,
    miss: wire::ControlMiss,
}

impl ControlMissing {
    fn to_json(&self) -> serde_json::Value {
        let guid = match &self.miss.guid {
            None => serde_json::json!("not_recorded"),
            Some(wire::GuidSeen::NotSeen) => serde_json::json!("not_seen"),
            Some(wire::GuidSeen::Seen {
                number,
                date,
                voucher_type,
            }) => serde_json::json!({
                "seen_as": {"voucher_number": number, "date": date, "voucher_type": voucher_type}
            }),
        };
        serde_json::json!({
            "voucher_number": self.number,
            "date": self.date,
            "sales_rows_in_answer": self.miss.sales_rows,
            "guid_in_answer": guid,
        })
    }
}

impl InvoiceRefusal {
    /// The refusal as a caller reads it: its code, what it concerns, and the
    /// next step where the code has one (the invoice-number codes name GST
    /// rule 46(b)).
    pub(super) fn to_json(&self) -> serde_json::Value {
        let detail = match &self.detail {
            RefusalDetail::Nothing => serde_json::json!(""),
            RefusalDetail::Ledger(name) => {
                serde_json::json!(super::super::party_name(name.as_str()))
            }
            RefusalDetail::Value(text) => serde_json::json!(text),
            RefusalDetail::ControlMissing(missing) => serde_json::json!(missing.batch_id),
        };
        let mut value = serde_json::json!({"code": self.code.as_str(), "detail": detail});
        if let RefusalDetail::ControlMissing(missing) = &self.detail {
            value["control"] = missing.to_json();
        }
        if let Some(remediation) = super::super::refusal_remediation(self.code.as_str()) {
            value["remediation"] = serde_json::json!(remediation);
        }
        value
    }
}

fn refuse(code: impl Into<FailureCode>) -> InvoiceRefusal {
    InvoiceRefusal {
        code: code.into(),
        detail: RefusalDetail::Nothing,
    }
}

fn refuse_ledger(code: impl Into<FailureCode>, ledger: &str) -> InvoiceRefusal {
    InvoiceRefusal {
        code: code.into(),
        detail: RefusalDetail::Ledger(ledger.to_string()),
    }
}

fn refuse_value(code: impl Into<FailureCode>, value: impl Into<String>) -> InvoiceRefusal {
    InvoiceRefusal {
        code: code.into(),
        detail: RefusalDetail::Value(value.into()),
    }
}

/// A Purchase refused because its bill could not be checked against `month`'s
/// answer (#628), naming the month and why.
fn supplier_bills_not_checked(
    month: &crate::agent::read_profiles::CalendarMonth,
    reason: &str,
) -> InvoiceRefusal {
    refuse_value(
        PurchaseRefusalCode::SupplierBillsNotChecked,
        month_detail(month.first(), month.last(), reason),
    )
}

/// The month a supplier-bill refusal names, and why, as the build and the
/// queue both word it.
fn month_detail(first: &TallyDate, last: &TallyDate, reason: &str) -> String {
    format!("{} to {}: {reason}", first.as_str(), last.as_str())
}

/// A supplier-bill month read that failed in transport (#628) on one of the
/// two limits that mean the month asked for more than one read can carry
/// (`is_window_too_large_code`): the bill cannot be checked, which refuses the
/// Purchase under its own code, naming the month and the limit. Over the
/// response cap the month is too large to check
/// (`supplier_bills_month_too_large`); past the per-leg deadline it was too
/// slow this time (`supplier_bills_month_too_slow`), which a busy Tally can
/// also cause. Any other failure stays the read's own.
fn supplier_bill_read_failed(
    month: &crate::agent::read_profiles::CalendarMonth,
    sent: SupplierBillSend,
    failure: super::super::ToolFailure,
) -> InvoiceAdmission {
    match window_failure_reason(sent, &failure.code) {
        Some(reason) => InvoiceAdmission::Refused(vec![supplier_bills_not_checked(month, &reason)]),
        None => InvoiceAdmission::Failed(failure),
    }
}

/// Why a supplier-bill month whose read `sent` failed in transport with
/// `code` was not checked, `None` for a failure that is not one of the two
/// limits. A month read for the supplier's ledger alone, because it was too
/// large to read whole, is refused under the same reason, saying that read
/// failed.
fn window_failure_reason(sent: SupplierBillSend, code: &str) -> Option<String> {
    if !super::super::is_window_too_large_code(code) {
        return None;
    }
    let reason = if code == bridge_tally_transport::TallyTransportError::RequestTimedOut.safe_code()
    {
        "supplier_bills_month_too_slow"
    } else {
        "supplier_bills_month_too_large"
    };
    Some(match sent {
        SupplierBillSend::Month => format!("{reason} ({code})"),
        SupplierBillSend::SupplierLedger => format!("{reason} (supplier's ledger read: {code})"),
    })
}

/// The queue's rule for a Purchase's supplier-bill month (#628), the build's
/// own: before the month is sent, which read the size its number month
/// predicts asks for (`MonthBound::send`), or a refusal; after the read it sent
/// failed in transport, whether that failure is one of the two limits
/// (`window_failure_reason`). A refusal names the month and why, as the
/// build's does.
pub(super) fn queued_supplier_bill(
    read: &crate::tally::approved_import::SupplierBillRead,
    step: crate::tally::approved_import::SupplierBillStep<'_>,
) -> Result<SupplierBillSend, ApprovedImportAdmissionError> {
    use crate::tally::approved_import::SupplierBillStep;
    let refused = |reason: &str| ApprovedImportAdmissionError::SupplierBillsNotChecked {
        detail: month_detail(&read.first, &read.last, reason),
    };
    match step {
        SupplierBillStep::Unsent(number) => {
            let ledger = read
                .supplier_ledger
                .as_ref()
                .map(|_| ())
                .map_err(|code| *code);
            supplier_bills::month_bound(number)
                .send(ledger)
                .map_err(|reason| refused(&reason.detail()))
        }
        SupplierBillStep::Failed { sent, code } => match window_failure_reason(sent, code) {
            Some(reason) => Err(refused(&reason)),
            None => Ok(sent),
        },
    }
}

/// GST state codes and the names Tally uses for them.
const STATES: &[(&str, &str)] = &[
    ("01", "Jammu & Kashmir"),
    ("02", "Himachal Pradesh"),
    ("03", "Punjab"),
    ("04", "Chandigarh"),
    ("05", "Uttarakhand"),
    ("06", "Haryana"),
    ("07", "Delhi"),
    ("08", "Rajasthan"),
    ("09", "Uttar Pradesh"),
    ("10", "Bihar"),
    ("11", "Sikkim"),
    ("12", "Arunachal Pradesh"),
    ("13", "Nagaland"),
    ("14", "Manipur"),
    ("15", "Mizoram"),
    ("16", "Tripura"),
    ("17", "Meghalaya"),
    ("18", "Assam"),
    ("19", "West Bengal"),
    ("20", "Jharkhand"),
    ("21", "Odisha"),
    ("22", "Chhattisgarh"),
    ("23", "Madhya Pradesh"),
    ("24", "Gujarat"),
    ("26", "Dadra & Nagar Haveli and Daman & Diu"),
    ("27", "Maharashtra"),
    ("29", "Karnataka"),
    ("30", "Goa"),
    ("31", "Lakshadweep"),
    ("32", "Kerala"),
    ("33", "Tamil Nadu"),
    ("34", "Puducherry"),
    ("35", "Andaman & Nicobar Islands"),
    ("36", "Telangana"),
    ("37", "Andhra Pradesh"),
    ("38", "Ladakh"),
];

pub(super) fn state_name_for_code(code: &str) -> Option<&'static str> {
    STATES
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, name)| *name)
}

pub(super) fn is_state_name(name: &str) -> bool {
    STATES.iter().any(|(_, known)| *known == name)
}

const GSTIN_ALPHABET: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// Format and check digit of a GSTIN (the public mod-36 scheme).
pub(super) fn gstin_valid(gstin: &str) -> bool {
    let bytes = gstin.as_bytes();
    if bytes.len() != 15
        || !bytes
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
    {
        return false;
    }
    let digit = |i: usize| bytes[i].is_ascii_digit();
    let upper = |i: usize| bytes[i].is_ascii_uppercase();
    if !(digit(0)
        && digit(1)
        && (2..7).all(upper)
        && (7..11).all(digit)
        && upper(11)
        && bytes[12] != b'0'
        && bytes[13] == b'Z')
    {
        return false;
    }
    let mut total = 0usize;
    for (i, ch) in gstin[..14].chars().enumerate() {
        let Some(value) = GSTIN_ALPHABET.find(ch) else {
            return false;
        };
        let product = value * if i % 2 == 0 { 1 } else { 2 };
        total += product / 36 + product % 36;
    }
    let expected = (36 - total % 36) % 36;
    GSTIN_ALPHABET.as_bytes()[expected] == bytes[14]
}

pub(super) fn gstin_state(gstin: &str) -> Option<&'static str> {
    state_name_for_code(gstin.get(..2)?)
}

/// Paise of a plain two-decimal amount (an `ImportAmount` has been parsed).
fn paise(amount: &str) -> Option<i128> {
    let (whole, fraction) = amount.split_once('.')?;
    if fraction.len() != 2 {
        return None;
    }
    let whole: i128 = whole.parse().ok()?;
    let fraction: i128 = fraction.parse().ok()?;
    whole.checked_mul(100)?.checked_add(fraction)
}

/// The largest voucher mark (an upper bound on the book's vouchers) a v0
/// invoice is built or posted on. PARTIAL: one Sales invoice and one Purchase
/// were built, posted and verified through `post_import` on one synthetic book,
/// at marks 29,900 and 29,901 (protocol reference §9.16), so the bound is the
/// round figure just above them. No note has been posted on a book past 25,000,
/// and nothing on a book past 29,901; a lab post on a larger book moves it.
const INVOICE_MAX_VOUCHER_MARK: u64 = 30_000;

/// Why a book is refused on its voucher mark, or `None` when the mark admits
/// it. A mark Tally did not give never admits.
fn voucher_mark_refusal(mark: Option<u64>) -> Option<InvoiceRefusal> {
    match mark {
        Some(vouchers) if vouchers <= INVOICE_MAX_VOUCHER_MARK => None,
        Some(vouchers) => Some(refuse_value(
            InvoiceRefusalCode::BookTooManyVouchers,
            format!("voucher mark {vouchers}"),
        )),
        None => Some(refuse(InvoiceRefusalCode::BookSizeUnknown)),
    }
}

/// The most legs an invoice may carry: the customer, up to three Sales Accounts
/// ledgers, the two tax heads (or two sales ledgers, the heads and a round off).
/// What the approval window can show, with its blank line dropped when nothing
/// stands under the entries. It is the bound of the ledger part the rate read
/// names (#1331), so every ledger an admitted invoice names fits one read; the
/// part's own documentation says what has been sent live.
const MAX_INVOICE_ENTRIES: usize =
    bridge_tally_protocol::ledger_guid_part::LEDGER_GUID_PART_MAX_GUIDS;

/// The IGST rates GST has, in thousandths of a percent: the slab list the check
/// admitted before it read ledgers (5, 12, 18, 28 and 40 percent). A ledger at
/// any other rate (a mistyped one, or 3 or 0.25 percent) is refused as no slab,
/// though the invoice and the ledger agree.
const SLAB_IGST_MILLI: &[i128] = &[5_000, 12_000, 18_000, 28_000, 40_000];

/// The slabs the lab measured on this path (§9.17), the only ones admitted: 5
/// percent (2.5 a head) and 18 percent (9 a head, on one exact two-rate bill,
/// voucher 0009). A slab not here is refused as not measured. A lab
/// measurement of Tally's expected tax at a rate would open it; the slabs it
/// would open are 12, 28 and 40 percent.
const MEASURED_IGST_MILLI: &[i128] = &[5_000, 18_000];

/// The most sales lines an invoice may carry. Tax was measured on one and two
/// lines (the lab, 10 Oct 2026); a third waits for a measured three-line bill.
const MAX_SALES_LINES: usize = 2;

/// A rate in thousandths of a percent: at most three decimals, as Tally writes
/// a rate (`"2.50"`, `"5"`, after the text is cleaned). `None` for anything
/// else, a zero or a negative.
fn rate_milli(text: &str) -> Option<i128> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    if whole.is_empty()
        || fraction.len() > 3
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let fraction = format!("{fraction:0<3}");
    let milli = whole
        .parse::<i128>()
        .ok()?
        .checked_mul(1000)?
        .checked_add(fraction.parse::<i128>().ok()?)?;
    (milli > 0).then_some(milli)
}

/// One cess head of a sales ledger's rate row that charges no cess: valued
/// `valued`, with the rate `cess_rate` its row's shape gives (none in a plain
/// row, the text `0` in a zero per-unit row).
fn no_cess(
    head: &wire::HeadRate,
    cess_rate: Option<&str>,
    valued: &str,
) -> Result<(), InvoiceRefusalCode> {
    if cess_rate.is_some() && head.rate.is_none() {
        return Err(InvoiceRefusalCode::SalesLedgerRateShapeUnmeasured);
    }
    if head.rate.as_deref() != cess_rate || head.valuation.as_deref() != Some(valued) {
        return Err(InvoiceRefusalCode::CessRateNotSupported);
    }
    Ok(())
}

/// The state tax rate of a sales ledger in force on `as_of` (`YYYYMMDD`), in
/// thousandths of a percent, from the rows the rate listing returned. Only
/// what the lab measured is read: one dated row, in force, ledger-specified
/// and taxable, made of nothing but the elements the lab's rows carried, one
/// all-states block that gives CGST, SGST/UTGST and IGST rates valued on value
/// (the state heads equal, IGST twice one of them) and no cess. Each other
/// shape is its own refusal, never a guess.
///
/// No cess reads two ways. In a plain row neither cess head has a rate. In a
/// zero per-unit row (measured 24 Nov 2026, lab row 2162-RW, two service sales
/// ledgers; protocol reference §12a.31) the row has one Cess head and one
/// State Cess head, and both carry the rate `0`, as text, with the same
/// valuations. A zero per-unit row without exactly one of each, or with a
/// cess head that has no rate, was not seen, so it is unmeasured.
fn sales_rate_milli(row: &wire::LedgerRateRow, as_of: &str) -> Result<i128, InvoiceRefusalCode> {
    let [gst] = row.gst_rows.as_slice() else {
        return Err(match row.gst_rows.len() {
            0 => InvoiceRefusalCode::SalesLedgerRateUnknown,
            _ => InvoiceRefusalCode::SalesLedgerRateHistoryUnmeasured,
        });
    };
    if !gst
        .applicable_from
        .as_deref()
        .is_some_and(|from| TallyDate::parse(from).is_ok() && from <= as_of)
    {
        return Err(InvoiceRefusalCode::SalesLedgerRateNotInForce);
    }
    // The rate each cess head must carry in a row of this shape.
    let cess_rate = match gst.shape {
        wire::RowShape::Unmeasured => {
            return Err(InvoiceRefusalCode::SalesLedgerRateShapeUnmeasured)
        }
        wire::RowShape::Plain => None,
        wire::RowShape::ZeroPerUnit => Some("0"),
    };
    if gst.taxability.as_deref() != Some("Taxable") {
        return Err(InvoiceRefusalCode::SalesLedgerNotTaxable);
    }
    if gst.source.as_deref() != Some("Specify Details Here") {
        return Err(InvoiceRefusalCode::SalesLedgerRateNotLedgerSpecified);
    }
    let [block] = gst.states.as_slice() else {
        return Err(InvoiceRefusalCode::SalesLedgerRateStateWiseUnmeasured);
    };
    if block.state.as_deref() != Some("Any") {
        return Err(InvoiceRefusalCode::SalesLedgerRateStateWiseUnmeasured);
    }
    let unreadable = InvoiceRefusalCode::SalesLedgerRateHeadsUnreadable;
    let mut cgst = None;
    let mut state = None;
    let mut igst = None;
    // How many Cess heads, then State Cess heads, the block has.
    let mut cess_heads = [0_usize; 2];
    for head in &block.heads {
        match head.head.as_str() {
            "CGST" | "SGST/UTGST" | "IGST" => {
                if head.valuation.as_deref() != Some("Based on Value") {
                    return Err(unreadable);
                }
                let milli = head
                    .rate
                    .as_deref()
                    .and_then(rate_milli)
                    .ok_or(unreadable)?;
                let slot = match head.head.as_str() {
                    "CGST" => &mut cgst,
                    "SGST/UTGST" => &mut state,
                    _ => &mut igst,
                };
                if slot.replace(milli).is_some() {
                    return Err(unreadable);
                }
            }
            // No cess at all, as the lab's rows read: Cess "Not Applicable"
            // and State Cess "Based on Value", with the shape's rate (none,
            // or `0` in a zero per-unit row). A zero per-unit row whose cess
            // head has no rate is a mix the lab did not see. A head with
            // another rate, or valued any other way, is a tax this build does
            // not work out.
            "Cess" => {
                cess_heads[0] += 1;
                no_cess(head, cess_rate, "Not Applicable")?;
            }
            "State Cess" => {
                cess_heads[1] += 1;
                no_cess(head, cess_rate, "Based on Value")?;
            }
            _ => return Err(unreadable),
        }
    }
    // Each captured zero per-unit row has one head of each cess; a row of
    // that shape with a cess head absent or repeated was not seen. A plain
    // row is read as before, whichever cess heads it has.
    if cess_rate.is_some() && cess_heads != [1, 1] {
        return Err(InvoiceRefusalCode::SalesLedgerRateShapeUnmeasured);
    }
    let (Some(cgst), Some(state), Some(igst)) = (cgst, state, igst) else {
        return Err(unreadable);
    };
    if cgst != state {
        return Err(InvoiceRefusalCode::SalesLedgerRateHeadsUnequal);
    }
    if cgst.checked_mul(2) != Some(igst) {
        return Err(InvoiceRefusalCode::SalesLedgerRateIgstNotTwiceState);
    }
    if !SLAB_IGST_MILLI.contains(&igst) {
        return Err(InvoiceRefusalCode::SalesLedgerRateNotASlab);
    }
    if !MEASURED_IGST_MILLI.contains(&igst) {
        return Err(InvoiceRefusalCode::SalesLedgerRateNotMeasured);
    }
    Ok(cgst)
}

/// What a tax ledger must say for the invoice to be checked against its rate:
/// its own rate of tax is the one the sales ledgers give, it rounds nothing
/// (the measured ledgers read "Not Applicable" and 0), and its GST rows carry
/// no rate. No tax ledger in a capture has a rate in those rows, so how Tally
/// reads one beside the ledger's own rate is not known; a row of elements the
/// lab did not read could hold one. A ledger that reads anything else, or
/// nothing, was not measured. A zero per-unit row was measured on sales
/// ledgers only (24 Nov 2026, lab row 2162-RW, two service sales ledgers), so
/// on a tax ledger it is refused with the rows of unmeasured shape.
fn tax_ledger_refusal(row: &wire::LedgerRateRow, half_milli: i128) -> Option<InvoiceRefusalCode> {
    let own = row.rate_of_tax_calculation.as_deref().and_then(rate_milli);
    if own != Some(half_milli) {
        return Some(InvoiceRefusalCode::TaxLedgerRateMismatch);
    }
    if row.rounding_method.as_deref() != Some("Not Applicable")
        || row.rounding_limit.as_deref() != Some("0")
    {
        return Some(InvoiceRefusalCode::TaxLedgerRoundingUnsupported);
    }
    let rated = |gst: &wire::GstRow| {
        let measured = match gst.shape {
            wire::RowShape::Plain => true,
            wire::RowShape::ZeroPerUnit | wire::RowShape::Unmeasured => false,
        };
        !measured
            || gst
                .states
                .iter()
                .flat_map(|state| &state.heads)
                .any(|head| head.rate.is_some())
    };
    if row.gst_rows.iter().any(rated) {
        return Some(InvoiceRefusalCode::TaxLedgerGstRateUnmeasured);
    }
    None
}

/// The tax Tally's GSTR-1 expects on the invoice for each state head: the sum
/// over the sales lines of the line's amount at the head's rate, rounded
/// half-up to the paisa, line by line (the lab, 10 Oct 2026: sixteen vouchers,
/// "included" exactly when both heads equal it). An error code when a figure
/// does not fit, and when a line's tax is not a whole paisa at a rate other
/// than 2.5 percent: the lab measured the rounding of inexact figures only at
/// 2.5 percent (the other rates were exact), so elsewhere only exact lines are
/// admitted.
fn expected_tax_paise(lines: &[i128], half_milli: i128) -> Result<i128, InvoiceRefusalCode> {
    let mut total = 0_i128;
    for line in lines {
        let scaled = line
            .checked_mul(half_milli)
            .ok_or(InvoiceRefusalCode::AmountInvalid)?;
        if scaled % 100_000 != 0 && half_milli != 2_500 {
            return Err(InvoiceRefusalCode::TaxRoundingUnmeasured);
        }
        let tax = scaled
            .checked_add(50_000)
            .ok_or(InvoiceRefusalCode::AmountInvalid)?
            / 100_000;
        total = total
            .checked_add(tax)
            .ok_or(InvoiceRefusalCode::AmountInvalid)?;
    }
    Ok(total)
}

/// A paise figure as Tally writes it: `25.03`.
fn paise_text(paise: i128) -> String {
    format!("{}.{:02}", paise / 100, paise % 100)
}

/// An invoice number in the alphabet GST rule 46(b) allows: at most 16
/// characters, letters and digits and the two characters hyphen and slash. A
/// number outside it is rejected by the GSTR-1 upload, so it is refused here,
/// and it is also a closed alphabet for the TDL literals the duplicate check
/// and the read-back put it in. Parsed once; the builders take only this.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub(in crate::agent) struct InvoiceNumber(String);

impl TryFrom<String> for InvoiceNumber {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value).ok_or("an invoice number is 1 to 16 ASCII letters, digits, / or -")
    }
}

impl From<InvoiceNumber> for String {
    fn from(value: InvoiceNumber) -> Self {
        value.0
    }
}

impl InvoiceNumber {
    pub(in crate::agent) fn parse(number: &str) -> Option<Self> {
        let admitted = !number.is_empty()
            && number.chars().count() <= 16
            && number
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-'));
        admitted.then(|| Self(number.to_string()))
    }

    pub(in crate::agent) fn as_str(&self) -> &str {
        &self.0
    }
}

/// What Tally returned is the build's to record, never the caller's: refused
/// on the way in. A saved batch carries it (and `admit_saved` requires it), so
/// this runs only on a caller's payload.
pub(super) fn refuse_supplied_observed<D: super::PayloadDate>(
    vouchers: &[ImportVoucher<D>],
) -> Result<(), InvoiceInputCode> {
    if vouchers.iter().any(|voucher| {
        voucher
            .invoice
            .as_ref()
            .is_some_and(|detail| detail.observed.is_some())
    }) {
        return Err(InvoiceInputCode::ObservedNotInput);
    }
    Ok(())
}

/// An amendment alters a voucher in place: it replaces the entries and drops
/// their allocations, and the amendment check compares neither an invoice's
/// party nor its reference nor its bill name. So an invoice is never amended.
pub(super) fn refuse_invoice_amendment(vouchers: &[ImportVoucher]) -> Result<(), InvoiceInputCode> {
    if vouchers
        .iter()
        .any(|voucher| voucher.voucher_type.invoice_class().is_some())
    {
        return Err(InvoiceInputCode::AmendmentNotSupported);
    }
    Ok(())
}

/// Structural validation of a Sales invoice, before any read. Everything that
/// needs a master waits for `classify_sales_invoice`.
pub(super) fn validate_invoice_voucher(voucher: &ImportVoucher) -> Result<(), InvoiceInputCode> {
    let Some(class) = voucher.voucher_type.invoice_class() else {
        // A non-invoice voucher must not carry invoice detail.
        return match voucher.invoice {
            None => Ok(()),
            Some(_) => Err(InvoiceInputCode::DetailOnNonInvoice),
        };
    };
    let Some(detail) = voucher.invoice.as_ref() else {
        return Err(InvoiceInputCode::DetailRequired);
    };
    let plain = |text: &str, max: usize| {
        !text.trim().is_empty()
            && text.chars().count() <= max
            && !text.chars().any(char::is_control)
            && text == text.trim()
    };
    if !plain(&detail.voucher_type_name, super::MAX_MASTER_NAME_CHARS)
        || super::reads_back_as_other_text(&detail.voucher_type_name)
    {
        return Err(InvoiceInputCode::VoucherTypeNameInvalid);
    }
    if !is_state_name(&detail.place_of_supply) {
        return Err(InvoiceInputCode::PlaceOfSupplyUnknown);
    }
    // The invoice number is the document number GSTR-1 reports, in the
    // alphabet GST rule 46(b) allows and no other (a space is refused). It
    // goes into a TDL string literal for the duplicate check, so a closed
    // alphabet, not a deny-list.
    let Some(number) = voucher.voucher_number.as_deref() else {
        return Err(InvoiceInputCode::NumberRequired);
    };
    if InvoiceNumber::parse(number).is_none() {
        return Err(InvoiceInputCode::NumberInvalid);
    }
    // The supplier reference is a purchase notion: a Purchase must carry its
    // supplier's bill, a Sales invoice has none, and a note carries the
    // invoice it adjusts in its own typed field.
    validate_supplier_bill(voucher, class, detail)?;
    validate_original_invoice(voucher, class, detail)?;
    let round_off = detail.round_off_ledger.as_deref();
    if let Some(name) = round_off {
        if !plain(name, super::MAX_MASTER_NAME_CHARS)
            || !voucher.entries.iter().any(|entry| entry.ledger == name)
        {
            return Err(InvoiceInputCode::RoundOffLedgerInvalid);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    if !voucher
        .entries
        .iter()
        .all(|entry| seen.insert(entry.ledger.as_str()))
    {
        return Err(InvoiceInputCode::LedgerRepeated);
    }
    let counted = voucher
        .entries
        .iter()
        .filter(|entry| Some(entry.ledger.as_str()) != round_off);
    let party_side = class.party_side();
    let parties = counted.clone().filter(|e| e.side == party_side).count();
    let others = counted.filter(|e| e.side != party_side).count();
    // One party entry on its class's side (a Sales invoice's debit); the sales
    // legs and one tax leg per head stand on the other side.
    if parties != 1 || others < 3 {
        return Err(InvoiceInputCode::EntryShapeInvalid);
    }
    // The approval window holds this many legs and no more (24 lines, 1,600
    // characters); an invoice that would not fit is refused here, before any read.
    if voucher.entries.len() > MAX_INVOICE_ENTRIES {
        return Err(InvoiceInputCode::TooManyEntries);
    }
    Ok(())
}

/// A Purchase's reference is its supplier's bill (section 9.19): its number in
/// the voucher's `reference`, parsed as the duplicate rule reads a supplier's
/// number (`SupplierInvoiceRef`, #1904), and its date in `supplier_bill_date`,
/// on or before the Purchase and in the Purchase's financial year (a later
/// duplicate read covers only that year). Its number must read back as sent:
/// the read-back compares it. A Purchase carries no e-invoice details. Every
/// other invoice carries neither a reference nor a bill date.
fn validate_supplier_bill(
    voucher: &ImportVoucher,
    class: InvoiceClass,
    detail: &InvoiceDetail,
) -> Result<(), InvoiceInputCode> {
    use bridge_tally_core::supplier_invoice::{FinancialYear, SupplierInvoiceRef};
    match class.reference() {
        InvoiceReference::OwnNumber | InvoiceReference::OriginalInvoice => {
            if voucher.reference.is_some() {
                return Err(InvoiceInputCode::ReferenceNotForSales);
            }
            if detail.supplier_bill_date.is_some() {
                return Err(InvoiceInputCode::SupplierBillDateNotForSales);
            }
            Ok(())
        }
        InvoiceReference::SupplierBill => {
            let Some(bill) = voucher.reference.as_deref() else {
                return Err(InvoiceInputCode::PurchaseBillRequired);
            };
            if SupplierInvoiceRef::parse(bill).is_err()
                || bill != bill.trim()
                || bill.chars().any(char::is_control)
                || bill.chars().any(bridge_tally_core::text::draws_nothing)
                || super::reads_back_as_other_text(bill)
            {
                return Err(InvoiceInputCode::PurchaseBillInvalid);
            }
            let Some(bill_date) = detail.supplier_bill_date.as_ref() else {
                return Err(InvoiceInputCode::PurchaseBillDateRequired);
            };
            if *bill_date > voucher.date {
                return Err(InvoiceInputCode::PurchaseBillAfterVoucher);
            }
            if FinancialYear::of(bill_date) != FinancialYear::of(&voucher.date) {
                return Err(InvoiceInputCode::PurchaseBillOtherYear);
            }
            if detail.e_invoice.is_some() {
                return Err(InvoiceInputCode::PurchaseEInvoiceNotSupported);
            }
            Ok(())
        }
    }
}

/// A Sales invoice's reference is its own number and date; a note's is the
/// Sales invoice it adjusts, which it must name, dated on or before the note
/// and in the note's financial year (a reference into an earlier year, row N6
/// of the design, was not measured). E-invoice details on a note were not
/// measured either, so a note carries none.
fn validate_original_invoice(
    voucher: &ImportVoucher,
    class: InvoiceClass,
    detail: &InvoiceDetail,
) -> Result<(), InvoiceInputCode> {
    match (class.reference(), detail.original_invoice.as_ref()) {
        (InvoiceReference::OwnNumber | InvoiceReference::SupplierBill, None) => Ok(()),
        (InvoiceReference::OwnNumber, Some(_)) => Err(InvoiceInputCode::OriginalNotForSales),
        (InvoiceReference::SupplierBill, Some(_)) => {
            Err(InvoiceInputCode::PurchaseOriginalInvoiceNotSupported)
        }
        (InvoiceReference::OriginalInvoice, None) => {
            Err(InvoiceInputCode::NoteOriginalInvoiceRequired)
        }
        (InvoiceReference::OriginalInvoice, Some(_)) if detail.e_invoice.is_some() => {
            Err(InvoiceInputCode::NoteEInvoiceNotSupported)
        }
        (InvoiceReference::OriginalInvoice, Some(original)) => {
            if original.date > voucher.date {
                Err(InvoiceInputCode::NoteOriginalInvoiceAfterNote)
            } else if financial_year_window(original.date.as_str())
                != financial_year_window(voucher.date.as_str())
            {
                Err(InvoiceInputCode::NoteOriginalInvoiceOtherYear)
            } else {
                Ok(())
            }
        }
    }
}

/// What an invoice's `REFERENCE` and `REFERENCEDATE` carry, by its class: a
/// Sales invoice's own number and `date`, a note's original invoice's number
/// and date, a Purchase's supplier bill number and date. `None` when the
/// voucher is not an invoice or its detail does not fit its class (a note with
/// no original invoice, a Sales invoice with one, a Purchase with no bill),
/// which the edge refuses: the render, the read-back and the approval text
/// then fail closed rather than guess.
pub(super) fn invoice_reference<'a>(
    voucher: &'a ImportVoucher,
    date: &'a str,
) -> Option<(&'a str, &'a str)> {
    let detail = voucher.invoice.as_ref()?;
    match (
        voucher.voucher_type.invoice_class()?.reference(),
        detail.original_invoice.as_ref(),
    ) {
        (InvoiceReference::OwnNumber, None) => Some((voucher.voucher_number.as_deref()?, date)),
        (InvoiceReference::OriginalInvoice, Some(original)) => {
            Some((original.number.as_str(), original.date.as_str()))
        }
        (InvoiceReference::SupplierBill, None) => Some((
            voucher.reference.as_deref()?,
            detail.supplier_bill_date.as_ref()?.as_str(),
        )),
        (InvoiceReference::OwnNumber | InvoiceReference::SupplierBill, Some(_))
        | (InvoiceReference::OriginalInvoice, None) => None,
    }
}

/// Classify every entry of a Sales invoice from what the masters say, and
/// check the arithmetic. `facts` is keyed by ledger name. A Sales invoice, a
/// note and a Purchase are classified by this one rule, read through their
/// class (`ClassRoles`), and each refusal carries its class's code
/// (`code_for_class`).
pub(super) fn classify_sales_invoice(
    voucher: &ImportVoucher,
    facts: &BTreeMap<String, LedgerFacts>,
    company_state: &str,
    as_of: &str,
) -> Result<InvoiceRoles, Vec<InvoiceRefusal>> {
    classify_in_class(voucher, facts, company_state, as_of).map_err(|refusals| {
        match voucher.voucher_type.invoice_class() {
            Some(class) => for_class(class, refusals),
            None => refusals,
        }
    })
}

/// What an invoice class reads each leg's role from, and the codes it refuses
/// a leg on the wrong side with. Sales keeps its codes; a note's and a
/// Purchase's are their own, so no code changes meaning between classes.
struct ClassRoles {
    /// The reserved group the party's ledger stands under.
    party_group: &'static str,
    /// The reserved group each sales or purchase line's ledger stands under.
    line_group: &'static str,
    party_code: FailureCode,
    line_code: FailureCode,
    tax_code: FailureCode,
}

fn class_roles(class: InvoiceClass) -> ClassRoles {
    match class {
        InvoiceClass::Sales => ClassRoles {
            party_group: "Sundry Debtors",
            line_group: "Sales Accounts",
            party_code: InvoiceRefusalCode::PartyMustBeDebit.into(),
            line_code: InvoiceRefusalCode::SalesMustBeCredit.into(),
            tax_code: InvoiceRefusalCode::TaxMustBeCredit.into(),
        },
        InvoiceClass::CreditNote => ClassRoles {
            party_group: "Sundry Debtors",
            line_group: "Sales Accounts",
            party_code: InvoiceRefusalCode::NotePartyMustBeCredit.into(),
            line_code: InvoiceRefusalCode::NoteSalesMustBeDebit.into(),
            tax_code: InvoiceRefusalCode::NoteTaxMustBeDebit.into(),
        },
        InvoiceClass::DebitNote => ClassRoles {
            party_group: "Sundry Debtors",
            line_group: "Sales Accounts",
            party_code: InvoiceRefusalCode::NotePartyMustBeDebit.into(),
            line_code: InvoiceRefusalCode::NoteSalesMustBeCredit.into(),
            tax_code: InvoiceRefusalCode::NoteTaxMustBeCredit.into(),
        },
        // Section 9.19: the supplier's leg is a credit, the purchase and the
        // input tax legs debits.
        InvoiceClass::Purchase => ClassRoles {
            party_group: "Sundry Creditors",
            line_group: "Purchase Accounts",
            party_code: PurchaseRefusalCode::PartyMustBeCredit.into(),
            line_code: PurchaseRefusalCode::LineMustBeDebit.into(),
            tax_code: PurchaseRefusalCode::TaxMustBeDebit.into(),
        },
    }
}

/// Each Sales code whose name or next step speaks of a customer, a sale or
/// Sales vouchers, and the code a Purchase is refused with in its place (#628).
/// A code not listed here means the same for both and is kept.
pub(super) const PURCHASE_CODES: &[(InvoiceRefusalCode, PurchaseRefusalCode)] = &[
    (
        InvoiceRefusalCode::PartyMissing,
        PurchaseRefusalCode::SupplierMissing,
    ),
    (
        InvoiceRefusalCode::NeedsASalesLedger,
        PurchaseRefusalCode::NeedsAPurchaseLedger,
    ),
    (
        InvoiceRefusalCode::TooManySalesLines,
        PurchaseRefusalCode::TooManyPurchaseLines,
    ),
    (
        InvoiceRefusalCode::PartyNotRegular,
        PurchaseRefusalCode::SupplierNotRegular,
    ),
    (
        InvoiceRefusalCode::PartyBillWiseNotSupported,
        PurchaseRefusalCode::SupplierBillWiseNotSupported,
    ),
    (
        InvoiceRefusalCode::PartyBillWiseUnknown,
        PurchaseRefusalCode::SupplierBillWiseUnknown,
    ),
    (
        InvoiceRefusalCode::PartyGstinIsCompanyOwn,
        PurchaseRefusalCode::SupplierGstinIsCompanyOwn,
    ),
    (
        InvoiceRefusalCode::PartyRegistrationNotInForce,
        PurchaseRefusalCode::SupplierRegistrationNotInForce,
    ),
    (
        InvoiceRefusalCode::PartyRegistrationTypeNotReported,
        PurchaseRefusalCode::SupplierRegistrationTypeNotReported,
    ),
    (
        InvoiceRefusalCode::CompanyGstOff,
        PurchaseRefusalCode::CompanyGstOff,
    ),
    (
        InvoiceRefusalCode::NumberAlreadyUsed,
        PurchaseRefusalCode::NumberAlreadyUsed,
    ),
    (
        InvoiceRefusalCode::NumberAlreadyUsedWithIrn,
        PurchaseRefusalCode::NumberAlreadyUsedWithIrn,
    ),
    (
        InvoiceRefusalCode::NumberControlMissing,
        PurchaseRefusalCode::NumberControlMissing,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateUnknown,
        PurchaseRefusalCode::LedgerRateUnknown,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateHistoryUnmeasured,
        PurchaseRefusalCode::LedgerRateHistoryUnmeasured,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotInForce,
        PurchaseRefusalCode::LedgerRateNotInForce,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateShapeUnmeasured,
        PurchaseRefusalCode::LedgerRateShapeUnmeasured,
    ),
    (
        InvoiceRefusalCode::SalesLedgerNotTaxable,
        PurchaseRefusalCode::LedgerNotTaxable,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotLedgerSpecified,
        PurchaseRefusalCode::LedgerRateNotLedgerSpecified,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateStateWiseUnmeasured,
        PurchaseRefusalCode::LedgerRateStateWiseUnmeasured,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateHeadsUnreadable,
        PurchaseRefusalCode::LedgerRateHeadsUnreadable,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateHeadsUnequal,
        PurchaseRefusalCode::LedgerRateHeadsUnequal,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateIgstNotTwiceState,
        PurchaseRefusalCode::LedgerRateIgstNotTwiceState,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotASlab,
        PurchaseRefusalCode::LedgerRateNotASlab,
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotMeasured,
        PurchaseRefusalCode::LedgerRateNotMeasured,
    ),
    (
        InvoiceRefusalCode::SalesLedgersRatesDiffer,
        PurchaseRefusalCode::LedgersRatesDiffer,
    ),
    (
        InvoiceRefusalCode::SalesLedgerHsnUnresolved,
        PurchaseRefusalCode::LedgerHsnUnresolved,
    ),
    (
        InvoiceRefusalCode::SalesLedgerHsnSourceNotMeasured,
        PurchaseRefusalCode::LedgerHsnSourceNotMeasured,
    ),
];

/// The code a refusal of an invoice of `class` carries: a Purchase's own in
/// place of each Sales code `PURCHASE_CODES` lists, and every other code as it
/// is. Sales and the notes keep every code.
pub(super) fn code_for_class(class: InvoiceClass, code: FailureCode) -> FailureCode {
    match class {
        InvoiceClass::Sales | InvoiceClass::CreditNote | InvoiceClass::DebitNote => code,
        InvoiceClass::Purchase => PURCHASE_CODES
            .iter()
            .find(|(sales, _)| FailureCode::from(*sales) == code)
            .map_or(code, |(_, purchase)| (*purchase).into()),
    }
}

/// `refusals` with each code its class's (`code_for_class`).
fn for_class(class: InvoiceClass, mut refusals: Vec<InvoiceRefusal>) -> Vec<InvoiceRefusal> {
    for refusal in &mut refusals {
        refusal.code = code_for_class(class, refusal.code);
    }
    refusals
}

fn classify_in_class(
    voucher: &ImportVoucher,
    facts: &BTreeMap<String, LedgerFacts>,
    company_state: &str,
    as_of: &str,
) -> Result<InvoiceRoles, Vec<InvoiceRefusal>> {
    let Some(detail) = voucher.invoice.as_ref() else {
        return Err(vec![refuse(InvoiceInputCode::DetailRequired)]);
    };
    let Some(class) = voucher.voucher_type.invoice_class() else {
        return Err(vec![refuse(InvoiceInputCode::DetailOnNonInvoice)]);
    };
    // The party stands on its class's side and every sales or purchase line
    // and tax leg on the other.
    let party_side = class.party_side();
    let ClassRoles {
        party_group,
        line_group,
        party_code,
        line_code: sales_code,
        tax_code,
    } = class_roles(class);
    let round_off_name = detail.round_off_ledger.as_deref();
    let mut refusals = Vec::new();
    let mut party = None;
    let mut sales = Vec::new();
    let mut cgst = Vec::new();
    let mut state_tax = Vec::new();
    let mut round_off = None;
    for (index, entry) in voucher.entries.iter().enumerate() {
        let Some(fact) = facts.get(&entry.ledger) else {
            refusals.push(refuse_ledger(
                InvoiceRefusalCode::LedgerNotObserved,
                &entry.ledger,
            ));
            continue;
        };
        if fact.reserved_groups.is_empty() {
            refusals.push(refuse_ledger(
                InvoiceRefusalCode::LedgerGroupUnresolved,
                &entry.ledger,
            ));
            continue;
        }
        if Some(entry.ledger.as_str()) == round_off_name {
            if !(fact.under("Indirect Expenses") || fact.under("Indirect Incomes")) {
                refusals.push(refuse_ledger(
                    InvoiceRefusalCode::RoundOffLedgerGroup,
                    &entry.ledger,
                ));
            }
            // The lab's round-off ledger carried exactly one GST row and it
            // was empty (the `pilot-lab` rate listing, where each of the
            // fourteen ledgers carried exactly one row). A row that says
            // anything, a rate or a taxability, might make Tally count the
            // ledger in the tax; a ledger with no row, or with several, is a
            // shape Tally was not seen to send. None of these was measured.
            // Measured on one ledger under Indirect Expenses only: whether a
            // group-level GST setting reaches a ledger whose own row is empty
            // is not known. The same ledger's own rate of tax and rounding
            // limit read 0 and it had no rounding method element; any other
            // answer, an empty field or an absent one among them, was not
            // measured on a round-off ledger.
            match fact.rates.as_ref() {
                None => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::RoundOffLedgerGstUnknown,
                    &entry.ledger,
                )),
                Some(row) => {
                    match row.gst_rows.as_slice() {
                        [] => refusals.push(refuse_ledger(
                            InvoiceRefusalCode::RoundOffLedgerGstRowAbsent,
                            &entry.ledger,
                        )),
                        [only] if only.empty => {}
                        _ => refusals.push(refuse_ledger(
                            InvoiceRefusalCode::RoundOffLedgerGstRow,
                            &entry.ledger,
                        )),
                    }
                    if (
                        row.rate_of_tax_calculation.as_deref(),
                        row.rounding_limit.as_deref(),
                        row.rounding_method.as_deref(),
                    ) != (Some("0"), Some("0"), None)
                    {
                        refusals.push(refuse_ledger(
                            InvoiceRefusalCode::RoundOffLedgerTaxFields,
                            &entry.ledger,
                        ));
                    }
                }
            }
            round_off = Some(index);
        } else if fact.under(party_group) {
            if entry.side != party_side {
                refusals.push(refuse_ledger(party_code, &entry.ledger));
            }
            if party.replace(index).is_some() {
                refusals.push(refuse_ledger(
                    InvoiceRefusalCode::MoreThanOneParty,
                    &entry.ledger,
                ));
            }
        } else if fact.under(line_group) {
            if entry.side == party_side {
                refusals.push(refuse_ledger(sales_code, &entry.ledger));
            }
            sales.push(index);
        } else if fact.under("Duties & Taxes") {
            if entry.side == party_side {
                refusals.push(refuse_ledger(tax_code, &entry.ledger));
            }
            match fact.duty_head {
                DutyHead::Cgst => cgst.push(index),
                DutyHead::State => state_tax.push(index),
                DutyHead::Igst => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::IgstNotSupported,
                    &entry.ledger,
                )),
                DutyHead::Cess => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::CessNotSupported,
                    &entry.ledger,
                )),
                DutyHead::Other | DutyHead::NotTax => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::TaxLedgerHeadUnknown,
                    &entry.ledger,
                )),
            }
        } else {
            refusals.push(refuse_ledger(
                InvoiceRefusalCode::LedgerRoleUnknown,
                &entry.ledger,
            ));
        }
    }
    let one = |found: &[usize], code: InvoiceRefusalCode, refusals: &mut Vec<InvoiceRefusal>| {
        if found.len() == 1 {
            Some(found[0])
        } else {
            refusals.push(refuse_value(code, format!("{} found", found.len())));
            None
        }
    };
    if sales.is_empty() {
        refusals.push(refuse_value(
            InvoiceRefusalCode::NeedsASalesLedger,
            "0 found",
        ));
    }
    let cgst_index = one(
        &cgst,
        InvoiceRefusalCode::NeedsExactlyOneCgstLedger,
        &mut refusals,
    );
    let state_index = one(
        &state_tax,
        InvoiceRefusalCode::NeedsExactlyOneStateTaxLedger,
        &mut refusals,
    );
    if party.is_none() {
        refusals.push(refuse(InvoiceRefusalCode::PartyMissing));
    }
    // The shape posted is CGST plus state tax, so the supply must be made in
    // the company's own state. A registered customer's GSTIN must agree.
    if detail.place_of_supply != company_state {
        refusals.push(refuse_value(
            InvoiceRefusalCode::PlaceOfSupplyNotCompanyState,
            &detail.place_of_supply,
        ));
    }
    if let Some(party_index) = party {
        let name = &voucher.entries[party_index].ledger;
        if let Some(fact) = facts.get(name) {
            // Each state is refused under its own code. A type Tally did not
            // report is never read as Regular or as unregistered.
            let type_not_reported = InvoiceRefusalCode::PartyRegistrationTypeNotReported;
            match (&fact.gstin, fact.registration_type.as_deref()) {
                (GstinEvidence::Unsettled, _) => {
                    refusals.push(refuse_ledger(InvoiceRefusalCode::PartyGstinUnsettled, name))
                }
                (GstinEvidence::NotReported, _) => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::PartyRegistrationNotReported,
                    name,
                )),
                (GstinEvidence::NoEntryInForce, _) => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::PartyRegistrationNotInForce,
                    name,
                )),
                (GstinEvidence::FlatFieldOnly, _) => {
                    refusals.push(refuse_ledger(type_not_reported, name))
                }
                (GstinEvidence::InForce(gstin), _) if !gstin_valid(gstin) => {
                    refusals.push(refuse_ledger(InvoiceRefusalCode::PartyGstinInvalid, name))
                }
                (GstinEvidence::InForce(gstin), kind) => {
                    // A customer's GSTIN must be of the place of supply; a
                    // supplier's of the company's own state, since a supplier
                    // in another state charges IGST, which is not built (#628).
                    match class {
                        InvoiceClass::Sales
                        | InvoiceClass::CreditNote
                        | InvoiceClass::DebitNote
                            if gstin_state(gstin) != Some(detail.place_of_supply.as_str()) =>
                        {
                            refusals.push(refuse_ledger(
                                InvoiceRefusalCode::PlaceOfSupplyNotPartyState,
                                name,
                            ));
                        }
                        InvoiceClass::Purchase if gstin_state(gstin) != Some(company_state) => {
                            refusals
                                .push(refuse_ledger(PurchaseRefusalCode::SupplierOtherState, name));
                        }
                        InvoiceClass::Sales
                        | InvoiceClass::CreditNote
                        | InvoiceClass::DebitNote
                        | InvoiceClass::Purchase => {}
                    }
                    match kind {
                        Some("Regular") => {}
                        None => refusals.push(refuse_ledger(type_not_reported, name)),
                        Some(_) => {
                            refusals.push(refuse_ledger(InvoiceRefusalCode::PartyNotRegular, name))
                        }
                    }
                }
                // An entry in force that names no GSTIN: an unregistered
                // customer only when the entry says so. One that says it is
                // registered has its number missing. An unregistered supplier
                // is refused: its purchase would be under reverse charge,
                // which is not built (#628).
                (GstinEvidence::NoneInForce, Some("Unregistered/Consumer" | "Unregistered")) => {
                    match class {
                        InvoiceClass::Sales
                        | InvoiceClass::CreditNote
                        | InvoiceClass::DebitNote => {}
                        InvoiceClass::Purchase => {
                            refusals.push(refuse_ledger(
                                PurchaseRefusalCode::SupplierUnregistered,
                                name,
                            ));
                        }
                    }
                }
                (GstinEvidence::NoneInForce, None) => {
                    refusals.push(refuse_ledger(type_not_reported, name))
                }
                (GstinEvidence::NoneInForce, Some(_)) => {
                    refusals.push(refuse_ledger(InvoiceRefusalCode::PartyGstinMissing, name))
                }
            }
            // A New Ref is written exactly when the party is bill-wise and never
            // otherwise (an allocation on a non-bill-wise ledger is dropped
            // silently). So the flag must be known, and only a party that is
            // not bill-wise admits: Tally applies a New Ref to a bill of the
            // same name the customer already holds, settled ones included, and
            // the build does not read those bills (voucher-writes reference
            // §9.16, "A bill of the same name").
            match fact.bill_wise {
                None => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::PartyBillWiseUnknown,
                    name,
                )),
                Some(true) => refusals.push(refuse_ledger(
                    InvoiceRefusalCode::PartyBillWiseNotSupported,
                    name,
                )),
                Some(false) => {}
            }
        }
    }
    if !refusals.is_empty() {
        return Err(refusals);
    }
    let (party, sales, cgst, state_tax) = (
        party.expect("checked"),
        sales,
        cgst_index.expect("checked"),
        state_index.expect("checked"),
    );
    let amount = |index: usize| paise(voucher.entries[index].amount.as_str());
    let lines = sales
        .iter()
        .map(|index| amount(*index))
        .collect::<Option<Vec<_>>>();
    let (Some(party_amount), Some(lines), Some(cgst_amount), Some(state_amount)) =
        (amount(party), lines, amount(cgst), amount(state_tax))
    else {
        return Err(vec![refuse(InvoiceRefusalCode::AmountInvalid)]);
    };
    let Some(taxable) = lines
        .iter()
        .try_fold(0_i128, |sum, line| sum.checked_add(*line))
    else {
        return Err(vec![refuse(InvoiceRefusalCode::AmountInvalid)]);
    };
    // The tax Tally's GSTR-1 expects is worked out per sales line from the
    // sales ledger's own rate, never from the tax typed on the invoice (the
    // lab, 10 Oct 2026). Every doubt about the rate is a refusal.
    let mut tax_refusals = Vec::new();
    if sales.len() > MAX_SALES_LINES {
        tax_refusals.push(refuse_value(
            InvoiceRefusalCode::TooManySalesLines,
            format!("{} sales lines, at most {MAX_SALES_LINES}", sales.len()),
        ));
    }
    let mut rates = std::collections::BTreeSet::new();
    for index in &sales {
        let name = &voucher.entries[*index].ledger;
        match facts.get(name).and_then(|fact| fact.rates.as_ref()) {
            None => tax_refusals.push(refuse_ledger(
                InvoiceRefusalCode::SalesLedgerRateUnknown,
                name,
            )),
            Some(row) => match sales_rate_milli(row, as_of) {
                Ok(milli) => {
                    rates.insert(milli);
                }
                Err(code) => tax_refusals.push(refuse_ledger(code, name)),
            },
        }
    }
    if !tax_refusals.is_empty() {
        return Err(tax_refusals);
    }
    let mut rates = rates.into_iter();
    let (Some(half_milli), None) = (rates.next(), rates.next()) else {
        return Err(vec![refuse(InvoiceRefusalCode::SalesLedgersRatesDiffer)]);
    };
    for index in [cgst, state_tax] {
        let name = &voucher.entries[index].ledger;
        // A tax ledger the rate listing did not return has no known rate,
        // which is not a rate that differs.
        let code = match facts.get(name).and_then(|fact| fact.rates.as_ref()) {
            None => Some(InvoiceRefusalCode::TaxLedgerRateUnknown),
            Some(row) => tax_ledger_refusal(row, half_milli),
        };
        if let Some(code) = code {
            tax_refusals.push(refuse_ledger(code, name));
        }
    }
    if !tax_refusals.is_empty() {
        return Err(tax_refusals);
    }
    let expected = expected_tax_paise(&lines, half_milli).map_err(|code| vec![refuse(code)])?;
    for (label, entered) in [("CGST", cgst_amount), ("State tax", state_amount)] {
        if entered != expected {
            tax_refusals.push(refuse_value(
                InvoiceRefusalCode::TaxHeadNotExpected,
                format!(
                    "{label} {} expected {}",
                    paise_text(entered),
                    paise_text(expected)
                ),
            ));
        }
    }
    if !tax_refusals.is_empty() {
        return Err(tax_refusals);
    }
    let Some(base) = taxable
        .checked_add(cgst_amount)
        .and_then(|sum| sum.checked_add(state_amount))
    else {
        return Err(vec![refuse(InvoiceRefusalCode::AmountInvalid)]);
    };
    let round = match round_off {
        None => 0,
        Some(index) => {
            let Some(value) = amount(index) else {
                return Err(vec![refuse(InvoiceRefusalCode::AmountInvalid)]);
            };
            // A round off on the side opposite the party raises the party's
            // amount, one on its side lowers it: on a Sales invoice a credit
            // round off raises what the customer owes, a debit lowers it.
            if voucher.entries[index].side == party_side {
                -value
            } else {
                value
            }
        }
    };
    if round.abs() >= 100 {
        return Err(vec![refuse(InvoiceRefusalCode::RoundOffTooLarge)]);
    }
    if base.checked_add(round) != Some(party_amount) {
        return Err(vec![refuse(InvoiceRefusalCode::PartyAmountDoesNotClose)]);
    }
    Ok(InvoiceRoles {
        party,
        sales,
        cgst,
        state_tax,
        round_off,
    })
}

/// Why a build admitted no invoice: Bridge refused it, or a read failed.
pub(super) enum InvoiceAdmission {
    Refused(Vec<InvoiceRefusal>),
    Failed(super::super::ToolFailure),
}

impl From<super::super::ToolFailure> for InvoiceAdmission {
    fn from(failure: super::super::ToolFailure) -> Self {
        Self::Failed(failure)
    }
}

fn refused(refusal: InvoiceRefusal) -> InvoiceAdmission {
    InvoiceAdmission::Refused(vec![refusal])
}

fn failed(code: impl Into<FailureCode>) -> InvoiceAdmission {
    InvoiceAdmission::Failed(code.into().into())
}

/// What a verdict is when the answers it needed are already in hand.
fn admission_of(verdict: Verdict) -> InvoiceAdmission {
    match verdict {
        Verdict::Refused(refusals) => InvoiceAdmission::Refused(refusals),
        Verdict::Failed(code) => failed(code),
        Verdict::Need(_) => failed(InvoiceJudgeCode::PlanInconsistent),
    }
}

/// What the re-read before a post answers when the invoice is refused again: the first
/// refusal under its own code.
fn recheck_refusal(refusals: &[InvoiceRefusal]) -> super::super::ToolFailure {
    match refusals.first() {
        // The month and why travel with this code alone (#628).
        Some(InvoiceRefusal {
            code,
            detail: RefusalDetail::Value(detail),
        }) if *code == PurchaseRefusalCode::SupplierBillsNotChecked.into() => {
            super::super::ToolFailure::from(*code).with_supplier_bills(detail.clone())
        }
        Some(first) => super::super::ToolFailure::from(first.code),
        None => masters_changed(NOT_RECORDED),
    }
}

impl super::super::Server {
    /// Read the invoice's masters again. The invoice must be admitted again
    /// (every leg's group and duty head, the type's series, the number still
    /// unused: a refusal there comes back under its own code), and what the
    /// build recorded must be unchanged (`import_invoice_masters_changed`, its
    /// `cause` naming the first field that differs): the
    /// party's GSTIN, state, registration and bill-wise flag, the type's GUID,
    /// the company's state (its registration's, ADR 0004 slice 1), the sales
    /// ledgers and the HSN/SAC warnings on their codes (see `first_difference`
    /// for the whole list, in order). Run
    /// before the approval
    /// dialog and again, after it is answered, before the post is dispatched,
    /// because a dialog can stay open and a book can change under it. The post
    /// reads them once more in the endpoint queue (#1337).
    /// Also returns the plan of the reads it made, for the queue to make again
    /// (#1337).
    pub(super) async fn recheck_sales_invoice(
        &self,
        identity: &super::super::VerifiedCompanyIdentity,
        saved: &ImportVoucher,
        catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
    ) -> Result<(super::super::Evidence, InvoiceReadPlan), super::super::ToolFailure> {
        let mut fresh = saved.clone();
        let recorded = fresh
            .invoice
            .as_mut()
            .and_then(|detail| detail.observed.take());
        // Boxed, with the other large futures of this path: the post's own
        // future holds this one twice, and a thread's stack is small (#1337).
        let (evidence, plan) =
            match Box::pin(self.admit_sales_invoice_planned(identity, &mut fresh, catalogue)).await
            {
                Ok(admitted) => admitted,
                Err(InvoiceAdmission::Failed(failure)) => return Err(failure),
                // The refusal's own code is the answer: a number now in use is not
                // "a master changed", and a rebuild would only be refused again.
                Err(InvoiceAdmission::Refused(refusals)) => {
                    return Err(recheck_refusal(&refusals));
                }
            };
        let now = fresh
            .invoice
            .as_ref()
            .and_then(|detail| detail.observed.as_ref());
        match first_difference(recorded.as_ref(), now) {
            None => Ok((evidence, plan)),
            Some(field) => Err(masters_changed(field)),
        }
    }
}

impl super::super::Server {
    /// The number control the journal offers now for the invoice of `line`, in
    /// its class, or none for a batch with no invoice. Read inside the
    /// endpoint's dispatch lease, for the queue's judge (#1337).
    pub(super) fn queued_invoice_control(
        &self,
        line: &super::ImportLedgerLine,
    ) -> Result<Option<super::ledger::NumberControl>, FailureCode> {
        let Some((voucher, class)) = line.vouchers.iter().find_map(|voucher| {
            voucher
                .voucher_type
                .invoice_class()
                .map(|class| (voucher, class))
        }) else {
            return Ok(None);
        };
        let year =
            financial_year_window(voucher.date.as_str()).ok_or(InvoiceInputCode::DateInvalid)?;
        self.import_invoice_number_control(
            &line.company_guid,
            class,
            (year.0.as_str(), year.1.as_str()),
        )
        .map(Some)
    }
}

/// Whether the queue's reads and the batch agree on there being an invoice: a
/// batch with none carries no reads and no control, and a batch with exactly
/// one invoice carries its reads and its control. Anything else is a wiring
/// fault, refused before the intent and never skipped (#1337). The queue sends
/// a carried plan's read-only reads before this check, so reads without an
/// invoice are refused after them; an invoice without reads sends none.
pub(super) fn queued_invoice_for<'a>(
    vouchers: &'a [ImportVoucher],
    invoice: Option<crate::tally::approved_import::QueuedInvoice<'a>>,
    control: Option<&'a super::ledger::NumberControl>,
) -> Result<
    Option<(
        &'a ImportVoucher,
        crate::tally::approved_import::QueuedInvoice<'a>,
        &'a super::ledger::NumberControl,
    )>,
    crate::tally::approved_import::ApprovedImportAdmissionError,
> {
    let invoiced = vouchers
        .iter()
        .any(|voucher| voucher.voucher_type.invoice_class().is_some());
    match (invoiced, invoice, control, vouchers) {
        (false, None, None, _) => Ok(None),
        (true, Some(queued), Some(control), [voucher]) => Ok(Some((voucher, queued, control))),
        _ => {
            Err(crate::tally::approved_import::ApprovedImportAdmissionError::AdmissionInconsistent)
        }
    }
}

/// Whether the plan the queue sent is the one this invoice calls for. Every
/// part of it is a function of the invoice and the clock alone (the company,
/// the date the listing is read as of, and each request) apart from the
/// number's control, which is the journal's, and the
/// rates request and its ledgers' parents, which are also functions of the
/// catalogue: the request names the invoice's ledgers by GUID, and the plan
/// records the parent the catalogue gave each (#1331). A plan that differs in the
/// company or in any other request is a wiring fault. A listing date that is
/// not the queue's day is not a fault but a clock that moved since the plan
/// (midnight fell between the last re-read before the queue, which made the
/// plan, and the queue's judgement; midnight while the dialog was open does
/// not), a control that moved since the plan is a change,
/// and so is a rates request or a ledger's parent that differs when every
/// request the invoice alone decides is equal (a named ledger replaced under
/// its name, regrouped, or its group renamed, since the plan's catalogue was
/// read): each is named by its own cause. The precheck is the invoice module's own function; the judge decides
/// again whatever it answered.
pub(super) fn fit_plan(
    wanted: &InvoiceReadPlan,
    carried: &InvoiceReadPlan,
) -> Result<(), ApprovedImportAdmissionError> {
    let InvoiceReadPlan {
        company_name,
        listing_as_of,
        precheck: _,
        supplier_bill_rule: _,
        listing_ledgers,
        rates,
        ledger_parents,
        voucher_types,
        number,
        number_control,
        original_invoice,
        supplier_bills,
        registration,
        company_hsn,
        group_hsn,
    } = wanted;
    if *company_name != carried.company_name
        || *voucher_types != carried.voucher_types
        || *number != carried.number
        || *original_invoice != carried.original_invoice
        || *supplier_bills != carried.supplier_bills
        || *registration != carried.registration
        || *company_hsn != carried.company_hsn
        || *group_hsn != carried.group_hsn
    {
        return Err(ApprovedImportAdmissionError::AdmissionInconsistent);
    }
    if *listing_as_of != carried.listing_as_of {
        return Err(ApprovedImportAdmissionError::InvoiceMastersChanged {
            field: "listing_date",
        });
    }
    if *number_control != carried.number_control {
        return Err(ApprovedImportAdmissionError::InvoiceMastersChanged {
            field: "number_control",
        });
    }
    if *rates != carried.rates
        || *listing_ledgers != carried.listing_ledgers
        || *ledger_parents != carried.ledger_parents
    {
        return Err(ApprovedImportAdmissionError::InvoiceMastersChanged {
            field: "ledger_scope",
        });
    }
    Ok(())
}

/// An invoice's masters, read again in the endpoint queue, judged by the rule
/// the build judged them by and held to what the build recorded (#1337).
///
/// Refused, each before any intent: a plan that is not the one this invoice
/// calls for (a wiring fault); a plan made on another day than `today`, named
/// by its date; a number control, or a ledger scope (a named ledger regrouped
/// since the plan's catalogue was read), that moved since the plan; the judge's
/// own refusal; and an observation that differs from the recorded one, naming the first field that does. The size limit and the
/// currency were judged before the plan's reads were sent.
pub(super) fn admit_queued_invoice(
    voucher: &ImportVoucher,
    identity: &crate::tally::VerifiedCompanyIdentity,
    catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
    control: &super::ledger::NumberControl,
    today: &bridge_tally_core::TallyDate,
    queued: &crate::tally::approved_import::QueuedInvoice<'_>,
) -> Result<(), ApprovedImportAdmissionError> {
    let mut fresh = voucher.clone();
    let recorded = fresh
        .invoice
        .as_mut()
        .and_then(|detail| detail.observed.take());
    let judge = InvoiceJudge {
        identity,
        voucher: &fresh,
        catalogue,
        control,
    };
    // What the queue read must be what this invoice's admission reads.
    let wanted = judge.plan(today.clone()).map_err(queued_refusal)?;
    fit_plan(&wanted, queued.plan)?;
    match judge.judge(queued.answers) {
        Ok(observed) => match first_difference(recorded.as_ref(), Some(&observed)) {
            None => Ok(()),
            Some(field) => Err(ApprovedImportAdmissionError::InvoiceMastersChanged { field }),
        },
        Err(verdict) => Err(queued_refusal(verdict)),
    }
}

/// The refusal for an invoice whose masters moved, naming the first field that
/// differs as its typed cause.
fn masters_changed(field: &'static str) -> super::super::ToolFailure {
    let mut failure = super::super::ToolFailure::from(InvoiceMastersCode::Changed);
    failure.cause = Some(field);
    failure
}

/// What `first_difference` names when the build recorded no observation, or
/// the re-read made none.
pub(super) const NOT_RECORDED: &str = "observation";

/// The first field in which what the re-read observed differs from what the
/// build recorded, or none when they are equal whole. An invoice with no
/// observation recorded is never "unchanged". The recorded fields are
/// destructured, so a field added to the observation cannot be left out.
pub(super) fn first_difference(
    recorded: Option<&InvoiceObserved>,
    now: Option<&InvoiceObserved>,
) -> Option<&'static str> {
    let (Some(recorded), Some(now)) = (recorded, now) else {
        return Some(NOT_RECORDED);
    };
    let InvoiceObserved {
        voucher_type_guid,
        party_gstin,
        party_state,
        party_registration_type,
        party_bill_wise,
        company_state,
        sales_ledgers,
        hsn_warnings,
        supplier_ledger_months,
    } = recorded;
    if *voucher_type_guid != now.voucher_type_guid {
        Some("voucher_type")
    } else if *party_gstin != now.party_gstin {
        Some("party_gstin")
    } else if *party_state != now.party_state {
        Some("party_state")
    } else if *party_registration_type != now.party_registration_type {
        Some("party_registration")
    } else if *party_bill_wise != now.party_bill_wise {
        Some("party_bill_wise")
    } else if *company_state != now.company_state {
        Some("company_state")
    } else if *sales_ledgers != now.sales_ledgers {
        Some("sales_ledgers")
    } else if *hsn_warnings != now.hsn_warnings {
        Some("hsn_warnings")
    } else if *supplier_ledger_months != now.supplier_ledger_months {
        Some("supplier_ledger_months")
    } else {
        None
    }
}

/// Every field of an invoice's detail, one length-prefixed value each, for the
/// approval digest: written out field by field, never serde output, so a
/// serializer change cannot move a digest and a new field cannot be left out
/// (the destructurings are exhaustive).
pub(super) fn encode_detail(field: &mut dyn FnMut(&[u8]), detail: &InvoiceDetail) {
    let InvoiceDetail {
        voucher_type_name,
        place_of_supply,
        round_off_ledger,
        e_invoice,
        original_invoice,
        supplier_bill_date,
        observed,
    } = detail;
    field(voucher_type_name.as_bytes());
    field(place_of_supply.as_bytes());
    match round_off_ledger {
        Some(ledger) => {
            field(b"1");
            field(ledger.as_bytes());
        }
        None => field(b"0"),
    }
    // Nothing for an invoice without details, so its digest is the one it always was; the tag
    // is one no field after it starts with (`observed` writes "0" or "1").
    if let Some(details) = e_invoice {
        field(b"e_invoice");
        for value in details.digest_fields() {
            field(value);
        }
    }
    // Nothing for an invoice without one (every Sales invoice), so its digest
    // is unchanged; the tag is one no field after it starts with.
    if let Some(OriginalInvoice { number, date }) = original_invoice {
        field(b"original_invoice");
        field(number.as_str().as_bytes());
        field(date.as_str().as_bytes());
    }
    // Nothing for an invoice without one (every Sales invoice and note), so its
    // digest is unchanged; the tag is one no field after it starts with. The
    // bill's number is the voucher's reference, which the digest binds apart.
    if let Some(date) = supplier_bill_date {
        field(b"supplier_bill_date");
        field(date.as_str().as_bytes());
    }
    match observed {
        None => field(b"0"),
        Some(InvoiceObserved {
            voucher_type_guid,
            party_gstin,
            party_state,
            party_registration_type,
            party_bill_wise,
            company_state,
            sales_ledgers,
            hsn_warnings,
            supplier_ledger_months,
        }) => {
            field(b"1");
            field(voucher_type_guid.as_bytes());
            match party_gstin {
                Some(gstin) => {
                    field(b"1");
                    field(gstin.as_bytes());
                }
                None => field(b"0"),
            }
            field(party_state.as_bytes());
            field(party_registration_type.as_bytes());
            field(if *party_bill_wise { b"1" } else { b"0" });
            field(company_state.as_bytes());
            field(sales_ledgers.len().to_string().as_bytes());
            for ledger in sales_ledgers {
                field(ledger.as_bytes());
            }
            field(hsn_warnings.len().to_string().as_bytes());
            for wire::HsnWarning {
                code,
                ledger,
                level,
                characters,
            } in hsn_warnings
            {
                field(code.as_str().as_bytes());
                field(ledger.as_bytes());
                match level {
                    wire::HsnLevel::Ledger => field(b"ledger"),
                    wire::HsnLevel::Group(group) => {
                        field(b"group");
                        field(group.as_bytes());
                    }
                    wire::HsnLevel::Company => field(b"company"),
                }
                field(characters.to_string().as_bytes());
            }
            // Nothing for an invoice with none (every invoice read whole), so
            // its digest is unchanged; the tag is no HSN/SAC warning's code.
            if !supplier_ledger_months.is_empty() {
                field(b"supplier_ledger_months");
                field(supplier_ledger_months.len().to_string().as_bytes());
                for month in supplier_ledger_months {
                    field(month.as_bytes());
                }
            }
        }
    }
}

/// A signed two-decimal amount as read (`-11200.00`, `373175.00`) in paise.
fn signed_paise(amount: &str) -> Option<i128> {
    let (negative, digits) = match amount.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, amount),
    };
    let value = paise(digits)?;
    Some(if negative { -value } else { value })
}

/// Every way a posted invoice reads back differently from what the saved
/// batch carries: the voucher-level fields, each leg, the bill allocation.
/// The codes name fields, never values.
fn invoice_readback_differences(
    expected: &ImportVoucher,
    read: &wire::ReadInvoice,
    date: &str,
) -> Vec<String> {
    let mut diffs = Vec::new();
    let (Some(class), Some(detail), Some(observed)) = (
        expected.voucher_type.invoice_class(),
        expected.invoice.as_ref(),
        expected
            .invoice
            .as_ref()
            .and_then(|detail| detail.observed.as_ref())
            .filter(|observed| !observed.sales_ledgers.is_empty()),
    ) else {
        return vec![InvoiceReadbackCode::NotObserved.as_str().to_string()];
    };
    let number = expected.voucher_number.as_deref().unwrap_or_default();
    let party = party_entry(expected)
        .map(|entry| entry.ledger.as_str())
        .unwrap_or_default();
    let want = |field: &str, value: Option<&str>, diffs: &mut Vec<String>| {
        if read
            .fields
            .get(field)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
            != value
        {
            diffs.push(field.to_string());
        }
    };
    want("DATE", Some(date), &mut diffs);
    want("VOUCHERNUMBER", Some(number), &mut diffs);
    // A Sales invoice's own number and date, a note's original invoice's. A
    // detail that does not fit its class has nothing to compare: both fields
    // differ rather than pass.
    match invoice_reference(expected, date) {
        Some((reference, reference_date)) => {
            want("REFERENCE", Some(reference), &mut diffs);
            want("REFERENCEDATE", Some(reference_date), &mut diffs);
        }
        None => diffs.extend(["REFERENCE", "REFERENCEDATE"].map(String::from)),
    }
    want(
        "VOUCHERTYPENAME",
        Some(&detail.voucher_type_name),
        &mut diffs,
    );
    want("PARTYLEDGERNAME", Some(party), &mut diffs);
    want("PARTYGSTIN", observed.party_gstin.as_deref(), &mut diffs);
    want("STATENAME", Some(&observed.party_state), &mut diffs);
    want("PLACEOFSUPPLY", Some(&detail.place_of_supply), &mut diffs);
    want(
        "GSTREGISTRATIONTYPE",
        Some(&observed.party_registration_type),
        &mut diffs,
    );
    want("ISINVOICE", Some("Yes"), &mut diffs);
    want("ISCANCELLED", Some("No"), &mut diffs);
    want("ISOPTIONAL", Some("No"), &mut diffs);
    if let Some(code) = registration_difference(&read.fields, &observed.company_state) {
        diffs.push(code.as_str().to_string());
    }
    // Legs: the same multiset of (ledger, signed amount, side).
    let key = |ledger: &str, amount: i128, positive: bool| (ledger.to_string(), amount, positive);
    let mut expected_legs = expected
        .entries
        .iter()
        .map(|entry| {
            let value = paise(entry.amount.as_str()).unwrap_or(i128::MIN);
            match entry.side {
                EntrySide::Dr => key(&entry.ledger, -value, true),
                EntrySide::Cr => key(&entry.ledger, value, false),
            }
        })
        .collect::<Vec<_>>();
    let mut read_legs = Vec::new();
    for leg in &read.legs {
        match (signed_paise(&leg.amount), leg.deemed_positive.as_deref()) {
            (Some(amount), Some("Yes")) => read_legs.push(key(&leg.ledger, amount, true)),
            (Some(amount), Some("No")) => read_legs.push(key(&leg.ledger, amount, false)),
            _ => {
                diffs.push(InvoiceReadbackCode::LegsUnreadable.as_str().to_string());
                read_legs.clear();
                break;
            }
        }
    }
    expected_legs.sort();
    read_legs.sort();
    if !diffs
        .iter()
        .any(|d| d == InvoiceReadbackCode::LegsUnreadable.as_str())
        && expected_legs != read_legs
    {
        diffs.push("legs".to_string());
    }
    // Bill allocation: exactly one New Ref named by the number on the party leg
    // of a Sales invoice to a bill-wise party, for the party leg's amount; none
    // anywhere otherwise, and none at all on a note (`new_ref_party`).
    let new_ref = new_ref_party(expected);
    let party_amount = expected
        .entries
        .iter()
        .find(|entry| entry.ledger == party)
        .and_then(|entry| paise(entry.amount.as_str()))
        .map(|value| -value);
    let allocation_ok = read.legs.iter().all(|leg| {
        if Some(leg.ledger.as_str()) == new_ref {
            matches!(
                leg.allocations.as_slice(),
                [(Some(name), Some(kind), amount)]
                    if name == number && kind == "New Ref" && signed_paise(amount) == party_amount
            )
        } else {
            leg.allocations.is_empty()
        }
    });
    if !allocation_ok {
        diffs.push("bill_allocation".to_string());
    }
    // Each sales line names the HSN/SAC Tally used and the kind of master it
    // took it from (§9.16); the code itself is not judged here.
    if sales_legs(observed, read).any(|leg| !leg.line_hsn().resolved()) {
        diffs.push(InvoiceReadbackCode::LineHsnUnresolved.as_str().to_string());
    }
    diffs.extend(
        item_line_differences(read)
            .into_iter()
            .map(|code| code.as_str().to_string()),
    );
    diffs.extend(
        gst_status_differences(class, &read.fields)
            .into_iter()
            .map(|difference| difference.code().to_string()),
    );
    diffs
}

/// What differs about the stock items Tally holds under the invoice's legs,
/// each code once, in a fixed order. The build sends no item line yet
/// (#1379), so any item is stored other than sent. Each item is also held to
/// the one form row 1379-IT measured: an amount-only line, whose side and
/// amount are its leg's, with no rate or quantity, and one batch allocation
/// naming a godown and a batch for its amount (on that book, its one godown
/// and `Primary Batch`, which Tally added). The item's name and godown are not
/// compared: nothing the build sends names them yet.
fn item_line_differences(read: &wire::ReadInvoice) -> Vec<InvoiceItemLineCode> {
    let text = |value: &wire::EntryText| match value {
        wire::EntryText::Text(text) => Some(text.clone()),
        wire::EntryText::Absent | wire::EntryText::Empty => None,
    };
    let mut found = Vec::new();
    for leg in &read.legs {
        let item = match &leg.items {
            wire::LegItems::None => continue,
            wire::LegItems::Several => {
                found.push(InvoiceItemLineCode::NotSent);
                found.push(InvoiceItemLineCode::Several);
                continue;
            }
            wire::LegItems::One(item) => item,
        };
        found.push(InvoiceItemLineCode::NotSent);
        let amount = text(&item.amount).and_then(|amount| signed_paise(&amount));
        let quantified = [&item.rate, &item.actual_qty, &item.billed_qty]
            .iter()
            .any(|value| text(value).is_some());
        if amount.is_none()
            || amount != signed_paise(&leg.amount)
            || text(&item.deemed_positive) != leg.deemed_positive
            || quantified
        {
            found.push(InvoiceItemLineCode::Differs);
        }
        let batch_ok = matches!(
            item.batches.as_slice(),
            [(Some(_), Some(_), batch)] if amount.is_some() && signed_paise(batch) == amount
        );
        if !batch_ok {
            found.push(InvoiceItemLineCode::Batch);
        }
    }
    [
        InvoiceItemLineCode::NotSent,
        InvoiceItemLineCode::Several,
        InvoiceItemLineCode::Differs,
        InvoiceItemLineCode::Batch,
    ]
    .into_iter()
    .filter(|code| found.contains(code))
    .collect()
}

/// The company registration Tally filed the invoice under, as the read-back
/// returns it: the unit's name (`GSTREGISTRATION`) and its GSTIN (`CMPGSTIN`).
/// On the one-registration book, Tally filed the build's request under that
/// registration, naming none in it (row 2464-GN, `BP/26-27/0010`). Either
/// field not back, or back empty, is missing: the row reader keeps voucher-level
/// empties, and `readback_fields` drops the absent/empty distinction by omitting
/// both from its map. A GSTIN that is not a valid GSTIN of
/// the company's state the build recorded differs. The name is not compared,
/// since the build records no unit's name, and a second registration in the
/// same state is not told apart by the GSTIN's state. The registration's state
/// and type (`CMPGSTSTATE`, `CMPGSTREGISTRATIONTYPE`) are not fetched, so an
/// invoice that stored its name and GSTIN with those two empty reads no
/// difference here (row 2464-RB, `BP/26-27/0107`); its GSTR-1 status and its
/// lines' HSN/SAC are judged on their own.
fn registration_difference(
    fields: &BTreeMap<String, String>,
    company_state: &str,
) -> Option<InvoiceRegistrationCode> {
    let text = |name: &str| fields.get(name).filter(|value| !value.is_empty());
    match (text("GSTREGISTRATION"), text("CMPGSTIN")) {
        (Some(_), Some(gstin))
            if gstin_valid(gstin) && gstin_state(gstin) == Some(company_state) =>
        {
            None
        }
        (Some(_), Some(_)) => Some(InvoiceRegistrationCode::Differs),
        _ => Some(InvoiceRegistrationCode::Missing),
    }
}

/// DERIVED, not Tally's bytes: a read-back answer from before the request
/// fetched the registration, with the two fields added once to each voucher
/// (counted), valued as the lab's answer for `BP/26-27/0010` returned them on
/// 10 Nov 2026 (row 2464-GN): the pilot lab's unit name, with `TYPE="String"`,
/// and its GSTIN. They go last in the voucher and the GSTIN has no attribute,
/// which is not how Tally writes them: its answer for `BP/26-27/0105` has the
/// pair after `VOUCHERTYPENAME`, the empty GSTIN with `TYPE="String"` too
/// (§9.16, row 2464-RB). The read takes fields by tag and keeps no attribute,
/// so the position and the attribute change no result, and the helper keeps its
/// own form: its tests replace the two fields by their text, and a filled GSTIN
/// is held on the lab PC alone. The captured answer itself
/// (`REGISTRATION_EMPTY_GSTIN` in the invoice tests) is read with no helper.
#[cfg(test)]
pub(super) fn with_registration(xml: &str) -> String {
    // By the whole tag: `<GSTREGISTRATIONTYPE>` begins with `<GSTREGISTRATION`.
    for tag in ["GSTREGISTRATION", "CMPGSTIN"] {
        for open in [format!("<{tag}>"), format!("<{tag} "), format!("<{tag}/")] {
            assert!(!xml.contains(&open), "{open}");
        }
    }
    // Each row closes at the first `</VOUCHER>` after its own opening tag. The
    // answer's CMPINFO block, before the rows, holds a `<VOUCHER>` counter.
    let added = "<GSTREGISTRATION TYPE=\"String\">Rajasthan Registration</GSTREGISTRATION><CMPGSTIN>08ZZZZZ0000Z1ZQ</CMPGSTIN></VOUCHER>";
    let mut parts = xml.split("<VOUCHER ");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        assert!(part.contains("</VOUCHER>"), "a row with no close");
        out.push_str("<VOUCHER ");
        out.push_str(&part.replacen("</VOUCHER>", added, 1));
    }
    out
}

/// The read-back's legs on the ledgers the build classified as sales lines.
fn sales_legs<'a>(
    observed: &'a InvoiceObserved,
    read: &'a wire::ReadInvoice,
) -> impl Iterator<Item = &'a wire::ReadLeg> + 'a {
    read.legs
        .iter()
        .filter(|leg| observed.sales_ledgers.contains(&leg.ledger))
}

/// What Tally used as the HSN/SAC of each sales line, as a caller reads it: the
/// ledger, the code and the master it came from, null where Tally gave no
/// value, and whether the line is resolved (`invoice_line_hsn_unresolved` names
/// the lines that are not). Ledger and group names are marked as party names,
/// so the response's redaction applies to them.
fn sales_line_evidence(
    voucher: &ImportVoucher,
    read: &wire::ReadInvoice,
) -> Vec<serde_json::Value> {
    let Some(observed) = voucher
        .invoice
        .as_ref()
        .and_then(|detail| detail.observed.as_ref())
    else {
        return Vec::new();
    };
    let text = |value: &wire::EntryText| match value {
        wire::EntryText::Text(text) => Some(text.clone()),
        wire::EntryText::Absent | wire::EntryText::Empty => None,
    };
    let name = |value: &wire::EntryText| text(value).map(super::super::party_name);
    sales_legs(observed, read)
        .map(|leg| {
            serde_json::json!({
                "ledger": super::super::party_name(leg.ledger.as_str()),
                "hsn_code": text(&leg.line_hsn().code),
                "hsn_source_type": text(&leg.line_hsn().source_type),
                "hsn_ledger_source": name(&leg.line_hsn().ledger_source),
                "hsn_group_source": name(&leg.line_hsn().group_source),
                "hsn_resolved": leg.line_hsn().resolved(),
            })
        })
        .collect()
}

/// The HSN/SAC warnings a saved invoice carries, as a caller reads them: the
/// rule's code, the sales ledger, where the code came from (the group's name
/// when a group's), and the code's length. Names are marked as party names,
/// so the response's redaction applies to them.
pub(super) fn hsn_warnings_json(voucher: &ImportVoucher) -> Vec<serde_json::Value> {
    let Some(observed) = voucher
        .invoice
        .as_ref()
        .and_then(|detail| detail.observed.as_ref())
    else {
        return Vec::new();
    };
    observed
        .hsn_warnings
        .iter()
        .map(|warning| {
            let (source, group) = match &warning.level {
                wire::HsnLevel::Ledger => ("ledger", None),
                wire::HsnLevel::Group(group) => ("group", Some(super::super::party_name(group))),
                wire::HsnLevel::Company => ("company", None),
            };
            serde_json::json!({
                "code": warning.code.as_str(),
                "ledger": super::super::party_name(warning.ledger.as_str()),
                "source": source,
                "group": group,
                "characters": warning.characters,
            })
        })
        .collect()
}

/// The months of a saved Purchase's supplier-bill check read only for the
/// vouchers touching the supplier's ledger (#628), each by its first day.
pub(super) fn supplier_ledger_months(voucher: &ImportVoucher) -> &[String] {
    voucher
        .invoice
        .as_ref()
        .and_then(|detail| detail.observed.as_ref())
        .map_or(&[], |observed| observed.supplier_ledger_months.as_slice())
}

/// The sales-line evidence of one read-back answer, for the tests of the
/// verification result that carries it.
#[cfg(test)]
pub(super) fn sales_line_evidence_of(voucher: &ImportVoucher, xml: &str) -> Vec<serde_json::Value> {
    match wire::parse_invoice_readback(xml) {
        Ok(wire::Readback::One(read)) => sales_line_evidence(voucher, &read),
        other => panic!("one voucher expected, got {other:?}"),
    }
}

/// A state of Tally's GSTR-1 status of a posted invoice other than the one
/// that leaves it verified, each under its own code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GstStatusDifference {
    /// The return lists the invoice as uncertain.
    Uncertain,
    /// The return lists it as excluded (never observed on the lab's book).
    Excluded,
    /// All three flags No: the return does not list it at all.
    NotInReturn,
    /// Tally marks it post-dated, whatever its three flags state.
    PostDated,
    /// A person accepted it as it stands (Accept As Is).
    Overridden,
    /// The flags came back in a combination that states no status.
    Unreadable,
    /// The flags did not come back.
    NotReported,
}

impl GstStatusDifference {
    fn code(self) -> &'static str {
        match self {
            Self::Uncertain => "gst_status_uncertain",
            Self::Excluded => "gst_status_excluded",
            Self::NotInReturn => "gst_status_not_in_return",
            Self::PostDated => "gst_status_post_dated",
            Self::Overridden => "gst_status_overridden",
            Self::Unreadable => "gst_status_unreadable",
            Self::NotReported => "gst_status_not_reported",
        }
    }

    /// Why the status module read no state: the flags were absent, or anything
    /// else, which is never read as a state.
    fn unread(code: &str) -> Self {
        if code == "gst_status_not_reported" {
            Self::NotReported
        } else {
            Self::Unreadable
        }
    }
}

/// Whether a finding of Tally's GST status flags is not a difference for an
/// invoice of `class`. Only one is: a Purchase Tally marks uncertain (#628).
/// PARTIAL: every Purchase keyed in Tally on a lab book whose supplier GSTIN
/// was made up has read uncertain (TALLY_PROTOCOL_REFERENCE section 9.19, two
/// vouchers; lab row 628-C0, a third), and the cause was not read there. No
/// Purchase ComplyEaze Bridge built has been read back on a real Tally: the
/// lab's Purchase proof row decides this rule. Every other finding stays a
/// difference for a Purchase too, and Sales and the notes keep every finding.
const fn status_not_a_difference(class: InvoiceClass, finding: GstStatusDifference) -> bool {
    match class {
        InvoiceClass::Purchase => matches!(finding, GstStatusDifference::Uncertain),
        InvoiceClass::Sales | InvoiceClass::CreditNote | InvoiceClass::DebitNote => false,
    }
}

/// What a posted Purchase's row says when Tally marks its GST status uncertain,
/// which `status_not_a_difference` does not count against it.
pub(super) const PURCHASE_GST_STATUS_UNCERTAIN_NOTE: &str = "Tally marks this Purchase's GST status uncertain. ComplyEaze Bridge does not count that against the post: Purchases saved in Tally on a lab book with a made-up supplier GSTIN read the same, and the cause was not read there. Before relying on its input tax credit, open Tally's GST return view for the voucher's period and read the reason there.";

/// The GST status a read-back of an invoice of `class` lets stand
/// (`status_not_a_difference`), as the posted row reports it, or none.
pub(super) fn gst_status_shown(
    class: InvoiceClass,
    fields: &BTreeMap<String, String>,
) -> Option<serde_json::Value> {
    gst_status_findings(fields)
        .into_iter()
        .find(|finding| status_not_a_difference(class, *finding))
        .map(|finding| match finding {
            GstStatusDifference::Uncertain => serde_json::json!({
                "status": "uncertain",
                "note": PURCHASE_GST_STATUS_UNCERTAIN_NOTE,
            }),
            other => serde_json::json!({ "status": other.code() }),
        })
}

/// The findings of Tally's GST status flags that make a posted invoice of
/// `class` differ: `gst_status_findings`, less any finding
/// `status_not_a_difference` lets stand.
fn gst_status_differences(
    class: InvoiceClass,
    fields: &BTreeMap<String, String>,
) -> Vec<GstStatusDifference> {
    gst_status_findings(fields)
        .into_iter()
        .filter(|finding| !status_not_a_difference(class, *finding))
        .collect()
}

/// What Tally's own GSTR-1 says of the posted invoice, through the GST status
/// read's own reading of the voucher (`status_of_voucher`, `overridden_of`).
/// Only an invoice the return lists as included, that is not post-dated, and
/// that no one accepted as it stands, is clean (§9.16). A flag that did not
/// come back is never a pass.
fn gst_status_findings(fields: &BTreeMap<String, String>) -> Vec<GstStatusDifference> {
    use super::super::gst_status::{overridden_of, status_of_voucher, GstStatus};
    let flag = |name: &str| fields.get(name).map(String::as_str);
    // A post-dated invoice reads its three flags included (lab, 3 Nov 2026), so the state
    // comes from `ISPOSTDATED` first. A cancelled or optional invoice is refused by the
    // field comparison, which wants both flags `No`, so it adds no second finding here.
    // The request names `ISPOSTDATED`, so an answer without it did not report the state.
    let status = match flag("ISPOSTDATED").map(|_| {
        status_of_voucher(
            flag("ISCANCELLED"),
            flag("ISOPTIONAL"),
            flag("ISPOSTDATED"),
            flag("VCHGSTSTATUSISINCLUDED"),
            flag("VCHGSTSTATUSISUNCERTAIN"),
            flag("VCHGSTSTATUSISEXCLUDED"),
        )
    }) {
        None => Some(GstStatusDifference::NotReported),
        Some(Ok(GstStatus::Included | GstStatus::Cancelled | GstStatus::Optional)) => None,
        Some(Ok(GstStatus::Uncertain)) => Some(GstStatusDifference::Uncertain),
        Some(Ok(GstStatus::Excluded)) => Some(GstStatusDifference::Excluded),
        Some(Ok(GstStatus::NotInReturn)) => Some(GstStatusDifference::NotInReturn),
        Some(Ok(GstStatus::PostDated)) => Some(GstStatusDifference::PostDated),
        Some(Err(code)) => Some(GstStatusDifference::unread(code)),
    };
    let overridden = match overridden_of(flag("ISGSTOVERRIDDEN")) {
        Ok(false) => None,
        Ok(true) => Some(GstStatusDifference::Overridden),
        Err(code) => Some(GstStatusDifference::unread(code)),
    };
    let mut differences = status.into_iter().chain(overridden).collect::<Vec<_>>();
    // Four absent fields are one finding, never two.
    differences.dedup();
    differences
}

impl super::super::Server {
    /// Read the posted invoice back by its type and number over its financial
    /// year and compare every field the build wrote. The fields the standard
    /// readback never sees: party, GST header, reference, allocation. An absent
    /// voucher, an unreadable answer and a repeated one are all differences,
    /// never a pass. The read walks the book's vouchers, so the voucher mark is
    /// read first and bounds it, as it bounds the build: a book that has grown
    /// past the bound since the post is a difference, not a read.
    pub(super) async fn read_back_sales_invoice(
        &self,
        identity: &super::super::VerifiedCompanyIdentity,
        company: &bridge_tally_protocol::TallyCompany,
        voucher: &ImportVoucher,
    ) -> Result<
        (
            Vec<String>,
            Option<String>,
            Option<String>,
            Vec<serde_json::Value>,
            Option<serde_json::Value>,
            super::super::Evidence,
        ),
        super::super::ToolFailure,
    > {
        let Some(observed) = voucher
            .invoice
            .as_ref()
            .and_then(|detail| detail.observed.as_ref())
        else {
            return Ok((
                vec![InvoiceReadbackCode::NotObserved.as_str().to_string()],
                None,
                None,
                Vec::new(),
                None,
                super::local_evidence("invoice_readback"),
            ));
        };
        // Once a post is in the book, nothing here is an error that would hide
        // the post's own verification: each failure is a difference.
        let only = |difference: &str, evidence| {
            Ok((
                vec![difference.to_string()],
                None,
                None,
                Vec::new(),
                None,
                evidence,
            ))
        };
        let local = || super::local_evidence("invoice_readback");
        let Ok((mark, mark_evidence)) = self.pre_import_mark(company, identity).await else {
            return only("invoice_readback_failed", local());
        };
        if voucher_mark_refusal(mark.value).is_some() {
            return only("invoice_readback_book_too_large", mark_evidence);
        }
        let date = voucher.date.as_str();
        let (Some(class), Some(year), Some(type_guid), Some(number)) = (
            voucher.voucher_type.invoice_class(),
            financial_year_window(date),
            VoucherTypeGuid::parse(&observed.voucher_type_guid),
            voucher
                .voucher_number
                .as_deref()
                .and_then(InvoiceNumber::parse),
        ) else {
            return only("invoice_readback_failed", mark_evidence);
        };
        let request = super::super::invoice_readback_read(
            identity.company_name(),
            &type_guid,
            &number,
            (&year.0, &year.1),
        );
        let Ok((xml, evidence)) = self.post_read(identity, request).await else {
            return only("invoice_readback_failed", mark_evidence);
        };
        let mut evidence = super::super::combine_evidence(mark_evidence, evidence);
        let parsed = wire::parse_invoice_readback(&xml);
        let posted_type = match &parsed {
            Ok(wire::Readback::One(read)) => read.fields.get("VOUCHERTYPENAME").cloned(),
            _ => None,
        };
        let (mut differences, alter_id, guid, lines, gst_status) =
            readback_outcome(parsed, voucher, date);
        // The read-back finds the invoice in its own type only, so a Sales
        // voucher of another type holding the number is seen only by the
        // number's month reads the build sends, sent again here for every
        // month of the invoice's financial year (#2162). A month that fails
        // ends the reads, and the post is not verified.
        if differences.is_empty() {
            let mut answers = Vec::new();
            let mut failed = false;
            match wire::calendar_months(&year.0, &year.1) {
                Some(months) => {
                    for month in &months {
                        let request = super::super::invoice_window_numbers_read(
                            identity.company_name(),
                            class,
                            (&month.0, &month.1),
                        );
                        match self.post_read(identity, request).await {
                            Ok((month_xml, month_evidence)) => {
                                evidence = super::super::combine_evidence(evidence, month_evidence);
                                answers.push(month_xml);
                            }
                            Err(_) => {
                                failed = true;
                                break;
                            }
                        }
                    }
                }
                None => failed = true,
            }
            if failed {
                differences.push(
                    crate::agent::failure_code::InvoiceNumberAfterPostCode::ReadFailed
                        .as_str()
                        .to_owned(),
                );
            } else {
                differences.extend(wire::number_after_post_difference(
                    &answers,
                    class,
                    number.as_str(),
                    posted_type.as_deref(),
                ));
            }
        }
        if let Some(details) = voucher
            .invoice
            .as_ref()
            .and_then(|detail| detail.e_invoice.as_ref())
        {
            // Without the GUID the details cannot be matched to a voucher: not found, never a pass.
            let Some(guid) = guid.as_deref() else {
                differences.push(
                    crate::agent::failure_code::EInvoiceReadbackCode::NotFound
                        .as_str()
                        .to_string(),
                );
                return Ok((differences, alter_id, guid, lines, gst_status, evidence));
            };
            let (found, read_evidence) = self
                .read_back_e_invoice(identity, voucher, details, guid)
                .await;
            differences.extend(found);
            if let Some(read_evidence) = read_evidence {
                evidence = super::super::combine_evidence(evidence, read_evidence);
            }
        }
        Ok((differences, alter_id, guid, lines, gst_status, evidence))
    }

    /// The e-invoice details of a posted invoice, read over its one date and found by the GUID
    /// its read-back returned (#2162 item 9). The invoice read-back's own request does not name
    /// the three elements, so the measured window read that does is sent instead of a new shape.
    /// A failed or unreadable read is a difference, never a pass.
    async fn read_back_e_invoice(
        &self,
        identity: &super::super::VerifiedCompanyIdentity,
        voucher: &ImportVoucher,
        details: &EInvoiceDetails,
        guid: &str,
    ) -> (Vec<String>, Option<super::super::Evidence>) {
        use crate::agent::failure_code::EInvoiceReadbackCode;
        let failed = |code: EInvoiceReadbackCode| vec![code.as_str().to_string()];
        let request = super::super::invoice_e_invoice_read(identity.company_name(), &voucher.date);
        let Ok((xml, evidence)) = self.post_read(identity, request).await else {
            return (failed(EInvoiceReadbackCode::ReadFailed), None);
        };
        match e_invoice::read_rows(&xml, identity.company_guid()) {
            Ok(rows) => (details.readback_differences(&rows, guid), Some(evidence)),
            Err(_) => (failed(EInvoiceReadbackCode::Unreadable), Some(evidence)),
        }
    }
}

/// `readback_outcome`'s answer, in its order.
type ReadbackOutcome = (
    Vec<String>,
    Option<String>,
    Option<String>,
    Vec<serde_json::Value>,
    Option<serde_json::Value>,
);

/// What a read-back answer means for the posted invoice: its differences from
/// the saved batch, the AlterID and GUID of the one voucher found, what
/// Tally used as each sales line's HSN/SAC (`sales_line_evidence`), and a GST
/// status the class lets stand (`gst_status_shown`).
fn readback_outcome(
    parsed: Result<wire::Readback, InvoiceReadCode>,
    voucher: &ImportVoucher,
    date: &str,
) -> ReadbackOutcome {
    let only = |difference: &str| (vec![difference.to_string()], None, None, Vec::new(), None);
    match parsed {
        // Two vouchers of this type and number: the number is not unique,
        // which a post must surface, never hide behind a generic error.
        Ok(wire::Readback::Several) => only("invoice_number_not_unique"),
        Ok(wire::Readback::Absent) => only("invoice_not_found"),
        Err(_) => only("invoice_readback_unreadable"),
        Ok(wire::Readback::One(read)) => (
            invoice_readback_differences(voucher, &read, date),
            read.fields.get("ALTERID").cloned(),
            read.fields.get("GUID").cloned(),
            sales_line_evidence(voucher, &read),
            voucher
                .voucher_type
                .invoice_class()
                .and_then(|class| gst_status_shown(class, &read.fields)),
        ),
    }
}

/// The voucher an invoice read-back found by type and number must be the one
/// the standard readback attributed to this batch: its GUID and its AlterID
/// must both come back, on both reads, and agree. A value that did not come
/// back is a difference, never a pass.
pub(super) fn readback_identity_differences(
    guid: Option<&str>,
    alter_id: Option<&str>,
    matched: &serde_json::Value,
) -> Vec<String> {
    let mut differences = Vec::new();
    match (guid, matched["guid"].as_str()) {
        (Some(read), Some(attributed)) if read.eq_ignore_ascii_case(attributed) => {}
        _ => differences.push("guid".to_string()),
    }
    match (
        alter_id.and_then(|read| read.trim().parse::<u64>().ok()),
        matched["alter_id"].as_u64(),
    ) {
        (Some(read), Some(attributed)) if read == attributed => {}
        _ => differences.push("alter_id".to_string()),
    }
    differences
}

/// What a ledger's GST registration says on a date, and the type its entry in
/// force names. "No GSTIN in force" from the ledger read covers two things, so
/// they are told apart here: an entry in force that names no GSTIN, and a
/// history whose first entry starts after the date, which says nothing of that
/// day and is never read as unregistered.
pub(super) fn gstin_evidence(
    flat: Option<&str>,
    history: &bridge_tally_protocol::gst_registration::GstRegistrationHistory,
    as_of: &str,
) -> (GstinEvidence, Option<String>) {
    let read = super::super::ledgers::party_gstin_on(flat, history, as_of);
    let evidence = if read.sources_disagree || read.status == "history_unreadable" {
        GstinEvidence::Unsettled
    } else {
        match (read.gstin, read.status) {
            (Some(gstin), "in_force") => GstinEvidence::InForce(gstin),
            (Some(_), "flat_field") => GstinEvidence::FlatFieldOnly,
            (None, "no_gstin_in_force") if history.in_force(as_of).is_some() => {
                GstinEvidence::NoneInForce
            }
            (None, "no_gstin_in_force") => GstinEvidence::NoEntryInForce,
            _ => GstinEvidence::NotReported,
        }
    };
    (evidence, read.registration_type)
}

/// A ledger's bill-wise flag as the V2 ledger catalogue read it: `None` when
/// the catalogue holds the name zero times or more than once.
pub(super) fn party_bill_wise_in(
    catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
    ledger: &str,
) -> Option<bool> {
    let mut found = catalogue
        .bill_wise_flags()
        .filter(|(name, _, _)| *name == ledger)
        .map(|(_, _, flag)| flag == bridge_tally_protocol::BillWiseFlag::On);
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

/// The party ledger of an invoice that will carry a New Ref. Its entry is
/// written with a bill allocation, so it does not land On Account and needs
/// no On Account approval (#1234); every other leg is judged as before.
/// Since `classify_sales_invoice` refuses a bill-wise party, this, the New Ref
/// render and the read-back's bill-wise branch serve only batches saved before
/// that refusal, which the re-judge then refuses; they stay for a later read
/// of the customer's bills.
pub(super) fn new_ref_party(voucher: &ImportVoucher) -> Option<&str> {
    // Only a Sales invoice has one, whatever detail another voucher may carry.
    // A note never writes a bill allocation: `classify_sales_invoice` refuses
    // a bill-wise customer for every class (`invoice_party_bill_wise_not_supported`),
    // and a saved note whose customer reads bill-wise renders nothing and has
    // no approval text, rather than a note On Account. A Purchase is the same:
    // its supplier's bill-wise flag is refused for it too, and no bill
    // allocation on a Purchase was measured (#628).
    match voucher.voucher_type.invoice_class()? {
        InvoiceClass::Sales => {}
        InvoiceClass::CreditNote | InvoiceClass::DebitNote | InvoiceClass::Purchase => return None,
    }
    let detail = voucher.invoice.as_ref()?;
    if !detail.observed.as_ref()?.party_bill_wise {
        return None;
    }
    party_entry(voucher).map(|entry| entry.ledger.as_str())
}

/// The party's entry of an invoice: the entry on its class's party side that
/// is not the round off (a Sales invoice's customer is the debit). One rule,
/// asked by the build, the render, the read-back, the On Account exemption and
/// the approval text. `None` for a voucher that is not an invoice.
pub(super) fn party_entry(voucher: &ImportVoucher) -> Option<&ImportEntry> {
    let side = voucher.voucher_type.invoice_class()?.party_side();
    let round_off = voucher.invoice.as_ref()?.round_off_ledger.as_deref();
    voucher
        .entries
        .iter()
        .find(|entry| entry.side == side && Some(entry.ledger.as_str()) != round_off)
}

/// The index of the month among `months` whose first and last day hold a
/// YYYYMMDD date, if one does.
fn month_holding(months: &[(TallyDate, TallyDate)], date: &str) -> Option<usize> {
    months
        .iter()
        .position(|(first, last)| first.as_str() <= date && date <= last.as_str())
}

/// The financial year (1 April to 31 March) a YYYYMMDD date falls in, as the
/// dates the request builders take.
fn financial_year_window(date: &str) -> Option<(TallyDate, TallyDate)> {
    let year: i32 = date.get(..4)?.parse().ok()?;
    let month: u32 = date.get(4..6)?.parse().ok()?;
    let start = if month >= 4 { year } else { year - 1 };
    Some((
        TallyDate::parse(format!("{start}0401")).ok()?,
        TallyDate::parse(format!("{}0331", start + 1)).ok()?,
    ))
}

/// Why a build believes that no voucher carries its invoice number. The read
/// answers "not in use" with no row, which a filter that matches nothing on
/// another release also gives, so the answer stands only on one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumberAbsence {
    /// The same read for an invoice the journal holds as verified posted
    /// found it.
    Controlled,
    /// The book's voucher mark is 0: it holds no voucher at all.
    EmptyBook,
    /// No invoice of this company stands as sent (none was sent, or a person
    /// released each one sent): the post stands on the voucher type's own
    /// duplicate guard and its read-back.
    NoStandingInvoice,
}

/// The basis for "not in use" when the journal names no verified invoice of
/// the company to read beside it. While an invoice stands as sent and none
/// stands verified, a read that matches nothing could not be told from an
/// unused number, so the build is refused until that post is verified or
/// released.
fn absence_without_control(
    sent_standing: bool,
    voucher_mark: Option<u64>,
) -> Result<NumberAbsence, InvoiceRefusal> {
    match (voucher_mark, sent_standing) {
        (Some(0), _) => Ok(NumberAbsence::EmptyBook),
        (_, false) => Ok(NumberAbsence::NoStandingInvoice),
        (_, true) => Err(refuse(InvoiceRefusalCode::NumberControlUnavailable)),
    }
}

fn duty_head_of(observation: &bridge_tally_protocol::GstDutyHeadObservation) -> DutyHead {
    use bridge_tally_protocol::{GstDutyHead, GstDutyHeadObservation};
    match observation {
        GstDutyHeadObservation::Recognized { head, .. } => match head {
            GstDutyHead::Cgst => DutyHead::Cgst,
            GstDutyHead::StateTax | GstDutyHead::SgstUtgst => DutyHead::State,
            GstDutyHead::Igst => DutyHead::Igst,
            GstDutyHead::Cess => DutyHead::Cess,
            GstDutyHead::UtTax => DutyHead::Other,
        },
        GstDutyHeadObservation::Unrecognized { .. }
        | GstDutyHeadObservation::Contradictory { .. } => DutyHead::Other,
        GstDutyHeadObservation::NotTaxLedger { .. } | GstDutyHeadObservation::Absent => {
            DutyHead::NotTax
        }
    }
}

/// What the admission's judge still needs read before it can decide (#1337).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Need {
    Marks,
    Listing,
    Rates,
    VoucherTypes,
    /// The read of the month at this index of the invoice's financial year
    /// (`wire::calendar_months`), in order from April (#2162 item 11).
    Number(usize),
    /// The read of the control's month, when the control is dated outside the
    /// invoice's financial year.
    NumberControl,
    /// A note's original invoice: the Sales-class read of its month (#2346).
    OriginalInvoice,
    /// The supplier-bill read of the month at this index of a Purchase's
    /// bill's financial year, in order from April (#628).
    SupplierBills(usize),
    /// The same month read for the vouchers touching the supplier's ledger
    /// alone: a month too large to read whole (#628).
    SupplierLedgerBills(usize),
    Registration,
    /// The company object, for the HSN/SAC check (asked once the classification
    /// admits).
    CompanyHsn,
    /// The groups with their HSN/SAC rows, asked only when a sales ledger's own
    /// row defers to its groups.
    GroupHsn,
}

/// Why the judge has no observation yet.
#[derive(Debug)]
pub(super) enum Verdict {
    /// The next answer it needs, which the caller reads and offers again.
    Need(Need),
    Refused(Vec<InvoiceRefusal>),
    /// A read that could not be used, under the code that names it.
    Failed(FailureCode),
}

fn refusing(refusal: InvoiceRefusal) -> Verdict {
    Verdict::Refused(vec![refusal])
}

fn unusable(code: impl Into<FailureCode>) -> Verdict {
    Verdict::Failed(code.into())
}

/// What one Sales invoice's admission is judged on, apart from the answers: the
/// invoice, the catalogue its party's bill-wise flag is read from, and the
/// number control the journal offers.
pub(super) struct InvoiceJudge<'a> {
    pub(super) identity: &'a crate::tally::VerifiedCompanyIdentity,
    pub(super) voucher: &'a ImportVoucher,
    pub(super) catalogue: &'a bridge_tally_protocol::StandardLedgerCatalogV2,
    pub(super) control: &'a super::ledger::NumberControl,
}

fn admitted(
    request: super::super::ReadRequest,
) -> Result<crate::tally::agent_read_request::AgentReadRequest, Verdict> {
    crate::tally::agent_read_request::AgentReadRequest::parse(request.into_xml())
        .map_err(|_| unusable(InvoiceJudgeCode::DispatchForbidden))
}

/// The size limit on a book, judged on its marks: the marks it admits or a
/// refusal. The build's judge and the queue's precheck both call it, so the
/// limit has one copy and is decided before the listing is read (#1337). The
/// masters' mark limits nothing: the listing names the invoice's ledgers
/// (#1331), and the listing's own read refuses a book that gives no master
/// mark. A voucher mark Tally did not give never admits.
fn size_gate(marks: &str, company_guid: &str) -> Result<super::PreImportMark, Verdict> {
    let mark = super::pre_import_mark_of(marks, company_guid).map_err(unusable)?;
    // The duplicate number's month reads walk the book's vouchers (a formula
    // decides the rows, so Tally evaluates every voucher) at the build, at
    // both re-reads (a redeemed approval repeats them) and in the endpoint
    // queue; after the post and at every later verification the read-back
    // walks them, and so do the month reads again when the read-back is
    // clean. The voucher mark bounds that walk.
    if let Some(refusal) = voucher_mark_refusal(mark.value) {
        return Err(refusing(refusal));
    }
    Ok(mark)
}

/// What the endpoint queue asks before it sends any read of an invoice's
/// masters (#1337): the company's currency, then the size limit, judged on the
/// marks and currencies it has already read. A book the limits or the currency
/// refuse is refused with none of the listing, rates, voucher types, number or
/// registration reads sent, as the build refuses it.
pub(super) fn queued_precheck(
    input: &InvoicePrecheckInput<'_>,
) -> Result<(), ApprovedImportAdmissionError> {
    super::post::admit_post_currency(input.currencies)?;
    size_gate(input.marks, input.company_guid)
        .map(|_| ())
        .map_err(queued_refusal)
}

/// What a judge's verdict is as a refusal in the queue: the admission's own
/// refusal under its code, a read that could not be used under its code, or,
/// for a request the plan does not carry, a plan that does not fit.
fn queued_refusal(verdict: Verdict) -> ApprovedImportAdmissionError {
    match verdict {
        Verdict::Refused(refusals) => match refusals.first() {
            // The month and why travel with this code alone (#628).
            Some(InvoiceRefusal {
                code,
                detail: RefusalDetail::Value(detail),
            }) if *code == PurchaseRefusalCode::SupplierBillsNotChecked.into() => {
                ApprovedImportAdmissionError::SupplierBillsNotChecked {
                    detail: detail.clone(),
                }
            }
            Some(first) => ApprovedImportAdmissionError::InvoiceRefused {
                code: first.code.as_str().to_string(),
            },
            None => ApprovedImportAdmissionError::InvoiceMastersChanged {
                field: NOT_RECORDED,
            },
        },
        Verdict::Failed(code) => ApprovedImportAdmissionError::InvoiceReadUnusable {
            code: code.as_str().to_string(),
        },
        Verdict::Need(_) => ApprovedImportAdmissionError::AdmissionInconsistent,
    }
}

impl InvoiceJudge<'_> {
    fn as_of(&self) -> Result<String, Verdict> {
        Ok(self.voucher.date.as_str().to_string())
    }

    /// The ledgers the invoice names, in entry order.
    fn named(&self) -> Vec<&str> {
        self.voucher
            .entries
            .iter()
            .map(|entry| entry.ledger.as_str())
            .collect()
    }

    /// The rate read asks only for the ledgers this invoice names, by the GUID
    /// the catalogue the caller has just read gave each, so every refusal of
    /// the scope comes before any request to Tally (#1331).
    fn scope(&self) -> Result<scope::InvoiceLedgerScope, Verdict> {
        scope::InvoiceLedgerScope::from_catalogue(self.catalogue.catalog(), &self.named())
            .map_err(refusing)
    }

    fn year(&self) -> Result<(TallyDate, TallyDate), Verdict> {
        financial_year_window(&self.as_of()?).ok_or_else(|| unusable(InvoiceInputCode::DateInvalid))
    }

    /// The request that reads what `need` names, fixed from the invoice: the
    /// build sends it and the queue sends it again. The marks and the listing
    /// are not requests of the plan (the queue's binding marks are the marks;
    /// the listing is read as the compliance read reads it).
    pub(super) fn request(
        &self,
        need: Need,
    ) -> Result<crate::tally::agent_read_request::AgentReadRequest, Verdict> {
        let company = self.identity.company_name();
        match need {
            Need::VoucherTypes => admitted(super::super::invoice_voucher_types_read(company)),
            Need::Registration => {
                admitted(super::super::invoice_company_registration_read(company))
            }
            Need::GroupHsn => admitted(super::super::invoice_group_hsn_read(company)),
            Need::CompanyHsn => Ok(
                crate::tally::agent_read_request::AgentReadRequest::invoice_company_hsn(
                    self.identity,
                ),
            ),
            Need::Rates => {
                let scope = self.scope()?;
                let window = self.year()?;
                admitted(super::super::invoice_ledger_rates_scoped_read(
                    company,
                    (&window.0, &self.voucher.date),
                    scope.part(),
                ))
            }
            Need::Number(index) => {
                // The month read carries no number, but a number outside the
                // invoice alphabet is refused before any read of it.
                self.number()?;
                let months = self.months()?;
                let month = months
                    .get(index)
                    .ok_or_else(|| unusable(InvoiceJudgeCode::PlanInconsistent))?;
                admitted(super::super::invoice_window_numbers_read(
                    company,
                    self.class()?,
                    (&month.0, &month.1),
                ))
            }
            Need::NumberControl => match self.number_control_request()? {
                Some(request) => Ok(request),
                None => Err(unusable(InvoiceJudgeCode::NumberControlUnreadable)),
            },
            Need::OriginalInvoice => match self.original_invoice_request()? {
                Some(request) => Ok(request),
                None => Err(unusable(InvoiceJudgeCode::PlanInconsistent)),
            },
            Need::SupplierBills(index) => {
                let months = self.supplier_bill_months()?;
                let month = months
                    .get(index)
                    .ok_or_else(|| unusable(InvoiceJudgeCode::PlanInconsistent))?;
                admitted(super::super::supplier_bill_month_read(company, month))
            }
            Need::SupplierLedgerBills(index) => {
                let months = self.supplier_bill_months()?;
                let month = months
                    .get(index)
                    .ok_or_else(|| unusable(InvoiceJudgeCode::PlanInconsistent))?;
                let ledger = self
                    .supplier_ledger()?
                    .map_err(|_| unusable(InvoiceJudgeCode::PlanInconsistent))?;
                admitted(super::super::supplier_ledger_month_read(
                    company, &ledger, month,
                ))
            }
            Need::Marks | Need::Listing => Err(unusable(InvoiceJudgeCode::PlanInconsistent)),
        }
    }

    /// The invoice's class, from its voucher type. A judge is made only for
    /// an invoice, so `None` is a plan that cannot be (#2346).
    fn class(&self) -> Result<super::InvoiceClass, Verdict> {
        self.voucher
            .voucher_type
            .invoice_class()
            .ok_or_else(|| unusable(InvoiceJudgeCode::PlanInconsistent))
    }

    /// The invoice's number, parsed once: the month reads compare it after
    /// they return, so an absent or out-of-alphabet number is refused here,
    /// never folded to nothing and judged unheld.
    fn number(&self) -> Result<InvoiceNumber, Verdict> {
        let supplied = self.voucher.voucher_number.as_deref().unwrap_or_default();
        InvoiceNumber::parse(supplied)
            .ok_or_else(|| refusing(refuse_value(InvoiceInputCode::NumberInvalid, supplied)))
    }

    /// The calendar months of the invoice's financial year, each as its first
    /// and last day: the windows of the number's reads.
    fn months(&self) -> Result<Vec<(TallyDate, TallyDate)>, Verdict> {
        let year = self.year()?;
        wire::calendar_months(&year.0, &year.1)
            .ok_or_else(|| unusable(InvoiceJudgeCode::PlanInconsistent))
    }

    /// The read of the month of the invoice the journal offers as the
    /// number's control, when that invoice is dated outside the invoice's
    /// financial year. None when the journal offers none, or when the control
    /// is dated inside that year: it is then checked in that month's answer.
    fn number_control_request(
        &self,
    ) -> Result<Option<crate::tally::agent_read_request::AgentReadRequest>, Verdict> {
        let super::ledger::NumberControl::Known { number, date, .. } = self.control else {
            return Ok(None);
        };
        let unreadable = || unusable(InvoiceJudgeCode::NumberControlUnreadable);
        financial_year_window(date).ok_or_else(unreadable)?;
        InvoiceNumber::parse(number).ok_or_else(unreadable)?;
        if month_holding(&self.months()?, date).is_some() {
            return Ok(None);
        }
        self.month_read(
            self.class()?,
            date,
            InvoiceJudgeCode::NumberControlUnreadable,
        )
        .map(Some)
    }

    /// The read of the calendar month holding `date`, as the number's month
    /// reads read a month, for the rows of `class`; `unreadable` names a date
    /// that gives no such month.
    fn month_read(
        &self,
        class: super::InvoiceClass,
        date: &str,
        unreadable: impl Into<FailureCode> + Copy,
    ) -> Result<crate::tally::agent_read_request::AgentReadRequest, Verdict> {
        let window = financial_year_window(date).ok_or_else(|| unusable(unreadable))?;
        let months =
            wire::calendar_months(&window.0, &window.1).ok_or_else(|| unusable(unreadable))?;
        let month = month_holding(&months, date)
            .map(|index| &months[index])
            .ok_or_else(|| unusable(unreadable))?;
        admitted(super::super::invoice_window_numbers_read(
            self.identity.company_name(),
            class,
            (&month.0, &month.1),
        ))
    }

    /// The Sales invoice a note adjusts, `None` for a Sales invoice. A detail
    /// that does not fit its class is refused under the code the edge gives it
    /// (`validate_original_invoice`), never planned around.
    fn original(&self) -> Result<Option<&OriginalInvoice>, Verdict> {
        let detail = self
            .voucher
            .invoice
            .as_ref()
            .ok_or_else(|| refusing(refuse(InvoiceInputCode::DetailRequired)))?;
        match (self.class()?.reference(), detail.original_invoice.as_ref()) {
            (InvoiceReference::OwnNumber | InvoiceReference::SupplierBill, None) => Ok(None),
            (InvoiceReference::OriginalInvoice, Some(original)) => Ok(Some(original)),
            (InvoiceReference::OwnNumber, Some(_)) => {
                Err(refusing(refuse(InvoiceInputCode::OriginalNotForSales)))
            }
            (InvoiceReference::SupplierBill, Some(_)) => Err(refusing(refuse(
                InvoiceInputCode::PurchaseOriginalInvoiceNotSupported,
            ))),
            (InvoiceReference::OriginalInvoice, None) => Err(refusing(refuse(
                InvoiceInputCode::NoteOriginalInvoiceRequired,
            ))),
        }
    }

    /// The read of a note's original invoice (#2346): the month it is dated
    /// in, read for its Sales-class rows. It is the request row 2162-M1 sent
    /// for that month, unchanged, and a read of its own even when the note's
    /// year reads the same month, because those reads carry the note's class.
    /// None for a Sales invoice.
    fn original_invoice_request(
        &self,
    ) -> Result<Option<crate::tally::agent_read_request::AgentReadRequest>, Verdict> {
        let Some(original) = self.original()? else {
            return Ok(None);
        };
        self.month_read(
            super::InvoiceClass::Sales,
            original.date.as_str(),
            InvoiceInputCode::DateInvalid,
        )
        .map(Some)
    }

    /// A Purchase's supplier ledger as a month too large to read whole is
    /// read by (#628): the party ledger the invoice names, in the catalogue's
    /// spelling (the scope matches names exactly), or the code that says why
    /// that name cannot be sent ledger-scoped. A busy month of a supplier
    /// whose name is refused is refused as too large, naming that code.
    fn supplier_ledger(
        &self,
    ) -> Result<Result<bridge_tally_protocol::ledger_scope::LedgerScopeName, &'static str>, Verdict>
    {
        let party = party_entry(self.voucher)
            .ok_or_else(|| refusing(refuse(InvoiceRefusalCode::PartyMissing)))?;
        Ok(
            bridge_tally_protocol::ledger_scope::LedgerScopeName::new(&party.ledger)
                .map_err(|error| error.code()),
        )
    }

    /// The months a Purchase's supplier-bill reads cover (#628): every
    /// calendar month of its bill's financial year, April to March, which is
    /// also the Purchase's (`validate_supplier_bill`). A later month can hold
    /// an entry dated ahead of the bill's Purchase, and its read is the same
    /// request as an earlier month's. None for any other invoice.
    fn supplier_bill_months(
        &self,
    ) -> Result<Vec<crate::agent::read_profiles::CalendarMonth>, Verdict> {
        if self.class()? != InvoiceClass::Purchase {
            return Ok(Vec::new());
        }
        let bill_date = self.incoming_bill()?.invoice_date;
        let unreadable = || unusable(InvoiceJudgeCode::PlanInconsistent);
        let year = financial_year_window(bill_date.as_str()).ok_or_else(unreadable)?;
        wire::calendar_months(&year.0, &year.1)
            .ok_or_else(unreadable)?
            .iter()
            .map(|month| {
                crate::agent::read_profiles::CalendarMonth::holding(&month.0).ok_or_else(unreadable)
            })
            .collect()
    }

    /// A Purchase's supplier bill as the duplicate rule reads it (#1904):
    /// its number, its date, an invoice, and the supplier's leg as its value.
    /// A bill the edge would refuse is refused under the edge's code.
    fn incoming_bill(
        &self,
    ) -> Result<bridge_tally_core::supplier_invoice::IncomingInvoice, Verdict> {
        use bridge_tally_core::supplier_invoice::{
            IncomingInvoice, SupplierDocument, SupplierInvoiceRef,
        };
        let detail = self
            .voucher
            .invoice
            .as_ref()
            .ok_or_else(|| refusing(refuse(InvoiceInputCode::DetailRequired)))?;
        let reference = self
            .voucher
            .reference
            .as_deref()
            .ok_or_else(|| refusing(refuse(InvoiceInputCode::PurchaseBillRequired)))?;
        let reference = SupplierInvoiceRef::parse(reference)
            .map_err(|_| refusing(refuse(InvoiceInputCode::PurchaseBillInvalid)))?;
        let invoice_date = detail
            .supplier_bill_date
            .clone()
            .ok_or_else(|| refusing(refuse(InvoiceInputCode::PurchaseBillDateRequired)))?;
        let value = party_entry(self.voucher).and_then(|entry| {
            bridge_tally_core::ExactDecimal::parse(entry.amount.as_str().to_string()).ok()
        });
        Ok(IncomingInvoice {
            reference,
            invoice_date,
            document: SupplierDocument::Invoice,
            value,
        })
    }

    /// The plan of an admission: every request fixed from the invoice.
    pub(super) fn plan(
        &self,
        listing_as_of: bridge_tally_core::TallyDate,
    ) -> Result<InvoiceReadPlan, Verdict> {
        Ok(InvoiceReadPlan {
            company_name: self.identity.display_name().to_string(),
            listing_as_of,
            precheck: queued_precheck,
            listing_ledgers: self.scope()?.part().clone(),
            rates: self.request(Need::Rates)?,
            ledger_parents: self.scope()?.parents(),
            voucher_types: self.request(Need::VoucherTypes)?,
            number: (0..self.months()?.len())
                .map(|index| self.request(Need::Number(index)))
                .collect::<Result<_, _>>()?,
            number_control: self.number_control_request()?,
            original_invoice: self.original_invoice_request()?,
            supplier_bills: self
                .supplier_bill_months()?
                .iter()
                .enumerate()
                .map(|(index, month)| {
                    Ok(crate::tally::approved_import::SupplierBillRead {
                        first: month.first().clone(),
                        last: month.last().clone(),
                        request: self.request(Need::SupplierBills(index))?,
                        supplier_ledger: match self.supplier_ledger()? {
                            Ok(_) => Ok(self.request(Need::SupplierLedgerBills(index))?),
                            Err(code) => Err(code),
                        },
                    })
                })
                .collect::<Result<_, _>>()?,
            supplier_bill_rule: queued_supplier_bill,
            registration: self.request(Need::Registration)?,
            company_hsn: self.request(Need::CompanyHsn)?,
            group_hsn: self.request(Need::GroupHsn)?,
        })
    }

    /// Classify the invoice on the answers read so far: the observation the
    /// build records, a refusal, or the next answer needed. The same function
    /// runs in the build, in the re-read before the dialog and after it, and in
    /// the queue (#1337); each answer is judged as it arrives, in this order,
    /// so a refusal needs none of the reads after it. Each refusal carries its
    /// class's code (`code_for_class`).
    pub(super) fn judge(&self, answers: &InvoiceAnswers) -> Result<InvoiceObserved, Verdict> {
        let class = self.class()?;
        self.judge_answers(answers)
            .map_err(|verdict| match verdict {
                Verdict::Refused(refusals) => Verdict::Refused(for_class(class, refusals)),
                other => other,
            })
    }

    fn judge_answers(&self, answers: &InvoiceAnswers) -> Result<InvoiceObserved, Verdict> {
        let voucher = self.voucher;
        let Some(detail) = voucher.invoice.as_ref() else {
            return Err(refusing(refuse(InvoiceInputCode::DetailRequired)));
        };
        let as_of = self.as_of()?;
        let type_name = detail.voucher_type_name.clone();
        let party_name = party_entry(voucher)
            .map(|entry| entry.ledger.clone())
            .ok_or_else(|| refusing(refuse(InvoiceRefusalCode::PartyMissing)))?;
        let scope = self.scope()?;

        // 0. Refuse a book whose vouchers are too many for the number read.
        let Some(marks) = answers.marks.as_deref() else {
            return Err(Verdict::Need(Need::Marks));
        };
        let mark = size_gate(marks, self.identity.company_guid())?;

        // 0b. A note's original invoice must be in the book: a live Sales-class
        // voucher of its number and date in its month's read (#2346, question
        // 3b). Read before the masters, so a note against an invoice the book
        // does not hold costs one read.
        if let Some(original) = self.original()? {
            let Some(body) = answers.original_invoice.as_deref() else {
                return Err(Verdict::Need(Need::OriginalInvoice));
            };
            let number = original.number.as_str();
            match wire::original_invoice_row(body, number, original.date.as_str())
                .map_err(|code| Verdict::Failed(code.into()))?
            {
                wire::OriginalInvoiceRow::Live => {}
                wire::OriginalInvoiceRow::Absent => {
                    return Err(refusing(refuse_value(
                        InvoiceRefusalCode::NoteOriginalInvoiceNotInBook,
                        number,
                    )));
                }
                wire::OriginalInvoiceRow::Cancelled => {
                    return Err(refusing(refuse_value(
                        InvoiceRefusalCode::NoteOriginalInvoiceCancelled,
                        number,
                    )));
                }
            }
        }

        // 1. The compliance listing.
        let Some(listing) = answers.listing.as_ref() else {
            return Err(Verdict::Need(Need::Listing));
        };
        scope.prove_listing(listing).map_err(refusing)?;
        let index =
            bridge_tally_protocol::group_ancestry::GroupIndex::build(listing.groups.clone());
        // 1b. Each ledger's GST rate and rounding, from the same listing with
        // four fields added (W7, 10 Oct 2026): the tax is worked out from the
        // sales ledger's own rate, so the rate is read, never inferred.
        let Some(rates_body) = answers.rates.as_deref() else {
            return Err(Verdict::Need(Need::Rates));
        };
        let (rates, listed) = wire::parse_ledger_rates_and_rows(
            rates_body,
            self.identity.company_guid(),
            &self.named(),
        )
        .map_err(|code| Verdict::Failed(code.into()))?;
        // A scoped read is believed only when its rows are exactly the named
        // ledgers, with the catalogue's names and parents.
        scope.prove(&listed).map_err(refusing)?;
        let mut facts = BTreeMap::new();
        for entry in &voucher.entries {
            let matching = listing
                .records
                .iter()
                .filter(|record| record.ledger.name == entry.ledger)
                .collect::<Vec<_>>();
            let [record] = matching.as_slice() else {
                // Absent or repeated: classification reports it as not observed.
                continue;
            };
            let parent = record.ledger.parent.returned_text().map(str::to_string);
            let chain = index.ancestry_chain(parent.as_deref());
            let (reserved_groups, group_names) = if chain.is_complete() {
                chain
                    .hops
                    .iter()
                    .map(|hop| (hop.reserved_name.clone(), hop.name.clone()))
                    .unzip()
            } else {
                (Vec::new(), Vec::new())
            };
            let (gstin, registration_type) = gstin_evidence(
                record.ledger.party_gstin.returned_text(),
                &record.fields.gst_registrations,
                &as_of,
            );
            facts.insert(
                entry.ledger.clone(),
                LedgerFacts {
                    reserved_groups,
                    group_names,
                    duty_head: duty_head_of(&record.fields.gst_duty_head),
                    gstin,
                    registration_type,
                    bill_wise: None,
                    rates: rates.get(&entry.ledger).cloned(),
                },
            );
        }

        // 2. The party's bill-wise flag, from the ledger catalogue the build
        // already reads (the V2 catalogue carries ISBILLWISEON per ledger,
        // section 12a.15): no extra read, and the same answer the bill-wise
        // approval gate judges.
        let bill_wise = party_bill_wise_in(self.catalogue, &party_name).ok_or_else(|| {
            refusing(refuse_ledger(
                InvoiceRefusalCode::PartyBillWiseUnknown,
                &party_name,
            ))
        })?;
        if let Some(fact) = facts.get_mut(&party_name) {
            fact.bill_wise = Some(bill_wise);
        }

        // 2b. A note is built only for a customer with no GSTIN in force on its
        // date: no note to a registered customer has been measured (#2346).
        // Judged from the listing already read, before the voucher type, so it
        // costs no read; a Sales invoice and a Purchase are classified as
        // before (a Purchase's supplier must be registered, #628).
        let class = self.class()?;
        match class {
            InvoiceClass::Sales | InvoiceClass::Purchase => {}
            InvoiceClass::CreditNote | InvoiceClass::DebitNote => {
                if facts
                    .get(&party_name)
                    .is_some_and(|fact| matches!(fact.gstin, GstinEvidence::InForce(_)))
                {
                    return Err(refusing(refuse_ledger(
                        InvoiceRefusalCode::NoteRegisteredCustomerNotSupported,
                        &party_name,
                    )));
                }
            }
        }

        // 3. The voucher type: named by the caller, never chosen.
        let Some(types_body) = answers.voucher_types.as_deref() else {
            return Err(Verdict::Need(Need::VoucherTypes));
        };
        let types =
            wire::parse_voucher_types(types_body).map_err(|code| Verdict::Failed(code.into()))?;
        let resolved = wire::resolve_voucher_type(&types, &type_name, class.reserved())
            .map_err(|code| refusing(refuse_value(code, &type_name)))?;

        // 3b. The number must not already be in use on a Sales-class voucher
        // of the invoice's financial year, compared as the leading-zero rule
        // folds it (#2162 item 11, decided 4 November 2026). Each month's
        // answer is judged as it arrives; the first that holds the number
        // refuses, with the IRN of the holders that month shows.
        let number = self.number()?;
        let number = number.as_str();
        let months = self.months()?;
        for body in &answers.number {
            if let wire::NumberHolding::Held { with_irn } =
                wire::number_holding(body, class, number)
                    .map_err(|code| Verdict::Failed(code.into()))?
            {
                let code = if with_irn {
                    InvoiceRefusalCode::NumberAlreadyUsedWithIrn
                } else {
                    InvoiceRefusalCode::NumberAlreadyUsed
                };
                return Err(refusing(refuse_value(code, number)));
            }
        }
        match answers.number.len().cmp(&months.len()) {
            std::cmp::Ordering::Less => {
                return Err(Verdict::Need(Need::Number(answers.number.len())));
            }
            std::cmp::Ordering::Greater => {
                return Err(unusable(InvoiceJudgeCode::PlanInconsistent))
            }
            std::cmp::Ordering::Equal => {}
        }
        // 3c. "No voucher carries this number" is believed only beside a
        // control: the same read for an invoice this company is known to hold
        // must find it (a read that matches nothing on this Tally fails
        // here), or the book holds no voucher at all, or no invoice of this
        // company stands as sent (the read-back is then the check).
        let _absence = match self.control {
            super::ledger::NumberControl::Known {
                batch_id,
                number: known,
                date,
                guid,
            } => {
                // A control dated inside the year is looked for in its month's
                // answer; one dated outside it in its own month's read.
                let control_body = match month_holding(&months, date) {
                    Some(index) => answers.number[index].as_str(),
                    None => match answers.number_control.as_deref() {
                        Some(body) => body,
                        None => return Err(Verdict::Need(Need::NumberControl)),
                    },
                };
                if !wire::control_row_found(control_body, class, known, date)
                    .map_err(|code| Verdict::Failed(code.into()))?
                {
                    let miss = wire::control_miss(control_body, class, guid.as_deref())
                        .map_err(|code| Verdict::Failed(code.into()))?;
                    return Err(refusing(InvoiceRefusal {
                        code: InvoiceRefusalCode::NumberControlMissing.into(),
                        detail: RefusalDetail::ControlMissing(Box::new(ControlMissing {
                            batch_id: batch_id.clone(),
                            number: known.clone(),
                            date: date.clone(),
                            miss,
                        })),
                    }));
                }
                NumberAbsence::Controlled
            }
            super::ledger::NumberControl::NoneStanding => {
                absence_without_control(false, mark.value).map_err(refusing)?
            }
            super::ledger::NumberControl::NoneVerified => {
                absence_without_control(true, mark.value).map_err(refusing)?
            }
        };

        // 3d. A Purchase's supplier bill must not already be booked in its
        // financial year's Purchases of this supplier, by ledger or GSTIN
        // (#628). Each month's answer is judged as it arrives, as the number's
        // are; the first that holds a copy refuses, naming its voucher, and an
        // answer that cannot be judged refuses as not checked, so no later
        // month is read. A month too large to read whole is read for the
        // vouchers touching the supplier's ledger alone, and the observation
        // names it. Every other invoice reads no month here.
        let bill_months = self.supplier_bill_months()?;
        let mut supplier_ledger_months = Vec::new();
        if !bill_months.is_empty() {
            // Each bill month is paired with the number month of the same
            // dates (a Purchase's bill is in its own year); lists of two
            // lengths are never zipped.
            if bill_months.len() != months.len() {
                return Err(unusable(InvoiceJudgeCode::PlanInconsistent));
            }
            let number_of = |month: &crate::agent::read_profiles::CalendarMonth| {
                months
                    .iter()
                    .position(|(first, last)| first == month.first() && last == month.last())
                    .and_then(|index| answers.number.get(index))
            };
            let incoming = self.incoming_bill()?;
            let gstin = match facts.get(&party_name).map(|fact| &fact.gstin) {
                Some(GstinEvidence::InForce(gstin)) => Some(gstin.as_str()),
                _ => None,
            };
            let supplier = supplier_bills::Supplier {
                ledger: &party_name,
                gstin,
            };
            // Which read checks each month, from its number month's size: the
            // same rule the queue asks before it sends each month.
            let ledger = self.supplier_ledger()?.map(|_| ());
            let send = |month: &crate::agent::read_profiles::CalendarMonth| {
                supplier_bills::month_bound(number_of(month).map(String::as_str)).send(ledger)
            };
            for (month, answer) in bill_months.iter().zip(&answers.supplier_bills) {
                let judged = match (send(month), answer) {
                    // The control: the number read of the same month.
                    (Ok(SupplierBillSend::Month), SupplierBillAnswer::Month(body)) => {
                        number_of(month)
                            .ok_or("supplier_bills_control_unavailable")
                            .and_then(|number| {
                                wire::class_guids(number, class).map_err(InvoiceReadCode::as_str)
                            })
                            .and_then(|control| {
                                supplier_bills::copy_in_month(
                                    body,
                                    self.identity.company_guid(),
                                    month,
                                    &supplier,
                                    &incoming,
                                    &control,
                                )
                            })
                    }
                    // Classed, row by row, by the number read of the same
                    // month, which must hold every row.
                    (
                        Ok(SupplierBillSend::SupplierLedger),
                        SupplierBillAnswer::SupplierLedger(body),
                    ) => {
                        supplier_ledger_months.push(month.first().as_str().to_string());
                        number_of(month)
                            .ok_or("supplier_bills_control_unavailable")
                            .and_then(|number| {
                                wire::guid_classes(number, class).map_err(InvoiceReadCode::as_str)
                            })
                            .and_then(|classes| {
                                supplier_bills::copy_in_supplier_ledger_month(
                                    body,
                                    self.identity.company_guid(),
                                    month,
                                    &supplier,
                                    &incoming,
                                    &classes,
                                )
                            })
                    }
                    // An answer to a read the rule would not have sent.
                    _ => return Err(unusable(InvoiceJudgeCode::PlanInconsistent)),
                };
                match judged {
                    Ok(None) => {}
                    Ok(Some(supplier_bills::BookedCopy::Booked(holder))) => {
                        return Err(refusing(refuse_value(
                            PurchaseRefusalCode::SupplierBillAlreadyBooked,
                            holder.named(),
                        )));
                    }
                    Ok(Some(supplier_bills::BookedCopy::PossiblyBooked(holder))) => {
                        return Err(refusing(refuse_value(
                            PurchaseRefusalCode::SupplierBillPossiblyBooked,
                            holder.named(),
                        )));
                    }
                    Err(reason) => {
                        return Err(refusing(supplier_bills_not_checked(month, reason)));
                    }
                }
            }
            // The next month is read whole only if its number month predicts
            // its answer within the read budget (`month_bound`), else for the
            // supplier's ledger alone, else not at all.
            let next = answers.supplier_bills.len();
            if let Some(month) = bill_months.get(next) {
                return Err(match send(month) {
                    Ok(SupplierBillSend::Month) => Verdict::Need(Need::SupplierBills(next)),
                    Ok(SupplierBillSend::SupplierLedger) => {
                        Verdict::Need(Need::SupplierLedgerBills(next))
                    }
                    Err(reason) => refusing(supplier_bills_not_checked(month, &reason.detail())),
                });
            }
        }
        if answers.supplier_bills.len() != bill_months.len() {
            return Err(unusable(InvoiceJudgeCode::PlanInconsistent));
        }

        // 4. The company's own GST registration in force on the invoice date
        // (ADR 0004, slice 1); its state is the supplier's state.
        let Some(registration_body) = answers.registration.as_deref() else {
            return Err(Verdict::Need(Need::Registration));
        };
        let registration = wire::parse_company_registration(
            registration_body,
            self.identity.company_guid(),
            &as_of,
        )
        .map_err(|outcome| match outcome {
            wire::RegistrationOutcome::Refused(code) => refusing(refuse(code)),
            wire::RegistrationOutcome::Failed(code) => unusable(code),
        })?;

        let roles = classify_sales_invoice(voucher, &facts, &registration.state, &as_of)
            .map_err(Verdict::Refused)?;
        let party = &voucher.entries[roles.party].ledger;
        // A customer holding the company's own GSTIN: Tally lists such an
        // invoice as uncertain (section 9.16). Both GSTINs are valid here (the
        // classification checked the party's), so equal means byte-equal.
        if matches!(&facts[party].gstin, GstinEvidence::InForce(gstin) if *gstin == registration.gstin)
        {
            return Err(refusing(refuse_ledger(
                InvoiceRefusalCode::PartyGstinIsCompanyOwn,
                party,
            )));
        }
        let sales_ledgers: Vec<String> = roles
            .sales
            .iter()
            .map(|&index| voucher.entries[index].ledger.clone())
            .collect();
        // 5. The HSN/SAC each sales line's ledger resolves to on the invoice
        // date (#691, section 9.16), asked only of an invoice admitted so
        // far: a code is fixed in Tally and the rest by the caller, and an
        // invoice refused above costs these reads nothing. The company object
        // is read for every admitted invoice, because its settings decide
        // whether the measured order holds at any level, and it alone says
        // whether the company's GST is on; the groups only when a sales
        // ledger's own row defers.
        let (hsn_refusals, hsn_warnings) =
            self.sales_hsn_refusals(&sales_ledgers, &facts, &as_of, answers)?;
        if !hsn_refusals.is_empty() {
            return Err(Verdict::Refused(hsn_refusals));
        }
        Ok(observe(
            &facts[party].gstin,
            resolved.guid,
            bill_wise,
            registration.state,
            sales_ledgers,
            hsn_warnings,
            supplier_ledger_months,
        ))
    }

    /// One refusal per sales ledger (the classification's sales lines) whose
    /// HSN/SAC does not resolve on the invoice date, and the warnings on the
    /// codes that do, in ledger-name order; or the next answer the check
    /// needs. A company object whose GST setting is not on refuses the
    /// invoice first, by itself.
    fn sales_hsn_refusals(
        &self,
        sales_ledgers: &[String],
        facts: &BTreeMap<String, LedgerFacts>,
        as_of: &str,
        answers: &InvoiceAnswers,
    ) -> Result<(Vec<InvoiceRefusal>, Vec<wire::HsnWarning>), Verdict> {
        let mut sales = sales_ledgers
            .iter()
            .map(|name| (name, facts.get(name)))
            .collect::<Vec<_>>();
        sales.sort_by(|left, right| left.0.cmp(right.0));
        sales.dedup_by(|left, right| left.0 == right.0);
        let Some(company_body) = answers.company_hsn.as_deref() else {
            return Err(Verdict::Need(Need::CompanyHsn));
        };
        let company = wire::parse_company_hsn(company_body, self.identity.company_guid())
            .map_err(|code| Verdict::Failed(code.into()))?;
        // A tax invoice needs the company's GST on. Off, or not stated, the
        // invoice is refused whatever its lines resolve to.
        match company.gst {
            wire::CompanyGst::On => {}
            wire::CompanyGst::Off => {
                return Err(refusing(refuse(InvoiceRefusalCode::CompanyGstOff)))
            }
            wire::CompanyGst::Unstated => {
                return Err(refusing(refuse(InvoiceRefusalCode::CompanyGstUnstated)))
            }
        }
        // The build reads the groups only when a sales ledger's own row defers
        // to them. The queue's `read_invoice_plan` always reads them, and an
        // answer that is present is always parsed here, needed or not: a groups
        // answer that cannot be read fails the post in the queue only
        // (`InvoiceReadUnusable`, before any intent), never the build.
        let groups = match answers.group_hsn.as_deref() {
            Some(body) => Some(
                wire::parse_group_hsn(body, self.identity.company_guid())
                    .map_err(|code| Verdict::Failed(code.into()))?,
            ),
            None => None,
        };
        let steps = sales
            .iter()
            .map(|(name, fact)| {
                let chain = fact
                    .map(|fact| fact.group_names.as_slice())
                    .filter(|names| !names.is_empty());
                let rates = fact.and_then(|fact| fact.rates.as_ref());
                let step = match rates {
                    // Not reachable after the classification; this check
                    // never passes a ledger it did not read.
                    None => wire::HsnStep::Refused(wire::HSN_NOT_MEASURED),
                    Some(row) => {
                        wire::resolve_hsn(&row.hsn, chain, groups.as_ref(), &company, as_of)
                    }
                };
                let supply = rates.map_or(wire::SupplyType::NotJudged, |row| row.supply);
                (name.as_str(), step, supply)
            })
            .collect::<Vec<_>>();
        if groups.is_none()
            && steps
                .iter()
                .any(|(_, step, _)| *step == wire::HsnStep::NeedsGroups)
        {
            return Err(Verdict::Need(Need::GroupHsn));
        }
        Ok(hsn_admission(steps))
    }
}

impl super::super::Server {
    /// Read what the masters say about one Sales invoice, classify every leg,
    /// and record what was observed on the voucher. The reads: the company's
    /// marks, the ledger compliance listing of the invoice's ledgers (reserved
    /// group ancestry, duty head, the GSTIN in force on the invoice date), the
    /// same listing with each ledger's GST
    /// rate and rounding (the tax is worked out from it), the voucher types (the named type, its
    /// class and its series-level numbering), the vouchers carrying the number
    /// and the company's GST registration in force on the invoice date. The
    /// party's bill-wise flag comes from the
    /// catalogue the caller already read. Each answer is bound to the verified
    /// company.
    pub(super) async fn admit_sales_invoice(
        &self,
        identity: &super::super::VerifiedCompanyIdentity,
        voucher: &mut ImportVoucher,
        catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
    ) -> Result<super::super::Evidence, InvoiceAdmission> {
        Box::pin(self.admit_sales_invoice_planned(identity, voucher, catalogue))
            .await
            .map(|(evidence, _)| evidence)
    }

    /// [`Self::admit_sales_invoice`], also returning the reads it made as the
    /// plan the queue makes again under its lock (#1337).
    pub(super) async fn admit_sales_invoice_planned(
        &self,
        identity: &super::super::VerifiedCompanyIdentity,
        voucher: &mut ImportVoucher,
        catalogue: &bridge_tally_protocol::StandardLedgerCatalogV2,
    ) -> Result<(super::super::Evidence, InvoiceReadPlan), InvoiceAdmission> {
        if voucher.invoice.is_none() {
            return Err(refused(refuse(InvoiceInputCode::DetailRequired)));
        }
        // Only an invoice is admitted here; its class picks the number's control.
        let class = voucher
            .voucher_type
            .invoice_class()
            .ok_or_else(|| failed(InvoiceJudgeCode::PlanInconsistent))?;
        let year = financial_year_window(voucher.date.as_str())
            .ok_or_else(|| failed(InvoiceInputCode::DateInvalid))?;

        // A sent invoice of this company that is not verified posted stops
        // every further invoice until a person releases it (ADR 0004, slice
        // 4). Asked first, from the journal alone, so a stopped company costs
        // Tally no request; the post asks again under its lock.
        if let Some(batch_id) = self
            .import_invoice_stop(identity.company_guid())
            .map_err(|_| failed(InvoiceJudgeCode::StopUnreadable))?
        {
            return Err(refused(refuse_value(
                ImportBuildCode::InvoiceCompanyStopped,
                &batch_id,
            )));
        }
        // The journal's offer of a control for the number read, as it stands now.
        let control = self
            .import_invoice_number_control(
                identity.company_guid(),
                class,
                (year.0.as_str(), year.1.as_str()),
            )
            .map_err(|_| failed(InvoiceJudgeCode::NumberControlUnreadable))?;
        let today = bridge_tally_core::TallyDate::parse(super::super::tally_host_today())
            .map_err(|_| failed(ReadCode::CurrentDateInvalid))?;
        let judge = InvoiceJudge {
            identity,
            voucher: &*voucher,
            catalogue,
            control: &control,
        };
        let mut answers = InvoiceAnswers::default();
        let mut evidence: Option<super::super::Evidence> = None;
        let note = |evidence: &mut Option<super::super::Evidence>, read: super::super::Evidence| {
            *evidence = Some(match evidence.take() {
                Some(earlier) => super::super::combine_evidence(earlier, read),
                None => read,
            });
        };
        let observed = loop {
            match judge.judge(&answers) {
                Ok(observed) => break observed,
                Err(Verdict::Refused(refusals)) => return Err(InvoiceAdmission::Refused(refusals)),
                Err(Verdict::Failed(code)) => {
                    let failure = super::super::ToolFailure::from(code);
                    return Err(InvoiceAdmission::Failed(match evidence.clone() {
                        Some(read) => failure.with_prior_evidence(read),
                        None => failure,
                    }));
                }
                Err(Verdict::Need(need)) => match need {
                    Need::Marks => {
                        let (xml, read) = self
                            .post_read(
                                identity,
                                super::super::company_high_water_read(identity.company_name()),
                            )
                            .await?;
                        answers.marks = Some(xml);
                        note(&mut evidence, read);
                    }
                    Need::Listing => {
                        let ledgers = judge.scope().map_err(admission_of)?.part().clone();
                        let listing =
                            Box::pin(self.runtime.fetch_named_ledger_masters_with_evidence(
                                self.tally_config(),
                                identity,
                                today.clone(),
                                ledgers,
                            ))
                            .await
                            .map_err(|error| {
                                super::super::ToolFailure::from_runtime(
                                    "party_ledger_master_read_failed",
                                    error,
                                )
                            })?;
                        note(
                            &mut evidence,
                            super::super::evidence_from_runtime_read(listing.evidence.clone()),
                        );
                        answers.listing = Some(listing);
                    }
                    Need::CompanyHsn
                    | Need::Rates
                    | Need::VoucherTypes
                    | Need::Number(_)
                    | Need::NumberControl
                    | Need::OriginalInvoice
                    | Need::SupplierBills(_)
                    | Need::SupplierLedgerBills(_)
                    | Need::GroupHsn
                    | Need::Registration => {
                        let request = judge.request(need).map_err(admission_of)?;
                        let (xml, read, _) =
                            match (need, self.post_admitted_read(identity, request).await) {
                                (_, Ok(answer)) => answer,
                                (
                                    Need::SupplierBills(index) | Need::SupplierLedgerBills(index),
                                    Err(failure),
                                ) => {
                                    let months =
                                        judge.supplier_bill_months().map_err(admission_of)?;
                                    let month = months.get(index).ok_or_else(|| {
                                        failed(InvoiceJudgeCode::PlanInconsistent)
                                    })?;
                                    let sent = match need {
                                        Need::SupplierLedgerBills(_) => {
                                            SupplierBillSend::SupplierLedger
                                        }
                                        _ => SupplierBillSend::Month,
                                    };
                                    return Err(supplier_bill_read_failed(month, sent, failure));
                                }
                                (_, Err(failure)) => return Err(failure.into()),
                            };
                        note(&mut evidence, read);
                        // Each need names its own slot, so a need added
                        // without one does not compile.
                        let slot = match need {
                            Need::Number(_) => {
                                answers.number.push(xml);
                                continue;
                            }
                            Need::SupplierBills(_) => {
                                answers.supplier_bills.push(SupplierBillAnswer::Month(xml));
                                continue;
                            }
                            Need::SupplierLedgerBills(_) => {
                                answers
                                    .supplier_bills
                                    .push(SupplierBillAnswer::SupplierLedger(xml));
                                continue;
                            }
                            Need::Rates => &mut answers.rates,
                            Need::VoucherTypes => &mut answers.voucher_types,
                            Need::NumberControl => &mut answers.number_control,
                            Need::OriginalInvoice => &mut answers.original_invoice,
                            Need::CompanyHsn => &mut answers.company_hsn,
                            Need::GroupHsn => &mut answers.group_hsn,
                            Need::Registration => &mut answers.registration,
                            Need::Marks | Need::Listing => {
                                return Err(failed(InvoiceJudgeCode::PlanInconsistent));
                            }
                        };
                        *slot = Some(xml);
                    }
                },
            }
        };
        let plan = judge.plan(today).map_err(admission_of)?;
        if let Some(detail) = voucher.invoice.as_mut() {
            detail.observed = Some(observed);
        }
        match evidence {
            Some(evidence) => Ok((evidence, plan)),
            None => Err(failed(InvoiceJudgeCode::PlanInconsistent)),
        }
    }
}

/// The refusals and the warnings of the sales ledgers' last pass: a ledger
/// whose code resolved is never refused, only warned about.
fn hsn_admission(
    steps: Vec<(&str, wire::HsnStep, wire::SupplyType)>,
) -> (Vec<InvoiceRefusal>, Vec<wire::HsnWarning>) {
    let mut refusals = Vec::new();
    let mut warnings = Vec::new();
    for (name, step, supply) in steps {
        match step {
            wire::HsnStep::Resolved { code, level } => {
                warnings.extend(wire::hsn_warnings(name, &code, &level, supply));
            }
            wire::HsnStep::Refused(code) => refusals.push(refuse_ledger(code, name)),
            wire::HsnStep::NeedsGroups => {
                refusals.push(refuse_ledger(wire::HSN_NOT_MEASURED, name));
            }
        }
    }
    (refusals, warnings)
}

/// What the build records of an admitted invoice. `classify_sales_invoice` has
/// run: a GSTIN in force is a valid Regular one in the company's state, and no
/// GSTIN means an entry in force that says the customer is unregistered.
fn observe(
    party: &GstinEvidence,
    voucher_type_guid: String,
    party_bill_wise: bool,
    company_state: String,
    sales_ledgers: Vec<String>,
    hsn_warnings: Vec<wire::HsnWarning>,
    supplier_ledger_months: Vec<String>,
) -> InvoiceObserved {
    let party_gstin = match party {
        GstinEvidence::InForce(gstin) => Some(gstin.clone()),
        _ => None,
    };
    InvoiceObserved {
        voucher_type_guid,
        party_state: match party_gstin.as_deref() {
            Some(gstin) => gstin_state(gstin).unwrap_or_default().to_string(),
            None => company_state.clone(),
        },
        party_registration_type: if party_gstin.is_some() {
            "Regular".to_string()
        } else {
            "Unregistered/Consumer".to_string()
        },
        party_gstin,
        party_bill_wise,
        company_state,
        sales_ledgers,
        hsn_warnings,
        supplier_ledger_months,
    }
}

/// The XML of one Sales invoice, Credit Note or Debit Note, in the invoice
/// view, from the saved batch alone: the party leg first (a Sales invoice's
/// with its New Ref), then the other legs. A note is the same voucher with its
/// class's sides and its original invoice as its reference (row 2346-N134's
/// request, pinned byte for byte in the tests). The
/// header carries the buyer and consignee block a hand-keyed invoice carries
/// (section 9.16): the three names are the party ledger's name, because its
/// mailing name is not read; the consignee's state is the party's state; the
/// dealer type is the value the keyed invoices read.
///
/// A Purchase (#628) is the same voucher with its class's sides (section
/// 9.19: the supplier's leg a credit, the purchase and input tax legs debits),
/// its supplier's bill as its reference, the supplier's GSTIN and state, and
/// the company's state as the place of supply. It carries no buyer or
/// consignee block: on a keyed Purchase the buyer is the company (section
/// 9.19), whose name the render is not given, and no import of a Purchase
/// carrying or omitting that block has been measured. No e-invoice details.
pub(super) fn render_sales_invoice_xml(
    voucher: &ImportVoucher,
    remote_id: Uuid,
    date: &str,
    narration: &str,
    action: super::VoucherAction,
) -> Option<String> {
    let detail = voucher.invoice.as_ref()?;
    let observed = detail.observed.as_ref()?;
    let number = voucher.voucher_number.as_deref()?;
    // A Sales invoice's own number and date, a note's original invoice's: a
    // note that names none renders nothing rather than its own number there.
    let (reference, reference_date) = invoice_reference(voucher, date)?;
    // The New Ref is a Sales invoice's alone. A note to a bill-wise customer
    // is refused at the build; one saved so renders nothing rather than a note
    // On Account, which no lab row measured.
    // A Purchase is the same: a bill-wise supplier is refused at the build.
    let class = voucher.voucher_type.invoice_class()?;
    let new_ref = match class {
        InvoiceClass::Sales => observed.party_bill_wise,
        InvoiceClass::CreditNote | InvoiceClass::DebitNote | InvoiceClass::Purchase
            if observed.party_bill_wise =>
        {
            return None
        }
        InvoiceClass::CreditNote | InvoiceClass::DebitNote | InvoiceClass::Purchase => false,
    };
    // A Purchase writes no e-invoice details (`validate_supplier_bill`); one
    // saved with them renders nothing rather than drop them.
    let e_invoice = match (class, detail.e_invoice.as_ref()) {
        (_, None) => String::new(),
        (InvoiceClass::Purchase, Some(_)) => return None,
        (
            InvoiceClass::Sales | InvoiceClass::CreditNote | InvoiceClass::DebitNote,
            Some(details),
        ) => details.render(),
    };
    let party_entry = party_entry(voucher)?;
    let leg = |entry: &ImportEntry, bill: bool| {
        let signed = entry.amount.signed_lexeme(&entry.side);
        let allocation = if bill {
            format!(
                "<BILLALLOCATIONS.LIST><NAME>{}</NAME><BILLTYPE>New Ref</BILLTYPE><AMOUNT>{signed}</AMOUNT></BILLALLOCATIONS.LIST>",
                xml_escape(number)
            )
        } else {
            String::new()
        };
        format!(
            "<LEDGERENTRIES.LIST><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>{}</ISDEEMEDPOSITIVE><AMOUNT>{signed}</AMOUNT>{allocation}</LEDGERENTRIES.LIST>",
            xml_escape(&entry.ledger),
            entry.side.tally_positive()
        )
    };
    let mut legs = leg(party_entry, new_ref);
    for entry in voucher
        .entries
        .iter()
        .filter(|entry| !std::ptr::eq(*entry, party_entry))
    {
        legs.push_str(&leg(entry, false));
    }
    let type_name = xml_escape(&detail.voucher_type_name);
    let action = action.as_str();
    let party = xml_escape(&party_entry.ledger);
    let gstin = observed
        .party_gstin
        .as_deref()
        .map(|gstin| format!("<PARTYGSTIN>{}</PARTYGSTIN>", xml_escape(gstin)))
        .unwrap_or_default();
    let state = xml_escape(&observed.party_state);
    // The buyer and consignee block of a sales-side invoice, in its three
    // places; a Purchase has none (see above).
    let (buyer, consignee_state, consignee_country) = match class {
        InvoiceClass::Sales | InvoiceClass::CreditNote | InvoiceClass::DebitNote => (
            format!("<BASICBUYERNAME>{party}</BASICBUYERNAME><CONSIGNEEMAILINGNAME>{party}</CONSIGNEEMAILINGNAME>"),
            format!("<CONSIGNEESTATENAME>{state}</CONSIGNEESTATENAME>"),
            "<CONSIGNEECOUNTRYNAME>India</CONSIGNEECOUNTRYNAME>",
        ),
        InvoiceClass::Purchase => (String::new(), String::new(), ""),
    };
    Some(format!(
        "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER REMOTEID=\"{remote_id}\" VCHTYPE=\"{type_name}\" ACTION=\"{action}\" OBJVIEW=\"Invoice Voucher View\"><DATE>{date}</DATE><EFFECTIVEDATE>{date}</EFFECTIVEDATE><REFERENCEDATE>{}</REFERENCEDATE><REFERENCE>{}</REFERENCE><VOUCHERTYPENAME>{type_name}</VOUCHERTYPENAME><VOUCHERNUMBER>{}</VOUCHERNUMBER><PARTYLEDGERNAME>{party}</PARTYLEDGERNAME><PARTYNAME>{party}</PARTYNAME><BASICBASEPARTYNAME>{party}</BASICBASEPARTYNAME><PARTYMAILINGNAME>{party}</PARTYMAILINGNAME>{buyer}{gstin}<STATENAME>{state}</STATENAME>{consignee_state}<PLACEOFSUPPLY>{}</PLACEOFSUPPLY><GSTREGISTRATIONTYPE>{}</GSTREGISTRATIONTYPE><VATDEALERTYPE>Regular</VATDEALERTYPE><COUNTRYOFRESIDENCE>India</COUNTRYOFRESIDENCE>{consignee_country}<PERSISTEDVIEW>Invoice Voucher View</PERSISTEDVIEW><VCHENTRYMODE>Accounting Invoice</VCHENTRYMODE><ISINVOICE>Yes</ISINVOICE>{e_invoice}{narration}{legs}</VOUCHER></TALLYMESSAGE>",
        xml_escape(reference_date),
        xml_escape(reference),
        xml_escape(number),
        xml_escape(&detail.place_of_supply),
        xml_escape(&observed.party_registration_type),
    ))
}

#[cfg(test)]
#[path = "agent_import_invoice_tests.rs"]
mod tests;
