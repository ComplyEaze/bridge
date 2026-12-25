//! The local stdio MCP surface. It uses Bridge's loopback-only Tally XML
//! transport. Posting is opt-in and requires an independent native confirmation.

use crate::local_files::directory::{ensure_private_directory, DirectoryAdmissionError};
use crate::local_files::file as local_file;
use crate::local_files::paths::default_data_dir;
use bridge_tally_protocol::outstandings_shared::DateBoundaryProfile;
use bridge_tally_protocol::xml_text::escape_text as xml_escape;

#[path = "agent_import.rs"]
mod agent_import;
pub use crate::tally::approved_import::{
    run_confirmation, run_masters_confirmation, run_release_confirmation,
    run_release_rows_confirmation, run_review_confirmation, run_settle_confirmation,
    run_stock_item_confirmation,
};
pub(crate) use agent_import::desktop_journal_review as desktop_journal;

// LAB-ONLY additive surface (audit-sprint 2026-09-14, Phase 3). Compiled only
// behind the `lab-writes` Cargo feature (not default, never enabled in a
// release/CI workflow -- see `tests/lab_writes_ci_gate.rs`) and every tool it
// registers additionally refuses at runtime unless `BRIDGE_LAB_WRITES=1` and
// the rest of the lab guard env is present. Never modifies the production
// write guards (`agent_import.rs`/`agent_import_post.rs`/`approved_import.rs`).
#[cfg(feature = "lab-writes")]
#[path = "agent_lab.rs"]
mod lab;

#[path = "agent_bank_statement.rs"]
mod bank_statement;
#[path = "agent_catalog.rs"]
mod catalog;
#[path = "agent_transfer_pairing.rs"]
mod transfer_pairing;
#[cfg(test)]
use catalog::tool_definitions;
use catalog::validate_tool_arguments;
#[path = "agent_protocol.rs"]
pub(super) mod agent_protocol;
#[path = "agent_receipt_fields.rs"]
mod agent_receipt_fields;
#[path = "agent_delivery.rs"]
mod delivery;
use agent_protocol::serve_stdio;
#[path = "agent_company.rs"]
mod company;
use company::*;
#[path = "agent_cash_flow.rs"]
mod cash_flow;
#[path = "agent_company_features.rs"]
mod company_features;
#[path = "agent_currencies.rs"]
mod currencies;
#[path = "agent_failure_code.rs"]
mod failure_code;
use failure_code::{AgentSettingCode, AgentToolCode, ArgumentRefusal, FailureCode};
#[path = "agent_gst_status.rs"]
mod gst_status;
#[path = "agent_gst_uncertain.rs"]
mod gst_uncertain;
#[path = "agent_headline.rs"]
mod headline;
#[path = "agent_ledger_candidates.rs"]
mod ledger_candidates;
#[path = "agent_month_register.rs"]
mod month_register;
#[path = "agent_negative_ledgers.rs"]
mod negative_ledgers;
#[path = "agent_negative_stock.rs"]
mod negative_stock;
#[path = "agent_stock_by_godown.rs"]
mod stock_by_godown;
use ledger_candidates::{
    ledger_match_json, resolve_catalogue_ledger_or_refuse, resolve_ledger_or_refuse,
    CatalogueLedger,
};
#[path = "agent_ledgers.rs"]
mod ledgers;
#[path = "agent_masters.rs"]
mod masters;
#[path = "agent_stock_by_batch.rs"]
mod stock_by_batch;
#[path = "agent_stock_summary.rs"]
mod stock_summary;
use ledgers::{ListingKind, ListingSnapshot, ListingSnapshots};
use vouchers::VoucherPages;
#[path = "agent_bill_trail.rs"]
mod bill_trail;
#[path = "agent_outstandings.rs"]
mod outstandings;
#[path = "agent_party_bills.rs"]
mod party_bills;
#[path = "agent_presence.rs"]
mod presence;
#[path = "agent_voucher_search.rs"]
mod voucher_search;
#[path = "agent_vouchers.rs"]
mod vouchers;
use voucher_search::VoucherSearch;
#[path = "agent_voucher_groups.rs"]
mod voucher_groups;
#[path = "agent_voucher_summary.rs"]
mod voucher_summary;
#[cfg(test)]
use outstandings::*;
use voucher_groups::Placements;
use voucher_summary::{SummaryGroup, SummaryRequest};
#[path = "agent_movement.rs"]
mod movement;
#[path = "agent_register.rs"]
mod register;
#[path = "agent_statement_tie_out.rs"]
mod statement_tie_out;
#[path = "agent_statements.rs"]
mod statements;
#[path = "agent_trial_balance.rs"]
mod trial_balance;
#[cfg(test)]
use movement::parse_movement_vouchers;
#[path = "agent_responses.rs"]
mod responses;
use responses::*;
#[path = "agent_voucher_parse.rs"]
mod voucher_parse;
use voucher_parse::*;
#[path = "agent_read_validation.rs"]
mod read_validation;
use read_validation::validate_agent_envelope;
#[path = "agent_change_parse.rs"]
mod change_parse;
use change_parse::*;
#[path = "agent_read_profiles.rs"]
mod read_profiles;
use read_profiles::*;
#[path = "agent_audit_read.rs"]
mod audit_read;
#[path = "agent_audit_run.rs"]
mod audit_run;
#[path = "agent_read_cost.rs"]
mod read_cost;
#[path = "agent_read_cost_preview.rs"]
mod read_cost_preview;
#[path = "agent_voucher_window.rs"]
mod voucher_window;
use voucher_window::*;
#[path = "agent_voucher_type_class.rs"]
mod voucher_type_class;
use voucher_type_class::*;
#[path = "agent_movement_math.rs"]
mod movement_math;
use movement_math::*;
#[path = "agent_egress.rs"]
mod egress;
use egress::{append_egress_line, read_egress_tail};
#[path = "agent_terms.rs"]
pub(crate) mod terms;

use crate::tally::runtime::RuntimeReadEvidence;
use crate::tally::{
    ExposureDirection, OpenBillRow, OutstandingsAgeingAnchor, OutstandingsLoadResult, TallyConfig,
    TallyRuntime, UnallocatedComposition, UnallocatedParty, VerifiedCompanyIdentity,
};
use bridge_tally_protocol::xml_read_profiles::{
    ReadOnlyProfile, ValidatedCompanyName, ValidatedDateRange,
};
use bridge_tally_protocol::{TallyCompany, TallyLedger};
use bridge_tally_transport::{canonical_loopback_origin, TallyEndpointConfig};
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::env;
#[cfg(test)]
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};

const SERVER_NAME: &str = "bridge-tally";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// The date (YYYY-MM-DD) of the release this build belongs to, from `release-date.txt` through
/// `build.rs`. `scripts/next-version.mjs --apply` writes it with the version. A build made between
/// releases carries the last release's date, so its notice comes early; a computer clock running
/// forward when `--apply` ran would delay it (#2391).
const RELEASE_DATE: &str = env!("BRIDGE_RELEASE_DATE");
/// A build whose date is more than this many days before the computer's date gets the notice.
const BUILD_NOTICE_AFTER_DAYS: i64 = 60;
const MAX_EVIDENCE_RECORDS: usize = 256;
const SUPPORTED_PROTOCOL_VERSIONS: [&str; 2] = ["2025-06-18", "2024-11-05"];
const PARTY_NAME_MARKER: &str = "$bridge_agent_party_name";

/// A response-only marker for text that identifies a party. It serializes to
/// an internal object so [`redact_value`] can materialize or mask it without
/// relying on a field-name allowlist.
#[derive(Clone, Debug)]
pub(super) struct PartyName(String);

impl PartyName {
    pub(super) fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

impl Serialize for PartyName {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeMap;

        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry(PARTY_NAME_MARKER, &self.0)?;
        map.end()
    }
}

pub(super) fn party_name(value: impl Into<String>) -> PartyName {
    PartyName::new(value)
}

fn party_name_value(value: String) -> Value {
    serde_json::to_value(party_name(value)).unwrap_or_default()
}

/// A row's `parent`, shown as Tally sent the root (`tally_root_as_sent`). Call it on the
/// row an answer carries, never on one a later step reads back: some listings walk the
/// group chain from the held row's parent, which must stay the decoders' form.
fn show_root_parent(row: &mut Value) {
    let Some(Value::String(parent)) = row.get("parent") else {
        return;
    };
    let shown = bridge_tally_protocol::tally_root_as_sent(parent).into_owned();
    row["parent"] = Value::String(shown);
}

fn mark_party_field(value: &mut Value, field: &str) {
    let Some(object) = value.as_object_mut() else {
        return;
    };
    let Some(Value::String(name)) = object.remove(field) else {
        return;
    };
    object.insert(field.to_string(), party_name_value(name));
}

/// Marks a text field only when it holds text: an address Tally returned empty
/// stays empty, not "…".
fn mark_party_field_if_text(value: &mut Value, field: &str) {
    let has_text = value
        .get(field)
        .and_then(Value::as_str)
        .is_some_and(|text| !text.is_empty());
    if has_text {
        mark_party_field(value, field);
    }
}

fn mark_compliance_party_names(mut compliance: Value) -> Value {
    for field in ["name_on_pan", "bank_account_holder_name", "bank_details"] {
        mark_party_field(&mut compliance, field);
    }
    // The flat address and every mailing address line can repeat the party's
    // name (a "C/o" or a firm name on its first line), so they are masked like
    // the name (#1490). The PIN code, state and country stay readable.
    mark_party_field_if_text(&mut compliance, "address");
    // A mailing entry's `mailing_name` is the party's name as Tally prints it on its
    // address block (#1490): masked like the row's own name, or it would carry it out.
    if let Some(entries) = compliance
        .pointer_mut("/mailing_details/entries")
        .and_then(Value::as_array_mut)
    {
        for entry in entries {
            mark_party_field(entry, "mailing_name");
            if let Some(lines) = entry.get_mut("address_lines").and_then(Value::as_array_mut) {
                for line in lines {
                    if let Some(text) = line.as_str().filter(|text| !text.is_empty()) {
                        *line = party_name_value(text.to_string());
                    }
                }
            }
        }
    }
    compliance
}

/// An entry's ledger and, when it carries cost-centre allocations, the names of their cost
/// categories and cost centres: a customer-named or job-work cost centre can carry a party's
/// name, and the masters tool masks the same names under `mask_parties`. Every tool that
/// returns a voucher's entries marks them through this one function.
fn mark_entry_party_names(entry: &mut Value) {
    mark_party_field(entry, "ledger");
    if let Some(allocations) = entry
        .get_mut("cost_centre_allocations")
        .and_then(Value::as_array_mut)
    {
        for allocation in allocations {
            mark_party_field(allocation, "cost_centre");
            mark_party_field(allocation, "category");
        }
    }
    mark_goods_line_party_names(entry, "goods_lines");
}

/// A goods line's item, godown and batch, for the reason the masters tool masks item and
/// godown names: a supplier-named item or a job-work godown can carry a party's name, and
/// a batch name is whatever text was typed (#2015).
fn mark_goods_line_party_names(holder: &mut Value, list: &str) {
    if let Some(lines) = holder.get_mut(list).and_then(Value::as_array_mut) {
        for line in lines {
            mark_party_field(line, "stock_item");
            if let Some(batches) = line.get_mut("batches").and_then(Value::as_array_mut) {
                for batch in batches {
                    for field in ["godown", "batch"] {
                        if let Some(state) = batch.get_mut(field) {
                            mark_party_field(state, "value");
                        }
                    }
                }
            }
        }
    }
}

/// Whether an answer that returns a voucher's entries shows their bank allocations (#1231).
/// Only `vouchers` called with `bank_allocations: true` shows them; the parse always reads them,
/// for the readers inside ComplyEaze Bridge that use them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BankAllocationsShown {
    Withheld,
    Shown,
}

impl BankAllocationsShown {
    /// From the `bank_allocations` argument: absent or false withholds them.
    pub(super) fn from_args(args: &Value) -> Result<Self, ArgumentRefusal> {
        Ok(match optional_bool(args, "bank_allocations")? {
            Some(true) => Self::Shown,
            Some(false) | None => Self::Withheld,
        })
    }
}

/// An entry as an answer that did not ask for bank allocations shows it: without them.
fn withhold_entry_bank_allocations(entry: &mut Value) {
    if let Some(entry) = entry.as_object_mut() {
        entry.remove("bank_allocations");
        entry.remove("bank_allocations_unreadable");
    }
}

/// A voucher's entries without their bank allocations, unless `shown` asks for them.
fn present_voucher_bank_allocations(mut voucher: Value, shown: BankAllocationsShown) -> Value {
    if shown == BankAllocationsShown::Withheld {
        if let Some(entries) = voucher.get_mut("amounts").and_then(Value::as_array_mut) {
            entries.iter_mut().for_each(withhold_entry_bank_allocations);
        }
    }
    voucher
}

/// Whether an answer that returns a voucher's entries shows their goods lines (#2015).
/// Only `vouchers` called with `goods_lines: true` shows them; the parse always reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GoodsLinesShown {
    Withheld,
    Shown,
}

impl GoodsLinesShown {
    /// From the `goods_lines` argument: absent or false withholds them.
    pub(super) fn from_args(args: &Value) -> Result<Self, ArgumentRefusal> {
        Ok(match optional_bool(args, "goods_lines")? {
            Some(true) => Self::Shown,
            Some(false) | None => Self::Withheld,
        })
    }
}

/// An entry as an answer that did not ask for goods lines shows it: without them.
fn withhold_entry_goods_lines(entry: &mut Value) {
    if let Some(entry) = entry.as_object_mut() {
        entry.remove("goods_lines");
        entry.remove("goods_lines_unreadable");
    }
}

/// A voucher's entries without their goods lines, unless `shown` asks for them.
fn present_voucher_goods_lines(mut voucher: Value, shown: GoodsLinesShown) -> Value {
    if shown == GoodsLinesShown::Withheld {
        if let Some(entries) = voucher.get_mut("amounts").and_then(Value::as_array_mut) {
            entries.iter_mut().for_each(withhold_entry_goods_lines);
        }
    }
    voucher
}

/// Whether an answer that returns a voucher's entries shows their GST details (#2027): each
/// entry's rates per duty head, taxability and type of supply. Only `vouchers` called with
/// `include_gst_details: true` shows them, and only that call's parse reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GstDetailsShown {
    Withheld,
    Shown,
}

impl GstDetailsShown {
    /// From the `include_gst_details` argument: absent or false withholds them.
    pub(super) fn from_args(args: &Value) -> Result<Self, ArgumentRefusal> {
        Ok(match optional_bool(args, "include_gst_details")? {
            Some(true) => Self::Shown,
            Some(false) | None => Self::Withheld,
        })
    }
}

/// An entry as an answer that did not ask for GST details shows it: without them.
fn withhold_entry_gst_details(entry: &mut Value) {
    if let Some(entry) = entry.as_object_mut() {
        entry.remove("gst_details");
        entry.remove("gst_details_unreadable");
    }
}

/// A voucher's entries without their GST details, unless `shown` asks for them.
fn present_voucher_gst_details(mut voucher: Value, shown: GstDetailsShown) -> Value {
    if shown == GstDetailsShown::Withheld {
        if let Some(entries) = voucher.get_mut("amounts").and_then(Value::as_array_mut) {
            entries.iter_mut().for_each(withhold_entry_gst_details);
        }
    }
    voucher
}

fn mark_voucher_party_names(mut voucher: Value) -> Value {
    for field in ["party", "party_ledger_name"] {
        mark_party_field(&mut voucher, field);
    }
    if let Some(entries) = voucher.get_mut("amounts").and_then(Value::as_array_mut) {
        for entry in entries {
            mark_entry_party_names(entry);
        }
    }
    mark_goods_line_party_names(&mut voucher, "stock_lines");
    // The transporter, the carrier and the vehicle number name or identify a business or person
    // other than the book's own; the other dispatch details stay as the book has them, as place of
    // supply does.
    if let Some(dispatch) = voucher.get_mut("dispatch") {
        for field in ["dispatched_through", "carrier", "vehicle_no"] {
            if let Some(state) = dispatch.get_mut(field) {
                mark_party_field(state, "value");
            }
        }
    }
    voucher
}

fn open_bill_json(bill: &OpenBillRow) -> Value {
    let mut value = serde_json::to_value(bill).unwrap_or_default();
    mark_party_field(&mut value, "party");
    value
}

fn unallocated_party_json(party: &UnallocatedParty) -> Value {
    let mut value = serde_json::to_value(party).unwrap_or_default();
    mark_party_field(&mut value, "party");
    // The ledger's bill-wise flag, written from the composition that carries it
    // so the two cannot disagree. Absent with the composition.
    if let (Some(object), Some(composition)) = (value.as_object_mut(), party.composition) {
        object.insert(
            "ledger_bill_wise".to_string(),
            Value::Bool(matches!(
                composition,
                UnallocatedComposition::BillWiseLedgerComponentsNotSeparated
            )),
        );
    }
    value
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redaction {
    None,
    MaskParties,
    DropNarration,
}

impl Redaction {
    fn from_env() -> Result<Self, AgentSettingCode> {
        match env::var("BRIDGE_AGENT_REDACTION") {
            Ok(value) => Self::from_setting(Some(&value)),
            Err(env::VarError::NotPresent) => Self::from_setting(None),
            Err(_) => Err(AgentSettingCode::RedactionSettingInvalid),
        }
    }

    fn from_setting(value: Option<&str>) -> Result<Self, AgentSettingCode> {
        value.map_or(Ok(Self::None), Self::parse)
    }

    fn parse(value: &str) -> Result<Self, AgentSettingCode> {
        match value {
            "none" => Ok(Self::None),
            "mask_parties" => Ok(Self::MaskParties),
            "drop_narration" => Ok(Self::DropNarration),
            _ => Err(AgentSettingCode::RedactionSettingInvalid),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::MaskParties => "mask_parties",
            Self::DropNarration => "drop_narration",
        }
    }
}

#[derive(Clone)]
struct Settings {
    endpoint: TallyEndpointConfig,
    data_dir: PathBuf,
    max_rows: usize,
    max_bytes: usize,
    redaction: Redaction,
    import_enabled: bool,
    posting: Posting,
    /// `BRIDGE_AGENT_ENABLE_MASTER_WRITES`, in force only together with
    /// posting (`BRIDGE_AGENT_ENABLE_WRITES`, `Posting::On`): lets
    /// `prepare_ledger_creates`, `post_ledger_creates`, `prepare_stock_item`
    /// and `post_stock_item` be listed and called. Off by default; the
    /// extension maps its own setting to it.
    master_writes_enabled: bool,
    /// Whether the tax-audit tool (`audit_test_run`) is listed and callable. Off by default:
    /// the extension's setting turns it on.
    audit_enabled: bool,
}

/// Whether this server may post to Tally. One setting governs every post: one
/// voucher per approval, or a saved batch of 2 to 50 under one approval of its
/// summary (#1090). Off by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Posting {
    Off,
    On,
    /// Posting is on, but the retired `BRIDGE_AGENT_ENABLE_BATCH_POST` is still
    /// set. Someone may have set it off on purpose to keep to one voucher at a
    /// time, so `post_import` refuses in band (`setting_retired`) until it is
    /// removed, rather than widening posting silently or stopping every tool.
    RetiredSettingPresent,
}

impl Posting {
    /// The posting setting, and whether the retired batch setting is present
    /// with any value. The retired one matters only while posting is on.
    fn from_settings(enabled: bool, retired_present: bool) -> Self {
        match (enabled, retired_present) {
            (false, _) => Self::Off,
            (true, true) => Self::RetiredSettingPresent,
            (true, false) => Self::On,
        }
    }

    /// Posting is configured on: the posting tools are listed and reachable,
    /// even when the retired setting still makes `post_import` refuse.
    pub(super) fn enabled(self) -> bool {
        self != Self::Off
    }

    #[cfg(test)]
    pub(super) fn from_enabled(enabled: bool) -> Self {
        if enabled {
            Self::On
        } else {
            Self::Off
        }
    }
}

impl Settings {
    fn from_env() -> Result<Self, String> {
        let host = match env::var("BRIDGE_TALLY_HOST") {
            Ok(host) => host,
            Err(env::VarError::NotPresent) => "localhost".to_string(),
            Err(_) => return Err("host_setting_invalid".to_string()),
        };
        let port = tally_port(match env::var("BRIDGE_TALLY_PORT") {
            Ok(port) => Some(port),
            Err(env::VarError::NotPresent) => None,
            Err(_) => return Err(AgentSettingCode::PortSettingInvalid.as_str().to_string()),
        })
        .map_err(|code| code.as_str().to_string())?;
        let endpoint = TallyEndpointConfig { host, port };
        canonical_loopback_origin(&endpoint).map_err(|_| "host_setting_invalid".to_string())?;
        let redaction = Redaction::from_env().map_err(|code| code.as_str().to_string())?;
        let max_rows = bounded_env("BRIDGE_AGENT_MAX_ROWS", 500, 1, 10_000)?;
        let max_bytes = bounded_env("BRIDGE_AGENT_MAX_BYTES", 200_000, 256, 5_000_000)?;
        // The transport remains the authoritative hard cap.  The agent cap only
        // narrows it and is applied to the response before parsing/returning.
        let data_dir = env::var_os("BRIDGE_AGENT_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(default_data_dir);
        // Published artifact paths must be representable in the JSON response.
        // Admit the resolved override or default before creating any local state.
        if data_dir.to_str().is_none() {
            return Err(AgentSettingCode::DataDirEncodingInvalid
                .as_str()
                .to_string());
        }
        ensure_private_directory(&data_dir).map_err(|error| match error {
            DirectoryAdmissionError::Unavailable => {
                AgentSettingCode::DataDirUnavailable.as_str().to_string()
            }
            #[cfg(unix)]
            DirectoryAdmissionError::Permissions => AgentSettingCode::DataDirPermissionsFailed
                .as_str()
                .to_string(),
        })?;
        let posting =
            posting_from_env(process_variable).map_err(|code| code.as_str().to_string())?;
        let writes_enabled = posting.enabled();
        Ok(Self {
            endpoint,
            data_dir,
            max_rows,
            max_bytes,
            redaction,
            import_enabled: enabled_setting("BRIDGE_AGENT_ENABLE_IMPORT")
                .map_err(|code| code.as_str().to_string())?
                || writes_enabled,
            posting,
            master_writes_enabled: master_writes_effective(
                env::var("BRIDGE_AGENT_ENABLE_MASTER_WRITES"),
                posting,
            )
            .map_err(|code| code.as_str().to_string())?,
            audit_enabled: audit_from_env(process_variable)
                .map_err(|code| code.as_str().to_string())?,
        })
    }
}

fn enabled_setting(name: &str) -> Result<bool, AgentSettingCode> {
    enabled_value(env::var(name))
}

fn enabled_value(value: Result<String, env::VarError>) -> Result<bool, AgentSettingCode> {
    match value {
        Err(env::VarError::NotPresent) => boolean_setting(None),
        Ok(value) => boolean_setting(Some(&value)),
        Err(env::VarError::NotUnicode(_)) => Err(AgentSettingCode::BooleanSettingInvalid),
    }
}

/// Whether master writes are in force: the setting is on and posting is
/// `Posting::On`. A retired batch setting still present keeps them off, as it
/// keeps `post_import` refusing. The setting is validated first and always, so
/// a typo never hides behind a posting switch that is off. Empty or the
/// extension's unresolved placeholder is off, as for the posting setting.
fn master_writes_effective(
    setting: Result<String, env::VarError>,
    posting: Posting,
) -> Result<bool, AgentSettingCode> {
    let value = match setting {
        Err(env::VarError::NotPresent) => None,
        Ok(value) => Some(value),
        Err(env::VarError::NotUnicode(_)) => return Err(AgentSettingCode::BooleanSettingInvalid),
    };
    Ok(extension_switch(value.as_deref(), MASTER_WRITES_PLACEHOLDER)? && posting == Posting::On)
}

/// An extension switch's raw value: the extension may pass a key it stores no
/// value for as its unresolved placeholder or as an empty string, and both read
/// as off. Anything else that is not a plain boolean fails loud.
fn extension_switch(value: Option<&str>, placeholder: &str) -> Result<bool, AgentSettingCode> {
    match value {
        Some("") => Ok(false),
        Some(value) if value == placeholder => Ok(false),
        other => boolean_setting(other),
    }
}

/// A boolean setting's raw value: absent is off, and anything but `true`,
/// `false`, `1` or `0` fails loud.
fn boolean_setting(value: Option<&str>) -> Result<bool, AgentSettingCode> {
    match value {
        None => Ok(false),
        Some("1" | "true") => Ok(true),
        Some("0" | "false") => Ok(false),
        Some(_) => Err(AgentSettingCode::BooleanSettingInvalid),
    }
}

/// The version of the posting consent the extension's setting asks for. The
/// manifest names the setting after it (`enable_posting_2026_10`), so a change
/// in what posting covers means a new setting and a new prompt: a "true" stored
/// for the old one-voucher setting cannot stand for batch posting. A test ties
/// the key and its placeholder to `packaging/mcpb/manifest.json`.
#[cfg(test)]
pub(super) const POSTING_SETTING_KEY: &str = "enable_posting_2026_10";
const POSTING_PLACEHOLDER: &str = "${user_config.enable_posting_2026_10}";
/// Retired 12 Oct 2026: batch posting follows the posting setting.
const RETIRED_BATCH_POST_SETTING: &str = "BRIDGE_AGENT_ENABLE_BATCH_POST";

/// The posting setting's raw value. An upgrade stores nothing for the new key,
/// so a host may pass its placeholder unresolved, or an empty string: both read
/// as off, so the upgrader starts with posting off and every read keeps working.
/// Anything else that is not a plain boolean still fails loud.
fn posting_setting(value: Option<&str>) -> Result<bool, AgentSettingCode> {
    extension_switch(value, POSTING_PLACEHOLDER)
}

/// The extension's tax-audit setting, named after the version of what it offers, as the posting
/// one is. A test ties the key and its placeholder to `packaging/mcpb/manifest.json`.
#[cfg(test)]
pub(super) const AUDIT_SETTING_KEY: &str = "enable_tax_audit_2026_10";
const AUDIT_PLACEHOLDER: &str = "${user_config.enable_tax_audit_2026_10}";
/// The environment variable the setting is mapped to.
pub(super) const AUDIT_SETTING_VARIABLE: &str = "BRIDGE_AGENT_ENABLE_TAX_AUDIT";

/// The tax-audit setting, read through `var` as [`posting_from_env`] reads posting: absent,
/// empty or the unresolved placeholder is off; anything but a plain boolean fails loud.
fn audit_from_env(
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<bool, AgentSettingCode> {
    let value = var(AUDIT_SETTING_VARIABLE)
        .map(|value| {
            value
                .into_string()
                .map_err(|_| AgentSettingCode::BooleanSettingInvalid)
        })
        .transpose()?;
    extension_switch(value.as_deref(), AUDIT_PLACEHOLDER)
}

/// The extension's master-writes setting, named after the version of what it
/// offers, as the posting one is. A test ties the key and its placeholder to
/// `packaging/mcpb/manifest.json`.
#[cfg(test)]
pub(super) const MASTER_WRITES_SETTING_KEY: &str = "enable_master_writes_2026_12";
const MASTER_WRITES_PLACEHOLDER: &str = "${user_config.enable_master_writes_2026_12}";

fn process_variable(name: &str) -> Option<std::ffi::OsString> {
    env::var_os(name)
}

/// The posting setting and whether the retired batch setting is present, read
/// through `var`: the process environment in `Settings::from_env`, a map in tests.
fn posting_from_env(
    var: impl Fn(&str) -> Option<std::ffi::OsString>,
) -> Result<Posting, AgentSettingCode> {
    let writes = var("BRIDGE_AGENT_ENABLE_WRITES")
        .map(|value| {
            value
                .into_string()
                .map_err(|_| AgentSettingCode::BooleanSettingInvalid)
        })
        .transpose()?;
    Ok(Posting::from_settings(
        posting_setting(writes.as_deref())?,
        var(RETIRED_BATCH_POST_SETTING).is_some(),
    ))
}

fn tally_port(value: Option<String>) -> Result<u16, AgentSettingCode> {
    match value {
        None => Ok(9000),
        Some(value) => value
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)
            .ok_or(AgentSettingCode::PortSettingInvalid),
    }
}

fn bounded_env(name: &str, default: usize, min: usize, max: usize) -> Result<usize, String> {
    match env::var(name) {
        Err(env::VarError::NotPresent) => Ok(default),
        Ok(value) => parse_bounded_limit(name, &value, min, max),
        Err(_) => Err(format!("limit_setting_invalid:{name}")),
    }
}

fn parse_bounded_limit(name: &str, value: &str, min: usize, max: usize) -> Result<usize, String> {
    value
        .parse::<usize>()
        .ok()
        .filter(|value| (*value >= min) && (*value <= max))
        .ok_or_else(|| format!("limit_setting_invalid:{name}"))
}

fn endpoint_origin(endpoint: &TallyEndpointConfig) -> Result<String, AgentSettingCode> {
    canonical_loopback_origin(endpoint).map_err(|_| AgentSettingCode::EndpointInvalid)
}

#[derive(Clone, Debug, Serialize)]
struct Evidence {
    request_sha256: String,
    response_sha256: String,
    bytes: usize,
    state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    read_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason_code: Option<String>,
}

fn receipt_tool_identity(tool: &str) -> (&str, Option<String>) {
    if catalog::registered_tool_definitions(true, true)
        .as_array()
        .is_some_and(|tools| tools.iter().any(|definition| definition["name"] == tool))
    {
        (tool, None)
    } else {
        ("unknown", Some(sha256_hex(tool.as_bytes())))
    }
}

struct EgressContext {
    evidence: Option<Evidence>,
    tool: String,
    args_sha256: String,
    company_guid: Option<String>,
    /// What each Tally send of the call was and how it ended (#918).
    request_trail: Option<Value>,
}

struct ToolResponse {
    value: Value,
    egress: EgressContext,
    recovery_batch_id: Option<String>,
}

#[derive(Default)]
struct EvidenceStore {
    records: Vec<Evidence>,
    evicted: bool,
}

struct Server {
    settings: Settings,
    runtime: TallyRuntime,
    evidence: Arc<Mutex<EvidenceStore>>,
    /// Ledger listings read once and served page by page (#630). In memory
    /// only; see `agent_ledgers.rs`.
    listings: Arc<Mutex<ListingSnapshots>>,
    /// `vouchers` windows read once and served page by page (#485). In memory
    /// only; see `agent_vouchers.rs`.
    voucher_pages: Arc<Mutex<VoucherPages>>,
    /// Censuses of finished `vouchers` window reads, reused while the company's
    /// marks are unchanged (#2399). In memory only; see `agent_voucher_window.rs`.
    held_censuses: Arc<Mutex<HeldCensuses>>,
    /// A post dialog or approval that outlived the call which asked it
    /// (#725). In memory only; see `agent_import_approval.rs`.
    post_approvals: Arc<agent_import::PostApprovals>,
    /// The Terms-of-Use gate. Open for tests and the desktop app's local views; the server that
    /// answers an MCP client is built by [`Server::for_mcp`], which closes it until the user has
    /// accepted the Terms (see `agent_terms.rs`).
    terms: terms::TermsGate,
    /// Whether this session has already been given `tally_status`'s build notice (#2391).
    build_notice_sent: std::sync::atomic::AtomicBool,
}

struct ToolOutcome {
    payload: Value,
    evidence: Evidence,
    company_guid: Option<String>,
    truncated: bool,
}

#[derive(Debug)]
struct ToolFailure {
    code: String,
    evidence: Option<Box<Evidence>>,
    /// Why the operation named by `code` failed, when a typed, data-free cause
    /// is known. `code` keeps naming what failed.
    cause: Option<&'static str>,
    /// How many rows a refused read returned against how many it was counted
    /// to hold, when the refusal is that disagreement. Numbers only; boxed to
    /// keep the refusal under clippy's 128-byte large-error limit on every
    /// other path.
    counts: Option<Box<RowCounts>>,
    /// What each request of a window read cost up to its failure (#595), when
    /// the failure came out of one. Data-free.
    window_timings: Option<Box<WindowReadTimings>>,
    /// The mark and estimate a read was refused on before it was sent (#637).
    /// Numbers only; boxed to keep the refusal small on every other path.
    read_size: Option<Box<ReadSize>>,
    /// How many ledgers a parent-group read was refused over because their
    /// parent group name cannot be carried in a filter. A count only.
    unsupported_parent_ledgers: Option<u64>,
    /// Set when no response reached Tally-protocol parsing (#629). The refusal
    /// then names the configured endpoint, so a wrong or reset port is visible
    /// instead of reading as a Tally data problem.
    unanswered: Option<Unanswered>,
    /// The voucher types a type-filter refusal is about, so a caller can pick
    /// one (bridge#625, bridge#664). Boxed to keep the refusal small on every
    /// other path.
    candidates: Option<Box<Candidates>>,
    /// What the refusal says about the read it depends on (#945): why that
    /// read was not complete, or how many requests it needed. Codes and
    /// numbers only; both in one box to keep the refusal under clippy's
    /// 128-byte large-error limit.
    read_detail: Option<Box<ReadDetail>>,
}

/// See [`ToolFailure::read_detail`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ReadDetail {
    /// The partial result's own reason, kept beside a refusal that needed a
    /// complete read instead of being replaced by its code.
    incomplete_read: Option<IncompleteRead>,
    /// How many data requests a refused window read needed, at least, against
    /// the allowance it may spend.
    planned_reads: Option<PlannedReads>,
    /// The report kind and 1-based row of a Bills report whose row could not be
    /// read (bridge#1091). A word and a number: never the bill's party or reference.
    bill_row: Option<BillRowRef>,
    /// The ledger a group summary could not place (#1230). Shown as a party name, so `mask_parties`
    /// masks it; a group is never named (its name is in the book's groups, and only the ledger is known).
    unplaced_ledger: Option<String>,
    /// What a party detail's refusal says about the read by the party's ledger (#1356).
    window_scope: Option<ScopeReport>,
    /// The first Trial Balance row that does not add up, for a statement refusal (#692). Its
    /// ledger is shown as a party name, so `mask_parties` masks it.
    inconsistent_row: Option<crate::reports::statements::RowGap>,
    /// Which request of the party ledger read failed (#2265). A code from a closed set.
    failed_request: Option<&'static str>,
    /// The named ledger a several-currency movement set aside, and the rule's code (#683). The
    /// ledger is shown as a party name, so `mask_parties` masks it; no figure is carried.
    set_aside: Option<(String, &'static str)>,
    /// The month a Purchase's supplier bill could not be checked in, and why (#628): dates,
    /// codes and counts only, as the build's refusal words it.
    supplier_bills: Option<String>,
    /// The days a window asked for against the most days the tool reads:
    /// two numbers, for a refusal that named the limit only in a schema.
    window_days: Option<(i64, i64)>,
    /// Which recorded details of a saved batch's company differ from the company
    /// verified now (#2776). Names of fields, never their values.
    company_differs: Vec<CompanyField>,
}

/// A detail of the company a saved batch was built for (#2776).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompanyField {
    Name,
    Guid,
    CompanyNumber,
    BooksFrom,
}

impl CompanyField {
    fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Guid => "guid",
            Self::CompanyNumber => "company_number",
            Self::BooksFrom => "books_from",
        }
    }
}

/// `error.company_differs`, as every refusal that carries it writes it.
fn company_differs_value(fields: &[CompanyField]) -> Value {
    json!(fields
        .iter()
        .map(|field| field.as_str())
        .collect::<Vec<_>>())
}

/// See [`ReadDetail::window_scope`]: whether the refusal is that of the read by the party's ledger
/// (`ledger_scoped`) or the company window's, which stands (`whole_book`), why, and a fixed
/// sentence. Codes and fixed text only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ScopeReport {
    pub(super) basis: &'static str,
    pub(super) reason: Option<&'static str>,
    pub(super) note: &'static str,
}

impl ScopeReport {
    /// As the result or a refusal carries it: `reason` only when there is one.
    pub(super) fn json(self) -> Value {
        let mut value = json!({"basis": self.basis, "note": self.note});
        if let Some(reason) = self.reason {
            value["reason"] = json!(reason);
        }
        value
    }
}

/// See [`ReadDetail::bill_row`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BillRowRef {
    report: Option<&'static str>,
    row: u32,
}

impl ToolFailure {
    /// The planned size of a refused window read, when it is one.
    #[cfg(test)]
    fn planned_reads(&self) -> Option<&PlannedReads> {
        self.read_detail.as_ref()?.planned_reads.as_ref()
    }

    /// The row a statement derivation refused on (#692), read from `error`
    /// before [`Self::from_runtime`] takes it.
    fn inconsistent_row(error: &anyhow::Error) -> Option<crate::reports::statements::RowGap> {
        match error
            .chain()
            .find_map(|cause| cause.downcast_ref::<crate::reports::statements::StatementsError>())
        {
            Some(crate::reports::statements::StatementsError::RowInconsistent(row)) => {
                Some(row.clone())
            }
            _ => None,
        }
    }

    fn with_inconsistent_row(mut self, row: Option<crate::reports::statements::RowGap>) -> Self {
        if let Some(row) = row {
            self.read_detail
                .get_or_insert_with(Box::default)
                .inconsistent_row = Some(row);
        }
        self
    }

    /// A window refused as longer than the tool reads: the days asked and the most it reads.
    fn with_window_days(mut self, asked: i64, at_most: i64) -> Self {
        self.read_detail
            .get_or_insert_with(Box::default)
            .window_days = Some((asked, at_most));
        self
    }

    /// A saved batch refused because its company's recorded details changed: which ones.
    fn with_company_differs(mut self, fields: Vec<CompanyField>) -> Self {
        self.read_detail
            .get_or_insert_with(Box::default)
            .company_differs = fields;
        self
    }

    /// A `purchase_supplier_bills_not_checked` refusal with the month and why.
    fn with_supplier_bills(mut self, detail: String) -> Self {
        self.read_detail
            .get_or_insert_with(Box::default)
            .supplier_bills = Some(detail);
        self
    }

    fn with_planned_reads(mut self, reads: PlannedReads) -> Self {
        self.read_detail
            .get_or_insert_with(Box::default)
            .planned_reads = Some(reads);
        self
    }

    /// A read-count refusal with the stretch its census proves refused. Nothing
    /// changes on any other failure.
    fn with_certainly_refused(mut self, stretch: Option<CertainlyRefused>) -> Self {
        if let Some(reads) = self
            .read_detail
            .as_mut()
            .and_then(|detail| detail.planned_reads.as_mut())
        {
            reads.certainly_refused = stretch;
        }
        self
    }

    fn with_set_aside(mut self, ledger: &str, rule: &'static str) -> Self {
        self.read_detail.get_or_insert_with(Box::default).set_aside =
            Some((ledger.to_string(), rule));
        self
    }

    fn with_window_scope(mut self, report: ScopeReport) -> Self {
        self.read_detail
            .get_or_insert_with(Box::default)
            .window_scope = Some(report);
        self
    }

    /// The scope a refusal reports, when it reports one.
    #[cfg(test)]
    fn window_scope(&self) -> Option<ScopeReport> {
        self.read_detail.as_ref()?.window_scope
    }

    fn with_incomplete_read(mut self, read: IncompleteRead) -> Self {
        self.read_detail
            .get_or_insert_with(Box::default)
            .incomplete_read = Some(read);
        self
    }
}

/// A window read refused as needing more requests than one call may spend:
/// `needed_at_least` (exact when the plan was made, a lower bound when the
/// census stopped early) against `allowed`, and, when the refusal was decided
/// from the census, the stretch of days it proves refused (#2372).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlannedReads {
    needed_at_least: usize,
    allowed: usize,
    certainly_refused: Option<CertainlyRefused>,
}

/// The shortest stretch of a refused window's days whose counted vouchers
/// alone are more than the allowed reads carry, so that any window containing
/// it is refused too (`voucher_window::certainly_refused`). Dates and counts only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CertainlyRefused {
    from: NaiveDate,
    to: NaiveDate,
    vouchers_counted: u64,
    vouchers_allowed_at_most: u64,
}

/// The reason a partial read gave, carried by a refusal that needed a complete
/// one: its scalar `partial_reason` and, where the result derives them, its
/// `partial_reasons`. Codes only, never a name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct IncompleteRead {
    partial_reason: String,
    partial_reasons: Vec<&'static str>,
}

/// The types a refusal offers instead, and the name the caller asked for when
/// that name matched none (bridge#664).
#[derive(Debug)]
struct Candidates {
    requested: Option<String>,
    items: Vec<Value>,
    /// Set for a ledger name that was not found or was ambiguous: what the
    /// listing means, so an empty or cut list is never read as "no such
    /// ledger".
    miss: Option<ledger_candidates::LedgerMiss>,
}

/// A compliance read refused before any ledger request was sent because its
/// master mark is past the census's reach and the catalogue that would count
/// its ledgers is over the response limit: the master mark, the estimated
/// catalogue response, the limit it exceeded and the largest mark the census
/// counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ReadSize {
    master_alter_id: u64,
    estimated_bytes: u64,
    limit_bytes: u64,
    limit_master_alter_id: u64,
    /// For a read refused on a census's count, `stock_summary`'s (#1233) or `masters`' (#2753):
    /// the rows of the kind counted and the most one read is admitted for. `None` for every other
    /// refusal, whose `size` is unchanged.
    counted_items: Option<(u64, u64)>,
}

fn unsupported_parent_refusal(error: &anyhow::Error) -> Option<u64> {
    error.chain().find_map(|cause| {
        match cause
            .downcast_ref::<crate::tally::connection::PartyLedgerMasterSourceValidationError>()?
        {
            crate::tally::connection::PartyLedgerMasterSourceValidationError::ParentPartition {
                source:
                    bridge_tally_protocol::parent_partition::ParentPartitionError::ParentNameUnsupported {
                        ledgers,
                    },
            } => Some(*ledgers),
            _ => None,
        }
    })
}

/// The stock-item read's refusal, from either stock tool: `stock_by_batch` carries the shared
/// one inside its own error, under its own codes, so its size and cause are read through it.
fn stock_item_read_refusal<'a>(
    cause: &'a (dyn std::error::Error + 'static),
) -> Option<&'a crate::tally::runtime::StockSummaryReadError> {
    cause
        .downcast_ref::<crate::tally::runtime::StockSummaryReadError>()
        .or_else(|| {
            cause
                .downcast_ref::<crate::tally::runtime::StockByBatchReadError>()
                .map(|error| &error.0)
        })
}

fn read_size_refusal(error: &anyhow::Error) -> Option<ReadSize> {
    error.chain().find_map(|cause| {
        if let Some(crate::tally::runtime::MastersReadError::TooLarge {
            master_alter_id,
            estimated_bytes,
            limit_bytes,
            limit_master_alter_id,
        }) = cause.downcast_ref::<crate::tally::runtime::MastersReadError>()
        {
            return Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *limit_master_alter_id,
                counted_items: None,
            });
        }
        if let Some(crate::tally::runtime::MastersReadError::TooManyRows {
            master_alter_id,
            counted_rows,
            estimated_bytes,
            limit_bytes,
            limit_rows,
        }) = cause.downcast_ref::<crate::tally::runtime::MastersReadError>()
        {
            return Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *limit_rows,
                counted_items: Some((*counted_rows, *limit_rows)),
            });
        }
        if let Some(crate::tally::runtime::StockSummaryReadError::TooLarge {
            master_alter_id,
            estimated_bytes,
            limit_bytes,
            limit_master_alter_id,
        }) = stock_item_read_refusal(cause)
        {
            return Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *limit_master_alter_id,
                counted_items: None,
            });
        }
        if let Some(crate::tally::runtime::StockSummaryReadError::TooManyItems {
            master_alter_id,
            counted_items,
            estimated_bytes,
            limit_bytes,
            limit_items,
        }) = stock_item_read_refusal(cause)
        {
            return Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *limit_items,
                counted_items: Some((*counted_items, *limit_items)),
            });
        }
        if let Some(crate::tally::runtime::NegativeStockReadError::TooLarge {
            master_alter_id,
            estimated_bytes,
            limit_bytes,
            limit_master_alter_id,
        }) = cause.downcast_ref::<crate::tally::runtime::NegativeStockReadError>()
        {
            return Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *limit_master_alter_id,
                counted_items: None,
            });
        }
        if let Some(crate::tally::runtime::StockByGodownReadError::TooLarge {
            master_alter_id,
            estimated_bytes,
            limit_bytes,
            limit_master_alter_id,
        }) = cause.downcast_ref::<crate::tally::runtime::StockByGodownReadError>()
        {
            return Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *limit_master_alter_id,
                counted_items: None,
            });
        }
        match cause
            .downcast_ref::<crate::tally::connection::PartyLedgerMasterSourceValidationError>()?
        {
            crate::tally::connection::PartyLedgerMasterSourceValidationError::CatalogueTooLarge {
                master_alter_id,
                estimated_bytes,
                limit_bytes,
                mark_limit,
            } => Some(ReadSize {
                master_alter_id: *master_alter_id,
                estimated_bytes: *estimated_bytes,
                limit_bytes: *limit_bytes,
                limit_master_alter_id: *mark_limit,
                counted_items: None,
            }),
            _ => None,
        }
    })
}

/// Why a refused request produced no response Bridge could read, as a typed,
/// data-free code (#629). Three kinds count:
/// - nothing reached the endpoint or came back from it: the configured endpoint
///   is invalid, the connection was not accepted, the request failed before
///   any response, or the deadline passed;
/// - the responder was rejected on its HTTP status or headers before any body
///   was read: an error status, a content type that is not XML, or an
///   unsupported content encoding;
/// - Bridge's runtime held the request back and sent nothing.
///
/// A failure from a body or from Bridge's own limits is not counted, because it
/// does not suggest the endpoint is wrong: an oversized request or response, a
/// truncated or undecodable body, or a local policy or client fault. The
/// transport match is exhaustive, so a new transport error needs a decision
/// here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Unanswered(&'static str);

fn unanswered_cause(error: &anyhow::Error) -> Option<Unanswered> {
    use crate::tally::runtime::TallyRuntimeControlError as Control;
    use bridge_tally_transport::TallyTransportError as Transport;
    error.chain().find_map(|cause| {
        if let Some(transport) = cause.downcast_ref::<Transport>() {
            return match transport {
                Transport::EndpointInvalid { .. }
                | Transport::ConnectionFailed
                | Transport::RequestTimedOut
                | Transport::RequestFailed
                | Transport::HttpStatus { .. }
                | Transport::UnsupportedContentEncoding => Some(Unanswered(transport.safe_code())),
                // Bridge's own wire gate held the request back: nothing was sent.
                Transport::WireRefused { refusal } => Some(Unanswered(refusal.safe_code())),
                Transport::InvalidEncoding {
                    code: code @ "response_content_type_unsupported",
                } => Some(Unanswered(code)),
                // The same missing type, on the one empty head a reader asks for by name
                // (protocol reference §12a.27); any other reader reports it as before.
                Transport::EmptyAnswer => Some(Unanswered("response_content_type_unsupported")),
                Transport::InvalidEncoding { .. }
                | Transport::PolicyInvalid { .. }
                | Transport::ClientInitializationFailed
                | Transport::RequestTooLarge { .. }
                | Transport::ResponseTooLarge { .. }
                | Transport::ResponseTruncated
                | Transport::ResponseReadFailed => None,
                // The call was withdrawn (#778): not a Tally answer missing.
                Transport::SendWithdrawn => None,
            };
        }
        match cause.downcast_ref::<Control>()? {
            Control::Cancelled => None,
            Control::QueueDeadline => Some(Unanswered("endpoint_queue_deadline_exceeded")),
            Control::CircuitCooldown => Some(Unanswered("endpoint_circuit_cooldown")),
            Control::HalfOpenProbeInFlight => {
                Some(Unanswered("endpoint_half_open_probe_in_flight"))
            }
            Control::EndpointSessionCapacity => {
                Some(Unanswered("endpoint_session_capacity_reached"))
            }
        }
    })
}

/// A read's returned rows against the rows a census counted for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RowCounts {
    returned: u64,
    counted: u64,
}

impl From<failure_code::FailureCode> for ToolFailure {
    fn from(code: failure_code::FailureCode) -> Self {
        Self::from(code.as_str().to_string())
    }
}

impl From<String> for ToolFailure {
    fn from(code: String) -> Self {
        Self {
            code,
            evidence: None,
            cause: None,
            counts: None,
            window_timings: None,
            read_size: None,
            unsupported_parent_ledgers: None,
            unanswered: None,
            candidates: None,
            read_detail: None,
        }
    }
}

/// The first typed, data-free cause in a runtime error chain. Before this, an
/// operation code such as `party_ledger_master_read_failed` was all a caller
/// saw, whether the read refused on currency admission or on the ledger join.
fn runtime_refusal_cause(error: &anyhow::Error) -> Option<&'static str> {
    error.chain().find_map(|cause| {
        if let Some(refusal) =
            cause.downcast_ref::<crate::tally::runtime::CurrencyAdmissionRefusal>()
        {
            return Some(refusal.0);
        }
        if let Some(validation) =
            cause.downcast_ref::<crate::tally::connection::PartyLedgerMasterSourceValidationError>()
        {
            return Some(validation.safe_code());
        }
        if cause.is::<crate::tally::connection::NativeReportPairDrift>() {
            return Some(crate::tally::connection::NativeReportPairDrift::SAFE_CODE);
        }
        if cause.is::<crate::tally::runtime::BillsReportDeadlineExceeded>() {
            return Some(crate::tally::runtime::BillsReportDeadlineExceeded::SAFE_CODE);
        }
        // The named company is not loaded in Tally, was renamed, or was listed more than once
        // (#1699): the read failed closed, and this says why.
        if let Some(identity) = crate::tally::runtime::company_identity_cause(cause) {
            return Some(identity);
        }
        if let Some(catalogue) =
            cause.downcast_ref::<bridge_tally_protocol::StandardLedgerCatalogError>()
        {
            return Some(catalogue.safe_code());
        }
        if let Some(amount) = cause.downcast_ref::<bridge_tally_protocol::NativeLedgerAmountError>()
        {
            return Some(amount.safe_code());
        }
        // A native collection's whole-response refusal (#676), the ledger
        // collection's included (#718): before this, the class was decided in
        // the parser and then lost here.
        if let Some(collection) = cause.downcast_ref::<bridge_tally_protocol::NativeCollectionError>()
        {
            return Some(collection.safe_code());
        }
        if let Some(masters) =
            cause.downcast_ref::<bridge_tally_protocol::native_masters::NativeMastersError>()
        {
            return Some(masters.code());
        }
        if let Some(
            crate::tally::runtime::MastersReadError::PremiseViolated(reason)
            | crate::tally::runtime::MastersReadError::CensusRefused(reason),
        ) = cause.downcast_ref::<crate::tally::runtime::MastersReadError>()
        {
            return Some(reason);
        }
        if let Some(stock) =
            cause.downcast_ref::<bridge_tally_protocol::native_stock_summary::NativeStockError>()
        {
            return Some(stock.code());
        }
        if let Some(
            crate::tally::runtime::StockSummaryReadError::PremiseViolated(reason)
            | crate::tally::runtime::StockSummaryReadError::CensusRefused(reason),
        ) = stock_item_read_refusal(cause)
        {
            return Some(reason);
        }
        if let Some(negative_stock) = cause
            .downcast_ref::<bridge_tally_protocol::native_negative_stock::NativeNegativeStockError>()
        {
            return Some(negative_stock.code());
        }
        if let Some(crate::tally::runtime::NegativeStockReadError::PremiseViolated(reason)) =
            cause.downcast_ref::<crate::tally::runtime::NegativeStockReadError>()
        {
            return Some(reason);
        }
        if let Some(crate::tally::runtime::StockByGodownReadError::PremiseViolated(reason)) =
            cause.downcast_ref::<crate::tally::runtime::StockByGodownReadError>()
        {
            return Some(reason);
        }
        if let Some(statement) = cause
            .downcast_ref::<bridge_tally_protocol::native_statement_reports::NativeStatementError>()
        {
            return Some(statement.code());
        }
        if let Some(cash_flow) =
            cause.downcast_ref::<bridge_tally_protocol::native_cash_flow::NativeCashFlowError>()
        {
            return Some(cash_flow.code());
        }
        if let Some(register) = cause
            .downcast_ref::<bridge_tally_protocol::native_month_register::NativeMonthRegisterError>()
        {
            return Some(register.code());
        }
        if let Some(negative_ledgers) = cause
            .downcast_ref::<bridge_tally_protocol::native_negative_ledgers::NativeNegativeLedgersError>()
        {
            return Some(negative_ledgers.code());
        }
        if let Some(trial_balance) = cause
            .downcast_ref::<bridge_tally_protocol::native_trial_balance::NativeTrialBalanceError>()
        {
            return Some(trial_balance.code());
        }
        if let Some(check) =
            cause.downcast_ref::<crate::reports::cash_flow::CashFlowCheckError>()
        {
            return Some(check.code());
        }
        if let Some(features) = cause
            .downcast_ref::<bridge_tally_protocol::native_company_features::NativeCompanyFeaturesError>()
        {
            return Some(features.code());
        }
        if let Some(outstandings) =
            cause.downcast_ref::<bridge_tally_protocol::native_outstandings::NativeOutstandingsError>()
        {
            return Some(outstandings.code());
        }
        if let Some(derivation) =
            cause.downcast_ref::<crate::reports::statements::StatementsError>()
        {
            return Some(derivation.code());
        }
        cause
            .downcast_ref::<crate::tally::connection::PairedReadValidationError>()
            .map(crate::tally::connection::PairedReadValidationError::safe_code)
    })
}

/// The generic agent read-failure code. It names no operation and covers parse
/// failures, application rejections and transport faults alike, which is why a
/// deadline is worth substituting for this one and for nothing else.
const GENERIC_RUNTIME_READ_FAILURE: &str = "agent_runtime_read_failed";

/// Response budget below which a refusal carries no remediation, so that the
/// guidance can never displace the refusal code it explains. Well above the
/// longest guidance string plus the refusal envelope, and far below the 200,000
/// default, so only a caller that has deliberately asked for tiny responses
/// gives it up.
const REMEDIATION_MIN_RESPONSE_BUDGET: usize = 4_096;

/// The floor for a ledger refusal's candidate list. The whole refusal is
/// framed twice (as a structured result and as its text copy) and an error
/// object has no page to trim, so a list that does not fit costs the caller
/// the refusal code. At a sixteenth of this budget, the list, the guidance
/// and the framing together stay well inside it.
const LEDGER_CANDIDATES_MIN_RESPONSE_BUDGET: usize = 16_384;

/// The causes of a movement's ledger catalogue read that outlived its deadline
/// or the response cap. The catalogue lists every ledger in the book, so it does
/// not shrink with the voucher window.
const MOVEMENT_CATALOGUE_DEADLINE_EXCEEDED: &str = "movement_catalogue_deadline_exceeded";
const MOVEMENT_CATALOGUE_TOO_LARGE: &str = "movement_catalogue_too_large";

/// The cause a kept approval refusal's answer carries (#2516): its code is the
/// answer of a box an earlier call for this batch opened, given or ended after
/// that call had returned, and the call that reads it showed no box. Set only
/// from a kept refusal (`agent_import_approval.rs`). It carries no data.
const APPROVAL_ANSWERED_EARLIER: &str = "approval_answered_earlier";

/// Guidance for refusals whose remedy a caller cannot derive from the code alone.
///
/// Deliberately sparse. A code without a documented, concrete next step returns
/// `None` and its refusal keeps the general message, because filler guidance is
/// worse than none: it reads as authoritative while sending the caller nowhere.
/// This never softens a refusal — it only says what to do about one. A few codes
/// state a cause with no step instead, among them `empty_book_first_import`: no step
/// inside ComplyEaze Bridge exists for it yet, and it must not send anyone to enter a
/// voucher another way (#1709).
fn refusal_remediation(code: &str) -> Option<&'static str> {
    match code {
        // A kept approval refusal (#2516): no approval code has a step of its
        // own, so this is the step its answer carries.
        APPROVAL_ANSWERED_EARLIER => Some(
            "This call showed no approval box. The approval box an earlier call opened for this \
             batch was answered No, ran out of time or ended unanswered after that call had \
             returned, and this answer is that one, returned once. Nothing was sent. If the \
             person still wants it, call the same tool again with the same batch_id: that call \
             asks them again in a new approval box.",
        ),
        // The causes of a saved batch's `company_identity_mismatch`: three of a voucher batch
        // (#2776), then the one of a ledger or stock item batch (#2779). The code itself has no
        // step.
        agent_import::changed_company::SENT_BATCH_COMPANY_CHANGED => Some(
            "The company open in Tally is not the one this batch was built for, or its details \
             have changed since: company_differs names what differs. This batch already went to \
             Tally, or may have, so do not build it again: that could enter the vouchers twice. \
             After a year-end split, two books share one company GUID. If the book this batch was \
             built for is another one, ask the person to open that book in Tally, with the other \
             closed, then call verify_import with this same batch_id. If it is the same book with \
             a changed detail, ComplyEaze Bridge cannot check this batch while that detail \
             differs: ask the person to look for its vouchers in Tally by date and amount.",
        ),
        agent_import::changed_company::UNSENT_BATCH_COMPANY_CHANGED => Some(
            "The company open in Tally is not the one this batch was built for, or its details \
             have changed since: company_differs names what differs. ComplyEaze Bridge has no \
             record of sending this batch, but a person may have imported its file in Tally. \
             After a year-end split, two books share one company GUID. If the book this batch was \
             built for is another one, ask the person to open that book in Tally, with the other \
             closed, then call the same tool again with this batch_id. If it is the same book \
             with a changed detail, this batch cannot be used while that detail differs: ask the \
             person to check in Tally that its vouchers are not there, and only then build a new \
             batch.",
        ),
        agent_import::changed_company::BATCH_COMPANY_NOT_RECORDED => Some(
            "This batch was saved without its company's details, so ComplyEaze Bridge cannot \
             match it to any open book, and trying again gives the same refusal. Do not build it \
             again: that could enter the vouchers twice. Ask the person to look for its vouchers \
             in Tally by date and amount and to decide what to do.",
        ),
        // Shown only where no send is recorded: a batch that was sent has its own next step.
        agent_import::changed_company::MASTER_COMPANY_CHANGED => Some(
            "ComplyEaze Bridge has no record of sending this batch. The company open in Tally is \
             not the one it was prepared for, or its details have changed since: company_differs \
             names what differs. After a year-end split, two books share one company GUID. If the \
             book this batch was prepared for is another one, ask the person to open that book in \
             Tally, with the other closed, then call the same tool again with this batch_id. If \
             it is the same book with a changed detail, this batch cannot be used while that \
             detail differs: ask the person whether the open book is the right one, and only then \
             prepare a new batch.",
        ),
        // Only `derive_statements` raises it, under `profit_and_loss` and `balance_sheet`.
        "statement_trial_balance_row_inconsistent" => Some(
            "No statement figure was returned: ComplyEaze Bridge derives the statements only from \
             Trial Balance rows that add up, and the row in `ledger` does not. One of its amounts \
             is empty, taken as zero for this check, and its opening plus the window's debit and \
             credit then differs from its closing by `gap` (trial_balance shows the same row with \
             `movements_differ_by`). On the lab's books such a row was a Closing Stock ledger whose \
             closing balance was keyed in Tally: Tally keeps the opening in that ledger's closing \
             and shows the change from it only as a debit. Tell the user which ledger and the gap. \
             No change to the book was seen during the read, so retrying gives the same refusal. \
             Do not retry.",
        ),
        "gst_status_window_too_long" => Some(
            "Nothing was read from Tally: the window asked for is longer than this tool reads, and \
             `window_days` gives the days asked and the most it reads. Call again with a \
             window of at most that many days, from and to included; for a longer period, make \
             several calls over consecutive windows.",
        ),
        "voucher_mark_contradiction" => Some(
            "Tally gave this company's voucher mark earlier in this check and then twice without it, \
             so this check recorded nothing and did not settle the post. Run the same call again \
             once. If it is refused again, ask the person whether the company's books are being \
             restored or replaced in Tally.",
        ),
        "company_identity_absent_or_ambiguous" | "company_identity_not_matched" => Some(
            "Tally did not confirm the selected company as exactly one loaded company, so nothing \
             was returned. The company may not be loaded in Tally, may have been renamed since \
             list_companies, or Tally may list it more than once. Ask the user to open the company \
             in Tally, then call list_companies again and repeat the request with the \
             company_guid it returns.",
        ),
        // The company list Tally returned held no company with the GUID given (or, after a read
        // began, none with the identity it began on). The 7.2 read regression passed the GUID of a
        // company that was not open and got this code with no step.
        "company_identity_not_found" => Some(
            "The company list Tally returned held no company with this company_guid, so nothing \
             from its books was returned. The company may not be open in Tally, or may have been \
             closed while the read ran. Call list_companies and use a company_guid it returns; if \
             the company the user named is not listed, ask the user to open it in Tally, then call \
             list_companies again before repeating the request.",
        ),
        // Open companies under one GUID: the parts of a company split by year keep it (reference
        // §9.11b). A request names a company by its GUID alone, so it cannot say which of them it
        // means; closing the others is the user's act.
        "company_identity_ambiguous" => Some(
            "More than one company open in Tally has this company_guid, so ComplyEaze Bridge could \
             not tell which one was meant and returned nothing from any of their books. This \
             happens, for example, when a company was split by year: each part keeps the same \
             company_guid. Repeating the request while more than one of them is open is refused \
             again. Call list_companies: it marks them ambiguous_duplicate_guid and gives each \
             one's name and company_number. Ask the user which one they mean, and to close the \
             others with this company_guid in Tally. For a batch already prepared, the one to \
             keep open is the company it was prepared for. Then call list_companies again, and \
             repeat the request only if the company listed with this company_guid is the one the \
             user chose; if it is not, ask the user.",
        ),
        "setting_retired" => Some(
            "BRIDGE_AGENT_ENABLE_BATCH_POST was retired: batch posting now follows the posting \
             setting (BRIDGE_AGENT_ENABLE_WRITES), which covers one voucher or a saved batch of \
             2 to 50. Remove BRIDGE_AGENT_ENABLE_BATCH_POST from ComplyEaze Bridge's environment \
             and start it again. Nothing was sent to Tally.",
        ),
        "terms_not_accepted" => Some(
            "ComplyEaze Bridge is off until you accept its Terms of Use. Only you can accept \
             them, not the assistant: read the Terms of Use linked in the ComplyEaze Bridge \
             extension settings and tick \"I accept the ComplyEaze Bridge Terms of Use\" \
             there, then quit Claude completely and reopen it so ComplyEaze Bridge starts again. Nothing \
             was read from Tally.",
        ),
        "terms_record_unavailable" => Some(
            "ComplyEaze Bridge could not read or write terms-acceptance.jsonl in its local \
             folder, so it is off although the Terms of Use are accepted. Check that the folder \
             can be written; if the file is damaged, move it aside and ComplyEaze Bridge will record your \
             acceptance again. Then quit Claude completely and reopen it. Nothing was read from \
             Tally.",
        ),
        "statement_password_file_permissions" => Some(
            "The password file is not private to you: someone else may be able to read or change \
             it, so ComplyEaze Bridge did not read the password and parsed nothing. On a Mac, \
             turn off the file's group and other permissions (chmod 600). On Windows, make a new \
             copy of it in a folder of your own on this computer, then delete the original: moving \
             it keeps who can read it. Then run the parse again.",
        ),
        "statement_control_figures_required" => Some(
            "Give opening_balance and closing_balance from the source controls_source names, or \
             controls_source this_file if the file's own first and last balance are all there is. \
             Nothing was proposed and nothing was sent to Tally.",
        ),
        "statement_control_figures_with_this_file" => Some(
            "this_file means the file's own first and last balance, so it takes no figures: drop \
             opening_balance and closing_balance, or name where they came from in \
             controls_source. Nothing was proposed and nothing was sent to Tally.",
        ),
        "empty_book_first_import" => Some(
            "This company has never held a voucher, so Tally reports no voucher high-water \
             mark and ComplyEaze Bridge has no \"before\" to attribute an import against, so it \
             cannot build or post the first voucher into this company yet. Nothing was sent to Tally.",
        ),
        // A cause, reached through `ledger_export_invalid` (#714) and
        // `ledger_movement_read_failed` (#716).
        "company_several_currency_masters" => Some(
            "This company keeps more than one Currency master. The opening balances these \
             reads return (and ledger_movement's movements) name no currency, so ComplyEaze Bridge \
             refused before reading any ledger. ledger_masters with fields=compliance reads \
             such a book through the base currency Tally identifies: it returns the plain \
             base-currency ledgers and names the ones it leaves out (#551). ledger_movement \
             reads such a book only when from is the book's first day (books_from in \
             list_companies), the same way (#683); a later from, and the basic read, are \
             refused. Retrying this read refuses again.",
        ),
        "ledger_currency_set_aside" => Some(
            "The ledger named is one this several-currency book keeps in another currency, or a \
             base-currency ledger with a value Tally shows in another currency (set_aside_reason \
             says which), so ComplyEaze Bridge gives no figure for it. \
             ledger_movement without a ledger returns the base-currency ledgers and names the \
             ones it leaves out. Retrying this read refuses again.",
        ),
        "ledger_currency_scope_inconclusive" => Some(
            "On this several-currency book the ledger named has an opening or an entry in the \
             window with a value in another currency (set_aside_reason says which), but the Trial \
             Balance for the same window read it as a plain figure. The Trial Balance could then miss a ledger that only it shows in \
             another currency, so ComplyEaze Bridge returned no movement. This has been seen after \
             vouchers dated later than the window were saved and Tally's current date moved past \
             it; repeating the same read is expected to refuse again.",
        ),
        "ledger_currency_scope_unmatched" => Some(
            "On this several-currency book the Trial Balance and the ledger list did not name the \
             same ledgers, so ComplyEaze Bridge could not tell which ledgers to leave out and \
             returned no movement. The book may have changed between the two reads, so the same \
             read may be repeated once; if it refuses again, this read does not support this \
             book.",
        ),
        "gst_by_ledger_window_partial" => Some(
            "The voucher window was read but could not be checked against a separate count of its \
             vouchers, or holds a voucher whose foreign-currency amounts could not be read, so \
             gst_by_counter_ledger gives no totals for it rather than totals that may be short. \
             purchase_register for the same window returns the rows it read, marked partial, \
             and lists any voucher it withheld.",
        ),
        "register_master_mark_unavailable" => Some(
            "Tally did not report the company's master-alteration mark, which the purchase and sales \
             registers need to bind the ledger masters to the voucher window. It cannot be answered \
             from this book as Tally reports it; `ledger_masters` with fields=compliance and \
             `vouchers` still read it separately.",
        ),
        "ledger_not_found" => Some(
            "No ledger in this company is spelled this way, even ignoring ASCII case and extra \
             spaces (a symbol, an accent or the case of a letter outside A-Z is not ignored), and \
             ComplyEaze Bridge chose none. Show the user the ledgers in \
             `candidates`, if there are any, and ask which one they meant: even one candidate \
             needs the user's confirmation, and none is marked best: the order is by rule \
             strength and then name, not by likelihood. Then call again with that name exactly \
             as listed. `candidates_listing` says what an empty list means: `none` (nothing \
             resembles the name: ask the user to check the spelling, and do not say the ledger \
             does not exist), `withheld` (too many ledgers resemble it to list: ask for more \
             of the name), `truncated` (more were found than are listed: ask for more of the \
             name), `names_masked` (the redaction setting hides the names: ask the user to \
             type the full name) or `unavailable` (the search could not run: ask the user for \
             the exact name). If `candidates_total_is_lower_bound` is true, there may be more \
             ledgers than are counted. If `candidates_listing` is absent, no candidates were \
             attached because the response budget is small: ask the user for the exact name.",
        ),
        "ledger_ambiguous" => Some(
            "More than one ledger in this company matches this name once case and spaces are \
             ignored (they differ only in case or whitespace, such as a trailing line break), and \
             none is spelled exactly as requested, so ComplyEaze Bridge chose none. Show the user every ledger in `candidates` and \
             ask which one they meant, then call again with that name exactly as listed. If \
             `candidates_listing` is `truncated`, more ledgers match than are listed, and if \
             it is `names_masked` or absent the names are not shown: ask the user to type the \
             full name of the ledger exactly as spelled in Tally, since the names that clash \
             may differ only in case or whitespace.",
        ),
        "ledger_name_masked" => Some(
            "Refused: ask the user to type the full ledger name exactly as spelled in Tally. \
             This name looks like a shortened, masked name (party names are shortened with `…` \
             when masking is on), and using it could open a different ledger from the one \
             meant, so ComplyEaze Bridge did not use it.",
        ),
        "ledger_masters_as_of_requires_compliance" => Some(
            "`as_of` selects the date `party_gstin` is read as of, which only \
             fields=compliance returns. Pass fields=compliance, or drop `as_of`: a basic \
             read's opening balance is dated by `opening_balance_as_of`, not by `as_of`.",
        ),
        "ledger_masters_gst_details_requires_compliance" => Some(
            "`include_gst_details` adds each ledger's dated GST rate details, which only \
             fields=compliance reads. Pass fields=compliance, or drop `include_gst_details`.",
        ),
        "ledger_masters_mailing_details_requires_compliance" => Some(
            "`include_mailing_details` adds each ledger's dated mailing details (address \
             lines, PIN code, state, country), which only fields=compliance reads. Pass \
             fields=compliance, or drop `include_mailing_details`.",
        ),
        "ledger_masters_mailing_details_with_gst_details_not_captured" => Some(
            "`include_mailing_details` and `include_gst_details` were both asked for. The \
             request that names both has not been captured from a real Tally, so ComplyEaze \
             Bridge does not send it. Ask for one of them, then the other in a second call.",
        ),
        // A cause, reached through `ledger_export_invalid` (#675).
        "foreign_currency_ledger_balance" => Some(
            "A ledger in this company holds its opening balance in a foreign currency, which \
             Tally writes as `<amount> @ <rate> = <base amount>` rather than a number. ComplyEaze Bridge \
             does not read those amounts yet (#551, #683), so this read is refused on purpose, \
             not because the response was damaged. Retrying refuses again.",
        ),
        // The masters read's own size refusal (`size` carries the mark).
        "masters_too_large" => Some(
            "The company's master-alteration mark (`size.master_alter_id`) times an assumed \
             worst-case row of this kind is over ComplyEaze Bridge's response budget \
             (`size.limit_bytes`), so the list was not requested. The mark also counts \
             masters of every other kind, so where this kind was not counted a company with \
             fewer masters of it may be refused. With `size.counted_items`, the masters of \
             this kind were counted instead: `size.estimated_bytes` is that count times the \
             row, and there are more than one read is admitted for (`size.limit_items`). \
             A larger book refuses; retrying this call refuses again.",
        ),
        // #2753: the census that counts a kind past its mark could not finish.
        "masters_census_refused" => Some(
            "The company's master-alteration mark is past what one read of this kind is \
             admitted at, and counting the masters of this kind instead did not lead to a read \
             ComplyEaze Bridge makes, so the list was not requested; `error.cause` names why (a census slice \
             holding more rows than its span, a GUID in two slices, none found, or, as a \
             cause ending `_census_slice_invalid`, an answer that did not read, that repeats a \
             GUID or that is another company's). A mark past 400,000 always refuses (a cause \
             ending `_span_too_many_slices`), so calling again will not help. None found (a \
             cause ending `_span_census_empty`) refuses every time for a company that holds \
             none of the kind. Stock items that need more than 100 reads always refuse \
             (`stock_item_span_too_many_reads`), so calling again will not help. A cause of \
             `stock_item_span_count_differs` or `stock_item_span_count_unavailable` means that \
             Tally's own number of stock items is not the number counted, or was not given, so \
             the list could not be shown to be complete. For any cause except the three that \
             always refuse, check that the company is open in Tally and unchanged, then call \
             again once; if it refuses the same way, stop and tell the user.",
        ),
        // The rows read do not bear out the premise the read was sized or counted on.
        "masters_bound_premise_violated" => Some(
            "Tally's answer did not fit what ComplyEaze Bridge had worked out before the read \
             (the number of masters counted, their AlterIDs or names, or the size of the answer), \
             so the answer was not used; `error.cause`, where given, names what differed. Check \
             that the company is open in Tally and unchanged. A call that only reads may be made \
             again once. For a call that prepares or posts, tell the user and let them decide \
             before it is made again. If it refuses the same way, stop and tell the user.",
        ),
        // A cause of every read of one company's flags. The company list, read first, held this
        // GUID once: two open companies that share it are refused there, before this read.
        "company_flags_not_one_row" => Some(
            "Tally did not return exactly one open company with this GUID, though its company \
             list held one when this call started, so a company may have been opened or closed \
             since. Ask the user to check that the company is open in Tally and that no other \
             open company shares its GUID, as one split by year can. A call that only reads may \
             then be made again once. For a call that prepares or posts, tell the user and let \
             them decide before it is made again. If it refuses the same way, stop and tell the \
             user.",
        ),
        // Causes of `ledger_movement_read_failed`: the ledger catalogue is read whole,
        // whatever voucher window is asked for (#485).
        MOVEMENT_CATALOGUE_DEADLINE_EXCEEDED | MOVEMENT_CATALOGUE_TOO_LARGE => Some(
            "The book's ledger catalogue, which ledger_movement reads whole whatever \
             voucher window it is given, took longer than one request may or was larger than \
             one response may be. It lists every ledger in the book, so it does not shrink \
             when the window does: narrowing from and to is not known to help, and calling \
             again sends the same read again, so do not retry in a loop. trial_balance \
             reads Tally's own period figures per ledger without this catalogue read (a \
             whole-book read of its own, on a different basis: not literal voucher \
             movement).",
        ),
        // The stock summary read's own size refusal (`size` carries the mark, and the counted
        // items when the census counted them, #1233).
        "stock_summary_too_large" | "stock_by_batch_too_large" => Some(
            "The company holds more stock items than one read is admitted for: with \
             `size.counted_items`, the census counted them, and an assumed worst-case row for \
             each is over ComplyEaze Bridge's response budget (`size.limit_bytes`; at most \
             `size.limit_items` items), so no request for stock items was sent. A larger book \
             refuses; retrying this call refuses again.",
        ),
        // #1233: the census that counts a book past the single-read mark could not finish.
        "stock_summary_census_refused" | "stock_by_batch_census_refused" => Some(
            "ComplyEaze Bridge could not count the company's stock items or stock groups, so no \
             request for stock items was sent; `error.cause` names why (a census slice holding \
             more rows than its span, a GUID twice, no item found, or an answer that did not \
             read). No item found (`stock_item_span_census_empty`) also follows from a company \
             that holds no stock item. A master-alteration mark past 400,000 always refuses \
             (`stock_item_span_too_many_slices`), so calling again will not help. Otherwise check \
             that the company is open in Tally and unchanged, then call again once.",
        ),
        // #1233: the report, sized from the counted items and groups, is over the budget.
        "stock_summary_report_too_large" => Some(
            "The company's stock items and stock groups together, times an assumed worst-case \
             line of Tally's Stock Summary, are over ComplyEaze Bridge's response budget, so \
             no stock request was sent. A larger book refuses; retrying this call refuses again.",
        ),
        // #1233: Tally counts more stock items than the census found.
        "stock_summary_item_count_company_higher" | "stock_by_batch_item_count_company_higher" => Some(
            "Tally's own stock item count is higher than ComplyEaze Bridge counted, so a read \
             sized from that count could be too small and none was sent. An item may have been \
             added during the call: call again once; if it refuses again, the count cannot be \
             trusted on this book.",
        ),
        // The Negative Stock read's own size refusal (`size` carries the mark).
        "negative_stock_too_large" => Some(
            "The company's master-alteration mark (`size.master_alter_id`) times an assumed \
             worst-case row is over ComplyEaze Bridge's response budget (`size.limit_bytes`), \
             so Tally's Negative Stock was not requested. The mark counts masters of every \
             kind, so a company with few stock items may be refused, and the ceiling is a \
             stated guess, not a measurement of this report. A larger book refuses; retrying \
             this call refuses again.",
        ),
        // The stock-by-godown read's own size refusal (`size` carries the mark).
        "stock_by_godown_too_large" => Some(
            "The company's master-alteration mark (`size.master_alter_id`) times an assumed \
             worst-case row is over ComplyEaze Bridge's response budget (`size.limit_bytes`), \
             so no report was requested. The mark counts masters of every kind, and the \
             ceiling is a stated guess, not a measurement of these reports. A larger book \
             refuses; retrying this call refuses again.",
        ),
        // The stock summary read whose rows differ from Tally's own item count
        // (`counts` carries both numbers).
        "stock_summary_item_count_differs" => Some(
            "Tally's own count of this company's stock items (`counts.counted`) differs from \
             the number ComplyEaze Bridge read (`counts.returned`), so nothing is returned: with fewer \
             rows the list may be incomplete, and with more rows the count is not counting \
             the list ComplyEaze Bridge read. The book did not change during the read, so the same call \
             now gives the same refusal. Give the user both numbers and ask them to open the \
             Stock Summary in Tally for this company; why they differ is not known. Once the \
             user has looked, the next call is stock_summary with the same `company_guid` \
             and `as_of`.",
        ),
        // Causes, reached through `stock_summary_read_failed`.
        "stock_report_unknown" => Some(
            "Tally answered ComplyEaze Bridge's request for its Stock Summary without the report, both \
             times it was asked, so stock values cannot be checked and nothing is returned. \
             ComplyEaze Bridge cannot tell why. The book did not change during the read, so do not retry. \
             Tell the user ComplyEaze Bridge could not read stock from this Tally and that the Stock \
             Summary in Tally itself is the place to read it.",
        ),
        "stock_item_count_unavailable" => Some(
            "Tally gave no usable count of this company's stock items, both times it was asked, \
             so ComplyEaze Bridge cannot tell whether it read every item and returns nothing. Do not \
             retry. Tell the user that stock for this company has to be read in Tally itself.",
        ),
        // The stock summary's date refusal: it costs no Tally request.
        "stock_summary_as_of_not_measured" => Some(
            "stock_summary reads only an `as_of` that is the last day of a month, and no \
             request was sent. Ask for the last day of that month, or of another month; \
             retrying the same date refuses again.",
        ),
        // The stock-by-batch read's date refusal: it costs no Tally request.
        "stock_by_batch_as_of_not_measured" => Some(
            "stock_by_batch reads only an `as_of` that is the last day of a month, and no \
             request was sent. Ask for the last day of that month, or of another month; \
             retrying the same date refuses again.",
        ),
        // The stock-by-godown read's date refusal: it costs no Tally request.
        "stock_by_godown_as_of_not_measured" => Some(
            "stock_by_godown reads only an `as_of` that is the last day of a month, and no \
             request was sent. Ask for the last day of that month, or of another month; \
             retrying the same date refuses again.",
        ),
        "summary_group_unresolved" => Some(
            "A ledger in this window could not be placed under a group, so no group total was \
             given: a total that is short of an entry it could not place would mislead. `ledger` \
             names the ledger and `cause` says why: `no_parent` (the book gives it no parent \
             group, or one ComplyEaze Bridge will not carry: a name with a control character or \
             over 1,024 bytes), `group_absent` (its parent group is not in the group list), \
             `group_name_repeated`, `cycle`, `exhausted` (its chain is longer than the walk allows), \
             `reserved_name_missing`, `top_group_not_under_root` (the top group of its chain has \
             no parent, or none that is the root) or `ledger_not_in_catalogue` (the ledger list \
             does not hold it). Only the first such ledger is named: correct it and call again. Show the person the \
             ledger and the cause. Call ledger_masters for that ledger's `parent` and masters with \
             kind groups for the groups, and ask them to correct it in Tally; or summarise by \
             ledger, month or voucher_type instead. Retrying this call refuses again until the \
             book is corrected.",
        ),
        "summary_cost_centre_unreadable" => Some(
            "An entry in this window carries cost-centre allocations that could not be read whole, \
             so no cost-centre total was given: a total short of an allocation it could not read \
             would mislead. `cause` says why, as the entry's own \
             `cost_centre_allocations_unreadable` does. Call vouchers with the same window and \
             selectors and no `summarise_by` to find the entry, and show the person the entry and \
             the cause; or summarise by ledger, month or voucher_type instead. Retrying this call \
             refuses again until the book changes.",
        ),
        "summary_cost_centre_allocation_mismatch" => Some(
            "An entry's cost-centre allocations under one cost category do not add up to the \
             entry's amount, so no cost-centre total was given: every category measured held the \
             whole entry, and the part outside a centre cannot be placed. Call vouchers with the \
             same window and selectors and no `summarise_by`, find the entry whose \
             `cost_centre_allocations` under one category differ from its `amount`, and ask the \
             person to check that entry's cost-centre allocation in Tally; or summarise by ledger, \
             month or voucher_type instead. Retrying this call refuses again until the book \
             changes.",
        ),
        "summary_group_book_too_large" => Some(
            "The company's master-alteration mark (`size.master_alter_id`) is above the limit a \
             group summary reads the ledger list at (`size.limit_master_alter_id`), so no request \
             for the ledgers was sent. The limit is provisional and computed, not measured on this \
             list: 16 MiB, a size chosen here and not verified, over an estimate of 1,400 bytes a \
             ledger. A response past the transport's response cap is cut off mid-read, which can \
             leave Tally's gateway unable to answer (#637); this limit is about half of that cap. \
             The mark is an UPPER BOUND on ledgers, since every other master raises it too, so a \
             company with fewer ledgers may be refused. Tell the person the limit is provisional. \
             Summarise by ledger, month or voucher_type instead, and read ledger_masters for each \
             ledger's group. Retrying this call refuses again.",
        ),
        // The company's voucher mark, or another part of its book extent, differed between the two
        // reads that bracket a read (#1633). Codes and causes alike: the same text answers a
        // divided window read, the registers and every report read between two extent reads. One
        // measured case: a GST return export raised the voucher mark by 3 with no voucher change.
        "voucher_window_changed_during_read"
        | "native_ledger_extent_changed"
        | "party_ledger_extent_changed"
        | "company_book_extent_changed"
        | "company_features_extent_changed"
        | "currency_extent_changed"
        | "currency_to_master_extent_changed"
        | "masters_extent_changed"
        | "month_register_extent_changed"
        | "stock_by_batch_extent_changed"
        | "stock_by_godown_extent_changed"
        | "stock_summary_extent_changed" => Some(
            "The company's books changed in Tally while this call was being read, so the call \
             stopped and nothing was changed in Tally. Saving in Tally can do it, and so can a report that raises the voucher \
             mark without changing a voucher: one GST return export raised it by 3. Nothing is \
             wrong with the request. Ask the person whether anything is being saved or exported \
             in Tally, then run the same request again once, when that has finished.",
        ),
        // A later page asked for the held listing and could not have it: the book moved, or the
        // snapshot is gone (#1633).
        "listing_snapshot_changed" => Some(
            "A later page cannot be served from the listing the first page held: the company's \
             books changed in Tally since that page, or the held listing has expired, been \
             replaced or was never held. Run the request again from the first page, without snapshot_id, and page \
             through that result. If the person is saving or exporting in Tally, wait for it to \
             finish first.",
        ),
        "group_snapshot_drifted" => Some(
            "A ledger's group, or a group's place in the tree, changed in Tally while this call \
             was being read, so the groups read before the window and after it differ and no \
             group total was given. Nothing is wrong with the book: ask the person whether \
             anyone is editing it, then call this again once they have stopped.",
        ),
        // A cause, reached through the shared `party_ledger_master_read_failed`.
        "ledger_catalogue_too_large" => Some(
            "The company's master-alteration mark (`size.master_alter_id`) is above what \
             ComplyEaze Bridge can count ledgers for (400,000), so no request for ledgers was sent: a \
             response past the transport's response cap is cut off mid-read, which can leave \
             Tally's gateway unable to answer (#637). The mark is an UPPER BOUND on ledgers, \
             since stock items, units and every other master raise it too, so a company with \
             fewer ledgers may be refused. Call ledger_masters with fields=basic, which \
             returns names, parents and opening balances without the compliance fields. \
             Retrying this call refuses again. A `group` filter does not narrow the request.",
        ),
        // Causes reached through `party_ledger_master_read_failed` when a book whose mark is
        // past what its catalogue can be read for is counted by AlterID span (#679).
        "ledger_span_slice_over_bound"
        | "ledger_span_duplicate_identity"
        | "ledger_span_census_empty" => Some(
            "ComplyEaze Bridge counts this book's ledgers by AlterID span before reading them, because its \
             master-alteration mark is too high to read a catalogue for, and the count could not \
             be trusted: a slice returned more ledgers than its span can hold (Tally may have \
             ignored its filter), a ledger was seen twice, no ledger was found at all (a closed or \
             absent company answers an empty slice exactly like a book without ledgers). No \
             master was requested. A ledger added or deleted \
             during the count can cause it; retry once while the book is quiet. A repeat means \
             Tally's answer to the slice request is not what ComplyEaze Bridge expects: call ledger_masters \
             with fields=basic instead.",
        ),
        "ledger_span_slice_malformed" | "ledger_span_identity_mismatch" => Some(
            "ComplyEaze Bridge counts this book's ledgers by AlterID span before reading them, and a slice \
             of the answer was damaged, held a field it should not, or answered for another \
             company. No master was requested. Switching or closing the company in Tally during \
             the count can cause it; retry once with the company left alone. A repeat means \
             Tally's answer to the slice request is not what ComplyEaze Bridge expects: call ledger_masters \
             with fields=basic instead.",
        ),
        // Not reachable after admission (the plan is bounded before it is made); named so
        // a refusal here is never read as a transient one.
        "ledger_span_too_many_slices" | "ledger_span_plan_invalid" | "ledger_span_incomplete" => Some(
            "ComplyEaze Bridge could not plan or finish the AlterID-span count of this book's ledgers. No \
             master was requested. Retrying this call refuses again; call ledger_masters with \
             fields=basic instead.",
        ),
        "ledger_span_slice_response_too_large" => Some(
            "ComplyEaze Bridge counts this book's ledgers by AlterID span, and one slice's answer was \
             larger than ComplyEaze Bridge's response limit, far more than the slice's span can account \
             for: Tally may have ignored the slice's filter. ComplyEaze Bridge sent nothing after that \
             response and released nothing. Retrying is expected to refuse again; call \
             ledger_masters with fields=basic.",
        ),
        "ledger_count_differs" => Some(
            "Two counts of this book's ledgers, taken by different requests, disagree: the \
             AlterID-span census against the catalogue, or the catalogue's or census's count \
             against the ledgers the master read returned. A ledger added or deleted during the \
             read can cause it; retry once while the book is quiet. A repeat means Tally answers \
             one of the reads wrongly or, for a census, that a ledger's AlterID lies above the \
             book's master-alteration mark: call ledger_masters with fields=basic instead. An \
             invoice's read names its ledgers, so there the count is of the ledgers asked for: \
             nothing was written, so build once more, and report a repeat rather than retrying. \
             ComplyEaze Bridge released nothing.",
        ),
        "ledger_count_company_differs" => Some(
            "ComplyEaze Bridge counts this book's ledgers by AlterID span, and Tally's own count \
             of the company's ledgers is higher than that census found: the census missed ledgers, \
             because a ledger was added during the read or (reasoned, not reproduced) because a \
             ledger was altered during it before its slice was read, so its new AlterID is past \
             every slice, or the company was closed and reopened while it ran, and a read sized \
             from the low \
             count would have been sized too small. No master was requested. Retry once with the company left alone and \
             nobody editing it in Tally. A repeat means the census and Tally's count disagree \
             about this book: call ledger_masters with fields=basic instead."
        ),
        "ledger_count_company_invalid" => Some(
            "ComplyEaze Bridge counts this book's ledgers by AlterID span and asked Tally for the company's \
             own count of its ledgers to check it, and the answer was damaged, named another \
             company (or the company is no longer loaded), or held a count that is not a plain \
             number. No master was requested. Retry once with the company left alone. A repeat \
             means Tally's answer to that request is not what ComplyEaze Bridge expects: call ledger_masters \
             with fields=basic instead."
        ),
        "ledger_count_company_response_too_large" => Some(
            "ComplyEaze Bridge counts this book's ledgers by AlterID span and asked Tally for the \
             company's own count of its ledgers to check it, and the answer was larger than \
             ComplyEaze Bridge's response limit, far more than one company's count can account \
             for. No master was requested, and nothing was sent after that response. Retry once \
             with the company left alone. A repeat means Tally's answer to that request is not \
             what ComplyEaze Bridge expects: call ledger_masters with fields=basic instead.",
        ),
        "ledger_count_catalogue_too_large" => Some(
            "The census counted more ledgers than one compliance read holds, so ComplyEaze Bridge would \
             read them in parts by parent group, but the catalogue that names their parents \
             would itself be larger than ComplyEaze Bridge's response limit. Nothing was requested after \
             the census. Call ledger_masters with fields=basic. Retrying this call refuses again.",
        ),
        // Causes reached through `party_ledger_master_read_failed` when a book too
        // large for one compliance read is read as parts by parent group (#679).
        "parent_over_budget" | "parent_partition_too_many_parts" => Some(
            "This book has more ledgers than one compliance read may carry, so ComplyEaze Bridge reads it \
             as parts by immediate parent group, and it cannot be split that way: either one \
             group holds more ledgers than a part may, or the ledgers under parent groups whose \
             names a filter cannot carry, read together as one last part, are more than a part \
             may hold (ComplyEaze Bridge splits neither), or the groups need more parts than ComplyEaze Bridge will \
             send. No master was requested. Call \
             ledger_masters with fields=basic, which returns names, parents and opening \
             balances without the compliance fields. Retrying this call refuses again.",
        ),
        "parent_part_response_too_large" => Some(
            "This book is read as parts by parent group, and one part's answer was larger than \
             ComplyEaze Bridge's response limit, more than the catalogue can account for under that \
             part's groups: Tally may have ignored the part's filter. ComplyEaze Bridge sent nothing \
             after that response and released nothing. Retrying is expected to refuse again; call \
             ledger_masters with fields=basic.",
        ),
        "parent_complement_over_budget" => Some(
            "This book is too large for one compliance read and ComplyEaze Bridge reads it by parent \
             group, but reaching the ledgers under parent groups whose names a filter cannot \
             carry needs a filter larger than ComplyEaze Bridge will send. No master was requested. Call \
             ledger_masters with fields=basic. Retrying this call refuses again.",
        ),
        "parent_partition_voucher_witness_absent" => Some(
            "This book is too large for one compliance read, so ComplyEaze Bridge reads it as several \
             parts, and balances read at different moments only agree if no voucher was \
             written between them. ComplyEaze Bridge proves that with the company's voucher high-water \
             (`voucher_alter_id` in the company extent), and this Tally did not report one. \
             No part was requested. Call ledger_masters with fields=basic. Retrying this \
             call refuses again.",
        ),
        "parent_name_unsupported" => Some(
            "This book is too large for one compliance read and ComplyEaze Bridge reads it by parent \
             group, but all `unsupported_parent_ledgers` of its ledgers sit under parent \
             groups whose names a filter cannot carry (a quotation mark, a control character, \
             an empty name or an unexpected replacement character), so there is no named \
             group to read them apart from. No master was requested. Call ledger_masters with \
             fields=basic. Retrying this call refuses again.",
        ),
        "ledger_without_parent" | "parent_partition_duplicate_ledger_identity" => Some(
            "This book is too large for one compliance read and ComplyEaze Bridge reads it by parent \
             group, but its ledger catalogue holds a ledger with no parent group or a repeated \
             ledger identity. No master was requested. Call ledger_masters with fields=basic. \
             Retrying this call refuses again.",
        ),
        "parent_part_row_count_differs"
        | "parent_part_row_outside_parents"
        | "parent_part_row_not_in_catalogue"
        | "parent_part_row_differs_from_catalogue"
        | "parent_part_row_repeated"
        | "parent_part_rows_missing" => Some(
            "The parts of this parent-group read did not add up to the ledger catalogue that \
             planned them, so ComplyEaze Bridge released nothing: a part returned a ledger it should not \
             have, returned one twice, or missed one, or a ledger's name or group differs \
             between the catalogue and the part. A part whose master came back with a different \
             ledger count ends the read after that master: its balance, any later part and the \
             group read are never requested, though the master was sent, including for the last \
             part, the one that reads ledgers under parent names a filter cannot carry. A ledger added, renamed, moved or deleted \
             during the read can cause it; retry once while the book is quiet. A repeat means \
             Tally's filtered read and its catalogue disagree about this book: call \
             ledger_masters with fields=basic instead.",
        ),
        // Narration, reference and voucher number share this code for several
        // unrelated text failures (empty, over the schema's character cap, a
        // control character); the least discoverable of them applies to the
        // voucher number and the narration, so it is named here rather than
        // left for a caller to reverse-engineer.
        "voucher_text_invalid" => Some(
            "A narration, reference or voucher number is empty, longer than the schema \
             allows, or holds a control character; or — the one cause that is not visible by \
             inspection — the voucher number or narration holds a literal U+FFFD immediately \
             followed by `#`, digits and `;` (for example U+FFFD#5;). ComplyEaze Bridge's own agent \
             readers rewrite exactly that sequence before parsing, so a voucher number \
             carrying it could never be confirmed as posted, and a native post of a narration \
             carrying it could never be bound to the voucher it created, so never confirmed \
             either. A narration is also refused when it holds a character that draws nothing \
             (Unicode Default_Ignorable_Code_Point or Format, except ZWJ, ZWNJ and the \
             prepended concatenation marks). Remove that sequence or character from the \
             voucher number or narration and build the batch again with build_import_xml (for \
             proposals from an earlier bank statement parse, run that parse again \
             first): a saved batch cannot be changed, and post_import refuses one saved with \
             such a narration. The reference may carry either freely.",
        ),
        // Same shared-code shape as voucher_text_invalid, for a ledger name
        // instead of the voucher number.
        "voucher_entry_invalid" => Some(
            "A ledger name is empty, longer than the schema allows, holds a control character, \
             pairs with an amount that is not a valid two-decimal figure, or — the one cause \
             that is not visible by inspection — begins a literal U+FFFD immediately followed \
             by `#`, digits and `;` (for example U+FFFD#5;). ComplyEaze Bridge's own agent readers rewrite \
             exactly that sequence before parsing, so a ledger name carrying it would read back \
             as different text and could never be confirmed as posted. Rename the ledger to \
             drop that sequence and resubmit.",
        ),
        // The `outstandings` party detail's read by the party's ledger returned a voucher with no
        // line on that ledger (#1356): nothing was used, and the company window's own read had
        // already been refused as needing too many requests.
        "party_ledger_row_without_line" => Some(
            "ComplyEaze Bridge read this party's vouchers by its ledger, because the company's \
             vouchers for the window needed too many requests, and Tally returned a voucher that \
             has no line on that ledger, so the detail used none of them. Tell the user the \
             party's detail could not be read this way, and do not repeat the same call in a \
             loop. Only a bill trail can be narrowed: naming a `reference` that `open_bills` \
             lists for the party starts its read at that bill's date. The unadjusted detail has \
             no narrower read.",
        ),
        // A ledger-scoped movement read returned a voucher with no line on the ledger (#485):
        // nothing was summed. The Trial Balance gives that ledger's figures without reading
        // vouchers (not compared with this read's), but Education refuses it, so the step
        // names the condition.
        "ledger_scope_row_without_line" => Some(
            "ComplyEaze Bridge read this ledger's vouchers by the ledger, and Tally returned a \
             voucher that has no line on that ledger, so it summed nothing and released no \
             figure. Tell the user the ledger's movement could not be read this way, and do not \
             repeat the same call in a loop. Where Tally is not in Education mode (which \
             refuses it), trial_balance gives that ledger's opening, debit, credit and closing \
             over the dates without reading vouchers.",
        ),
        // A cause, reached through `voucher_window_part_not_admitted`. Since
        // #985 a window read whole is admitted against the census that sized
        // it, so this is reachable on an ordinary day's read, not only on a
        // divided one. Since #2145 that census is spanned to the marks read
        // before it, so a voucher saved between those marks and the census
        // also reaches it.
        "part_census_mismatch" => Some(
            "ComplyEaze Bridge counted this window's vouchers before reading them, and the read returned \
             different vouchers from the ones it counted (`counts` gives returned against \
             counted), so it released nothing. A voucher created, altered, re-dated or deleted \
             between the count and the read causes it: call the same tool again with the same \
             arguments, once, while the book is quiet. A repeat on a quiet book may mean Tally \
             did not honour the read's filter, or a fault in ComplyEaze Bridge; read this window in Tally \
             itself.",
        ),
        // The code of a `vouchers` read that took a census counted by an earlier call
        // (#2399) and found its part was not the vouchers that census described.
        "census_reused_mismatch" => Some(
            "ComplyEaze Bridge reused the count of this window's vouchers from an earlier call, \
             because Tally's change marks had not moved, and the read returned different vouchers \
             from the ones that count described, so it released nothing. It has discarded that \
             count: call the same tool again with the same arguments, once, and it counts the \
             window afresh. If the refusal comes back on a book nobody is changing, tell the user \
             and read the window in Tally itself.",
        ),
        // A product limit of the bounded window read (protocol reference §11c):
        // the census walks the book's AlterIDs whatever the window, so the
        // obvious retry — a shorter window — cannot succeed, and saying so is
        // the whole point of naming a step.
        "voucher_window_book_too_large" => Some(
            "This company's voucher history is too large for ComplyEaze Bridge to count before reading \
             it in bounded requests: its voucher high-water mark is above about 2.1 million. \
             A shorter date window will not help, because the count covers the whole book. \
             Read this company with Tally's own reports, or split the company in Tally so \
             that each part's books are smaller.",
        ),
        // A window that needs more data requests than one call may spend
        // (protocol reference §11c): the count proves a refusal, never a fit,
        // so the step names a narrower window and promises nothing about it.
        "voucher_window_too_many_reads" => Some(
            "This date window holds more vouchers than one call may read (`reads.needed_at_least` \
             requests against `reads.allowed`), so nothing was returned. Ask for a narrower \
             window. Where `reads.certainly_refused` is given, any window that contains its \
             `from` to `to` is refused again, because ComplyEaze Bridge already counted more \
             vouchers on those days than the allowed requests carry; a window that avoids them \
             is not promised to fit. On a very large book (a voucher history of about a million) \
             read one day per call, and a longer period a day at a time. For a period's totals, \
             use trial_balance instead of reading its vouchers.",
        ),
        // `open_bills` (#2480): the party's name was not sent; the cause says why, and its own step
        // (`party_name_cause_remediation`) is chosen first. This is the step without one.
        "party_name_not_admitted" => Some(
            "The party's ledger name is not one ComplyEaze Bridge sends to Tally's bill report, \
             so nothing was sent; the cause says why. Do not repeat the call or try another \
             spelling of the party: the name sent is always the book's own. This party's open \
             bills are still in outstandings without party (the book-wide bills), and its \
             balance in ledger_masters or trial_balance.",
        ),
        // `open_bills` (#2377): Tally's bill report sent nothing for the party, which it does for
        // a party it reports nothing for (protocol reference §12a.27). The ledger list decides
        // which refusal, and neither is told as no open bills.
        "party_bills_none_reported" => Some(
            "The ledger list carries this party, bill-wise, with an empty closing at as_of, and \
             Tally's bill report sent nothing for it. ComplyEaze Bridge does not state that the \
             party has no open bills: an empty closing is not established to be zero, and even a \
             zero balance may hold an open bill set against an on-account advance; that answer is \
             not measured. For the party's balance, read \
             ledger_masters or trial_balance. The same call refuses again.",
        ),
        "party_bills_answer_missing" => Some(
            "The ledger list carries a closing figure for this bill-wise party at as_of, but \
             Tally's bill report sent nothing for it, which has not been seen on a party with a \
             closing figure, so \
             no bills were returned. For the party's balance, read ledger_masters or \
             trial_balance. The same call refuses again.",
        ),
        // The `outstandings` party detail (#945) refuses, never cuts, an answer
        // over its row limit; each kind has its own code and its own remedy.
        "trail_too_large" => Some(
            "The party's bill trail has more than 500 allocations, so it was refused rather \
             than cut. Ask for one bill at a time with `reference`, using a reference that \
             `open_bills` lists for the party.",
        ),
        // The party detail's window read needs more requests than one call may
        // spend (`reads` gives how many against how many). Refused, never read
        // in part; `window` lists any part already read before the refusal.
        "trail_window_too_large" => Some(
            "The company's vouchers from the start of the books to as_of, which a bill trail \
             reads to find the party's allocations, need more requests than one call may \
             spend (`reads.needed_at_least` against `reads.allowed`), so the bill trail was \
             refused rather than read in part; `window` lists any part already read. Ask for \
             one bill with `reference`, using a reference that `open_bills` lists for the \
             party: the read then starts at that bill's date, so a recent bill reads less. \
             The same call refuses again.",
        ),
        "named_bill_window_too_large" => Some(
            "The company's vouchers from the named bill's earliest date in Tally's bills \
             reports (or from the start of the books, when they do not list it) to as_of \
             need more requests than one call may spend (`reads.needed_at_least` against `reads.allowed`), so \
             the bill's trail was refused rather than read in part; `window` lists any part \
             already read. Nothing narrows it further, so this bill's trail is not available \
             on this book. The party's vouchers, with their bill allocations, can still be \
             read untied with `vouchers` and `ledger` over shorter date windows. The same call \
             refuses again.",
        ),
        "unadjusted_window_too_large" => Some(
            "The company's vouchers from the start of the books to as_of, which the \
             unadjusted detail reads to find the party's allocations, need more requests than \
             one call may spend (`reads.needed_at_least` against `reads.allowed`), so it was \
             refused rather than read in part; `window` lists any part already read. Nothing \
             narrows it, because it needs every voucher from the start of the books, so it is \
             not available for this party on this book. The party's vouchers, with their bill \
             allocations, can still be read untied with `vouchers` and `ledger` over shorter \
             date windows. The same call refuses again.",
        ),
        "unadjusted_detail_too_large" => Some(
            "The party's unadjusted detail has more than 500 on-account, advance and pending \
             note rows, so it was refused rather than cut, and no argument narrows it: \
             `reference` applies only to `bill_trail`. The detail is not available for this \
             party. Its vouchers, with their bill allocations, can still be read with \
             `vouchers` and `ledger` over shorter date windows, without the tie-out.",
        ),
        // #697: every Bridge process sends to one Tally one request at a time.
        "tally_endpoint_busy" => Some(
            "Another ComplyEaze Bridge window or AI client was talking to this Tally for the whole \
             bounded wait, so nothing was sent. Call again after retry_after_s seconds; the \
             same request is safe to repeat.",
        ),
        // #2142: a post cut for time can leave Tally working on it.
        "tally_endpoint_lock_unavailable" => Some(
            "ComplyEaze Bridge could not open, read or write its local coordination files for \
             this Tally port, so nothing was sent. Ask the person to check that ComplyEaze \
             Bridge's folders are available and writable. If the one that cannot be read is the \
             file ending in .wire.debt in its coordination folder, deleting that file clears \
             it; then call again.",
        ),
        "tally_endpoint_draining" => Some(
            "Tally was still busy with an earlier request that did not finish, so this \
             request was not sent. Call again after retry_after_s seconds; the same request is \
             safe to repeat, and a different read would only wait behind the same work. It \
             clears by itself within 10 minutes of the earlier request.",
        ),
        "import_post_window_not_bounded" => Some(
            "Before posting, ComplyEaze Bridge checks the batch's whole date range in one request, and \
             this range holds too many vouchers for one request to stay within its bound. \
             Build the batch again over fewer days, then post that batch.",
        ),
        // build_import_xml refuses this before any live read (`refuse_mixed_shapes`):
        // the two shapes come from separate qualifications (protocol reference
        // §9.8 and §9.13), and no file mixing them has been imported (#1082).
        "voucher_type_shapes_mixed" => Some(
            "A batch holds Journals only, or Payment, Receipt and Contra vouchers only \
             (those three may share a batch), or one invoice alone: a Sales invoice, Credit \
             Note, Debit Note or Purchase. Split the vouchers into one batch of each kind and \
             build them separately; nothing was written or sent.",
        ),
        // An invoice's masters, its type's numbering and its party are read
        // for that one voucher (`refuse_mixed_shapes`).
        "invoice_one_per_batch" => Some(
            "An invoice (a Sales invoice, Credit Note, Debit Note or Purchase) is built and \
             posted alone. Build each one as a batch of its own; nothing was written or sent.",
        ),
        // A Sales invoice's number is the document number GSTR-1 reports, and
        // rule 46(b) of the CGST Rules fixes what it may be. A Purchase's is
        // the company's own voucher number, held to the same form, so the
        // first text names the rule for the sales side only (#628). Neither
        // text says what was or was not written: the first code is also a
        // build refusal, the second also a refusal of a post whose number came
        // into use.
        "invoice_number_invalid" => Some(
            "A voucher number of an invoice must be at most 16 characters, made only of \
             letters, digits, the hyphen (-) and the slash (/). For a Sales invoice, Credit \
             Note or Debit Note that is GST rule 46(b), which also needs it unique in the \
             financial year; a Purchase's is the company's own voucher number, held to the \
             same form. This number is longer than that or has a space or another character \
             not allowed, so ComplyEaze Bridge refuses it. Do not shorten or change the number \
             yourself: tell the user the rule and ask which number to use.",
        ),
        "invoice_number_already_used" => Some(
            "GST rule 46(b) needs an invoice number to be unique in the financial year (1 April \
             to 31 March), and the read of that year's Sales vouchers found this number already \
             in use, so ComplyEaze Bridge refuses it. The voucher that has the number may be this \
             same invoice, already in the book: open it in Tally first, and if an earlier \
             batch for this invoice was sent, run verify_import on it. Only if it is another \
             invoice, tell the user the number is in use and ask which invoice number to \
             use. Do not pick another number yourself.",
        ),
        "invoice_number_already_used_with_irn" => Some(
            "GST rule 46(b) needs an invoice number to be unique in the financial year (1 April \
             to 31 March), and the read of that year's Sales vouchers found this number already \
             in use on a voucher that carries an IRN, so the number belongs to an e-invoice and \
             ComplyEaze Bridge refuses it. The voucher that has the number may be this same \
             invoice, already in the book: open it in Tally first, and if an earlier batch for \
             this invoice was sent, run verify_import on it. Only if it is another invoice, tell \
             the user the number is in use and ask which invoice number to use. Do not pick \
             another number yourself.",
        ),
        // The control beside the number read (`NumberAbsence`): a read that
        // matches nothing must never pass as a number not in use.
        "invoice_number_control_missing" => Some(
            "Before trusting that this invoice number is not in use, ComplyEaze Bridge read the \
             month holding an earlier invoice it posted in this company and verified, and that \
             month's answer did not show it, so the read cannot be trusted here and the build is \
             refused. The detail names the batch that posted that invoice; control gives its \
             number and date, how many Sales vouchers the answer held, and whether the answer \
             held that invoice's GUID under another number, date or type. Run verify_import on \
             that batch. If it no longer reads verified, it no longer checks new numbers, and a \
             batch ComplyEaze Bridge sent then stops the company's invoices until the user \
             releases it (invoice_company_stopped says how). If it still reads posted and \
             verified, tell the user that ComplyEaze Bridge cannot check invoice numbers on this \
             company at present and that repeating the build does not clear this; an update of \
             ComplyEaze Bridge can. Until then the user enters this company's invoices in Tally, \
             where Tally's own duplicate-number check is the only one. Do not suggest editing or \
             deleting that invoice to get past this.",
        ),
        "invoice_company_stopped" => Some(
            "An earlier invoice of this company was sent to Tally and is not verified posted, so \
             ComplyEaze Bridge builds and posts no further invoice for this company until a \
             person decides about it. The detail names its batch. Run verify_import on that \
             batch: if it reads posted and verified, the stop lifts by itself; a batch whose \
             answer was lost or was not clean may never read so. If it does not, tell the \
             user to check that invoice in Tally, then call acknowledge_post_review with that \
             batch_id and doubt invoice_stop (available when posting is enabled): a native \
             dialog asks the user, and nothing but their answer releases the stop.",
        ),
        "import_journal_split" => Some(
            "Nothing was written or posted. On this computer Windows keeps a second copy of \
             ComplyEaze Bridge's data folder inside a Microsoft Store app's package, as it does \
             for Claude Desktop installed from the Microsoft Store, and that copy holds an \
             import journal other than this process's. The journal checks of one copy do not \
             see the batches of the other, so a row posted from one could be posted again \
             from the other. The cause says what was found. With other_journal_holds_batches \
             or other_journal_not_read, tell the user to post from the copy that already \
             keeps that journal (the extension inside Claude Desktop, when the package is \
             Claude Desktop's), not from this one. Batches this copy already built or posted \
             are not seen by that copy, so a row posted from here could be posted again from \
             there; check such a row in Tally before posting it there. With \
             package_copies_not_listed, journal_not_located or \
             package_copy_journal_not_located, ComplyEaze Bridge could not tell whether there \
             is a second journal, so no other copy is known to post from: tell the user to \
             restart the computer and try once more, and if it is refused again to stop \
             posting on this computer. Either way, tell the user not to move, merge or delete \
             either folder. Uninstalling, resetting or repairing that Microsoft \
             Store app removes its copy and the journal in it. Running bridge_mcp \
             --local-data-report --show-paths outside Claude Desktop lists the package copies \
             (package_copies). Apart from that one try, do not retry here.",
        ),
        "invoice_stop_unreadable" => Some(
            "ComplyEaze Bridge could not read its own import journal to see whether an earlier \
             invoice of this company stops this one, so the build is refused. Tell the user and \
             stop.",
        ),
        "invoice_number_control_unavailable" => Some(
            "An earlier invoice of this company was sent to Tally and none is verified posted \
             now, so ComplyEaze Bridge has no known invoice to check its number read against, \
             and refuses the build. Run verify_import on the earlier invoice batch: if it reads \
             as posted and verified, build this invoice again. If Tally never took that invoice \
             (it declined the post, or it was deleted), the user can release it with \
             acknowledge_post_review (that batch_id, doubt invoice_stop) after checking Tally; \
             until then this refusal stands.",
        ),
        "invoice_number_control_unreadable" => Some(
            "ComplyEaze Bridge could not read its own import journal, or the earlier invoice it \
             names, to check the number read, so the build is refused. Tell the user and \
             stop.",
        ),
        // A note's own refusals (#2346). Each also refuses a saved note at
        // post_import, so none says that no file was written.
        "invoice_original_not_for_sales" => Some(
            "A Sales invoice does not name an original invoice: original_invoice is only for \
             a Credit Note or Debit Note, to name the Sales invoice it adjusts. This Sales \
             voucher names one, so it was refused and nothing was posted. Remove \
             original_invoice and build it again. If the user meant a note, ask them; do not \
             change the voucher type yourself.",
        ),
        "note_original_invoice_required" => Some(
            "A Credit Note or Debit Note must name the Sales invoice it adjusts, in \
             invoice.original_invoice, with that invoice's number and date as Tally shows \
             them. This note names none, so it was refused and nothing was posted. Ask the \
             user which Sales invoice the note adjusts; do not choose one yourself.",
        ),
        "note_original_invoice_after_note" => Some(
            "The Sales invoice a note adjusts must be dated on or before the note. This \
             note's original_invoice is dated after it, so it was refused and nothing was \
             posted. Ask the user to check both dates; do not change either yourself.",
        ),
        "note_original_invoice_other_year" => Some(
            "ComplyEaze Bridge builds a Credit Note or Debit Note only against a Sales invoice \
             of the same financial year (1 April to 31 March). This note's original_invoice \
             is dated in another financial year, so it was refused and nothing was posted. \
             Ask the user to check the original invoice's date. If it is right, tell the user \
             this note has to be entered in Tally itself.",
        ),
        "note_e_invoice_not_supported" => Some(
            "ComplyEaze Bridge does not send e-invoice details (IRN, ack number and ack date) \
             on a Credit Note or Debit Note: they have not been checked against Tally on a \
             note. This note carries e_invoice, so it was refused and nothing was posted. Ask \
             the user whether to build the note again without e_invoice; ComplyEaze Bridge \
             then neither sends nor checks them, and any e-invoice details of the note are \
             for the user to enter in Tally.",
        ),
        "note_original_invoice_not_in_book" => Some(
            "The Sales invoice this note names in its original_invoice is not in the book: \
             the read of its month held no Sales voucher of that exact number and date. The \
             note was refused and nothing was posted. Ask the user to check the original \
             invoice's number and date as Tally shows them; do not name another invoice \
             yourself.",
        ),
        "note_original_invoice_cancelled" => Some(
            "The Sales invoice this note names in its original_invoice is cancelled in the \
             book, so ComplyEaze Bridge does not build a note against it. The note was refused \
             and nothing was posted. Tell the user; do not name another invoice in its place \
             yourself.",
        ),
        "note_registered_customer_not_supported" => Some(
            "ComplyEaze Bridge builds a Credit Note or Debit Note only for a customer with no \
             GSTIN in force on the note's date: a note to a registered customer has not been \
             checked against Tally. The customer ledger of this note has one, so the note was \
             refused and nothing was posted. Tell the user this note has to be entered in \
             Tally itself.",
        ),
        // A Purchase's own refusals (#628), and the Purchase spellings of the
        // invoice judge's codes whose Sales text speaks of a customer or a
        // sale (`PURCHASE_CODES`).
        "invoice_supplier_bill_date_not_for_sales" => Some(
            "Only a Purchase carries invoice.supplier_bill_date, the date of the supplier's \
             bill. This voucher is not a Purchase and names one, so it was refused and \
             nothing was posted. Remove supplier_bill_date and build it again; if the user \
             meant a Purchase, ask them, and do not change the voucher type yourself.",
        ),
        "purchase_supplier_bill_required" => Some(
            "A Purchase must carry the supplier's bill number in reference, exactly as the \
             supplier's bill shows it. This Purchase has none, so it was refused and nothing \
             was posted. Ask the user for the bill number; do not make one up.",
        ),
        "purchase_supplier_bill_invalid" => Some(
            "The supplier's bill number in this Purchase's reference is not one ComplyEaze \
             Bridge can carry: it has no letter or digit, has a space at either end, or holds \
             a character Tally would not keep as written. It was refused and nothing was \
             posted. Ask the user for the bill number exactly as the supplier's bill shows \
             it.",
        ),
        "purchase_supplier_bill_date_required" => Some(
            "A Purchase must carry the date of the supplier's bill in \
             invoice.supplier_bill_date. This Purchase has none, so it was refused and \
             nothing was posted. Ask the user for the bill's date; do not use the voucher \
             date in its place.",
        ),
        "purchase_supplier_bill_after_voucher" => Some(
            "The supplier's bill must be dated on or before the Purchase that records it. \
             This Purchase's supplier_bill_date is after the voucher date, so it was refused \
             and nothing was posted. Ask the user to check both dates; do not change either \
             yourself.",
        ),
        "purchase_supplier_bill_other_year" => Some(
            "ComplyEaze Bridge builds a Purchase only for a supplier's bill of the same \
             financial year (1 April to 31 March). This Purchase's supplier_bill_date is in \
             another financial year, so it was refused and nothing was posted. Ask the user \
             to check the bill's date. If it is right, tell the user this Purchase has to be \
             entered in Tally itself.",
        ),
        "purchase_original_invoice_not_supported" => Some(
            "A Purchase does not name an original invoice: original_invoice is only for a \
             Credit Note or Debit Note. This Purchase names one, so it was refused and nothing \
             was posted. Remove original_invoice and build it again; if the user meant \
             another voucher type, ask them.",
        ),
        "purchase_e_invoice_not_supported" => Some(
            "ComplyEaze Bridge does not send e-invoice details on a Purchase: an IRN on a \
             purchase is the supplier's, and none has been checked against Tally on a \
             Purchase. This Purchase carries e_invoice, so it was refused and nothing was \
             posted. Ask the user whether to build it again without e_invoice.",
        ),
        "purchase_supplier_other_state" => Some(
            "ComplyEaze Bridge builds a Purchase only from a supplier registered in the \
             company's own state, with CGST and state tax: a supplier in another state \
             charges IGST, which it does not build. This supplier's GSTIN is of another \
             state, so the Purchase was refused and nothing was posted. Tell the user this \
             Purchase has to be entered in Tally itself.",
        ),
        "purchase_supplier_unregistered" => Some(
            "ComplyEaze Bridge builds a Purchase only from a supplier registered Regular: a \
             purchase from an unregistered supplier may fall under reverse charge, which it \
             does not build. This supplier's ledger says it is unregistered, so the Purchase \
             was refused and nothing was posted. Tell the user this Purchase has to be \
             entered in Tally itself.",
        ),
        "purchase_supplier_not_regular" => Some(
            "ComplyEaze Bridge builds a Purchase only from a supplier registered Regular. \
             This supplier's GST registration in Tally is of another type, such as \
             Composition, so the Purchase was refused and nothing was posted. Tell the user \
             this Purchase has to be entered in Tally itself.",
        ),
        "purchase_supplier_gstin_is_company_own" => Some(
            "This supplier's ledger in Tally holds the company's own GSTIN, so ComplyEaze \
             Bridge does not post the Purchase. Nothing was posted. Ask the user to check the \
             GSTIN in the supplier's GST registration details in Tally: if the supplier has \
             its own GSTIN, correct it there and build again; if the purchase is from the \
             company itself, it is not a Purchase to post here.",
        ),
        "purchase_supplier_bill_wise_not_supported" => Some(
            "This supplier keeps its balance bill by bill in Tally, and ComplyEaze Bridge does \
             not post a Purchase to such a supplier yet. Nothing was posted. Ask the user to \
             enter this Purchase in Tally, or, if the supplier's bills are not tracked, to \
             turn off its bill-by-bill setting in Tally and build again.",
        ),
        "purchase_supplier_bill_wise_unknown" => Some(
            "Tally's ledger list did not name this supplier's ledger exactly once, so whether \
             it keeps its balance bill by bill is not known and the Purchase was not built. \
             Nothing was posted. Check that the supplier's ledger name matches Tally's \
             exactly, then build again.",
        ),
        "purchase_supplier_registration_not_in_force" => Some(
            "This supplier's GST registration details in Tally apply from a date after the \
             Purchase date, so nothing says what the supplier was on that day. Ask the user \
             to check the Purchase date and the date the supplier's GST registration applies \
             from in Tally. Then build again.",
        ),
        "purchase_supplier_registration_type_not_reported" => Some(
            "Tally's ledger for this supplier does not say what kind of GST registration it \
             holds on the Purchase date, so it is read neither as Regular nor as \
             unregistered. Ask the user to check the supplier's GST registration details in \
             Tally: the registration type, the GSTIN and the date they apply from. Then \
             build again.",
        ),
        "purchase_company_gst_off" => Some(
            "GST is turned off for this company in Tally, and ComplyEaze Bridge does not post \
             a GST Purchase into a company with GST off. Nothing was posted. Tell the user, \
             and ask them to confirm that this is the right company. Whether GST should be on \
             for it is the user's decision, made in Tally, not yours.",
        ),
        "purchase_number_already_used" | "purchase_number_already_used_with_irn" => Some(
            "The read of this financial year's Purchase vouchers found this voucher number \
             already in use, so ComplyEaze Bridge refuses it. The voucher that has the number \
             may be this same Purchase, already in the book: open it in Tally first, and if an \
             earlier batch for it was sent, run verify_import on it. Only if it is another \
             voucher, tell the user the number is in use and ask which number to use. Do not \
             pick another number yourself.",
        ),
        "purchase_number_control_missing" => Some(
            "Before trusting that this Purchase's number is not in use, ComplyEaze Bridge read \
             the month holding an earlier Purchase it posted in this company and verified, \
             and that month's answer did not show it, so the read cannot be trusted and the \
             build is refused. Run verify_import on the batch the detail names. If it still \
             reads posted and verified, tell the user that ComplyEaze Bridge cannot check \
             Purchase numbers on this company at present.",
        ),
        "purchase_supplier_bill_already_booked" => Some(
            "This supplier's bill is already in the book: a Purchase of the same supplier, by \
             its ledger or its GSTIN, in the same financial year carries the same bill \
             number and bill date, and the detail names that voucher. Posting it again would \
             claim its input tax credit twice, so it was refused and nothing was posted. Ask \
             the user to open that voucher in Tally. Do not change the bill number or date to \
             get past this.",
        ),
        "purchase_supplier_bill_possibly_booked" => Some(
            "This supplier's bill may already be in the book: a Purchase of the same supplier, \
             by its ledger or its GSTIN, in the same financial year carries a bill that may \
             be this one (the same number written another way, a bill named only in its bill \
             allocation, a voucher with no bill date, or an optional voucher), and the detail \
             names that voucher. It was refused and nothing was posted. A person must check \
             that voucher in Tally; ComplyEaze Bridge cannot release this yet. Do not change \
             the bill number or date to get past this.",
        ),
        "purchase_supplier_bills_not_checked" => Some(
            "ComplyEaze Bridge reads this financial year's vouchers one month at a time to \
             check that the supplier's bill is not already in the book, and the answer for \
             the month the detail names was not asked for, could not be read whole or did not \
             hold every Purchase of that month, so the bill was not checked and the Purchase \
             was refused. Nothing \
             was posted. If the detail says supplier_bills_month_too_large, that month holds \
             too many vouchers to read whole and was not checked by the supplier's ledger \
             instead (where the detail names a supplier's-ledger read, that read was too large \
             as well or the supplier's ledger name cannot be sent in it): tell the user the month is too large to check and that \
             this Purchase must be entered in Tally itself, and do not build it again. If it \
             says supplier_bills_month_too_slow, Tally did not answer for that \
             month in time: build it again once, later; if it is refused the same way, tell \
             the user to enter this Purchase in Tally itself. Otherwise build it again once; \
             if it is refused the same way, tell the user the bill could not be checked and \
             that this Purchase has to be entered in Tally itself.",
        ),
        "purchase_ledger_hsn_unresolved" => Some(
            "The named purchase ledger has no HSN/SAC code on the Purchase date: not on the \
             ledger, not on any group above it, and not at company level. Nothing was \
             posted. Ask the user to set the code in Tally on the ledger, a group or the \
             company, dated on or before the Purchase date, then build again. ComplyEaze \
             Bridge does not choose or suggest the code.",
        ),
        "purchase_ledger_hsn_source_not_measured" => Some(
            "The HSN/SAC code of the named purchase ledger, or the company's GST settings for \
             it, are set up in a way ComplyEaze Bridge has not checked against Tally, so it \
             cannot confirm that Tally will accept the code. Nothing was posted. Tell the user \
             which ledger it is and ask them to check its HSN/SAC details and the company's \
             GST details in Tally. Do not change the Purchase to get past this.",
        ),
        // The qualified list (`LIVE_QUALIFIED_VOUCHER_TYPES`) is what
        // `voucher_schema` offers. The text names no type, so it stays true as
        // the list grows.
        "import_voucher_type_unqualified" => Some(
            "ComplyEaze Bridge builds and posts only the voucher types voucher_schema lists. \
             This voucher's type is not one of them, so it was refused: a build stops before \
             anything is read from Tally and writes no file, and a saved batch of that type \
             is not posted. Tell the user this voucher has to be entered in Tally itself. Do \
             not rebuild it as a Journal: a GST invoice entered as a Journal is not filed as \
             an invoice.",
        ),
        // The build of an invoice post_import would refuse for its approval
        // text. These are the invoice build's own codes: the post's codes
        // (`import_review_*`) also refuse a Journal, Payment, Receipt or
        // Contra, whose advice is not this one.
        "invoice_review_layout_text" | "invoice_review_format_text" => Some(
            "A name or text in this invoice (the company, a ledger, the party, the narration \
             or the reference) holds a line break or a character the approval dialog cannot \
             show faithfully, so it cannot be approved or posted, and no file was written. \
             Ask the user to correct that text, then build the invoice again; do not offer to \
             import it by hand.",
        ),
        "invoice_review_too_large" => Some(
            "The approval text for this invoice does not fit in one native dialog, so it \
             cannot be approved or posted, and no file was written. Ask the user to shorten \
             the narration or reference, then build the invoice again; do not offer to import \
             it by hand.",
        ),
        // A Purchase's reference is the supplier's bill number (#628), which the
        // user must not shorten to make the approval text fit.
        "purchase_review_too_large" => Some(
            "The approval text for this Purchase does not fit in one native dialog, so it \
             cannot be approved or posted, and no file was written. Its reference is the \
             supplier's bill number, which must stay exactly as the bill shows it: do not ask \
             the user to shorten or change it. If the Purchase has a narration, ask the user \
             whether to shorten the narration, then build the Purchase again. If it has none, \
             or it still does not fit, tell the user this Purchase has to be entered in Tally \
             itself. Do not offer to import it by hand.",
        ),
        // The details' route in Tally is the one TALLY_PROTOCOL_REFERENCE section 8.2j measured
        // on invoices keyed there, not on one posted from here (#2574).
        "invoice_review_too_large_with_e_invoice" => Some(
            "The approval text for this invoice does not fit in one native dialog because of its \
             e-invoice details: the IRN takes a line of its own. The same invoice without them \
             fits. It cannot be approved or posted with them, and no file was written. Ask the \
             user whether to build the invoice again without e_invoice, so ComplyEaze Bridge \
             neither sends nor checks the IRN, ack number and ack date, and to enter them in \
             Tally on the voucher's Statutory Details screen after the post. Tally took them \
             there on an invoice keyed in Tally; adding them to an invoice posted from here was \
             not tried. Do not offer to import it by hand.",
        ),
        "invoice_post_not_enabled" => Some(
            "An invoice is posted by post_import and in no other way, and voucher posting is \
             switched off, so ComplyEaze Bridge built nothing and wrote no file. Tell the \
             user that invoices need voucher posting switched on in the ComplyEaze Bridge \
             settings; do not offer to import a file by hand, and do not enter the invoice \
             as a Journal. An invoice that post_import would refuse for another reason is \
             refused with that reason's code instead, and no file is written for it.",
        ),
        "import_invoice_masters_changed" => Some(
            "Since this invoice was built, what Tally says about it has changed: the \
             party's GSTIN, state, registration type or bill-wise setting, the voucher type, \
             the ledgers of its lines or the HSN/SAC warnings on their codes, or the state of \
             the company's GST registration. Nothing was posted. Build the invoice again, so it \
             is checked against the book as it is now, and show the user the new approval \
             text.",
        ),
        "invoice_sales_ledger_hsn_unresolved" => Some(
            "The named sales ledger has no HSN/SAC code on the invoice date: not on the \
             ledger, not on any group above it, and not at company level. Nothing was \
             written. Ask the user to set the code in Tally on the ledger, a group or the \
             company, dated on or before the invoice date, then build again. Do not post \
             first and fix the code after: in a lab test, Tally marked an invoice saved \
             without a code as uncertain in GSTR-1, correcting the master did not clear it, \
             and only opening and saving the invoice again did. ComplyEaze Bridge does not \
             choose or suggest the code.",
        ),
        "invoice_sales_ledger_hsn_source_not_measured" => Some(
            "The HSN/SAC code of the named sales ledger, or the company's GST settings for \
             it, are set up in a way ComplyEaze Bridge has not checked against Tally, so it \
             cannot confirm that Tally will accept the code: for example a code from GST \
             classification, several entries on one date, no entry in force on the invoice \
             date, a code that would have to come from further up than two groups, a code \
             shorter than the minimum \
             length in the company's GST details, or company HSN/SAC settings other than \
             the ones checked. Nothing was written. Tell the user which ledger it is and \
             ask them to check its HSN/SAC details and the company's GST details in Tally. \
             Do not change the invoice to get past this.",
        ),
        "invoice_company_registration_absent"
        | "invoice_company_registration_not_yet_in_force"
        | "invoice_company_registration_inactive"
        | "invoice_company_registration_ambiguous"
        | "invoice_company_registration_not_regular"
        | "invoice_company_registration_incomplete"
        | "invoice_company_registration_inconsistent"
        | "invoice_company_registration_unbound" => Some(
            "The company's own GST registration in Tally does not let ComplyEaze Bridge \
             issue a tax invoice on this date: it needs exactly one GST registration in force \
             on the invoice date, of type Regular and not inactive, whose GSTIN is valid and \
             belongs to the registration's state. The code names which of these failed. \
             Nothing was sent to Tally. Ask the user to check the company's GST registration \
             details in Tally, and the date they apply from, then build again. Do not change \
             the invoice's date or figures to get past this.",
        ),
        "invoice_company_gst_off" => Some(
            "GST is turned off for this company in Tally, and ComplyEaze Bridge does not \
             post a sale into a company with GST off. Nothing was written to Tally. Tell \
             the user, and ask them to confirm that this is the right company. Whether GST \
             should be on for it is the user's decision, made in Tally, not yours. Do not \
             record the sale another way to get past this.",
        ),
        "invoice_company_gst_unstated" => Some(
            "Tally's answer about the company did not say whether GST is on for it, so \
             ComplyEaze Bridge cannot post a Sales invoice, Credit Note, Debit Note or Purchase \
             in it. Nothing was written to Tally. Check that the company is still open in Tally, \
             then build again; if it repeats, report it rather than retrying.",
        ),
        "invoice_company_registration_unread" | "invoice_tax_unit_without_guid" => Some(
            "Tally's answer about the company's GST registrations could not be read: it \
             listed no tax unit at all, or a unit without its identifier. Nothing was \
             sent to Tally. Check that the company is still open in Tally, then build again; if it \
             repeats, report it rather than retrying.",
        ),
        "invoice_party_registration_type_not_reported" => Some(
            "Tally's ledger for this customer does not say what kind of GST registration it \
             holds on the invoice date (it may carry a GSTIN with no dated registration \
             details), so it is read neither as a Regular customer nor as an unregistered one. \
             Ask the user to check the customer's GST registration details in Tally: the \
             registration type, the GSTIN and the date they apply from. Then build again.",
        ),
        "invoice_party_registration_not_in_force" => Some(
            "This customer's GST registration details in Tally apply from a date after the \
             invoice date, so nothing says what the customer was on that day, and it is not \
             read as unregistered. Ask the user to check the invoice date and the date the \
             customer's GST registration applies from in Tally. Then build again.",
        ),
        "invoice_party_bill_wise_not_supported" => Some(
            "This customer keeps its balance bill by bill in Tally, and ComplyEaze Bridge does not \
             post an invoice to such a customer: Tally can apply it to a bill of the same name the \
             customer already holds, even a settled one. Nothing was written to Tally. Ask the \
             user to enter this invoice in Tally, or, if the customer's bills are not tracked, to \
             turn off its bill-by-bill setting in Tally and build again.",
        ),
        "invoice_party_gstin_is_company_own" => Some(
            "This customer's ledger in Tally holds the company's own GSTIN, and Tally lists an \
             invoice to such a customer as uncertain in GSTR-1, so ComplyEaze Bridge does not post \
             it. Nothing was written to Tally. Ask the user to check the GSTIN in the customer's GST \
             registration details in Tally: if the customer has its own GSTIN, correct it there and \
             build again; if the sale is to the company itself, it is not a Sales invoice to post \
             here.",
        ),
        "invoice_party_bill_wise_unknown" => Some(
            "Tally's ledger list did not name this customer's ledger exactly once, so whether it \
             keeps its balance bill by bill is not known and the invoice was not built. Nothing \
             was written to Tally. Check that the customer's ledger name matches Tally's exactly, \
             then build again.",
        ),
        "invoice_ledger_parent_unnameable"
        | "invoice_ledger_guid_unnameable"
        | "invoice_ledger_scope_unplannable" => Some(
            "ComplyEaze Bridge reads a ledger's tax rate only for the ledgers this invoice \
             names, by the identifier Tally gave each, and it could not name that read \
             safely: a ledger has no group it can check the answer against (none, or one the \
             ledger list could not carry: blank, over 1,024 bytes, or holding a control or \
             invisible character), or Tally gave it an identifier of another form. \
             Where `detail` is shown it names the ledger or the cause. Nothing was written, and \
             building again gives the same refusal until the book changes. Ask the user to \
             check the group of the ledgers on the invoice in Tally, or tell them this invoice \
             has to be entered in Tally itself.",
        ),
        "invoice_ledger_rates_rows_differ" => Some(
            "Tally's answer about the tax rates of this invoice's ledgers did not hold exactly \
             the ledgers ComplyEaze Bridge asked for: `detail` names how it differs (a \
             different number of ledgers, a ledger it did not ask for, one missing or repeated, \
             or one whose name or group has changed). Nothing was written. A ledger may have \
             been created, renamed or moved in Tally while this ran: build once more; if the \
             refusal repeats, report it rather than retrying.",
        ),
        "invoice_ledger_listing_rows_differ" => Some(
            "Tally's answer about this invoice's ledgers did not hold what ComplyEaze Bridge \
             asked for: `detail` names how it differs (a ledger it did not ask for, or one whose \
             name or group has changed). Nothing was written. A ledger may have been created, \
             renamed or moved in Tally while this ran: build once more; if the refusal repeats, \
             report it rather than retrying.",
        ),
        "invoice_book_too_many_vouchers" => Some(
            "ComplyEaze Bridge builds an invoice only on a company with a voucher mark of 30,000 \
             or less. `detail` gives the mark. Building again gives the same refusal while the \
             company is that size. Tell the user this invoice has to be entered in Tally itself.",
        ),
        "invoice_book_size_unknown" => Some(
            "Tally did not report the company's voucher mark, so ComplyEaze Bridge could not \
             tell whether the company is within the limit for an invoice, and nothing was \
             written. Build once more; if the refusal repeats, tell the user this invoice has to \
             be entered in Tally itself.",
        ),
        // Given by the journal reader for any line it cannot read (#1872), or whose ledger binding
        // disagrees with its cash projection (#1761); the local data report names that line. The
        // skip-only file's reader wraps it as `skip_file_unreadable`, and the master journal's maps
        // it to its own error, so neither shows this text.
        "import_ledger_invalid" | "import_ledger_binding_mismatch" => Some(
            "ComplyEaze Bridge cannot read its import journal, so the import tools are stopped \
             for every company on this computer until that is put right. Do not edit or delete \
             the file, and do not build, post or verify again on this answer: a wrong edit can \
             lose the record of a batch that was already sent. Tell the user to run the local \
             data report, which names the line of the journal that cannot be read, and to send \
             the journal file and that report to support.",
        ),
        // A date argument a caller can correct. `TallyDate` admits years 0001
        // to 9999, and the edge codes come from widening an empty window past
        // either end of that (#1268).
        "invalid_date" | "invalid_date_range" | "tally_date_overflow" | "tally_date_underflow" => {
            Some(DATE_REMEDIATION)
        }
        // One next step for both numbering refusals (bridge#724): a batch that
        // holds a voucher type of each is named
        // `import_voucher_numbering_not_automatic`.
        "import_voucher_numbering_not_automatic" | "import_voucher_numbering_not_retain" => {
            Some(agent_import::POST_NUMBERING_NEXT_STEP)
        }
        // The two refusals of the numbering check in `voucher_presence` (#1691).
        "presence_numbering_method_differs_from_book" => Some(PRESENCE_NUMBERING_REMEDIATION),
        "presence_numbering_unreadable" => Some(PRESENCE_NUMBERING_UNREADABLE_REMEDIATION),
        _ => None,
    }
}

/// The next step of the numbering refusal of `voucher_presence` (#1691): the
/// types it names are in the refusal's candidates, each with what the book says.
const PRESENCE_NUMBERING_REMEDIATION: &str = "A voucher type you declared manual is not numbered Manual with exactly one series that prevents duplicate numbers in the book, or the book holds no type of that exact name; the types, and what the book says of each, are in the candidates. Correct the spelling to the book's own type name, or declare the type automatic or unknown to compare by resemblance only. The check reads the book's numbering as it is now.";

/// The next step when the numbering could not be read for a manual declaration.
const PRESENCE_NUMBERING_UNREADABLE_REMEDIATION: &str = "The book's numbering could not be read, so a manual declaration cannot be checked. Declare the types automatic or unknown to compare by resemblance only, or ask again once the numbering can be read.";

/// The one next step every date refusal gives (#1268).
const DATE_REMEDIATION: &str = "Give each date as YYYYMMDD (YYYY-MM-DD also works), a real \
     calendar day from 0001-01-01 to 9999-12-31, with from no later than to. A window that \
     starts on 0001-01-01 or ends on 9999-12-31 cannot be widened to look for vouchers next \
     to it, so read one inside those days.";

/// A refused argument whose fix is to send it again in the right form, not to
/// make a different read. Seen in use: "last month" sent as `from`, and a
/// company's name sent as `company_guid`; both were refused with a bare code.
/// One type gives both the guidance and the typed `expected` field, so the two
/// cannot disagree. Only a refusal made before any read gets it:
/// `company_guid_invalid` is also returned after a read when Tally itself lists
/// a company whose GUID is malformed, and there the caller's GUID was right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArgumentRepair {
    /// `from`, `to` or `as_of` was not shaped like a date (the published
    /// pattern accepts YYYYMMDD or YYYY-MM-DD).
    CalendarDate(&'static str),
    /// `company_guid` was not the hyphenated GUID `list_companies` returns.
    CompanyGuid,
}

impl ArgumentRepair {
    fn of(code: &str) -> Option<Self> {
        match code {
            "argument_invalid:from" => Some(Self::CalendarDate("from")),
            "argument_invalid:to" => Some(Self::CalendarDate("to")),
            "argument_invalid:as_of" => Some(Self::CalendarDate("as_of")),
            "company_guid_invalid" => Some(Self::CompanyGuid),
            _ => None,
        }
    }

    fn remediation(self) -> &'static str {
        match self {
            Self::CalendarDate(_) => {
                "Send the date as text, YYYYMMDD (for example 20260930) or YYYY-MM-DD. If the \
                 user said \"last month\" or \"this financial year\" (1 April to 31 March), work \
                 out the exact dates yourself and tell the user which dates you used. Nothing was \
                 read from Tally."
            }
            Self::CompanyGuid => {
                "company_guid must be the 36-character ID that list_companies gives for the \
                 company, not its name. Call list_companies and use the company the user named; if \
                 more than one fits, ask which. Nothing was read from Tally."
            }
        }
    }

    /// What the argument should have been, as a typed field beside the code.
    fn expected(self) -> Value {
        match self {
            Self::CalendarDate(argument) => json!({
                "argument": argument,
                "kind": "calendar_date",
                "formats": ["YYYYMMDD", "YYYY-MM-DD"],
            }),
            Self::CompanyGuid => json!({
                "argument": "company_guid",
                "kind": "company_guid",
                "from_tool": "list_companies",
            }),
        }
    }
}

/// The next step when no response answered a request (#1458): the two reasons a person meets
/// first, Tally not running and the hold-back that follows repeated failures. It is consulted
/// last, so a code's or a typed cause's own next step wins, and it is a function of its own,
/// not arms of `refusal_remediation`, which is also asked with a code or a typed cause. The
/// other unanswered reasons name no step yet.
fn unanswered_remediation(reason: &str) -> Option<&'static str> {
    match reason {
        "endpoint_unreachable" => Some(
            "Tell the user to check, in this order: (1) TallyPrime is open with a company loaded; (2) in TallyPrime, F1, Settings, Connectivity, Client/Server configuration shows \"TallyPrime acts as\" set to Both, and TallyPrime was closed and reopened after that was saved; (3) the Tally port in the ComplyEaze Bridge extension settings equals the Port number in that box (the port named in this error is the one tried). Do not repeat the request until they have.",
        ),
        "endpoint_circuit_cooldown" => Some(
            "ComplyEaze Bridge held this request back after repeated failed requests to Tally, and sent nothing. Tell the user to confirm Tally is running with the XML server enabled; after about ten seconds the request can be repeated.",
        ),
        _ => None,
    }
}

/// The cause a refusal shows: its typed cause, else why no response answered its request, unless
/// the code already says it. One rule for every renderer of a refusal, the master tools' as well
/// (#2123), so a request cut at the limit on a busy gateway is named, not left behind the code of
/// the operation it was part of.
fn shown_cause(
    code: &str,
    cause: Option<&'static str>,
    unanswered: Option<Unanswered>,
) -> Option<&'static str> {
    cause.or_else(|| {
        unanswered
            .map(|unanswered| unanswered.0)
            .filter(|unanswered| *unanswered != code)
    })
}

/// The next step for a refusal: a party name's cause first under its code, else its own code's,
/// else its cause's, and the outstandings causes' only under the outstandings code.
fn remediation_for(code: &str, cause: Option<&str>) -> Option<&'static str> {
    (code == "party_name_not_admitted")
        .then(|| cause.and_then(party_name_cause_remediation))
        .flatten()
        .or_else(|| refusal_remediation(code))
        .or_else(|| cause.and_then(refusal_remediation))
        .or_else(|| {
            (code == "native_outstandings_read_failed")
                .then(|| cause.and_then(outstandings_cause_remediation))
                .flatten()
        })
        .or_else(|| {
            (code == "party_ledger_master_read_failed")
                .then(|| cause.and_then(party_ledger_master_cause_remediation))
                .flatten()
        })
}

/// The next step for a cause of `party_name_not_admitted` (#2480), chosen only under that code:
/// why the party's name was not sent, without repeating it, and what can still be read. The name
/// sent is always the book's own, so another spelling of it does not help.
fn party_name_cause_remediation(cause: &str) -> Option<&'static str> {
    macro_rules! step {
        ($reason:literal) => {
            concat!(
                $reason,
                " Do not repeat the call or try another spelling of the party: the name sent \
                 is always the book's own, so it refuses again. This party's open bills are \
                 still in outstandings without party (the book-wide bills), and its balance in \
                 ledger_masters or trial_balance."
            )
        };
    }
    match cause {
        "party_name_mark_not_measured" => Some(step!(
            "The party's ledger name holds a character ComplyEaze Bridge has not seen Tally \
             read in this report's party name, so nothing was sent."
        )),
        "party_name_position_not_measured" => Some(step!(
            "The party's ledger name holds a mark, or starts with a character, in a place \
             ComplyEaze Bridge has not seen Tally read in this report's party name, so \
             nothing was sent."
        )),
        "party_name_formula_word_not_measured" => Some(step!(
            "The party's ledger name holds a word on ComplyEaze Bridge's own list of words \
             Tally's formulas may read as operators, a list that errs wide, where ComplyEaze \
             Bridge has not seen Tally read it as part of a name, so nothing was sent."
        )),
        "party_name_marked_too_long" => Some(step!(
            "The party's ledger name holds a mark, a word Tally's formulas may read (and, or, not \
             and the like), or Devanagari, and is longer than any such name ComplyEaze Bridge has \
             seen Tally read in this report (72 characters), so nothing was sent."
        )),
        "party_name_key_shared" => Some(step!(
            "The party's ledger name is not the letters and digits of exactly one ledger in \
             ComplyEaze Bridge's list of this company's ledgers: another ledger shares them, or \
             no ledger in that list has them. ComplyEaze Bridge has seen Tally read such a name \
             only where exactly one ledger had them, so nothing was sent."
        )),
        "party_name_spacing" => Some(step!(
            "The party's ledger name starts or ends with a space, or holds two in a row. \
             This is ComplyEaze Bridge's own refusal: in this report a trailing space was \
             read once, matching the name without it, and a doubled inner space once, \
             answering as the exact name; no leading space was read. Nothing was sent."
        )),
        "party_name_combination_not_measured" => Some(step!(
            "The party's ledger name holds marks or words together in a way ComplyEaze Bridge \
             has not seen Tally read in this report's party name (a quote or bracket left \
             open, a mark repeated, or marks or words side by side), so nothing was sent."
        )),
        "party_name_empty" => Some(step!(
            "The party's ledger name is empty, so nothing was sent."
        )),
        "party_name_too_long" => Some(step!(
            "The party's ledger name is longer than ComplyEaze Bridge's own limit for a ledger \
             name it sends (1024 characters), so nothing was sent."
        )),
        _ => None,
    }
}

/// The next step for a cause of `party_ledger_master_read_failed` (#2071). It is chosen only under
/// that code, like [`outstandings_cause_remediation`]: the same cause code reaches the open-bills
/// read, which says it in-band, and the text would be wrong for it. The code is also raised by the
/// compliance read of `ledger_masters`, by the sales and purchase registers and by the invoice
/// import's admission, which read the same ledger source, so the step speaks of "this read".
///
/// Measured on one book (TallyPrime 7.2 Silver, a party ledger holding dollar vouchers): Tally
/// wrote a rupee ledger's closing balance as `$100.00 @ ₹ 87/$ = ₹ 8700.00`, with no space after
/// the foreign symbol, which the detector of the 7.1 captures did not recognise, so the row was
/// kept as a plain amount and the parse refused it as a foreign-currency balance, with this
/// cause. Both layouts are now recognised and the row is set aside by name (#551, #683); the
/// refusal that is left is for a layout no capture shows, for example a rate with decimals. It is
/// about a layout Bridge does not recognise yet, not about foreign currency as such. A retry gives
/// the same refusal.
fn party_ledger_master_cause_remediation(cause: &str) -> Option<&'static str> {
    match cause {
        "native_foreign_currency_ledger_balance" => Some(
            "Tally wrote a ledger's balance in a foreign currency in a layout ComplyEaze Bridge \
             does not recognise (#683), so this read is refused rather than guessed at, \
             not because the response was damaged, and nothing was returned from it. Do not \
             repeat it in a loop: it refuses again. Tell the user that this read cannot give this \
             company's ledgers while Tally writes a balance that way, and that Tally itself \
             shows them.",
        ),
        _ => None,
    }
}

/// The next step for a Trial Balance read that was refused and has none of its own. It is
/// tried after the code's, the cause's and the unanswered reason's (Tally not reachable), so
/// none of those is hidden behind it. The cause (when the refusal has one) says which rule or
/// check failed; the step does not claim a retry is pointless, because a cause such as a
/// changed book is not.
const TRIAL_BALANCE_READ_FAILED_REMEDIATION: &str = "No Trial Balance figures were returned for \
    this window. Tell the user what the cause says (when the refusal names none, that the Trial \
    Balance could not be read), and that no figure was derived. Do not repeat this same read in \
    a loop; another window or another read is a different request and is the user's call.";

/// The next step for a cause of `native_outstandings_read_failed` (bridge#1091). It is chosen
/// only under that code: the same cause codes reach other tools through `?` sites that never
/// read the Bills report, and the text below would be wrong for them. A refusal is whole:
/// leaving one bill out would change the totals, so nothing is returned.
///
/// A Bills report request cut at the 20-second limit (#1356, #2119) has its own cause, so this step
/// is never given for another request of the read cut the same way. Measured on one dense synthetic
/// book at year-end dates (`lab/2119-bills-read-timing-answers`): the report's time grew with the
/// bills open at the date. On that book a read sent straight after a cut was refused for time too,
/// since Tally goes on building an answer after the request is given up
/// (`lab/0.7.0-master-live-checks-answers`; protocol reference §11b.2).
fn outstandings_cause_remediation(cause: &str) -> Option<&'static str> {
    match cause {
        crate::tally::runtime::BillsReportDeadlineExceeded::SAFE_CODE => Some(
            "Tally took longer to answer one request of its Bills Receivable or Payable report at \
             this date than ComplyEaze Bridge waits (20 seconds), so no figures were returned. On \
             the one large book measured, that report's time grew with the bills open at the date: \
             with about 15,000 open bills it answered, and with about 22,500 and about 29,900 it \
             did not. Tally can go on building the report after ComplyEaze Bridge stops waiting, \
             and on that book a read sent straight after was refused for time as well. Do not \
             repeat the same call, and do not send another read of this company straight away: \
             tell the user, wait, then call `tally_status` once, and go on only when it answers. If the user needs one party's \
             outstanding at this date, ask them, and once it answers call `outstandings` with \
             that `party`, the same `as_of` and `detail` `open_bills`: that reads the party's \
             bills through Tally's Ledger Outstandings report, not this one, beside the book's \
             list of ledgers, and gives no total for the whole book (on that book, sent directly \
             and not through ComplyEaze Bridge, that report answered for each of its three \
             largest parties in about a second). On \
             that book an earlier `as_of`, with fewer bills open, answered; whether one does here \
             depends on how many bills were open then, and choosing it is the user's call.",
        ),
        cause if cause.starts_with("native_date_") => Some(
            "A date in Tally's Bills Receivable or Payable report is not one ComplyEaze Bridge can \
             read, so no figures were returned. When the refusal carries a `bill_row`, it names the \
             report and the row in the order Tally sent them, which may not be the order on screen, \
             and leaving that bill out would change the totals: look in that report for a bill \
             with a very long credit period or an unusual date and tell the user what Tally shows. \
             A refusal about the book's date window has no `bill_row`: tell the user what the cause \
             says. The book did not change during the read, so retrying gives the same refusal. Do \
             not retry.",
        ),
        cause if cause.starts_with("bills_") => Some(
            "Tally's Bills Receivable or Payable report came back in a shape ComplyEaze Bridge \
             does not recognise (the cause names the rule it broke; `bill_row` names the report \
             and row when a row is the problem), so no figures were returned. The book did not \
             change during the read, so retrying gives the same refusal. Do not retry; tell the \
             user what the cause says.",
        ),
        "native_amount_invalid" | "native_arithmetic_overflow" => Some(
            "A bill amount in Tally's Bills report could not be read exactly, so no figures were \
             returned. When the refusal carries a `bill_row`, it names the report and the row \
             in the order Tally sent them, which may not be the order on screen. Do not retry; \
             tell the user what the cause says.",
        ),
        "native_tally_reported_failure" => Some(
            "Tally answered the Bills report request with a failure, so no figures were returned. \
             Ask the user to check that the company is open in Tally and that its Bills \
             Receivable report opens, then call outstandings once more.",
        ),
        _ => None,
    }
}

/// Whether a refusal code is one of the two that mean "this window asked for
/// more than one read can carry".
///
/// The literals are pinned to `TallyTransportError::safe_code()` by
/// `the_oversized_window_codes_match_the_transport_vocabulary`, so renaming a
/// transport code cannot silently stop the splitter recognising it — which would
/// turn a recoverable oversized window back into a hard failure.
pub(super) fn is_window_too_large_code(code: &str) -> bool {
    matches!(
        code,
        "request_deadline_exceeded" | "response_size_limit_exceeded"
    )
}

/// Name the transport failures that mean "this window asked for more than one
/// read can carry", and nothing else.
///
/// Two limits produce that, and which one trips first depends on the book: the
/// 20s per-leg deadline (`DEFAULT_REQUEST_TIMEOUT`) and the 32MB transport
/// response cap (`XML_RESPONSE_MAX_BYTES`). Measured on one licensed book, a
/// month of vouchers took 7.6s and 11.8MB while a quarter took 25.7s and 41.2MB
/// — over both at once — so neither limit alone predicts the answer and a caller
/// that splits must react to either.
///
/// Returns the transport's own `safe_code()` so the vocabulary is not duplicated.
pub(super) fn window_too_large_code(error: &anyhow::Error) -> Option<&'static str> {
    error.chain().find_map(|cause| {
        match cause.downcast_ref::<bridge_tally_transport::TallyTransportError>() {
            Some(
                failure @ (bridge_tally_transport::TallyTransportError::RequestTimedOut
                | bridge_tally_transport::TallyTransportError::ResponseTooLarge { .. }),
            ) => Some(failure.safe_code()),
            _ => None,
        }
    })
}

impl ToolFailure {
    fn from_runtime(code: &str, error: anyhow::Error) -> Self {
        // Only the catch-all is eligible for substitution; a code that already
        // names its operation keeps it. Bound here rather than inline because
        // this edition has no let-chains.
        let oversized = if code == GENERIC_RUNTIME_READ_FAILURE {
            window_too_large_code(&error)
        } else {
            None
        };
        // A withdrawn call names the withdrawal, whatever operation it stopped.
        let code = if error.chain().any(|cause| {
            cause.is::<crate::tally::runtime::ToolCancelled>()
                || cause.downcast_ref::<bridge_tally_transport::TallyTransportError>()
                    == Some(&bridge_tally_transport::TallyTransportError::SendWithdrawn)
        }) {
            "request_cancelled"
        } else if let Some(refusal) = crate::endpoint_wire::wire_refusal(&error)
            // Never in place of an unknown post outcome: that code is what
            // tells the caller not to rebuild. A wire refusal cannot reach it
            // (the post's lock is taken before its attempt is recorded), and
            // this keeps it so.
            .filter(|_| code != "import_dispatch_outcome_unknown")
        {
            // Held back by the endpoint's wire gate: nothing was sent, and
            // the caller's next step is the refusal's, not the operation's.
            refusal.safe_code()
        } else if error
            .chain()
            .any(|cause| cause.is::<crate::tally::runtime::EducationBoundaryRefusal>())
        {
            "window_part_boundary_unsupported_in_education"
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::TrialBalanceReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::MastersReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::StockByBatchReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::StockSummaryReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::NegativeLedgersReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::PartyBillsReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::NegativeStockReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::StockByGodownReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::CompanyFeaturesReadError>()
        }) {
            error.safe_code()
        } else if let Some(error) = error.chain().find_map(|cause| {
            cause.downcast_ref::<crate::tally::runtime::MonthRegisterReadError>()
        }) {
            error.safe_code()
        } else if error.chain().any(|cause| {
            matches!(
                cause.downcast_ref::<crate::tally::runtime::OpeningBoundaryObservationError>(),
                Some(crate::tally::runtime::OpeningBoundaryObservationError::Period(_))
            )
        }) || error.chain().any(|cause| {
            matches!(
                cause.downcast_ref::<crate::tally::connection::PartyLedgerMasterSourceValidationError>(),
                Some(
                    crate::tally::connection::PartyLedgerMasterSourceValidationError::MasterPeriod
                        | crate::tally::connection::PartyLedgerMasterSourceValidationError::BalancePeriod
                )
            )
        }) {
            "opening_period_not_honoured"
        } else if error.chain().any(|cause| {
            matches!(
                cause.downcast_ref::<crate::tally::runtime::OpeningBoundaryObservationError>(),
                Some(crate::tally::runtime::OpeningBoundaryObservationError::Changed)
            )
        }) {
            "opening_boundary_profile_changed"
        } else if error.chain().any(|cause| {
            matches!(
                cause.downcast_ref::<crate::tally::runtime::OpeningBoundaryObservationError>(),
                Some(crate::tally::runtime::OpeningBoundaryObservationError::Unobserved)
            )
        }) {
            "financial_read_profile_unqualified"
        } else if let Some(oversized) = oversized {
            // A deadline or an oversized response are the transport failures a
            // caller can act on without reading Bridge's source: both mean the
            // window asked for more than one read can carry, and they differ only
            // in which limit tripped first — the 20s per-leg deadline or the 32MB
            // transport response cap. They used to fall through to
            // `agent_runtime_read_failed`, a catch-all that also covers parse
            // failures and application rejections, so neither was distinguishable
            // from them in a log.
            //
            // Scoped to that catch-all ON PURPOSE. Every other call site passes a
            // code that already names the operation — `import_mode_probe_failed`,
            // `ledger_movement_read_failed` — and replacing those would tell the
            // caller why it failed while taking away what failed. That is a net
            // loss of information, and an existing test caught it: naming the
            // cause is only an improvement where the code named nothing.
            oversized
        } else {
            code
        };
        let evidence = error.chain().find_map(|cause| {
            cause
                .downcast_ref::<crate::tally::runtime::RuntimeReadFailure>()
                // Empty hashes are the runtime's absent-source sentinel. A real
                // zero-byte response still has commitments and must survive.
                .filter(|failure| {
                    !failure.evidence.request_sha256.is_empty()
                        || !failure.evidence.response_sha256.is_empty()
                })
                .map(|failure| Box::new(evidence_from_runtime_read(failure.evidence.clone())))
        });
        let cause = runtime_refusal_cause(&error).filter(|cause| *cause != code);
        let bill_row = error.chain().find_map(|cause| {
            cause
                .downcast_ref::<bridge_tally_protocol::native_outstandings::NativeOutstandingsError>()
                .and_then(|error| error.bill_row())
                .map(|(report, row)| BillRowRef { report, row })
        });
        let failed_request =
            crate::tally::runtime::failed_ledger_request(&error).map(|request| request.code());
        Self {
            code: code.to_string(),
            evidence,
            cause,
            counts: None,
            window_timings: None,
            read_size: read_size_refusal(&error).map(Box::new),
            unsupported_parent_ledgers: unsupported_parent_refusal(&error),
            unanswered: unanswered_cause(&error),
            candidates: None,
            read_detail: (bill_row.is_some() || failed_request.is_some()).then(|| {
                Box::new(ReadDetail {
                    bill_row,
                    failed_request,
                    ..ReadDetail::default()
                })
            }),
        }
    }

    // The caller owns only observations completed before its failing child.
    // Combining prior first preserves read order without counting a read twice.
    fn with_prior_evidence(mut self, prior: Evidence) -> Self {
        self.evidence = Some(Box::new(match self.evidence {
            Some(current) => combine_evidence(prior, *current),
            None => prior,
        }));
        self
    }
}

/// Makes a tool's future in a frame of its own and boxes it. An unoptimised
/// build gives each arm of `tool_payload`'s match a stack slot of its own for
/// the future it awaits, so that one frame held every tool's future at once:
/// several hundred kilobytes, under every post's deeper frames, which ran a
/// post past a test thread's stack (#2142). A box built in the arm itself
/// keeps the slot; one built here does not.
fn in_own_frame<'a, F>(
    make: impl FnOnce() -> F,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = F::Output> + Send + 'a>>
where
    F: std::future::Future + Send + 'a,
{
    Box::pin(make())
}

impl Server {
    fn new(settings: Settings) -> Self {
        let post_approvals = Arc::new(agent_import::PostApprovals::new(&settings.data_dir));
        Self {
            settings,
            runtime: TallyRuntime::ungated(),
            evidence: Arc::new(Mutex::new(EvidenceStore::default())),
            listings: Arc::new(Mutex::new(ListingSnapshots::default())),
            voucher_pages: Arc::new(Mutex::new(VoucherPages::default())),
            held_censuses: Arc::new(Mutex::new(HeldCensuses::default())),
            post_approvals,
            terms: terms::TermsGate::NotRequired,
            build_notice_sent: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// The server that answers an MCP client: every tool refuses until the user has accepted the
    /// Terms of Use (`BRIDGE_TERMS_ACCEPTED`). `run_stdio` is its only production caller.
    fn for_mcp(settings: Settings) -> Self {
        let accepted = env::var(terms::TERMS_ENV).ok();
        Self::for_mcp_with(settings, accepted.as_deref())
    }

    fn for_mcp_with(settings: Settings, accepted: Option<&str>) -> Self {
        let terms = terms::TermsGate::for_mcp(accepted, &settings.data_dir);
        let mut server = Self::new(settings);
        server.terms = terms;
        server
    }

    fn tally_config(&self) -> TallyConfig {
        self.settings.endpoint.clone()
    }

    async fn post_read(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
    ) -> Result<(String, Evidence), ToolFailure> {
        self.post_read_observing_boundary(identity, request)
            .await
            .map(|(body, evidence, _)| (body, evidence))
    }

    /// As [`Self::post_read`], also returning the date-boundary profile the
    /// read's own identity bracket observed. It costs no request.
    async fn post_read_observing_boundary(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
    ) -> Result<(String, Evidence, DateBoundaryProfile), ToolFailure> {
        let admitted =
            crate::tally::agent_read_request::AgentReadRequest::parse(request.into_xml())
                .map_err(|error| error.to_string())?;
        self.post_admitted_read(identity, admitted).await
    }

    /// One admitted read, paired and inside the company's identity brackets.
    /// An invoice plan carries its requests already admitted (#1337), so the
    /// build sends the very request the queue will send again.
    async fn post_admitted_read(
        &self,
        identity: &VerifiedCompanyIdentity,
        admitted: crate::tally::agent_read_request::AgentReadRequest,
    ) -> Result<(String, Evidence, DateBoundaryProfile), ToolFailure> {
        self.post_admitted_read_observing_tally(identity, admitted)
            .await
            .map(|(body, evidence, boundary, _)| (body, evidence, boundary))
    }

    /// As [`Self::post_read_observing_boundary`], also returning the Tally the
    /// read's identity brackets saw (its release and licence tier).
    async fn post_read_observing_tally(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
    ) -> Result<
        (
            String,
            Evidence,
            DateBoundaryProfile,
            crate::tally::ObservedTally,
        ),
        ToolFailure,
    > {
        let admitted =
            crate::tally::agent_read_request::AgentReadRequest::parse(request.into_xml())
                .map_err(|error| error.to_string())?;
        self.post_admitted_read_observing_tally(identity, admitted)
            .await
    }

    async fn post_admitted_read_observing_tally(
        &self,
        identity: &VerifiedCompanyIdentity,
        admitted: crate::tally::agent_read_request::AgentReadRequest,
    ) -> Result<
        (
            String,
            Evidence,
            DateBoundaryProfile,
            crate::tally::ObservedTally,
        ),
        ToolFailure,
    > {
        let request_sha256 = sha256_hex(&bridge_tally_protocol::encode_tally_xml_request_utf16le(
            &admitted.clone().into_xml(),
        ));
        let response = self
            .runtime
            .fetch_agent_read(self.tally_config(), identity, admitted)
            .await
            .map_err(|error| ToolFailure::from_runtime(GENERIC_RUNTIME_READ_FAILURE, error))?;
        let evidence = Evidence {
            request_sha256,
            response_sha256: response.encoded_sha256,
            // Both accepted source bodies from the stable paired read; auxiliary
            // health and identity guards are outside this source commitment.
            bytes: response.encoded_bytes.saturating_mul(2),
            state: "complete",
            read_at: None,
            duration_ms: None,
            reason_code: None,
        };
        Ok((
            response.body,
            evidence,
            response.boundary_profile,
            response.observed_tally,
        ))
    }

    #[cfg(test)]
    async fn call_tool(&self, name: &str, args: Value) -> Value {
        let response = self.call_tool_response(name, args).await;
        // In-process tests consume the inner result; production records evidence
        // only after final JSON-RPC framing and receipt-stage substitutions.
        if let Some(evidence) = response.egress.evidence {
            self.record_evidence(evidence);
        }
        response.value
    }

    async fn call_tool_response(&self, name: &str, args: Value) -> ToolResponse {
        let started = Utc::now();
        let (result, request_trail) =
            crate::request_trail::with_request_trail(Box::pin(self.tool_payload(name, &args)))
                .await;
        let mut response = self.finish_tool_response(name, &args, started, result);
        response.egress.request_trail = request_trail;
        response
    }

    fn finish_tool_response(
        &self,
        name: &str,
        args: &Value,
        started: chrono::DateTime<Utc>,
        result: Result<ToolOutcome, ToolFailure>,
    ) -> ToolResponse {
        let args_sha256 = sha256_json(args);
        let ToolOutcome {
            payload,
            mut evidence,
            company_guid,
            truncated,
        } = match result {
            Ok(outcome) => outcome,
            Err(ToolFailure {
                code,
                evidence,
                cause,
                counts,
                window_timings,
                read_size,
                unsupported_parent_ledgers,
                unanswered,
                candidates,
                read_detail,
            }) => {
                // Nothing was read when the failure carries no evidence of a read.
                let repair = evidence
                    .is_none()
                    .then(|| ArgumentRepair::of(&code))
                    .flatten();
                let mut evidence = evidence.map(|value| *value).unwrap_or_else(|| Evidence {
                    request_sha256: sha256_hex(format!("{name}:{args_sha256}").as_bytes()),
                    response_sha256: sha256_hex(code.as_bytes()),
                    bytes: 0,
                    state: "partial",
                    read_at: None,
                    duration_ms: None,
                    reason_code: Some(code.clone()),
                });
                evidence.state = "partial";
                evidence.reason_code = Some(code.clone());
                let mut error =
                    json!({"code": code, "message": "ComplyEaze Bridge refused this operation."});
                // Retryable as it stands (#697): another Bridge window or AI
                // client held the Tally endpoint for the whole bounded wait.
                // A few bytes, so it is kept under any response budget.
                if let Some(after) = crate::endpoint_wire::wire_retry_after_s(&code) {
                    error["retry_after_s"] = json!(after);
                }
                // Additive: `code` and `message` keep their existing shape for
                // every refusal, and `remediation` appears only for the codes
                // that have a concrete next step to name.
                //
                // Never trade the code for the guidance. `max_bytes` is settable
                // down to 256, and `enforce_response_byte_cap` has no page shape
                // to trim inside an error object — it replaces the entire refusal
                // with `agent_response_too_large`. So at a deliberately small cap
                // these ~250 extra bytes could cost the caller the one thing it
                // most needs, leaving it worse off than before this field existed.
                // Guidance is a convenience; the refusal code is not.
                // A shared operation code can still have a cause with its own
                // next step (#637), so the cause is consulted when the code has
                // none.
                if let Some(remediation) = refusal_remediation(&code)
                    .or_else(|| repair.map(ArgumentRepair::remediation))
                    .or_else(|| remediation_for(&code, cause))
                    .or_else(|| {
                        unanswered.and_then(|unanswered| unanswered_remediation(unanswered.0))
                    })
                    .or((code == "trial_balance_read_failed")
                        .then_some(TRIAL_BALANCE_READ_FAILED_REMEDIATION))
                {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["remediation"] = json!(remediation);
                    }
                }
                // Same budget rule: what a refused argument should have been.
                if let Some(repair) = repair {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["expected"] = repair.expected();
                    }
                }
                // A typed validation cause wins; otherwise a request that no
                // response answered names why, unless the code already says it.
                let cause = shown_cause(&code, cause, unanswered);
                // Same budget rule as `remediation`: at a deliberately small cap
                // the refusal code must survive, so the cause is only added
                // where there is room for it.
                if let Some(cause) = cause {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["cause"] = json!(cause);
                    }
                }
                if let Some(ledgers) = unsupported_parent_ledgers {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["unsupported_parent_ledgers"] = json!(ledgers);
                    }
                }
                if let Some(size) = read_size {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["size"] = json!({
                            "master_alter_id": size.master_alter_id,
                            "estimated_bytes": size.estimated_bytes,
                            "limit_bytes": size.limit_bytes,
                            "limit_master_alter_id": size.limit_master_alter_id,
                        });
                        if let Some((counted, limit)) = size.counted_items {
                            error["size"]["counted_items"] = json!(counted);
                            error["size"]["limit_items"] = json!(limit);
                        }
                    }
                }
                // #629: the endpoint that was tried, so a wrong or reset port
                // is visible. Only in the refusal payload, never in evidence,
                // and under the same budget rule as the cause.
                if unanswered.is_some()
                    && self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET
                {
                    if let Ok(endpoint) = endpoint_origin(&self.settings.endpoint) {
                        error["endpoint"] = json!(endpoint);
                    }
                }
                // A voucher-type list grows with the window, so it is kept only
                // within a quarter of the response budget, like `window` below:
                // the refusal code must survive the byte cap. A ledger list
                // rides in the response twice and grows with the book, so it
                // has its own larger floor and a sixteenth of the budget; the
                // states that carry no list only need the guidance floor.
                if let Some(candidates) = candidates {
                    let max_bytes = self.settings.max_bytes;
                    match &candidates.miss {
                        Some(miss) => {
                            let floor = if miss.listing.has_list() {
                                LEDGER_CANDIDATES_MIN_RESPONSE_BUDGET
                            } else {
                                REMEDIATION_MIN_RESPONSE_BUDGET
                            };
                            if max_bytes >= floor {
                                use ledger_candidates::Listing;
                                match miss.listing {
                                    // Masked: the state only, no names and no
                                    // count. A count is a yes or no on every
                                    // prefix a caller tries.
                                    Listing::NamesMasked => {
                                        error["candidates_listing"] = json!(miss.listing.as_str());
                                    }
                                    // The search could not run: the state and
                                    // why, and no count (a 0 would read as
                                    // "no ledgers").
                                    Listing::Unavailable => {
                                        error["candidates_listing"] = json!(miss.listing.as_str());
                                        if let Some(reason) = miss.reason {
                                            error["candidates_reason"] = json!(reason);
                                        }
                                    }
                                    Listing::None
                                    | Listing::Withheld
                                    | Listing::Listed
                                    | Listing::Truncated => {
                                        let fields =
                                            candidate_fields(&candidates.items, max_bytes / 16);
                                        for (key, value) in fields {
                                            error[key] = value;
                                        }
                                        // A list cut to fit is `truncated`;
                                        // `candidates_truncated` says whether
                                        // anything was left out, which a
                                        // withheld family also is.
                                        let cut = error["candidates_truncated"] == json!(true);
                                        let word = miss.listing_word(cut);
                                        error["candidates_listing"] = json!(word);
                                        error["candidates_truncated"] =
                                            json!(word == "truncated" || word == "withheld");
                                        error["candidates_total"] = json!(miss.found);
                                        error["candidates_total_is_lower_bound"] =
                                            json!(miss.found_is_lower_bound);
                                        if let Some(reason) = miss.reason {
                                            error["candidates_reason"] = json!(reason);
                                        }
                                    }
                                }
                            }
                        }
                        None if max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET => {
                            if let Some(requested) = &candidates.requested {
                                error["requested"] = json!(requested);
                            }
                            for (key, value) in candidate_fields(&candidates.items, max_bytes / 4) {
                                error[key] = value;
                            }
                        }
                        None => {}
                    }
                }
                // The partial read's own reason, under the same budget rule:
                // a few codes, kept beside the refusal's code.
                let (
                    incomplete_read,
                    planned_reads,
                    bill_row,
                    unplaced_ledger,
                    window_scope,
                    inconsistent_row,
                    failed_request,
                    set_aside,
                    window_days,
                    company_differs,
                ) = read_detail
                    .map(|detail| {
                        (
                            detail.incomplete_read,
                            detail.planned_reads,
                            detail.bill_row,
                            detail.unplaced_ledger,
                            detail.window_scope,
                            detail.inconsistent_row,
                            detail.failed_request,
                            detail.set_aside,
                            detail.window_days,
                            detail.company_differs,
                        )
                    })
                    .unwrap_or_default();
                if let Some((asked, at_most)) = window_days {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["window_days"] = json!({"asked": asked, "at_most": at_most});
                    }
                }
                if !company_differs.is_empty()
                    && self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET
                {
                    error["company_differs"] = company_differs_value(&company_differs);
                }
                if let Some((ledger, rule)) = set_aside {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["ledger"] = party_name_value(ledger);
                        error["set_aside_reason"] = json!(rule);
                    }
                }
                if let Some(request) = failed_request {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["failed_request"] = json!(request);
                    }
                }
                if let Some(row) = inconsistent_row {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["ledger"] = party_name_value(row.ledger);
                        error["gap"] = json!(row.gap);
                    }
                }
                if let Some(ledger) = unplaced_ledger {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["ledger"] = party_name_value(ledger);
                    }
                }
                if let Some(bill_row) = bill_row {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["bill_row"] = json!({"report": bill_row.report, "row": bill_row.row});
                    }
                }
                if let Some(read) = incomplete_read {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["partial_reason"] = json!(read.partial_reason);
                        if !read.partial_reasons.is_empty() {
                            error["partial_reasons"] = json!(read.partial_reasons);
                        }
                    }
                }
                if let Some(reads) = planned_reads {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["reads"] = json!({
                            "needed_at_least": reads.needed_at_least,
                            "allowed": reads.allowed,
                        });
                        if let Some(stretch) = reads.certainly_refused {
                            error["reads"]["certainly_refused"] = json!({
                                "from": stretch.from.format("%Y%m%d").to_string(),
                                "to": stretch.to.format("%Y%m%d").to_string(),
                                "vouchers_counted": stretch.vouchers_counted,
                                "vouchers_allowed_at_most": stretch.vouchers_allowed_at_most,
                            });
                        }
                    }
                }
                if let Some(scope) = window_scope {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["window_scope"] = scope.json();
                    }
                }
                if let Some(counts) = counts {
                    if self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET {
                        error["counts"] =
                            json!({"returned": counts.returned, "counted": counts.counted});
                    }
                }
                // Same budget rule again, and the per-part list, which grows
                // with the window, is given up first: it is kept only while it
                // takes at most a quarter of the response budget. Only the
                // `vouchers` tool (#595) and the `outstandings` party detail
                // (#945), whose window can be refused after parts were read,
                // report it; the other tools that read a window keep their
                // refusal shape.
                if let Some(timings) = window_timings {
                    if matches!(name, "vouchers" | "outstandings")
                        && self.settings.max_bytes >= REMEDIATION_MIN_RESPONSE_BUDGET
                    {
                        error["window"] =
                            window_timings_within(&timings, self.settings.max_bytes / 4);
                        // Only `vouchers` says what the read cost; `outstandings`
                        // reports its timings as before (bridge#1239).
                        if name == "vouchers" {
                            let len = error.to_string().len();
                            read_cost::add_read_cost(
                                &mut error["window"],
                                len,
                                &timings,
                                read_cost::Ended::Stopped,
                                self.settings.max_bytes,
                            );
                        }
                    }
                }
                ToolOutcome {
                    payload: json!({ "error": error }),
                    evidence,
                    company_guid: args
                        .get("company_guid")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    truncated: false,
                }
            }
        };
        // A successfully persisted batch must remain recoverable even when its
        // normal result cannot fit the MCP or JSON-RPC framing budget.
        let recovery_batch_id = payload["result"]["batch_id"].as_str().map(str::to_string);
        let batch_error_code = recovery_batch_id.as_ref().and_then(|_| {
            payload["result"]["error"]["code"]
                .as_str()
                .map(str::to_string)
        });
        evidence.read_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));
        evidence.duration_ms = Some((Utc::now() - started).num_milliseconds().max(0) as u128);
        // A tool that states its outcome in words carries it as `headline`
        // beside `result`; it sorts ahead of `result` in the serialized form.
        let headline = payload.get("headline").cloned();
        let mut envelope = json!({
            "company": payload.get("company").cloned().unwrap_or_else(|| json!({"state":"not_company_scoped"})),
            "read_at": started.to_rfc3339_opts(SecondsFormat::Millis, true),
            "evidence": evidence,
            "truncated": truncated,
            "result": payload.get("result").cloned().unwrap_or(payload),
        });
        if let Some(headline) = headline {
            envelope["headline"] = headline;
        }
        let response_value = redact_tool_response(name, envelope, self.settings.redaction);
        let (response_value, _bytes_truncated, surviving_rows) =
            match enforce_response_byte_cap(response_value, self.settings.max_bytes) {
                Ok(value) => value,
                Err(code) => {
                    evidence.state = "partial";
                    evidence.reason_code = Some(code.as_str().to_string());
                    return ToolResponse {
                        recovery_batch_id,
                        value: response_too_large(
                            name,
                            batch_error_code.as_deref().unwrap_or(code.as_str()),
                        ),
                        egress: EgressContext {
                            evidence: Some(evidence),
                            tool: name.to_string(),
                            args_sha256,
                            company_guid,
                            request_trail: None,
                        },
                    };
                }
            };
        let mut mcp_response = json!({
            "content": [{"type":"text", "text": ""}],
            "structuredContent": response_value,
            "isError": response_value["result"].get("error").is_some(),
        });
        if let Err(code) = enforce_mcp_result_byte_cap(
            &mut mcp_response,
            self.settings.max_bytes,
            name,
            surviving_rows,
        ) {
            evidence.state = "partial";
            evidence.reason_code = Some(code.as_str().to_string());
            return ToolResponse {
                recovery_batch_id,
                value: response_too_large(
                    name,
                    batch_error_code.as_deref().unwrap_or(code.as_str()),
                ),
                egress: EgressContext {
                    evidence: Some(evidence),
                    tool: name.to_string(),
                    args_sha256,
                    company_guid,
                    request_trail: None,
                },
            };
        }
        ToolResponse {
            recovery_batch_id,
            value: mcp_response,
            egress: EgressContext {
                evidence: Some(evidence),
                tool: name.to_string(),
                args_sha256,
                company_guid,
                request_trail: None,
            },
        }
    }

    fn record_evidence(&self, evidence: Evidence) {
        let mut store = self.evidence.lock().expect("evidence mutex");
        store.records.push(evidence);
        if store.records.len() > MAX_EVIDENCE_RECORDS {
            store.records.remove(0);
            store.evicted = true;
        }
    }

    async fn tool_payload(&self, name: &str, args: &Value) -> Result<ToolOutcome, ToolFailure> {
        // First, before any argument or Tally request: every tool refuses until the Terms of Use
        // are accepted.
        if let Some(code) = self.terms.refusal() {
            return Err(code.to_string().into());
        }
        if matches!(
            name,
            "build_import_xml" | "parse_bank_statement" | "parse_bank_statement_csv"
        ) {
            self.import_enabled()?;
        }
        if matches!(name, "post_import" | "acknowledge_post_review")
            && !self.settings.posting.enabled()
        {
            return Err(AgentToolCode::ImportPostingDisabled.into());
        }
        if name == "post_import" && self.settings.posting == Posting::RetiredSettingPresent {
            return Err(AgentSettingCode::SettingRetired.into());
        }
        if matches!(
            name,
            "post_ledger_creates"
                | "post_stock_item"
                | "prepare_ledger_creates"
                | "prepare_stock_item"
        ) && !self.settings.master_writes_enabled
        {
            return Err(AgentToolCode::MasterWritesDisabled.into());
        }
        if name == "audit_test_run" && !self.settings.audit_enabled {
            return Err(AgentToolCode::AuditToolDisabled.into());
        }
        #[cfg(feature = "lab-writes")]
        if matches!(
            name,
            "lab_read_inventory"
                | "lab_read_purchase_identity"
                | "lab_voucher_key_probe"
                | "lab_import_masters"
                | "lab_import_vouchers"
        ) {
            lab::require_lab_writes_env()?;
        }
        validate_tool_arguments(name, args)?;
        match name {
            "acknowledge_post_review" => in_own_frame(|| self.acknowledge_post_review(args)).await,
            "audit_test_run" => in_own_frame(|| self.audit_test_run(args)).await,
            "balance_sheet" => in_own_frame(|| self.balance_sheet(args)).await,
            "build_import_xml" => {
                self.import_enabled()?;
                in_own_frame(|| self.build_import_xml(args)).await
            }
            "cash_flow" => in_own_frame(|| self.cash_flow(args)).await,
            "company_features" => in_own_frame(|| self.company_features(args)).await,
            "currencies" => in_own_frame(|| self.currencies(args)).await,
            "egress_log" => self.egress_log(args).map_err(Into::into),
            "gst_by_counter_ledger" => in_own_frame(|| self.gst_by_counter_ledger(args)).await,
            "gst_status" => in_own_frame(|| self.gst_status(args)).await,
            "gst_uncertain_vouchers" => in_own_frame(|| self.gst_uncertain_vouchers(args)).await,
            "ledger_masters" => in_own_frame(|| self.ledger_masters(args)).await,
            "ledger_movement" => in_own_frame(|| self.ledger_movement(args)).await,
            "list_companies" => {
                let (companies, evidence) = in_own_frame(|| self.companies()).await?;
                let flagged = companies
                    .iter()
                    .map(|company| company_json(company, &companies))
                    .collect::<Vec<_>>();
                Ok(ToolOutcome {
                    payload: json!({"result": {"companies": flagged}}),
                    evidence,
                    company_guid: None,
                    truncated: false,
                })
            }
            "local_data_report" => Ok(self.local_data_report()),
            "masters" => in_own_frame(|| self.masters(args)).await,
            "month_register" => in_own_frame(|| self.month_register(args)).await,
            "negative_ledgers" => in_own_frame(|| self.negative_ledgers(args)).await,
            "negative_stock" => in_own_frame(|| self.negative_stock(args)).await,
            "outstandings" => in_own_frame(|| self.outstandings(args)).await,
            "parse_bank_statement" => {
                self.import_enabled()?;
                in_own_frame(|| self.parse_bank_statement(args)).await
            }
            "parse_bank_statement_csv" => {
                in_own_frame(|| self.parse_bank_statement_csv(args)).await
            }
            "post_import" => in_own_frame(|| self.post_import(args)).await,
            "post_ledger_creates" => in_own_frame(|| self.post_ledger_creates(args)).await,
            "post_stock_item" => {
                let batch_id = required_string(args, "batch_id")?;
                in_own_frame(|| self.post_stock_item(batch_id)).await
            }
            "prepare_ledger_creates" => in_own_frame(|| self.prepare_ledger_creates(args)).await,
            "prepare_stock_item" => {
                let guid = required_string(args, "company_guid")?;
                let (name, sibling) = (
                    required_string(args, "name")?,
                    required_string(args, "sibling")?,
                );
                in_own_frame(|| self.prepare_stock_item(guid, name, sibling)).await
            }
            "profit_and_loss" => in_own_frame(|| self.profit_and_loss(args)).await,
            "purchase_register" => {
                in_own_frame(|| self.register(register::RegisterKind::Purchase, args)).await
            }
            "read_evidence" => self.read_evidence(args).map_err(Into::into),
            "sales_register" => {
                in_own_frame(|| self.register(register::RegisterKind::Sales, args)).await
            }
            "statement_tie_out" => in_own_frame(|| self.statement_tie_out(args)).await,
            "stock_by_batch" => in_own_frame(|| self.stock_by_batch(args)).await,
            "stock_by_godown" => in_own_frame(|| self.stock_by_godown(args)).await,
            "stock_summary" => in_own_frame(|| self.stock_summary(args)).await,
            "tally_status" => {
                let (result, evidence) = in_own_frame(|| self.status()).await?;
                Ok(ToolOutcome {
                    payload: json!({"result": result}),
                    evidence,
                    company_guid: None,
                    truncated: false,
                })
            }
            "trial_balance" => in_own_frame(|| self.trial_balance(args)).await,
            "validate_masters" => in_own_frame(|| self.validate_masters(args)).await,
            "verify_import" => in_own_frame(|| self.verify_import(args)).await,
            "voucher_presence" => in_own_frame(|| self.voucher_presence(args)).await,
            "voucher_read_cost" => in_own_frame(|| self.voucher_read_cost(args)).await,
            "voucher_schema" => Ok(self.voucher_schema()),
            "vouchers" => in_own_frame(|| self.vouchers(args)).await,
            #[cfg(feature = "lab-writes")]
            "lab_read_inventory" => in_own_frame(|| lab::lab_read_inventory(self, args)).await,
            #[cfg(feature = "lab-writes")]
            "lab_read_purchase_identity" => {
                in_own_frame(|| lab::lab_read_purchase_identity(self, args)).await
            }
            #[cfg(feature = "lab-writes")]
            "lab_voucher_key_probe" => {
                in_own_frame(|| lab::lab_voucher_key_probe(self, args)).await
            }
            #[cfg(feature = "lab-writes")]
            "lab_import_masters" => in_own_frame(|| lab::lab_import_masters(self, args)).await,
            #[cfg(feature = "lab-writes")]
            "lab_import_vouchers" => in_own_frame(|| lab::lab_import_vouchers(self, args)).await,
            _ => Err(AgentToolCode::ToolNotFound.into()),
        }
    }

    fn import_enabled(&self) -> Result<(), AgentToolCode> {
        self.settings
            .import_enabled
            .then_some(())
            .ok_or(AgentToolCode::ImportUnverifiedOnLiveTally)
    }

    fn read_evidence(&self, args: &Value) -> Result<ToolOutcome, AgentToolCode> {
        let take = arg_positive_usize(args, "limit", 20)?
            .min(self.settings.max_rows)
            .min(MAX_EVIDENCE_RECORDS);
        let store = self
            .evidence
            .lock()
            .map_err(|_| AgentToolCode::EvidenceStoreUnavailable)?;
        let truncated = store.evicted || store.records.len() > take;
        let values = store
            .records
            .iter()
            .rev()
            .take(take)
            .cloned()
            .collect::<Vec<_>>();
        let evidence = Evidence {
            request_sha256: sha256_hex(b"read_evidence"),
            response_sha256: sha256_json(&values),
            bytes: 0,
            state: "complete",
            read_at: None,
            duration_ms: None,
            reason_code: None,
        };
        Ok(ToolOutcome {
            payload: json!({"result": {"records": values}}),
            evidence,
            company_guid: None,
            truncated,
        })
    }

    /// What Bridge stores locally, by class: counts, sizes, ages and whether the
    /// import journal is settled. Reads Bridge's own data folder and the per-user
    /// lease-lock folder, and names no path: the result enters the AI conversation. The call is logged in the
    /// egress log like any tool call.
    fn local_data_report(&self) -> ToolOutcome {
        let (payload, incomplete) = agent_import::local_data::tool_payload(&self.settings.data_dir);
        let evidence = Evidence {
            request_sha256: sha256_hex(b"local_data_report"),
            response_sha256: sha256_json(&payload),
            bytes: 0,
            // A report that could not read part of what it reports on says so
            // in its evidence too, not only in its body.
            state: if incomplete.is_some() {
                "partial"
            } else {
                "complete"
            },
            read_at: None,
            duration_ms: None,
            reason_code: incomplete.map(str::to_string),
        };
        ToolOutcome {
            payload: json!({"result": payload}),
            evidence,
            company_guid: None,
            truncated: false,
        }
    }

    fn egress_log(&self, args: &Value) -> Result<ToolOutcome, failure_code::FailureCode> {
        let take = arg_positive_usize(args, "limit", 20)?
            .min(self.settings.max_rows)
            .min(MAX_EVIDENCE_RECORDS);
        let path = self.settings.data_dir.join("agent-egress.jsonl");
        let tail = read_egress_tail(&path, take)?;
        let evidence = Evidence {
            request_sha256: sha256_hex(b"egress_log"),
            // The records, and any torn records and unrepaired tail returned beside them.
            response_sha256: if tail.torn.is_empty() && tail.unrepaired_tail_bytes.is_none() {
                sha256_json(&tail.records)
            } else {
                sha256_json(&json!({
                    "records": tail.records,
                    "torn_records": tail.torn.iter().map(|torn| (torn.offset, torn.bytes, &torn.sha256)).collect::<Vec<_>>(),
                    "unrepaired_tail_bytes": tail.unrepaired_tail_bytes,
                }))
            },
            bytes: 0,
            state: "complete",
            read_at: None,
            duration_ms: None,
            reason_code: None,
        };
        Ok(ToolOutcome {
            payload: {
                let mut result = json!({"records": tail.records, "order": "newest_first"});
                if !tail.torn.is_empty() {
                    result["torn_records"] = json!(tail
                        .torn
                        .iter()
                        .map(|torn| json!({
                            "offset": torn.offset,
                            "bytes": torn.bytes,
                            "sha256": torn.sha256,
                        }))
                        .collect::<Vec<_>>());
                }
                if let Some(bytes) = tail.unrepaired_tail_bytes {
                    result["unrepaired_tail_bytes"] = json!(bytes);
                }
                json!({ "result": result })
            },
            evidence,
            company_guid: None,
            truncated: tail.truncated,
        })
    }
}

/// Desktop-only projection of the same selected-ledger voucher operation used
/// by MCP. The caller has already performed the normal desktop company-tuple
/// verification; this function owns no extra Tally request beyond the shared
/// operation itself.
pub(crate) struct DesktopSelectedVoucherRequest {
    pub(crate) ledger: String,
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) offset: usize,
    pub(crate) limit: usize,
}

pub(crate) async fn desktop_selected_vouchers(
    runtime: &TallyRuntime,
    config: TallyConfig,
    identity: VerifiedCompanyIdentity,
    request: DesktopSelectedVoucherRequest,
) -> Result<Value, String> {
    let DesktopSelectedVoucherRequest {
        ledger,
        from,
        to,
        offset,
        limit,
    } = request;
    let server = Server::with_runtime(
        Settings {
            endpoint: config,
            data_dir: default_data_dir(),
            max_rows: 500,
            max_bytes: 200_000,
            // A local desktop view follows the existing desktop policy. MCP
            // continues to apply its independently configured response policy.
            redaction: Redaction::None,
            import_enabled: false,
            posting: Posting::Off,
            master_writes_enabled: false,
            audit_enabled: false,
        },
        runtime.clone(),
    );
    let normalized_from = normalized_date(&from).map_err(|code| code.as_str().to_string())?;
    let normalized_to = normalized_date(&to).map_err(|code| code.as_str().to_string())?;
    let company_guid = identity.company_guid().to_string();
    let company = TallyCompany {
        name: identity.display_name().to_string(),
        guid: Some(company_guid.clone()),
        company_number: Some(identity.company_number().to_string()),
        books_from: Some(identity.books_from_yyyymmdd().to_string()),
    };
    let outcome = vouchers::selected_voucher_operation_for_verified(
        &server,
        &json!({
            "company_guid": company_guid,
            "from": normalized_from.as_str(),
            "to": normalized_to.as_str(),
            "ledger": ledger,
            "offset": offset,
            "limit": limit,
        }),
        vouchers::VoucherOperationScope::desktop(
            company_guid,
            normalized_from,
            normalized_to,
            company,
            identity,
        ),
    )
    .await
    .map_err(|failure| failure.code)?;
    let response = json!({
        "company": outcome.payload["company"].clone(),
        "read_at": Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        "evidence": outcome.evidence,
        "truncated": outcome.truncated,
        "result": outcome.payload["result"].clone(),
    });
    enforce_response_byte_cap(response, server.settings.max_bytes)
        .map_err(|code| code.as_str().to_string())
        .map(|(mut bounded, byte_truncated, _)| {
            if byte_truncated {
                bounded["truncated"] = Value::Bool(true);
            }
            bounded
        })
}

fn ledger_master_fields(fields: &str) -> Result<bool, ArgumentRefusal> {
    match fields {
        "basic" => Ok(false),
        "compliance" => Ok(true),
        _ => Err(ArgumentRefusal::Invalid("fields")),
    }
}

fn response_too_large(name: &str, code: &str) -> Value {
    let message = if code == "agent_response_too_large" {
        "ComplyEaze Bridge response exceeds the configured byte cap."
    } else {
        "ComplyEaze Bridge withheld this response; recover the retained batch before continuing."
    };
    json!({
        "content": [{"type":"text", "text": format!("{name}: read withheld\\n{code}")}],
        "structuredContent": {"error": {"code": code, "message": message}},
        "isError": true,
    })
}

fn page_is_truncated(total: usize, offset: usize, page_len: usize) -> bool {
    offset.saturating_add(page_len) < total
}

fn ensure_movement_window_within_books(
    from: &bridge_tally_core::TallyDate,
    books_from: &bridge_tally_core::TallyDate,
) -> Result<(), AgentToolCode> {
    (from >= books_from)
        .then_some(())
        .ok_or(AgentToolCode::WindowPrecedesBooksFrom)
}

/// Letters and digits only, lower-cased. It never resolves a name (#1076): it
/// offers the ledger a looser spelling may mean as a `lookup_key_equal`
/// candidate, and it is how a retyped masked name is recognised.
fn ledger_lookup_key(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// What may resolve without asking: ASCII case and ASCII spaces (trimmed and
/// collapsed). It is the part of the measured fold (reference 9.4d) that never
/// changes which ledger is meant. A non-ASCII letter's case is not folded
/// (9.4f), and neither is any symbol, accent or separator (#1076, decision A).
fn ledger_spelling_key(value: &str) -> String {
    value
        .split(' ')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Any case and any whitespace. It never resolves; it finds the ledgers a
/// name is nearly identical to, such as a twin that differs only by a
/// trailing CR LF (9.4e), which no one can type.
fn ledger_twin_key(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// A requested ledger name, resolved. `resolve_ledger_name` is its only
/// producer, by convention: the type does not enforce it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LedgerMatch {
    /// Spelled exactly as in the book. `similar` holds the other ledgers that
    /// differ from it only in case or whitespace: they are named in the
    /// answer, never a reason to refuse, because the exact spelling is how a
    /// twin is reached at all (an import binds the exact name, 9.4e).
    Exact { name: String, similar: Vec<String> },
    /// One ledger differs from the request only in ASCII case and ASCII
    /// spaces, and no other ledger is that close to it.
    CaseOrSpacing { name: String },
}

impl LedgerMatch {
    fn name(&self) -> &str {
        match self {
            Self::Exact { name, .. } | Self::CaseOrSpacing { name } => name,
        }
    }

    /// The `ledger_match` object a result carries, so the answer says which
    /// ledger was read and how the request reached it. Under `mask_parties`
    /// it names no similar ledger and gives no count of them, as a masked
    /// refusal gives none.
    fn to_json(&self, redaction: Redaction) -> Value {
        let (matched, similar) = match self {
            Self::Exact { similar, .. } => ("exact", similar.as_slice()),
            Self::CaseOrSpacing { .. } => ("case_or_spacing", &[][..]),
        };
        if redaction == Redaction::MaskParties {
            return redact_value(
                json!({
                    "ledger": party_name_value(self.name().to_string()),
                    "matched": matched,
                }),
                redaction,
            );
        }
        redact_value(
            json!({
                "ledger": party_name_value(self.name().to_string()),
                "matched": matched,
                // Bounded like a candidate list; the total says how many.
                "similar_ledgers": similar
                    .iter()
                    .take(bridge_tally_core::master_binding::MAX_CANDIDATES_PER_ENTITY)
                    .map(|name| party_name_value(name.clone()))
                    .collect::<Vec<_>>(),
                "similar_ledgers_total": similar.len(),
            }),
            redaction,
        )
    }
}

/// Why a requested ledger name did not resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LedgerRefusal {
    NotFound,
    /// More than one ledger is that close, sorted: the set the user chooses from.
    Ambiguous(Vec<String>),
    /// The exact spelling typed is the row spelling or the stored name of more
    /// than one ledger, sorted (#1085).
    SharedSpelling(Vec<String>),
}

impl LedgerRefusal {
    fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "ledger_not_found",
            Self::Ambiguous(_) | Self::SharedSpelling(_) => "ledger_ambiguous",
        }
    }
}

/// Resolves a requested ledger name: an exact spelling, or else the one ledger
/// equal to it in ASCII case and spaces when no other ledger is a twin of
/// it. Anything looser asks the user (#1076): a sole loose match is a
/// candidate, never the answer (reference 9.4b).
fn resolve_ledger_name<'a>(
    ledger_names: impl Iterator<Item = &'a str>,
    requested: &str,
) -> Result<LedgerMatch, LedgerRefusal> {
    let mut names = ledger_names.collect::<Vec<_>>();
    // A name listed twice is one ledger to the user, not a clash.
    names.sort_unstable();
    names.dedup();
    let twins_of = |name: &str| {
        let key = ledger_twin_key(name);
        let mut twins = names
            .iter()
            .filter(|candidate| ledger_twin_key(candidate) == key)
            .map(|candidate| (*candidate).to_string())
            .collect::<Vec<_>>();
        twins.sort_unstable();
        twins.dedup();
        twins
    };
    if names.contains(&requested) {
        let similar = twins_of(requested)
            .into_iter()
            .filter(|name| name != requested)
            .collect();
        return Ok(LedgerMatch::Exact {
            name: requested.to_string(),
            similar,
        });
    }
    let key = ledger_spelling_key(requested);
    let spelled = names
        .iter()
        .filter(|name| ledger_spelling_key(name) == key)
        .collect::<Vec<_>>();
    // Names equal in ASCII case and spaces are equal in any case and
    // whitespace, so the twins of the first are every ledger that close.
    match spelled.as_slice() {
        [] => Err(LedgerRefusal::NotFound),
        [only] => match twins_of(only).as_slice() {
            [_] => Ok(LedgerMatch::CaseOrSpacing {
                name: (**only).to_string(),
            }),
            twins => Err(LedgerRefusal::Ambiguous(twins.to_vec())),
        },
        [first, ..] => Err(LedgerRefusal::Ambiguous(twins_of(first))),
    }
}

fn filter_voucher_rows_for_ledger(rows: Vec<Value>, ledger: &str) -> Vec<Value> {
    rows.into_iter()
        .filter(|row| {
            row.get("amounts")
                .and_then(Value::as_array)
                .is_some_and(|entries| {
                    entries.iter().any(|entry| {
                        entry
                            .get("ledger")
                            .and_then(Value::as_str)
                            .is_some_and(|name| name == ledger)
                    })
                })
        })
        .collect()
}

fn validate_then_filter_voucher_rows(
    rows: Vec<Value>,
    from: &str,
    to: &str,
    selected_ledger: Option<&str>,
) -> Result<Vec<Value>, failure_code::ReadCode> {
    if !window_honoured(&rows, from, to) {
        return Err(failure_code::ReadCode::WindowNotHonoured);
    }
    match selected_ledger {
        Some(ledger) => Ok(filter_voucher_rows_for_ledger(rows, ledger)),
        None => Ok(rows),
    }
}

fn window_honoured(rows: &[Value], from: &str, to: &str) -> bool {
    rows.iter().all(|row| {
        row.get("date")
            .and_then(Value::as_str)
            .is_some_and(|date| date >= from && date <= to)
    })
}

/// What the widened read found, as the two facts the corroboration needs: any
/// voucher on a day inside the window, and any voucher at all in the widened
/// window. The rows of a data read and the days of a census both give them.
fn corroborate_empty_by_days(
    any_in_window: bool,
    any_in_widened: bool,
    company_high_water: Option<u64>,
) -> Result<(bool, Option<&'static str>), AgentToolCode> {
    if any_in_window {
        return Err(AgentToolCode::WindowContradicted);
    }
    if any_in_widened {
        // Boundary-day rows only prove that this wider read returned *some*
        // data. They provide no independent cardinality for the nonempty
        // response, so they cannot promote the original empty window. The
        // reason names the wider read as the nonempty one: the window's own
        // read found nothing.
        return Ok((true, Some("empty_window_wider_read_nonempty")));
    }
    match company_high_water {
        Some(0) => Ok((false, Some("company_has_no_vouchers"))),
        Some(_) => Ok((true, Some("empty_uncorroborated"))),
        None => Err(AgentToolCode::VoucherCheckpointInvalid),
    }
}

fn row_in_window(row: &Value, from: &str, to: &str) -> bool {
    row.get("date")
        .and_then(Value::as_str)
        .is_some_and(|date| date >= from && date <= to)
}

fn widened_window(
    from: &bridge_tally_core::TallyDate,
    to: &bridge_tally_core::TallyDate,
) -> Result<(bridge_tally_core::TallyDate, bridge_tally_core::TallyDate), String> {
    // A window at either end of the calendar has no day beyond it to read. It
    // is refused by `TallyDate`'s own code (`tally_date_overflow`,
    // `tally_date_underflow`) rather than sent on as a date that is not eight
    // digits (#861).
    let step = |stepped: Result<bridge_tally_core::TallyDate, bridge_tally_core::TallyError>| {
        match stepped {
            Ok(date) => Ok(date),
            Err(bridge_tally_core::TallyError::InvalidData { code }) => Err(code),
            Err(_) => Err(failure_code::ReadCode::InvalidDate.as_str().to_string()),
        }
    };
    Ok((step(from.previous_day())?, step(to.next_day())?))
}

/// Tally is local to the Bridge host; accounting-day defaults therefore use
/// that host's calendar rather than UTC's potentially different calendar day.
pub(super) fn tally_host_today() -> String {
    format_tally_date(Local::now())
}

fn format_tally_date<Tz: TimeZone>(now: DateTime<Tz>) -> String
where
    Tz::Offset: std::fmt::Display,
{
    now.format("%Y%m%d").to_string()
}

fn combine_evidence(left: Evidence, right: Evidence) -> Evidence {
    Evidence {
        request_sha256: sha256_hex(
            format!("{}:{}", left.request_sha256, right.request_sha256).as_bytes(),
        ),
        response_sha256: sha256_hex(
            format!("{}:{}", left.response_sha256, right.response_sha256).as_bytes(),
        ),
        bytes: left.bytes + right.bytes,
        state: if left.state == "complete" && right.state == "complete" {
            "complete"
        } else {
            "partial"
        },
        read_at: None,
        duration_ms: None,
        reason_code: left.reason_code.or(right.reason_code),
    }
}

fn evidence_from_runtime_read(read: RuntimeReadEvidence) -> Evidence {
    Evidence {
        request_sha256: read.request_sha256,
        response_sha256: read.response_sha256,
        bytes: read.bytes,
        state: "complete",
        read_at: None,
        duration_ms: None,
        reason_code: None,
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        use std::fmt::Write as _;
        let _ = write!(output, "{byte:02x}");
    }
    output
}

fn negotiate_protocol(requested: &str) -> Result<&'static str, FailureCode> {
    SUPPORTED_PROTOCOL_VERSIONS
        .into_iter()
        .find(|version| *version == requested)
        .or_else(|| SUPPORTED_PROTOCOL_VERSIONS.first().copied())
        .ok_or(AgentToolCode::UnsupportedProtocolVersion.into())
}

fn sha256_json<T: Serialize>(value: &T) -> String {
    sha256_hex(serde_json::to_vec(value).unwrap_or_default().as_slice())
}
fn optional_string(args: &Value, key: &'static str) -> Result<Option<String>, ArgumentRefusal> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(ArgumentRefusal::Invalid(key)),
    }
}
/// An optional argument that must be a real JSON boolean: a string or a number
/// is `argument_invalid:<key>`, never read as true or false.
fn optional_bool(args: &Value, key: &'static str) -> Result<Option<bool>, ArgumentRefusal> {
    match args.get(key) {
        None => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(ArgumentRefusal::Invalid(key)),
    }
}
fn required_string<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{key}_required"))
}
fn arg_usize(args: &Value, key: &str, default: usize) -> Result<usize, AgentToolCode> {
    match args.get(key) {
        None => Ok(default),
        Some(Value::Number(value)) => value
            .as_u64()
            .and_then(|value| usize::try_from(value).ok())
            .ok_or(AgentToolCode::PaginationInvalid),
        Some(_) => Err(AgentToolCode::PaginationInvalid),
    }
}
fn arg_positive_usize(args: &Value, key: &str, default: usize) -> Result<usize, AgentToolCode> {
    let value = arg_usize(args, key, default)?;
    (value > 0)
        .then_some(value)
        .ok_or(AgentToolCode::PaginationInvalid)
}
/// A tool's date argument, parsed once at the boundary: every `-` is dropped, and
/// the rest must be a valid `YYYYMMDD` date.
fn normalized_date(value: &str) -> Result<bridge_tally_core::TallyDate, failure_code::ReadCode> {
    bridge_tally_core::TallyDate::parse(value.replace('-', ""))
        .map_err(|_| failure_code::ReadCode::InvalidDate)
}

fn add_decimal(left: &str, right: &str) -> Result<String, failure_code::ReadCode> {
    sum_decimal(left, right)
}

/// The exact sum of two decimal texts, or the declared code of an amount that does not parse or a
/// sum out of range.
fn sum_decimal(left: &str, right: &str) -> Result<String, failure_code::ReadCode> {
    fn invalid<E>(_: E) -> failure_code::ReadCode {
        failure_code::ReadCode::VoucherAmountInvalid
    }
    let left = bridge_tally_core::ExactDecimal::parse(left.to_string()).map_err(invalid)?;
    let right = bridge_tally_core::ExactDecimal::parse(right.to_string()).map_err(invalid)?;
    left.checked_add(&right)
        .map(|value| value.as_str().to_string())
        .map_err(invalid)
}

/// A refusal's `candidates`: the longest prefix whose serialised size fits
/// `budget`, the full count, and whether any were left out.
fn candidate_fields(candidates: &[Value], budget: usize) -> [(&'static str, Value); 3] {
    let mut used = 0;
    let kept = candidates
        .iter()
        .take_while(|candidate| {
            used += candidate.to_string().len();
            used <= budget
        })
        .cloned()
        .collect::<Vec<_>>();
    [
        ("candidates_total", json!(candidates.len())),
        ("candidates_truncated", json!(kept.len() < candidates.len())),
        ("candidates", json!(kept)),
    ]
}

fn redact_tool_response(tool: &str, value: Value, redaction: Redaction) -> Value {
    // Only this local tool produces the server-defined input schema. Its
    // property names describe accepted input; they are not accounting data.
    let schema = (tool == "voucher_schema" && redaction == Redaction::DropNarration)
        .then(|| value.pointer("/result/schema").cloned())
        .flatten();
    let mut redacted = redact_value(value, redaction);
    if let Some(schema) = schema {
        redacted["result"]["schema"] = schema;
    }
    redacted
}

fn redact_value(mut value: Value, redaction: Redaction) -> Value {
    match &mut value {
        Value::Array(values) => {
            for value in values {
                *value = redact_value(std::mem::take(value), redaction);
            }
        }
        Value::Object(values) => {
            if values.len() == 1 {
                if let Some(Value::String(value)) = values.get(PARTY_NAME_MARKER) {
                    return Value::String(if redaction == Redaction::MaskParties {
                        mask(value)
                    } else {
                        value.clone()
                    });
                }
            }
            if redaction == Redaction::DropNarration {
                values.remove("narration");
            }
            // Tally's LINEERROR text is free text that can echo any name, and
            // no marker says which, so any redaction drops it and its omitted
            // count; counters.line_error_count stays.
            if redaction != Redaction::None {
                values.remove("tally_line_errors");
                values.remove("tally_line_errors_omitted");
            }
            for value in values.values_mut() {
                *value = redact_value(std::mem::take(value), redaction);
            }
        }
        _ => {}
    }
    value
}

fn mask(value: &str) -> String {
    let chars = value.chars().collect::<Vec<_>>();
    if chars.len() <= 4 {
        return "…".to_string();
    }
    format!(
        "{}{}…{}{}",
        chars[0],
        chars[1],
        chars[chars.len() - 2],
        chars[chars.len() - 1]
    )
}

/// `bridge_mcp --local-data-report [--show-paths]`: a read-only report of the
/// local data Bridge keeps. `None` when the first argument is not this mode; a
/// malformed use exits 2 with the usage, never starts the server.
pub fn run_local_data_report_from_args(mut args: impl Iterator<Item = String>) -> Option<i32> {
    if args.next().as_deref() != Some("--local-data-report") {
        return None;
    }
    let show_paths = match (args.next().as_deref(), args.next()) {
        (None, _) => false,
        (Some("--show-paths"), None) => true,
        _ => {
            eprintln!("usage: bridge_mcp --local-data-report [--show-paths]");
            return Some(2);
        }
    };
    Some(agent_import::local_data::run(show_paths))
}

pub async fn run_stdio() -> Result<(), String> {
    let server = Server::for_mcp(Settings::from_env()?);
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    serve_stdio(server, stdin, &mut stdout)
        .await
        .map_err(|code| code.as_str().to_string())
}

fn attach_build_egress_failure(response: &mut Value) -> bool {
    let batch_id = response["result"]["structuredContent"]["result"]["batch_id"].clone();
    if !batch_id.is_string() {
        return false;
    }
    response["result"]["structuredContent"]["result"] = json!({
        "batch_id": batch_id,
        "egress_recorded": false,
        "error": {"code": "egress_record_write_failed", "message": "The local batch was built, but its egress receipt was not recorded."}
    });
    response["result"]["structuredContent"]["evidence"]["state"] = json!("partial");
    response["result"]["structuredContent"]["evidence"]["reason_code"] =
        json!("egress_record_write_failed");
    set_mcp_content_json(&mut response["result"]);
    response["result"]["isError"] = Value::Bool(true);
    true
}

#[cfg(test)]
#[path = "agent_parse_record_tests.rs"]
mod parse_record_tests;
#[cfg(test)]
#[path = "agent_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "agent_financial_profile_tests.rs"]
mod financial_profile_tests;
