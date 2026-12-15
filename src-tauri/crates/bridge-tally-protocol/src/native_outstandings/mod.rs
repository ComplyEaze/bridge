//! Native `Bills Receivable`/`Bills Payable` + `List of Ledgers` outstandings
//! path.
//!
//! This is a second, independent way to reach [`crate::outstandings_shared::OutstandingsReport`]:
//! instead of scanning vouchers, it reads Tally's own bill-level reports
//! directly. Everything here was measured live against TallyPrime
//! (TALLY_PROTOCOL_REFERENCE ground truth captured 2026-08-07) and is
//! documented at each module:
//!
//! - `request` — exact request XML for both native reports.
//! - `date` — Tally's `D-MMM-YY` display dates: a bill date resolved in the
//!   pinned company's book window, a due date against its bill date.
//! - `wire` — the flat, inverted-`STATUS` Bills grammar and the
//!   `DATA`-scoped Ledger collection grammar (`CMPINFO` counter trap).
//! - `model` — row and result types; reuses `OutstandingsReport` so this
//!   path is a drop-in for the UI.
//! - `party_bills` — one party's open bills through `Ledger Outstandings`,
//!   tied to its ledger's closing (#2377).
//! - `party_name` — the party name that report's `LedgerName` variable
//!   admits: the marks, and the places of each, the lab read there (#2480).
//! - `compute` — assembles the report and the unallocated residual
//!   cross-check.

mod compute;
mod date;
mod group_name_index;
mod ledger_currency;
mod model;
mod party_bills;
mod party_name;
mod request;
mod wire;

pub use compute::{
    age_in_days, compute_native_outstandings, compute_native_outstandings_with_exclusions,
    NativeGroupSnapshot, NativeMasterSnapshot,
};
pub use date::{parse_native_bill_date, parse_native_due_date};
pub use group_name_index::{parse_group_name_index, GroupNameIndexError, GroupNameRow, NameShape};
pub use ledger_currency::{
    classify_ledger_currencies, parse_currency_master_list, BaseCurrencyName, CurrencyMasters,
    ForeignCurrencyLedger, IdentifiedBaseCurrency, LedgerCurrencies, LedgerCurrencyRefusal,
    ListedCurrency,
};
pub use model::{
    AgeingAnchor, BillClosing, CompanyCurrency, LedgerSnapshotEntry, NativeBillRow,
    NativeOutstandingsError, NativeOutstandingsResult, NativeOverdueCrosscheck, PartyResidual,
    UnadmittedBillRow, UnadmittedBillRows,
};
pub use party_bills::{
    parse_ledger_outstandings_answer, render_ledger_outstandings_request, PartyBill,
    PartyBillReference, PartyBillsAnswer, PartyBillsAnswerError, PartyBillsRead, PartyBillsRefusal,
};
pub use party_name::{
    Combination, LedgerOutstandingsParty, LedgerOutstandingsPartyError, Neighbour, WordKind,
    MARKED_NAME_MAX_CHARS, MEASURED_DEVANAGARI_WORD, MEASURED_FORMULA_WORDS, MEASURED_MARKS,
    MEASURED_MARK_MOST, MEASURED_MARK_PLACES, MEASURED_WORD_PAIRS,
};
pub use request::{
    ledger_guid_filter_parts, parent_filter_parts, render_company_base_currency_request,
    render_company_currency_request, render_company_currency_request_with_originalname,
    render_native_bills_request, render_native_group_snapshot_request,
    render_native_ledger_export_request, render_native_ledger_snapshot_request,
    render_native_ledger_snapshot_request_for_ledgers,
    render_native_ledger_snapshot_request_for_parents, render_native_voucher_export_request,
    render_native_voucher_type_export_request, render_party_ledger_master_request,
    render_party_ledger_master_request_for_ledgers, render_party_ledger_master_request_for_parents,
    render_party_ledger_master_request_for_parents_with_gst_details,
    render_party_ledger_master_request_for_parents_with_mailing_details,
    render_party_ledger_master_request_with_gst_details,
    render_party_ledger_master_request_with_mailing_details, NativeBillsReportKind,
    NativeLedgerExportPeriod, NativeLedgerExportPeriodError, NativeLedgerSnapshotPeriod,
    NativeLedgerSnapshotPeriodError,
};
pub(crate) use wire::is_foreign_currency_balance;
pub use wire::{
    parse_company_currency, parse_company_currency_name, parse_native_bill_rows,
    parse_native_bill_rows_unadmitted, parse_native_group_snapshot,
    parse_native_group_snapshot_with_evidence, parse_native_ledger_snapshot,
    parse_native_ledger_snapshot_classified, parse_native_ledger_snapshot_classified_for_company,
    parse_native_ledger_snapshot_for_company, ClassifiedLedgerSnapshot, NativeGroupSnapshotEntry,
};
pub use wire::{parse_compliance_ledger_snapshot_for_company, ComplianceLedgerSnapshot};
