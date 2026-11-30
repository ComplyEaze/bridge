//! LAB-ONLY write surface (audit-sprint 2026-09-14, Phase 3.4/3.5).
//!
//! Compiled only behind `lab-writes` (via `agent_lab.rs`'s `mod import`
//! declaration); every tool here additionally refuses at runtime unless
//! `BRIDGE_LAB_WRITES=1` -- checked by the caller in `agent.rs`, the same
//! gate `lab_read_inventory` uses. Every batch calls [`admit_lab_target`]
//! immediately before it is sent, so the loaded-company / deny-list /
//! target-identity guard is re-verified on every single write, not once per
//! tool call, matching the plan's "admits target before every batch"
//! requirement.
//!
//! Input is the book model its producer documents, outside this repository.
//! This module never reads a snapshot itself.
//!
//! **What is reused, and what is not, and why:**
//! - [`bridge_tally_protocol::parse_import_outcome`] parses every
//!   `<RESPONSE>` (§9.1/§9.2) -- genuinely shared code, not duplicated.
//! - The master-name matching predicate ([`canonical_master_key`], defined in
//!   `bridge_tally_core::master_binding`) is the
//!   composed fold measured on **licensed TallyPrime 7.1** in §9.4d (space,
//!   `-` and `/` interchangeable, internal runs collapsed, surrounding
//!   whitespace ignored, Unicode-lowercase case folded, otherwise exact codepoints; NFC/
//!   NFD is deliberately NOT folded -- §9.4d's own "canonical equivalence is
//!   still refused" finding). §9.4d's measurement scope is *ledgers, one
//!   company*; applying the same fold to every other master kind here is a
//!   deliberate conservative choice for a pre-*write* collision check (a
//!   false positive only makes this tool over-refuse, which is the safe
//!   failure direction for the Create-overwrite trap, §9.4) -- it is not a
//!   claim that Tally folds group/unit/godown/stock-item names the same way.
//! - The XML **shapes** for Payment/Receipt/Contra (§9.13: `EFFECTIVEDATE`,
//!   `PARTYLEDGERNAME` on the counterparty side, Dr-first ordering) and for
//!   invoice-mode Sales (§9.12a: `LEDGERENTRIES.LIST` + `ISINVOICE=Yes` +
//!   `ALLINVENTORYENTRIES.LIST`) are reused byte-for-byte against the
//!   documented captures. What is **not** reused is `agent_import.rs`'s
//!   `render_voucher_xml` function itself: its `ImportEntry` carries no
//!   `BILLALLOCATIONS.LIST`, and every voucher type this book model writes --
//!   Payment/Receipt/Contra included, per the rehearsal book -- can carry
//!   bill allocations against a bill-wise party. Reusing that function
//!   unmodified would silently drop them, which is exactly the class of
//!   defect §9.2/§12a.4 exist to catch. So this module renders its own
//!   entries from the proven wire shape rather than the Rust function.
//! - Group/Unit/Godown/StockGroup/StockItem **master** XML and
//!   Purchase/Credit-Note/Debit-Note **invoice** XML have no live capture
//!   anywhere in this repository's protocol reference. They are built from
//!   Tally's well-documented standard master schema and from §9.12a's
//!   invoice shape generalised across voucher types (a hypothesis §9.12
//!   explicitly says is untested for anything but Sales). **Both are
//!   UNVERIFIED for the gateway import path and need the one-voucher /
//!   one-master live probe §9.4/§9.12 themselves prescribe before a real
//!   batch** -- see this worker's final report. What a root parent is
//!   written as is the one measured exception (bridge#974): see
//!   [`render_parented_xml`] and [`render_stock_item_xml`].

use super::failure_code::{CompanyReadCode, LabImportCode, LabMastersCode, ReadCode};
use super::*;
use bridge_tally_core::master_binding::canonical_master_key;
use bridge_tally_core::master_name_index::{
    IndexedMaster, MasterKind as IndexKind, MasterNameIndex, MasterNameIndexError,
};
use bridge_tally_core::ExactDecimal;
use bridge_tally_protocol::import_envelope::{render_import_envelope, ImportReport};
use bridge_tally_protocol::is_tally_reserved_root;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

const MAX_MASTER_BATCH: usize = 200;
const MAX_VOUCHER_BATCH: usize = 100;

/// The `company_guid` the caller supplied must be the admitted lab target's
/// own GUID -- `admit_lab_target` already proved *a* target is loaded and
/// unique; this closes the separate hole of a caller passing a different
/// (e.g. stale) GUID than the one that was just admitted.
fn identity_matches_requested_guid(identity: &VerifiedCompanyIdentity, guid: &str) -> bool {
    identity.company_guid().eq_ignore_ascii_case(guid)
}

fn amounts_equal(a: &str, b: &str) -> bool {
    match (ExactDecimal::parse(a), ExactDecimal::parse(b)) {
        // `numeric_eq`, not `==`: ExactDecimal's derived equality is on its
        // stored lexeme, so "0" and "0.00" would otherwise compare unequal.
        (Ok(a), Ok(b)) => a.numeric_eq(&b),
        _ => a.trim() == b.trim(),
    }
}

/// Whether `value` is numerically zero (or blank/unparseable, which a master
/// renderer treats the same as zero -- nothing to report). Used to gate
/// `OPENINGBALANCE`/`OPENINGVALUE`: the proven-good capture, a masters
/// import file, only ever emits an opening amount element
/// when it is non-zero -- a zero-balance ledger's `<LEDGER>` carries no
/// `OPENINGBALANCE` at all.
fn is_zero_amount(value: &str) -> bool {
    match ExactDecimal::parse(value) {
        Ok(amount) => amount.numeric_eq(&ExactDecimal::parse("0").expect("literal parses")),
        Err(_) => value.trim().is_empty(),
    }
}

/// Whether a ledger's recorded `tax_type` is a real GST/duty classification
/// worth sending, as opposed to an empty value or Tally's own inert default
/// `"Others"` -- the shape that reached the gateway request in the 2026-09-14
/// rehearsal sent `<TAXTYPE>Others</TAXTYPE>` on every ledger, including bank
/// and expense ledgers that are not duty heads at all.
fn is_real_gst_duty_type(tax_type: &str) -> bool {
    let trimmed = tax_type.trim();
    !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("others")
}

/// Whether `parent` resolves (via the §9.4d fold) to the `Duties & Taxes`
/// group -- `TAXTYPE` is only ever meaningful on a ledger actually parented
/// there.
fn is_duties_and_taxes_parent(parent: &str) -> bool {
    canonical_master_key(parent) == canonical_master_key("Duties & Taxes")
}

// ---------------------------------------------------------------------------
// Book model (input) -- its producer, outside this repository, documents the full schema.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Default)]
struct BookMasters {
    #[serde(default)]
    units: Vec<BookUnit>,
    #[serde(default)]
    godowns: Vec<BookNamedParent>,
    #[serde(default)]
    stock_groups: Vec<BookNamedParent>,
    #[serde(default)]
    groups: Vec<BookNamedParent>,
    #[serde(default)]
    ledgers: Vec<BookLedger>,
    #[serde(default)]
    stock_items: Vec<BookStockItem>,
}

#[derive(Debug, Clone, Deserialize)]
struct BookUnit {
    name: String,
    #[serde(default)]
    is_simple_unit: Option<String>,
    #[serde(default)]
    decimal_places: Option<String>,
}

/// A book master's parent, parsed once where the book is read (P3).
///
/// `Root` is an absent parent or any spelling of Tally's reserved top-level
/// root that [`book_names_reserved_root`] accepts, bare `Primary` included.
/// What is written for it depends on the kind ([`render_parented_xml`],
/// [`render_stock_item_xml`]): TallyPrime 7.1 refused the bare word as a
/// stock group or godown name that does not exist (bridge#974). `Named` is
/// never a root spelling and is never blank.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum BookParent {
    #[default]
    Root,
    Named(String),
}

impl<'de> Deserialize<'de> for BookParent {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Option::<String>::deserialize(deserializer)? {
            None => Ok(Self::Root),
            Some(parent) if book_names_reserved_root(&parent) => Ok(Self::Root),
            Some(parent) if parent.trim().is_empty() => Err(serde::de::Error::custom(
                "a book parent is a name or absent, not blank",
            )),
            Some(parent) => Ok(Self::Named(parent)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct BookNamedParent {
    name: String,
    #[serde(default)]
    parent: BookParent,
}

#[derive(Debug, Clone, Deserialize)]
struct BookLedger {
    name: String,
    #[serde(default)]
    parent: Option<String>,
    #[serde(default)]
    opening_balance: Option<String>,
    #[serde(default)]
    is_billwise_on: Option<bool>,
    #[serde(default)]
    party_gstin: Option<String>,
    #[serde(default)]
    tax_type: Option<String>,
    #[serde(default)]
    gst_duty_head: Option<String>,
    /// Read only so that a ledger carrying opening bills is refused
    /// ([`refuse_unsendable_masters`]): Tally kept none of the bills this tool
    /// once sent inside the ledger master (bridge#1500), and no shape for them
    /// has been captured. Held as `IgnoredAny`, so no bill value can reach a
    /// renderer.
    #[serde(default)]
    opening_bill_allocations: Vec<serde::de::IgnoredAny>,
}

#[derive(Debug, Clone, Deserialize)]
struct BookBillAllocation {
    #[serde(default)]
    name: Option<String>,
    bill_type: String,
    amount: String,
}

#[derive(Debug, Clone, Deserialize)]
struct BookStockItem {
    name: String,
    #[serde(default)]
    parent: BookParent,
    #[serde(default)]
    base_unit: Option<String>,
    #[serde(default)]
    opening_qty: Option<String>,
    #[serde(default)]
    opening_rate: Option<String>,
    #[serde(default)]
    opening_value: Option<String>,
    #[serde(default)]
    gst_applicable: Option<String>,
    #[serde(default)]
    hsn_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct BookVoucher {
    source_guid: String,
    #[serde(rename = "type")]
    voucher_type: String,
    date: String,
    #[serde(default)]
    voucher_number: Option<String>,
    #[serde(default)]
    narration: Option<String>,
    #[serde(default)]
    party: Option<String>,
    #[serde(default)]
    is_invoice_mode: bool,
    ledger_lines: Vec<BookLedgerLine>,
    #[serde(default)]
    inventory_lines: Vec<BookInventoryLine>,
}

#[derive(Debug, Clone, Deserialize)]
struct BookLedgerLine {
    ledger: String,
    side: String,
    amount: String,
    #[serde(default)]
    bill_allocations: Vec<BookBillAllocation>,
}

#[derive(Debug, Clone, Deserialize)]
struct BookInventoryLine {
    #[serde(default)]
    stock_item: Option<String>,
    #[serde(default)]
    rate: Option<String>,
    #[serde(default)]
    qty: Option<String>,
    #[serde(default)]
    billed_qty: Option<String>,
    #[serde(default)]
    amount: Option<String>,
    #[serde(default)]
    godown: Option<String>,
    #[serde(default)]
    accounting_allocations: Vec<BookAccountingAllocation>,
    #[serde(default)]
    batch_allocations: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct BookAccountingAllocation {
    ledger: String,
    amount: String,
}

fn parse_book_value<T: for<'de> Deserialize<'de>>(
    args: &Value,
    inline_key: &str,
    section_key: &str,
) -> Result<T, ToolFailure> {
    if let Some(inline) = args.get(inline_key) {
        return serde_json::from_value(inline.clone())
            .map_err(|_| ToolFailure::from(format!("{inline_key}_invalid")));
    }
    let path = args
        .get("book_path")
        .and_then(Value::as_str)
        .ok_or_else(|| ToolFailure::from(format!("{inline_key}_or_book_path_required")))?;
    let text = fs::read_to_string(path)
        .map_err(|_| ToolFailure::from(LabImportCode::BookPathUnreadable.as_str().to_string()))?;
    let whole: Value = serde_json::from_str(&text)
        .map_err(|_| ToolFailure::from(LabImportCode::BookPathInvalidJson.as_str().to_string()))?;
    let section = whole.get(section_key).cloned().unwrap_or(whole);
    serde_json::from_value(section).map_err(|_| ToolFailure::from(format!("{inline_key}_invalid")))
}

// ---------------------------------------------------------------------------
// Master kinds, in the plan's required import order.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::agent) enum MasterKind {
    Unit,
    Godown,
    StockGroup,
    Group,
    Ledger,
    StockItem,
}

impl MasterKind {
    const IMPORT_ORDER: [Self; 6] = [
        Self::Unit,
        Self::Godown,
        Self::StockGroup,
        Self::Group,
        Self::Ledger,
        Self::StockItem,
    ];

    fn tally_type(self) -> &'static str {
        match self {
            Self::Unit => "Unit",
            Self::Godown => "Godown",
            Self::StockGroup => "StockGroup",
            Self::Group => "Group",
            Self::Ledger => "Ledger",
            Self::StockItem => "StockItem",
        }
    }

    fn readback_fetch_fields(self) -> &'static str {
        match self {
            Self::Unit => "NAME,ISSIMPLEUNIT,DECIMALPLACES,GUID,MASTERID,ALTERID",
            Self::Godown | Self::StockGroup | Self::Group => {
                "NAME,PARENT,RESERVEDNAME,GUID,MASTERID,ALTERID"
            }
            Self::Ledger => {
                "NAME,PARENT,OPENINGBALANCE,ISBILLWISEON,PARTYGSTIN,TAXTYPE,GSTDUTYHEAD,\
                GUID,MASTERID,ALTERID"
            }
            Self::StockItem => {
                "NAME,PARENT,BASEUNITS,OPENINGBALANCE,OPENINGRATE,OPENINGVALUE,\
                GSTAPPLICABLE,HSNCODE,GUID,MASTERID,ALTERID"
            }
        }
    }

    /// The book fields the post-Create read-back compares
    /// ([`readback_mismatches`]). A parent is always compared (an absent one
    /// is the root, bridge#974) and a ledger's `opening_balance` as `0.00`
    /// when the book omits it; every other field only when the book gives it.
    /// Nothing else is checked; in particular not a ledger's opening
    /// bills (bridge#1500).
    fn created_compared(self) -> &'static [&'static str] {
        match self {
            Self::Unit => &["decimal_places"],
            Self::Godown | Self::StockGroup | Self::Group => &["parent"],
            Self::Ledger => &["parent", "opening_balance", "party_gstin"],
            Self::StockItem => &["parent", "opening_qty"],
        }
    }

    /// The book fields compared before a master already in the target counts
    /// as `already_present_verified`, or after a reconcile Alter as
    /// `altered_verified` ([`already_present_verified_mismatches`]). A
    /// ledger's `is_billwise_on` is compared as `No` when the book omits it,
    /// and `tax_type` only when the renderer would send it.
    fn present_compared(self) -> &'static [&'static str] {
        match self {
            Self::Ledger => &[
                "parent",
                "opening_balance",
                "party_gstin",
                "is_billwise_on",
                "tax_type",
                "gst_duty_head",
            ],
            other => other.created_compared(),
        }
    }

    fn names(self, masters: &BookMasters) -> Vec<String> {
        match self {
            Self::Unit => masters.units.iter().map(|u| u.name.clone()).collect(),
            Self::Godown => masters.godowns.iter().map(|g| g.name.clone()).collect(),
            Self::StockGroup => masters
                .stock_groups
                .iter()
                .map(|g| g.name.clone())
                .collect(),
            Self::Group => masters.groups.iter().map(|g| g.name.clone()).collect(),
            Self::Ledger => masters.ledgers.iter().map(|l| l.name.clone()).collect(),
            Self::StockItem => masters.stock_items.iter().map(|s| s.name.clone()).collect(),
        }
    }

    fn count(self, masters: &BookMasters) -> usize {
        self.names(masters).len()
    }
}

/// The pre-check and read-back of a lab master write. It carries
/// [`lab_dated_master_read`]'s book-start period, because the read-back compares
/// `OPENINGBALANCE` against the book (bridge#568).
pub(in crate::agent) fn render_master_collection_request(
    company: &str,
    kind: MasterKind,
    period: &NativeLedgerExportPeriod,
) -> Result<String, String> {
    let company = ValidatedCompanyName::new(company.to_string())
        .map_err(|_| CompanyReadCode::NameInvalid.as_str().to_string())?;
    let object_type = kind.tally_type();
    let name = format!("Bridge Lab Write {object_type}s");
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            r#"<SVFROMDATE TYPE="Date">{}</SVFROMDATE><SVTODATE TYPE="Date">{}</SVTODATE>"#,
            period.from().as_str(),
            period.to().as_str(),
        ),
    );
    Ok(format!(
        r#"<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>{name}</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><COLLECTION NAME="{name}" ISMODIFY="No"><TYPE>{object_type}</TYPE><FETCH>{}</FETCH></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"#,
        kind.readback_fetch_fields()
    ))
}

fn find_readback_row<'a>(
    rows: &'a [BTreeMap<String, String>],
    name: &str,
) -> Option<&'a BTreeMap<String, String>> {
    let key = canonical_master_key(name);
    rows.iter()
        .find(|row| canonical_master_key(row.get("NAME").map(String::as_str).unwrap_or("")) == key)
}

/// What the pre-check found for one requested name among the rows read for
/// its kind.
#[derive(Debug)]
enum TargetRow<'a> {
    /// No row shares any of the name index's keys with the name.
    Absent,
    /// The first row whose name has the requested name's canonical key; every
    /// row that shares a key with the name has that canonical key too.
    Same(&'a BTreeMap<String, String>),
    /// A row whose name has another canonical key shares one of the index's
    /// keys with the requested name, so Tally may take the Create as an
    /// alteration of that row (§9.4; a removed space, §9.4d; a comma, lab row
    /// 2480-SK on #2480). Holds the row's name. The call is refused with
    /// [`LabMastersRefusal::NameSharesKey`].
    SharesKey(String),
    /// The requested name is blank, so it names no master to look for.
    Blank,
}

/// Indexes the rows read for one kind on the keys master's own name index
/// matches (`MasterNameIndex::collisions`). Each row's `NAME` is its one name,
/// as these reads fetch no alias, and its position in `rows` is its identity,
/// so the check does not depend on which fields a kind's rows carry. Fails
/// closed on a row with no `NAME` or a blank one.
fn index_target_rows(
    rows: &[BTreeMap<String, String>],
    kind: MasterKind,
) -> Result<MasterNameIndex, MasterNameIndexError> {
    let index_kind = match kind {
        MasterKind::Ledger => IndexKind::Ledger,
        _ => IndexKind::Group,
    };
    MasterNameIndex::new(
        rows.iter()
            .enumerate()
            .map(|(position, row)| IndexedMaster {
                kind: index_kind,
                guid: position.to_string(),
                alter_id: 0,
                names: vec![row.get("NAME").cloned().unwrap_or_default()],
            })
            .collect(),
    )
}

/// Finds the row of `rows` a requested name would reach, on every key of
/// `index` (built from `rows` by [`index_target_rows`]), not on the canonical
/// key alone.
fn find_target_row<'a>(
    rows: &'a [BTreeMap<String, String>],
    index: &MasterNameIndex,
    name: &str,
) -> TargetRow<'a> {
    // `collisions` refuses only a blank candidate.
    let Ok(collisions) = index.collisions(name) else {
        return TargetRow::Blank;
    };
    let key = canonical_master_key(name);
    if let Some(other) = collisions
        .iter()
        .find(|collision| canonical_master_key(&collision.name) != key)
    {
        return TargetRow::SharesKey(other.name.clone());
    }
    match collisions.first() {
        None => TargetRow::Absent,
        Some(first) => TargetRow::Same(
            first
                .guid
                .parse::<usize>()
                .ok()
                .and_then(|position| rows.get(position))
                .expect("the index holds the positions of these rows"),
        ),
    }
}

/// The raw control character behind Tally's `&#4;`, as a book value may
/// carry it.
const RESERVED_ROOT_RAW_MARKER: char = '\u{4}';

/// The literal, undecoded XML numeric-character-reference text for the same
/// marker -- observed verbatim in `book.json` (built by a separate Python
/// codebase that does not always XML-unescape a captured value before this
/// point; see `build_book.py`'s own widened `is_tally_reserved_root`).
const RESERVED_ROOT_UNDECODED_MARKER: &str = "&#4;";

/// Whether a *book* value names Tally's reserved top-level root.
///
/// Only `book.json` needs this. Every Tally read-back in this module goes
/// through the agent parsers, which read `&#4; Primary` as the marked
/// `U+FFFD#4; Primary` (`TALLY_PROTOCOL_REFERENCE.md` §1.1(d)), so an observed
/// value is tested with [`bridge_tally_protocol::is_tally_reserved_root`]
/// alone. A book is written by a separate codebase and has been seen to carry
/// the root three ways besides the marker: the raw U+0004 (found live in the
/// second 2026-09-14 rehearsal, where it caused a false
/// `lab_master_already_exists` refusal), the undecoded `&#4;` text, and the
/// bare word `Primary`, which is also what [`render_ledger_xml`] and its
/// siblings write for the root. On the write side `Primary` means the root,
/// so a book's bare `Primary` is the root here; on the read side it is a
/// group of that name, which is why the shared function refuses it.
fn book_names_reserved_root(value: &str) -> bool {
    let trimmed = value.trim();
    let stripped = trimmed
        .strip_prefix(RESERVED_ROOT_RAW_MARKER)
        .or_else(|| trimmed.strip_prefix(RESERVED_ROOT_UNDECODED_MARKER));
    match stripped {
        Some(rest) => rest.trim().eq_ignore_ascii_case("primary"),
        None => trimmed.eq_ignore_ascii_case("primary") || is_tally_reserved_root(trimmed),
    }
}

/// Whether an observed read-back `PARENT` is the parent the book asked for.
///
/// The §9.4d fold compares two group names. The reserved root is not a group
/// name: Tally returns it as the marked `U+FFFD#4; Primary` while the book
/// writes it in any of the spellings [`book_names_reserved_root`] accepts, so
/// that pair is matched by meaning. A bare `Primary` on the read side is a
/// group of that name and is compared by the fold like any other.
fn lab_parent_matches(expected: &str, observed: &str) -> bool {
    if is_tally_reserved_root(observed) {
        book_names_reserved_root(expected)
    } else {
        canonical_master_key(expected) == canonical_master_key(observed)
    }
}

// ---------------------------------------------------------------------------
// Tally default masters -- every new company has these before this tool ever
// runs, so a same-name row is not the Create-overwrite collision §9.4 exists
// to catch. Distinguished from a true collision so a default is (a) never
// sent as a Create, and (b) still diffed against the book and, for Ledger,
// partially Altered if a writable field differs. Any other same-name master
// remains an ordinary refusal.
// ---------------------------------------------------------------------------

/// Where a *default* ledger's `PARENT` is expected to resolve. Compared with
/// [`canonical_master_key`] / [`is_tally_reserved_root`] -- never written:
/// [`render_ledger_xml`] still defaults a missing parent to the plain word
/// `Primary`, never to the reserved-root marker.
enum DefaultLedgerParent {
    /// A named reserved group (matched by the §9.4d fold), e.g. `Cash-in-Hand`.
    ReservedGroup(&'static str),
    /// Tally's reserved primary root itself (`Profit & Loss A/c`'s parent).
    ReservedPrimary,
}

/// Tally auto-creates both of these in every new company: ledger `Cash`
/// under the reserved group `Cash-in-Hand`, and `Profit & Loss A/c` under
/// the reserved primary root. Matched by name only here -- the caller must
/// additionally confirm the *observed* parent before treating a same-name
/// row as this default; see [`is_default_ledger`].
fn default_ledger_parent(name: &str) -> Option<DefaultLedgerParent> {
    let key = canonical_master_key(name);
    if key == canonical_master_key("Cash") {
        Some(DefaultLedgerParent::ReservedGroup("Cash-in-Hand"))
    } else if key == canonical_master_key("Profit & Loss A/c") {
        Some(DefaultLedgerParent::ReservedPrimary)
    } else {
        None
    }
}

/// Whether an *existing* ledger row is Tally's own default for `name`, not a
/// same-name collision. Requires the observed parent to match the default's
/// expected parent too -- a ledger named "Cash" moved under a different
/// group, or a user-created "Profit & Loss A/c" that is not actually under
/// the reserved root, is a true collision and must still fall through to the
/// ordinary refusal, not be silently treated as the default.
fn is_default_ledger(name: &str, observed_parent: &str) -> bool {
    match default_ledger_parent(name) {
        Some(DefaultLedgerParent::ReservedGroup(expected)) => {
            canonical_master_key(observed_parent) == canonical_master_key(expected)
        }
        Some(DefaultLedgerParent::ReservedPrimary) => is_tally_reserved_root(observed_parent),
        None => false,
    }
}

/// Whether an existing Group row is one of Tally's own predefined/reserved
/// groups (every new company has all of them), signalled by a non-empty
/// `RESERVEDNAME` -- the same signal `group_ancestry.rs`'s `GroupIndex`
/// already uses to recognise a predefined group identity.
fn is_default_group(row: &BTreeMap<String, String>) -> bool {
    row.get("RESERVEDNAME")
        .is_some_and(|value| !value.trim().is_empty())
}

/// Whether an existing ledger row's `PARENT` differs from the book (via the
/// §9.4d fold). A hard mismatch -- coordinator instruction, 2026-09-14
/// (second live rehearsal): "parent/name differences still refuse". Split
/// out from the writable-field comparison below because only THIS mismatch
/// makes an existing ledger a true collision; any other difference is a
/// partial-Alter reconcile candidate. `None` when the book does not specify
/// a parent at all (nothing to compare, so nothing to refuse on).
fn ledger_parent_mismatch(book: &BookLedger, row: &BTreeMap<String, String>) -> Option<String> {
    let expected = book.parent.as_deref()?;
    let observed = row.get("PARENT").map(String::as_str).unwrap_or("");
    if !lab_parent_matches(expected, observed) {
        Some(format!(
            "ledger {}: parent expected {expected:?}, observed {observed:?}",
            book.name
        ))
    } else {
        None
    }
}

/// Which writable field(s) on an existing ledger differ from the book and
/// need a partial `Alter` (protocol reference §9.4: `Create` on an existing ledger
/// overwrites its opening balance instead of merging; a partial `Alter`
/// carrying only the changed field(s) is the safe write here). Used for
/// Tally's own default ledgers (Cash/Profit & Loss A/c) and, since
/// 2026-09-14 (coordinator instruction, second live rehearsal), for any
/// other pre-existing ledger whose `PARENT` already matches the book (see
/// `ledger_parent_mismatch` -- a parent difference is never offered here,
/// it must refuse instead).
///
/// Every writable field is offered EXCEPT `GSTDUTYHEAD`: §8.3 of
/// `TALLY_PROTOCOL_REFERENCE.md` measured that field specifically as
/// settable at Create but silently *not* updated at Alter -- "Measured both
/// ways... `ALTERED=1`... and the field stays empty" -- so offering it here
/// would only ever produce a write that reports success but never lands,
/// which the mandatory post-Alter read-back this feeds into would then
/// correctly report as a failed reconcile even when every *other* field
/// genuinely changed. `ISBILLWISEON`/`PARTYGSTIN`/`TAXTYPE` have no
/// equivalent citation establishing Alter-inertness -- an earlier version of
/// this function excluded them anyway, generalising the one measured field
/// to three unmeasured ones (a "private allowance" this module's own
/// discipline exists to catch). They are attempted here; the mandatory
/// read-back this feeds into is what actually proves whether Tally applied
/// them, exactly like every other write in this module.
fn ledger_alter_fields(
    book: &BookLedger,
    row: &BTreeMap<String, String>,
) -> Vec<(&'static str, String)> {
    let mut fields = Vec::new();
    let expected_opening = book.opening_balance.as_deref().unwrap_or("0.00");
    let observed_opening = row.get("OPENINGBALANCE").map(String::as_str).unwrap_or("");
    if !amounts_equal(expected_opening, observed_opening) {
        fields.push(("OPENINGBALANCE", expected_opening.to_string()));
    }
    let expected_billwise = if book.is_billwise_on.unwrap_or(false) {
        "Yes"
    } else {
        "No"
    };
    let observed_billwise = row.get("ISBILLWISEON").map(String::as_str).unwrap_or("");
    if !observed_billwise.eq_ignore_ascii_case(expected_billwise) {
        fields.push(("ISBILLWISEON", expected_billwise.to_string()));
    }
    if let Some(expected) = book.party_gstin.as_deref() {
        let observed = row.get("PARTYGSTIN").map(String::as_str).unwrap_or("");
        if expected != observed {
            fields.push(("PARTYGSTIN", expected.to_string()));
        }
    }
    // Only when the book actually carries a real GST/duty classification
    // (not empty, not Tally's own inert default "Others") AND the ledger is
    // parented under Duties & Taxes -- the same gate `render_ledger_xml`
    // uses at Create.
    let parent = book.parent.as_deref().unwrap_or("Primary");
    if let Some(expected) = book.tax_type.as_deref() {
        if is_real_gst_duty_type(expected) && is_duties_and_taxes_parent(parent) {
            let observed = row.get("TAXTYPE").map(String::as_str).unwrap_or("");
            if expected != observed {
                fields.push(("TAXTYPE", expected.to_string()));
            }
        }
    }
    fields
}

/// Renders a partial `Alter`: only the given fields, never the full ledger
/// (an Alter that omitted a field would leave it unchanged, but resending
/// every field would also silently re-assert ones §8.3 already says are
/// Alter-inert -- so this renders exactly, and only, `fields`).
fn render_ledger_alter_xml(name: &str, fields: &[(&'static str, String)]) -> String {
    let body: String = fields
        .iter()
        .map(|(tag, value)| format!("<{tag}>{}</{tag}>", xml_escape(value)))
        .collect();
    // No `xmlns:UDF`: this partial Alter carries only plain writable fields
    // (currently `OPENINGBALANCE`), never a `UDF:`-namespaced element, so the
    // namespace declaration has nothing to bind to -- see module doc / proven
    // shape of the captured masters import file for the same convention on Create.
    format!(
        "<TALLYMESSAGE><LEDGER NAME=\"{name}\" ACTION=\"Alter\">{body}</LEDGER></TALLYMESSAGE>",
        name = xml_escape(name)
    )
}

// ---------------------------------------------------------------------------
// Master XML renderers (Create). See module doc: UNVERIFIED for the gateway
// on every kind except the fields §8.3/§9.4a already qualify for Ledger.
// ---------------------------------------------------------------------------

// No renderer below declares `xmlns:UDF="TallyUDF"`: none of them emit a
// `UDF:`-namespaced element (that would require a genuine User Defined
// Field, which this book model never carries), so the earlier blanket
// declaration bound to nothing. The proven-good capture, a masters import
// file, confirms an ordinary ledger Create carries
// no such attribute at all -- only one incidental `TALLYMESSAGE` in that
// capture (for a UDF-bearing ledger the source system emitted) has it.

fn render_unit_xml(u: &BookUnit) -> String {
    let simple = u.is_simple_unit.as_deref().unwrap_or("Yes");
    let decimals = u.decimal_places.as_deref().unwrap_or("2");
    let name = xml_escape(&u.name);
    format!(
        "<TALLYMESSAGE><UNIT NAME=\"{name}\" ACTION=\"Create\"><NAME>{name}</NAME>\
<ISSIMPLEUNIT>{simple}</ISSIMPLEUNIT><DECIMALPLACES>{decimals}</DECIMALPLACES></UNIT></TALLYMESSAGE>",
        simple = xml_escape(simple),
        decimals = xml_escape(decimals)
    )
}

/// The one form of a root godown TallyPrime 7.1 accepted (bridge#974, third
/// measurement; a bare `Primary` and an absent parent were both refused with
/// "Godown 'Primary' does not exist!"). It is Tally's own export form of the
/// reserved root, written as the literal reference text, so it must not pass
/// through [`xml_escape`], which would turn the `&` into `&amp;`.
const ROOT_GODOWN_PARENT_ELEMENT: &str = "<PARENT>&#4; Primary</PARENT>";

/// A Godown, StockGroup or Group Create. What a root parent is written as
/// depends on the kind (bridge#974): a godown carries the reserved-root
/// reference, a stock group carries no `PARENT` (a bare `Primary` is
/// unmeasured for it). A Group has no measured root form, so a root Group is
/// refused here as well as before the first request
/// ([`refuse_unsendable_masters`]).
fn render_parented_xml(
    kind: MasterKind,
    item: &BookNamedParent,
) -> Result<String, LabMastersRefusal> {
    let parent = match (&item.parent, kind) {
        (BookParent::Named(parent), _) => format!("<PARENT>{}</PARENT>", xml_escape(parent)),
        (BookParent::Root, MasterKind::Godown) => ROOT_GODOWN_PARENT_ELEMENT.to_string(),
        (BookParent::Root, MasterKind::StockGroup) => String::new(),
        (BookParent::Root, _) => {
            return Err(LabMastersRefusal::RootParentUnmeasured {
                groups: vec![item.name.clone()],
            })
        }
    };
    let tag = kind.tally_type().to_ascii_uppercase();
    let name = xml_escape(&item.name);
    Ok(format!(
        "<TALLYMESSAGE><{tag} NAME=\"{name}\" ACTION=\"Create\"><NAME>{name}</NAME>{parent}</{tag}></TALLYMESSAGE>"
    ))
}

fn render_ledger_xml(l: &BookLedger) -> String {
    let parent = l.parent.as_deref().unwrap_or("Primary");
    // Only when non-zero: the proven capture's zero-balance ledgers (e.g.
    // "Sales", "Wages and Salary") carry no `OPENINGBALANCE` element at all.
    let opening = l.opening_balance.as_deref().unwrap_or("0.00");
    // Only when the book actually carries a real GST/duty classification
    // (not empty, not Tally's own inert default "Others") AND the ledger is
    // parented under Duties & Taxes -- the 2026-09-14 rehearsal sent
    // `<TAXTYPE>Others</TAXTYPE>` on every ledger, including a bank ledger
    // and a wages ledger, neither of which is a duty head.
    bridge_tally_protocol::ledger_create::LedgerCreate {
        name: &l.name,
        parent,
        // Explicit on every Create, defaulting the unspecified case to `No`.
        is_billwise_on: l.is_billwise_on.unwrap_or(false),
        opening_balance: (!is_zero_amount(opening)).then_some(opening),
        // GST fields are passed through exactly as observed on the source
        // ledger, never synthesised.
        party_gstin: l.party_gstin.as_deref(),
        tax_type: l
            .tax_type
            .as_deref()
            .filter(|t| is_real_gst_duty_type(t) && is_duties_and_taxes_parent(parent)),
        gst_duty_head: l.gst_duty_head.as_deref(),
    }
    .render_message()
}

fn render_stock_item_xml(s: &BookStockItem) -> String {
    // A root stock item carries no `PARENT`: the bare `Primary` this once sent
    // was refused with "Stock Group 'Primary' does not exist!", while the same
    // item with no element was created under the root (bridge#974, bridge#692).
    let parent = match &s.parent {
        BookParent::Named(parent) => format!("<PARENT>{}</PARENT>", xml_escape(parent)),
        BookParent::Root => String::new(),
    };
    let name = xml_escape(&s.name);
    let base_units = s
        .base_unit
        .as_deref()
        .map(|u| format!("<BASEUNITS>{}</BASEUNITS>", xml_escape(u)))
        .unwrap_or_default();
    // Only when there is a genuinely non-zero opening value -- same
    // zero-suppression convention as the ledger's `OPENINGBALANCE`.
    let opening = match (
        s.opening_qty.as_deref(),
        s.opening_rate.as_deref(),
        s.opening_value.as_deref(),
    ) {
        (Some(qty), Some(rate), Some(value)) if !is_zero_amount(value) => format!(
            "<OPENINGBALANCE>{}</OPENINGBALANCE><OPENINGRATE>{}</OPENINGRATE><OPENINGVALUE>{}</OPENINGVALUE>",
            xml_escape(qty), xml_escape(rate), xml_escape(value)
        ),
        _ => String::new(),
    };
    let gst = s
        .gst_applicable
        .as_deref()
        .map(|g| format!("<GSTAPPLICABLE>{}</GSTAPPLICABLE>", xml_escape(g)))
        .unwrap_or_default();
    let hsn = s
        .hsn_code
        .as_deref()
        .map(|h| format!("<HSNCODE>{}</HSNCODE>", xml_escape(h)))
        .unwrap_or_default();
    format!(
        "<TALLYMESSAGE><STOCKITEM NAME=\"{name}\" ACTION=\"Create\"><NAME>{name}</NAME>\
{parent}{base_units}{opening}{gst}{hsn}</STOCKITEM></TALLYMESSAGE>"
    )
}

fn render_master_batch_xml(
    company: &ValidatedCompanyName,
    kind: MasterKind,
    masters: &BookMasters,
) -> Result<String, LabMastersRefusal> {
    let messages = match kind {
        MasterKind::Unit => masters
            .units
            .iter()
            .map(render_unit_xml)
            .collect::<String>(),
        MasterKind::Godown => masters
            .godowns
            .iter()
            .map(|g| render_parented_xml(kind, g))
            .collect::<Result<String, _>>()?,
        MasterKind::StockGroup => masters
            .stock_groups
            .iter()
            .map(|g| render_parented_xml(kind, g))
            .collect::<Result<String, _>>()?,
        MasterKind::Group => masters
            .groups
            .iter()
            .map(|g| render_parented_xml(kind, g))
            .collect::<Result<String, _>>()?,
        MasterKind::Ledger => masters
            .ledgers
            .iter()
            .map(render_ledger_xml)
            .collect::<String>(),
        MasterKind::StockItem => masters
            .stock_items
            .iter()
            .map(render_stock_item_xml)
            .collect::<String>(),
    };
    Ok(render_import_envelope(
        company,
        ImportReport::AllMasters,
        &messages,
    ))
}

// ---------------------------------------------------------------------------
// Master read-back diff
// ---------------------------------------------------------------------------

fn diff_unit(u: &BookUnit, row: &BTreeMap<String, String>) -> Vec<String> {
    let mut mismatches = Vec::new();
    if let Some(expected) = u.decimal_places.as_deref() {
        let observed = row.get("DECIMALPLACES").map(String::as_str).unwrap_or("");
        if expected != observed {
            mismatches.push(format!(
                "unit {}: decimal_places expected {expected}, observed {observed}",
                u.name
            ));
        }
    }
    mismatches
}

/// The parent difference between a book master and its read-back row, if any.
/// The parent is always compared: a root master must read back under the
/// reserved root, and that is the only thing that shows a root master landed
/// there (the counters cannot, bridge#974).
fn parent_mismatch(
    label: &str,
    name: &str,
    expected: &BookParent,
    row: &BTreeMap<String, String>,
) -> Option<String> {
    let observed = row.get("PARENT").map(String::as_str).unwrap_or("");
    match expected {
        BookParent::Root if is_tally_reserved_root(observed) => None,
        BookParent::Root => Some(format!(
            "{label} {name}: parent expected the reserved root, observed {observed:?}"
        )),
        BookParent::Named(parent) if lab_parent_matches(parent, observed) => None,
        BookParent::Named(parent) => Some(format!(
            "{label} {name}: parent expected {parent:?}, observed {observed:?}"
        )),
    }
}

fn diff_parented(tag: &str, item: &BookNamedParent, row: &BTreeMap<String, String>) -> Vec<String> {
    parent_mismatch(tag, &item.name, &item.parent, row)
        .into_iter()
        .collect()
}

fn diff_ledger(l: &BookLedger, row: &BTreeMap<String, String>) -> Vec<String> {
    let mut mismatches = Vec::new();
    if let Some(expected) = l.parent.as_deref() {
        let observed = row.get("PARENT").map(String::as_str).unwrap_or("");
        if !lab_parent_matches(expected, observed) {
            mismatches.push(format!(
                "ledger {}: parent expected {expected:?}, observed {observed:?}",
                l.name
            ));
        }
    }
    let expected_opening = l.opening_balance.as_deref().unwrap_or("0.00");
    let observed_opening = row.get("OPENINGBALANCE").map(String::as_str).unwrap_or("");
    if !amounts_equal(expected_opening, observed_opening) {
        mismatches.push(format!(
            "ledger {}: opening_balance expected {expected_opening}, observed {observed_opening:?}",
            l.name
        ));
    }
    if let Some(expected) = l.party_gstin.as_deref() {
        let observed = row.get("PARTYGSTIN").map(String::as_str).unwrap_or("");
        if expected != observed {
            mismatches.push(format!(
                "ledger {}: party_gstin expected {expected:?}, observed {observed:?}",
                l.name
            ));
        }
    }
    mismatches
}

fn diff_stock_item(s: &BookStockItem, row: &BTreeMap<String, String>) -> Vec<String> {
    let mut mismatches: Vec<String> = parent_mismatch("stock item", &s.name, &s.parent, row)
        .into_iter()
        .collect();
    if let (Some(qty), Some(observed)) = (s.opening_qty.as_deref(), row.get("OPENINGBALANCE")) {
        if !amounts_equal(qty, observed) {
            mismatches.push(format!(
                "stock item {}: opening_qty expected {qty}, observed {observed}",
                s.name
            ));
        }
    }
    mismatches
}

// ---------------------------------------------------------------------------
// Idempotent-resume precheck (coordinator instruction, 2026-09-14): a
// same-name, non-default master already in the target is not automatically
// a collision. If every field this tool would itself have written already
// matches the book, it is evidence of a prior successful (or partially
// successful) write -- skip it (`already_present_verified`), do not refuse
// and do not re-Create. Any field difference still falls through to the
// ordinary `lab_master_already_exists` refusal.
// ---------------------------------------------------------------------------

/// Ledger-specific comparison for the idempotent-resume precheck: parent,
/// bill-wise flag, opening balance, and GST fields -- every field
/// `render_ledger_xml` would itself have sent, compared exactly as that
/// renderer computes the value, so a genuinely-identical prior write reads
/// back as equal rather than as a false mismatch. Extends `diff_ledger`
/// (parent/opening/GSTIN) rather than replacing it, so the ordinary
/// post-Create read-back check (which never looks at bill-wise/TAXTYPE/
/// GSTDUTYHEAD) is untouched by this addition.
fn ledger_already_present_mismatches(
    l: &BookLedger,
    row: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut mismatches = diff_ledger(l, row);
    let expected_billwise = if l.is_billwise_on.unwrap_or(false) {
        "Yes"
    } else {
        "No"
    };
    let observed_billwise = row.get("ISBILLWISEON").map(String::as_str).unwrap_or("");
    if !observed_billwise.eq_ignore_ascii_case(expected_billwise) {
        mismatches.push(format!(
            "ledger {}: is_billwise_on expected {expected_billwise}, observed {observed_billwise:?}",
            l.name
        ));
    }
    // Only compared when the renderer would actually have sent it (real
    // GST/duty type, parent resolves to Duties & Taxes) -- see
    // `render_ledger_xml`'s identical gate. Tally's own inert default
    // (`Others`) is never a mismatch source here.
    let parent = l.parent.as_deref().unwrap_or("Primary");
    if let Some(expected) = l.tax_type.as_deref() {
        if is_real_gst_duty_type(expected) && is_duties_and_taxes_parent(parent) {
            let observed = row.get("TAXTYPE").map(String::as_str).unwrap_or("");
            if expected != observed {
                mismatches.push(format!(
                    "ledger {}: tax_type expected {expected:?}, observed {observed:?}",
                    l.name
                ));
            }
        }
    }
    if let Some(expected) = l.gst_duty_head.as_deref() {
        let observed = row.get("GSTDUTYHEAD").map(String::as_str).unwrap_or("");
        if expected != observed {
            mismatches.push(format!(
                "ledger {}: gst_duty_head expected {expected:?}, observed {observed:?}",
                l.name
            ));
        }
    }
    mismatches
}

/// Dispatches to the right per-kind comparison for the idempotent-resume
/// precheck. Reuses the same diff functions the post-Create read-back check
/// uses (`diff_unit`/`diff_parented`/`diff_stock_item`) for every kind
/// except Ledger, which needs the wider `ledger_already_present_mismatches`
/// above. An empty result means "safe to skip"; any entry means "still a
/// real collision, refuse".
fn already_present_verified_mismatches(
    kind: MasterKind,
    masters: &BookMasters,
    name: &str,
    row: &BTreeMap<String, String>,
) -> Vec<String> {
    let key = canonical_master_key(name);
    match kind {
        MasterKind::Unit => masters
            .units
            .iter()
            .find(|u| canonical_master_key(&u.name) == key)
            .map(|u| diff_unit(u, row))
            .unwrap_or_default(),
        MasterKind::Godown => masters
            .godowns
            .iter()
            .find(|g| canonical_master_key(&g.name) == key)
            .map(|g| diff_parented("godown", g, row))
            .unwrap_or_default(),
        MasterKind::StockGroup => masters
            .stock_groups
            .iter()
            .find(|g| canonical_master_key(&g.name) == key)
            .map(|g| diff_parented("stock group", g, row))
            .unwrap_or_default(),
        MasterKind::Group => masters
            .groups
            .iter()
            .find(|g| canonical_master_key(&g.name) == key)
            .map(|g| diff_parented("group", g, row))
            .unwrap_or_default(),
        MasterKind::Ledger => masters
            .ledgers
            .iter()
            .find(|l| canonical_master_key(&l.name) == key)
            .map(|l| ledger_already_present_mismatches(l, row))
            .unwrap_or_default(),
        MasterKind::StockItem => masters
            .stock_items
            .iter()
            .find(|s| canonical_master_key(&s.name) == key)
            .map(|s| diff_stock_item(s, row))
            .unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// lab_import_masters
// ---------------------------------------------------------------------------

/// A book this tool refuses before it reads or writes anything in Tally.
#[derive(Debug, PartialEq, Eq)]
enum LabMastersRefusal {
    /// The ledgers that carry `opening_bill_allocations`. Sent inside the
    /// ledger master, Tally kept none of them and the read-back, which does
    /// not compare bills, passed (bridge#1500). No shape that Tally honours
    /// has been captured.
    OpeningBillsUnsupported { ledgers: Vec<String> },
    /// The groups whose parent is the root (or absent). A bare `Primary` was
    /// refused for a godown and a stock item (bridge#974), and no root form
    /// has been measured for a Group, so none is sent.
    RootParentUnmeasured { groups: Vec<String> },
    /// The requested names that share a key of master's name index with a
    /// target master of their kind whose name has another canonical key (see
    /// [`TargetRow::SharesKey`]), found by the pre-check's reads, each with
    /// that master's name (#2499).
    NameSharesKey { names: Vec<SharedKeyName> },
}

/// A requested name and the target master's name it shares a key with.
#[derive(Debug, PartialEq, Eq)]
struct SharedKeyName {
    kind: MasterKind,
    requested: String,
    existing: String,
}

impl LabMastersRefusal {
    fn code(&self) -> LabMastersCode {
        match self {
            Self::OpeningBillsUnsupported { .. } => LabMastersCode::OpeningBillsUnsupported,
            Self::RootParentUnmeasured { .. } => LabMastersCode::RootParentUnmeasured,
            Self::NameSharesKey { .. } => LabMastersCode::NameSharesKey,
        }
    }

    /// The precheck-log entries naming what was refused, in the
    /// `Kind:Name:reason` form the reserved-root refusal already uses there.
    fn logged_entries(&self) -> Vec<String> {
        match self {
            Self::OpeningBillsUnsupported { ledgers } => ledgers
                .iter()
                .map(|name| format!("Ledger:{name}:opening_bills"))
                .collect(),
            Self::RootParentUnmeasured { groups } => groups
                .iter()
                .map(|name| format!("Group:{name}:root_parent"))
                .collect(),
            Self::NameSharesKey { names } => names
                .iter()
                .map(|shared| {
                    format!(
                        "{}:{}:shares_a_key_with:{}",
                        shared.kind.tally_type(),
                        shared.requested,
                        shared.existing
                    )
                })
                .collect(),
        }
    }
}

fn refuse_unsendable_masters(masters: &BookMasters) -> Result<(), LabMastersRefusal> {
    let ledgers: Vec<String> = masters
        .ledgers
        .iter()
        .filter(|l| !l.opening_bill_allocations.is_empty())
        .map(|l| l.name.clone())
        .collect();
    if !ledgers.is_empty() {
        return Err(LabMastersRefusal::OpeningBillsUnsupported { ledgers });
    }
    let groups: Vec<String> = masters
        .groups
        .iter()
        .filter(|g| g.parent == BookParent::Root)
        .map(|g| g.name.clone())
        .collect();
    if groups.is_empty() {
        Ok(())
    } else {
        Err(LabMastersRefusal::RootParentUnmeasured { groups })
    }
}

/// The fields each requested kind's read-backs compared, by the state a
/// master can end in, so that `ok` is never read as covering more.
fn compared_report(masters: &BookMasters) -> Value {
    let mut report = serde_json::Map::new();
    for kind in MasterKind::IMPORT_ORDER {
        if kind.count(masters) == 0 {
            continue;
        }
        let mut states = serde_json::Map::new();
        states.insert("created".into(), json!(kind.created_compared()));
        states.insert(
            "already_present_verified".into(),
            json!(kind.present_compared()),
        );
        if kind == MasterKind::Ledger {
            states.insert("altered_verified".into(), json!(kind.present_compared()));
        }
        report.insert(kind.tally_type().into(), Value::Object(states));
    }
    Value::Object(report)
}

pub(in crate::agent) async fn lab_import_masters(
    server: &Server,
    args: &Value,
) -> Result<ToolOutcome, ToolFailure> {
    let masters: BookMasters = parse_book_value(args, "masters", "masters")?;
    // Before the first request: a refused book costs Tally nothing.
    if let Err(refusal) = refuse_unsendable_masters(&masters) {
        persist_lab_precheck_collisions(server, &refusal.logged_entries());
        return Err(ToolFailure::from(refusal.code()));
    }
    let guid = required_string(args, "company_guid")?;

    let (_company, identity, evidence) = admit_lab_target(server).await?;
    if !identity_matches_requested_guid(&identity, guid) {
        return Err(
            ToolFailure::from(LabImportCode::TargetCompanyMismatch.as_str().to_string())
                .with_prior_evidence(evidence),
        );
    }
    import_admitted_masters(server, masters, guid, identity, evidence).await
}

/// `lab_import_masters` after the lab guards have admitted the target: the
/// pre-check's reads, then the writes. Every write batch admits the target
/// again (`admit_lab_target`), so only the pre-check's reads run on this
/// admission alone.
async fn import_admitted_masters(
    server: &Server,
    masters: BookMasters,
    guid: &str,
    identity: VerifiedCompanyIdentity,
    mut evidence: Evidence,
) -> Result<ToolOutcome, ToolFailure> {
    // ---- Create-overwrite pre-check (§9.4): refuse before any write if the
    // target already carries a same-name master under ANY kind requested --
    // except a Tally *default* (ledger `Cash`/`Profit & Loss A/c`, or any
    // reserved Group), which every new company already has before this tool
    // ever runs and so is never a collision. A default is excluded from the
    // Create batch below and, for Ledger, scheduled for a partial Alter if a
    // writable field differs. Any other same-name master is still refused,
    // *unless* (coordinator instruction, 2026-09-14, second live rehearsal)
    // its only differences from the book are in writable fields (parent
    // matches) -- see `reconcile_ledger_alters` below.
    let mut collisions: Vec<String> = Vec::new();
    let mut shared_keys: Vec<SharedKeyName> = Vec::new();
    let mut default_ledger_alters: Vec<(BookLedger, BTreeMap<String, String>)> = Vec::new();
    // Ordinary (non-default) pre-existing ledgers whose PARENT matches the
    // book but some other writable field does not -- reconciled via the same
    // partial-Alter-then-verify mechanism as `default_ledger_alters` below,
    // merged with it before that mechanism runs. Never populated when the
    // parent itself differs (`ledger_parent_mismatch`), or when book.json
    // names the ledger as the reserved root (excluded above): those are
    // real collisions, not reconcile candidates.
    let mut reconcile_ledger_alters: Vec<(BookLedger, BTreeMap<String, String>)> = Vec::new();
    let mut default_group_keys: BTreeSet<String> = BTreeSet::new();
    // Idempotent resume (coordinator instruction, 2026-09-14): a same-name
    // master already in the target, verified equal to the book on every
    // field this tool would itself write, is not a collision -- see
    // `already_present_verified_mismatches` above. Also covers a Tally
    // default ledger (Cash/Profit & Loss A/c) that already matches: those
    // are classified below, not pushed to `default_ledger_alters` at all.
    let mut already_present_verified: Vec<String> = Vec::new();
    let mut already_present_keys: BTreeSet<(&'static str, String)> = BTreeSet::new();
    for kind in MasterKind::IMPORT_ORDER {
        let requested = kind.names(&masters);
        if requested.is_empty() {
            continue;
        }
        let (xml, read_evidence) =
            lab_dated_master_read(server, &identity, "lab_import_masters.precheck", |period| {
                lab_write_master_collection_read(identity.display_name(), kind, period)
            })
            .await?;
        evidence = combine_evidence(evidence.clone(), read_evidence);
        let rows = parse_lab_master_rows(&xml, kind.tally_type())
            .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
        let index = index_target_rows(&rows, kind).map_err(|_| {
            ToolFailure::from(ReadCode::ReadProtocolInvalid).with_prior_evidence(evidence.clone())
        })?;
        for name in &requested {
            if kind == MasterKind::Group && book_names_reserved_root(name) {
                // A requested Group named as Tally's own reserved-primary
                // root (any spelling `book_names_reserved_root` accepts) is
                // never a real master to create: it *is* the root every
                // company already has. It also never collision-matches by
                // name -- Tally's own row is plainly "Primary", not the
                // marker-decorated form a book may carry -- so without this
                // check it would fall through as "new" and get Created with
                // a garbled name. Refuse explicitly instead.
                collisions.push(format!("{}:{name}:reserved_root", kind.tally_type()));
                continue;
            }
            let existing = match find_target_row(&rows, &index, name) {
                TargetRow::Absent => continue,
                TargetRow::Same(existing) => existing,
                TargetRow::SharesKey(existing) => {
                    // Tally may resolve the Create to `existing` and alter it
                    // with no error (see `TargetRow::SharesKey`), so refuse
                    // before any write.
                    shared_keys.push(SharedKeyName {
                        kind,
                        requested: name.clone(),
                        existing,
                    });
                    continue;
                }
                TargetRow::Blank => {
                    collisions.push(format!("{}:{name}:blank_name", kind.tally_type()));
                    continue;
                }
            };
            match kind {
                MasterKind::Ledger => {
                    let observed_parent = existing.get("PARENT").map(String::as_str).unwrap_or("");
                    if is_default_ledger(name, observed_parent) {
                        let book_ledger = masters
                            .ledgers
                            .iter()
                            .find(|l| canonical_master_key(&l.name) == canonical_master_key(name))
                            .expect("name was drawn from kind.names(&masters)")
                            .clone();
                        // A default that already matches the book on every
                        // writable field is `already_present_verified`, not
                        // scheduled for an Alter that would carry no fields.
                        if ledger_alter_fields(&book_ledger, existing).is_empty() {
                            already_present_verified.push(format!("{}:{name}", kind.tally_type()));
                            already_present_keys
                                .insert((kind.tally_type(), canonical_master_key(name)));
                        } else {
                            default_ledger_alters.push((book_ledger, existing.clone()));
                        }
                        continue;
                    }
                }
                MasterKind::Group if is_default_group(existing) => {
                    default_group_keys.insert(canonical_master_key(name));
                    continue;
                }
                _ => {}
            }
            // Not a Tally default -- a genuine same-name master. Before
            // refusing, check whether it already matches the book on every
            // field this tool would itself have written: if so, a prior run
            // already created it (successfully, or up to this point before
            // stopping elsewhere), and resuming must not refuse or re-Create
            // it. Any field difference still falls through to the ordinary
            // refusal below.
            let already_mismatches =
                already_present_verified_mismatches(kind, &masters, name, existing);
            if already_mismatches.is_empty() {
                already_present_verified.push(format!("{}:{name}", kind.tally_type()));
                already_present_keys.insert((kind.tally_type(), canonical_master_key(name)));
                continue;
            }
            // A genuine difference from the book. For Ledger only
            // (coordinator instruction, 2026-09-14): if the difference is
            // confined to writable fields -- the parent itself matches --
            // reconcile it with a partial Alter instead of refusing. A
            // parent difference, or a difference `ledger_alter_fields`
            // deliberately never offers (GSTDUTYHEAD -- see its doc
            // comment), still falls through to the ordinary refusal.
            if kind == MasterKind::Ledger {
                let book_ledger = masters
                    .ledgers
                    .iter()
                    .find(|l| canonical_master_key(&l.name) == canonical_master_key(name))
                    .expect("name was drawn from kind.names(&masters)")
                    .clone();
                if ledger_parent_mismatch(&book_ledger, existing).is_none() {
                    let alter_fields = ledger_alter_fields(&book_ledger, existing);
                    if !alter_fields.is_empty() {
                        reconcile_ledger_alters.push((book_ledger, existing.clone()));
                        continue;
                    }
                    // Parent matches and nothing `ledger_alter_fields` can
                    // reconcile is offered, yet `already_mismatches` was
                    // non-empty -- the only way that happens is a GSTDUTYHEAD
                    // difference (the sole field excluded from that
                    // function, per its own doc comment). Not reconcilable:
                    // fall through to the ordinary refusal below.
                }
            }
            collisions.push(format!("{}:{name}", kind.tally_type()));
        }
    }
    if !shared_keys.is_empty() {
        let refusal = LabMastersRefusal::NameSharesKey { names: shared_keys };
        collisions.extend(refusal.logged_entries());
        persist_lab_precheck_collisions(server, &collisions);
        return Err(ToolFailure::from(refusal.code()).with_prior_evidence(evidence));
    }
    if !collisions.is_empty() {
        persist_lab_precheck_collisions(server, &collisions);
        return Err(
            ToolFailure::from(LabImportCode::MasterAlreadyExists.as_str().to_string())
                .with_prior_evidence(evidence),
        );
    }

    // Masters actually sent as Create: every requested master minus the
    // defaults just identified above (Creating an existing default would hit
    // the very overwrite trap the pre-check exists to avoid) and minus
    // whatever the idempotent-resume check above already verified present.
    let default_ledger_keys: BTreeSet<String> = default_ledger_alters
        .iter()
        .chain(reconcile_ledger_alters.iter())
        .map(|(ledger, _)| canonical_master_key(&ledger.name))
        .collect();
    let already_present = |kind: MasterKind, name: &str| {
        already_present_keys.contains(&(kind.tally_type(), canonical_master_key(name)))
    };
    let mut creatable = masters.clone();
    creatable
        .units
        .retain(|u| !already_present(MasterKind::Unit, &u.name));
    creatable
        .godowns
        .retain(|g| !already_present(MasterKind::Godown, &g.name));
    creatable
        .stock_groups
        .retain(|g| !already_present(MasterKind::StockGroup, &g.name));
    creatable.groups.retain(|g| {
        !default_group_keys.contains(&canonical_master_key(&g.name))
            && !already_present(MasterKind::Group, &g.name)
    });
    creatable.ledgers.retain(|l| {
        !default_ledger_keys.contains(&canonical_master_key(&l.name))
            && !already_present(MasterKind::Ledger, &l.name)
    });
    creatable
        .stock_items
        .retain(|s| !already_present(MasterKind::StockItem, &s.name));

    let mut log = CreateBatchLog::default();
    let mut counts = serde_json::Map::new();
    // Per-master report (coordinator instruction, 2026-09-14): every master
    // actually Created in this call, "Kind:Name" -- alongside
    // `already_present_verified`/`altered_verified` below, this is the
    // `created` quarter of "created / already_present_verified /
    // altered_verified / refused". Held by `log` with the batch reports and
    // the mismatches, so the loop below only calls the decisions that tests
    // drive.

    'kinds: for kind in MasterKind::IMPORT_ORDER {
        let total = kind.count(&creatable);
        if total == 0 {
            continue;
        }
        let mut created = 0usize;
        let mut chunk_start = 0usize;
        while chunk_start < total {
            // Re-admit before every batch, not just once per tool call.
            let (_company, identity, admit_evidence) = admit_lab_target(server).await?;
            evidence = combine_evidence(evidence.clone(), admit_evidence);

            let chunk_masters = chunked_masters(&creatable, kind, chunk_start, MAX_MASTER_BATCH);
            let chunk_len = kind.count(&chunk_masters);
            let xml = render_master_batch_xml(identity.company_name(), kind, &chunk_masters)
                .map_err(|refusal| ToolFailure::from(refusal.code()))?;
            let (response, post_evidence) =
                post_lab_batch(server, &identity, "lab_import_masters.write", xml).await?;
            evidence = combine_evidence(evidence.clone(), post_evidence);
            let outcome = bridge_tally_protocol::parse_import_outcome(&response).map_err(|_| {
                ToolFailure::from(LabImportCode::ResponseInvalid.as_str().to_string())
            })?;
            let counters = outcome.counters();

            if tally_rejected(counters) {
                // Tally refused the whole batch (e.g. the 2026-09-14
                // rehearsal's CREATED=0 ERRORS=0 EXCEPTIONS=17) -- report
                // that explicitly, with any LINEERROR text, before the
                // mandatory read-back rather than after it: a read-back can
                // only ever say "not found", which does not distinguish a
                // rejected write from one that was never sent.
                //
                // Then read once more, because a refused master can still be
                // held: the three stock items refused with `EXCEPTIONS=3` in
                // bridge#692 were kept as import-exception masters, and the
                // book was blocked until it was restored. The read says
                // which of the requested names it shows; when it shows none
                // that is all it says (bridge#974).
                let after = lab_dated_master_read(
                    server,
                    &identity,
                    "lab_import_masters.readback.rejected",
                    |period| {
                        lab_write_master_collection_read(identity.display_name(), kind, period)
                    },
                )
                .await;
                let readback_after_rejection = match after {
                    Ok((read_xml, read_evidence)) => {
                        evidence = combine_evidence(evidence.clone(), read_evidence);
                        match parse_lab_master_rows(&read_xml, kind.tally_type()) {
                            Ok(rows) => rejected_batch_readback(kind, &chunk_masters, &rows),
                            Err(code) => (read_after_rejection_failed(&code), Vec::new()),
                        }
                    }
                    Err(failure) => (read_after_rejection_failed(&failure.code), Vec::new()),
                };
                log.record_rejected(kind, chunk_len, &outcome, readback_after_rejection);
                break 'kinds;
            }

            let clean = counters.is_clean_success_for(chunk_len as u64, 0, 0);

            // Mandatory read-back, regardless of the counters (§9.2: never
            // trust CREATED/ERRORS alone).
            let (read_xml, read_evidence) =
                lab_dated_master_read(server, &identity, "lab_import_masters.readback", |period| {
                    lab_write_master_collection_read(identity.display_name(), kind, period)
                })
                .await?;
            evidence = combine_evidence(evidence.clone(), read_evidence);
            let rows = parse_lab_master_rows(&read_xml, kind.tally_type())
                .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;

            let batch_mismatches = readback_mismatches(kind, &chunk_masters, &rows);
            if !log.record_read_back(
                kind,
                &chunk_masters,
                clean,
                (counters.created, counters.altered),
                batch_mismatches,
            ) {
                break 'kinds; // stop on first mismatch, per the plan
            }
            created += chunk_len;
            chunk_start += MAX_MASTER_BATCH;
        }
        counts.insert(kind.tally_type().to_string(), json!(created));
    }
    let CreateBatchLog {
        mut batches,
        mut mismatches,
        created_masters,
    } = log;

    // ---- Ledger reconcile: partial Alter for every pre-existing ledger --
    // Tally default (Cash/Profit & Loss A/c) or ordinary (coordinator
    // instruction, 2026-09-14) -- whose only differences from the book are
    // in writable fields (protocol reference §9.4: Create on an existing ledger
    // overwrites its opening balance; a partial Alter carrying only the
    // changed field(s) is the safe write here). Only runs if nothing above
    // already stopped on a mismatch, and only sends an Alter for ledgers
    // whose book value actually differs from the target -- every entry here
    // was already confirmed non-empty-fields at precheck time (see the loop
    // above), so no further filtering is needed. ----
    let ledger_alter_candidates: Vec<(BookLedger, BTreeMap<String, String>)> =
        default_ledger_alters
            .into_iter()
            .chain(reconcile_ledger_alters)
            .collect();
    let mut altered_verified: Vec<String> = Vec::new();
    if mismatches.is_empty() && !ledger_alter_candidates.is_empty() {
        let to_alter: Vec<(&BookLedger, Vec<(&'static str, String)>)> = ledger_alter_candidates
            .iter()
            .map(|(ledger, row)| (ledger, ledger_alter_fields(ledger, row)))
            .collect();
        let (_company, identity, admit_evidence) = admit_lab_target(server).await?;
        evidence = combine_evidence(evidence.clone(), admit_evidence);
        let messages: String = to_alter
            .iter()
            .map(|(ledger, fields)| render_ledger_alter_xml(&ledger.name, fields))
            .collect();
        let xml =
            render_import_envelope(identity.company_name(), ImportReport::AllMasters, &messages);
        let (response, post_evidence) =
            post_lab_batch(server, &identity, "lab_import_masters.write.reconcile", xml).await?;
        evidence = combine_evidence(evidence.clone(), post_evidence);
        let outcome = bridge_tally_protocol::parse_import_outcome(&response)
            .map_err(|_| ToolFailure::from(LabImportCode::ResponseInvalid.as_str().to_string()))?;
        let counters = outcome.counters();
        counts.insert("LedgerReconcileAlter".to_string(), json!(to_alter.len()));
        if tally_rejected(counters) {
            batches.push(json!({
                "kind": "LedgerReconcileAlter",
                "requested": to_alter.len(),
                "state": "tally_rejected",
                "counters": tally_import_counters_json(counters),
                "tally_line_errors": outcome.tally_line_errors(),
                "tally_line_errors_omitted": outcome.tally_line_errors_omitted(),
                "ok": false,
            }));
            mismatches.push(tally_rejection_message("LedgerReconcileAlter", &outcome));
        } else {
            let clean = counters.is_clean_success_for(0, to_alter.len() as u64, 0);
            batches.push(json!({
                "kind": "LedgerReconcileAlter",
                "requested": to_alter.len(),
                "counters_clean": clean,
                "ok": clean,
            }));
            if !clean {
                mismatches.push(
                    "ledger reconcile alter: import counters not a clean altered-only success"
                        .to_string(),
                );
            }
        }

        // Mandatory read-back over every reconciled ledger, requiring full
        // equality with the book -- not just the fields this batch tried to
        // change: `ledger_already_present_mismatches` is the same "does this
        // now match the book" check the idempotent-resume precheck uses, so
        // "altered_verified" means exactly what "already_present_verified"
        // means, just reached by a write instead of by finding it already
        // so. This is also what actually proves whether Tally applied
        // ISBILLWISEON/PARTYGSTIN/TAXTYPE (§8.3 measured only GSTDUTYHEAD as
        // Alter-inert; this settles the other fields empirically rather
        // than assuming).
        if mismatches.is_empty() {
            let (_company, identity, admit_evidence) = admit_lab_target(server).await?;
            evidence = combine_evidence(evidence.clone(), admit_evidence);
            let (read_xml, read_evidence) = lab_dated_master_read(
                server,
                &identity,
                "lab_import_masters.readback.reconcile",
                |period| {
                    lab_write_master_collection_read(
                        identity.display_name(),
                        MasterKind::Ledger,
                        period,
                    )
                },
            )
            .await?;
            evidence = combine_evidence(evidence.clone(), read_evidence);
            let rows = parse_lab_master_rows(&read_xml, MasterKind::Ledger.tally_type())
                .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
            let mut reconcile_mismatches: Vec<String> = Vec::new();
            for (ledger, _) in &ledger_alter_candidates {
                match find_readback_row(&rows, &ledger.name) {
                    None => reconcile_mismatches
                        .push(format!("ledger {} not found on readback", ledger.name)),
                    Some(row) => {
                        let per_ledger = ledger_already_present_mismatches(ledger, row);
                        if per_ledger.is_empty() {
                            altered_verified.push(format!("Ledger:{}", ledger.name));
                        } else {
                            reconcile_mismatches.extend(per_ledger);
                        }
                    }
                }
            }
            let reconcile_ok = reconcile_mismatches.is_empty();
            batches.push(json!({
                "kind": "LedgerReconcileReadback",
                "requested": ledger_alter_candidates.len(),
                "counters_clean": true,
                "mismatches": reconcile_mismatches,
                "ok": reconcile_ok,
            }));
            if !reconcile_ok {
                mismatches.extend(reconcile_mismatches);
            }
        }
    }

    let ok = mismatches.is_empty();
    Ok(ToolOutcome {
        payload: json!({"result": {
            "ok": ok,
            "counts": counts,
            "batches": batches,
            "mismatches": mismatches,
            // Per-master reconcile report (coordinator instruction,
            // 2026-09-14): every requested master resolves to exactly one
            // of these four states -- `created` (this call's own Create
            // batches, "Kind:Name"), `already_present_verified` (existing,
            // matched the book, nothing written), `altered_verified`
            // (existing, a partial Alter reconciled the differing writable
            // field(s), and the mandatory read-back confirmed equality), or
            // refused (an unrecoverable collision -- reported via the
            // `lab_master_already_exists` error path instead, since any
            // such collision stops the whole call before any write; see
            // `persist_lab_precheck_collisions`).
            //
            // Idempotent-resume precheck: same-name masters already present
            // in the target and verified equal to the book, so skipped
            // rather than refused or re-Created. Non-empty even on a run
            // that creates nothing new -- `ok` is still true in that case
            // (an all-already_present_verified masters result is success,
            // not a no-op failure), so a caller resuming after a prior
            // successful write proceeds straight to vouchers.
            "created": created_masters,
            "already_present_verified": already_present_verified,
            "altered_verified": altered_verified,
            "compared": compared_report(&masters),
        }}),
        evidence,
        company_guid: Some(guid.to_string()),
        truncated: false,
    })
}

fn readback_mismatches(
    kind: MasterKind,
    chunk: &BookMasters,
    rows: &[BTreeMap<String, String>],
) -> Vec<String> {
    let mut mismatches = Vec::new();
    match kind {
        MasterKind::Unit => {
            for item in &chunk.units {
                match find_readback_row(rows, &item.name) {
                    None => mismatches.push(format!("unit {} not found on readback", item.name)),
                    Some(row) => mismatches.extend(diff_unit(item, row)),
                }
            }
        }
        MasterKind::Godown => {
            for item in &chunk.godowns {
                match find_readback_row(rows, &item.name) {
                    None => mismatches.push(format!("godown {} not found on readback", item.name)),
                    Some(row) => mismatches.extend(diff_parented("godown", item, row)),
                }
            }
        }
        MasterKind::StockGroup => {
            for item in &chunk.stock_groups {
                match find_readback_row(rows, &item.name) {
                    None => {
                        mismatches.push(format!("stock group {} not found on readback", item.name))
                    }
                    Some(row) => mismatches.extend(diff_parented("stock group", item, row)),
                }
            }
        }
        MasterKind::Group => {
            for item in &chunk.groups {
                match find_readback_row(rows, &item.name) {
                    None => mismatches.push(format!("group {} not found on readback", item.name)),
                    Some(row) => mismatches.extend(diff_parented("group", item, row)),
                }
            }
        }
        MasterKind::Ledger => {
            for item in &chunk.ledgers {
                match find_readback_row(rows, &item.name) {
                    None => mismatches.push(format!("ledger {} not found on readback", item.name)),
                    Some(row) => mismatches.extend(diff_ledger(item, row)),
                }
            }
        }
        MasterKind::StockItem => {
            for item in &chunk.stock_items {
                match find_readback_row(rows, &item.name) {
                    None => {
                        mismatches.push(format!("stock item {} not found on readback", item.name))
                    }
                    Some(row) => mismatches.extend(diff_stock_item(item, row)),
                }
            }
        }
    }
    mismatches
}

fn chunked_masters(
    masters: &BookMasters,
    kind: MasterKind,
    start: usize,
    len: usize,
) -> BookMasters {
    let end_of = |n: usize| (start + len).min(n);
    match kind {
        MasterKind::Unit => BookMasters {
            units: masters.units[start.min(masters.units.len())..end_of(masters.units.len())]
                .to_vec(),
            ..Default::default()
        },
        MasterKind::Godown => BookMasters {
            godowns: masters.godowns
                [start.min(masters.godowns.len())..end_of(masters.godowns.len())]
                .to_vec(),
            ..Default::default()
        },
        MasterKind::StockGroup => BookMasters {
            stock_groups: masters.stock_groups
                [start.min(masters.stock_groups.len())..end_of(masters.stock_groups.len())]
                .to_vec(),
            ..Default::default()
        },
        MasterKind::Group => BookMasters {
            groups: masters.groups[start.min(masters.groups.len())..end_of(masters.groups.len())]
                .to_vec(),
            ..Default::default()
        },
        MasterKind::Ledger => BookMasters {
            ledgers: masters.ledgers
                [start.min(masters.ledgers.len())..end_of(masters.ledgers.len())]
                .to_vec(),
            ..Default::default()
        },
        MasterKind::StockItem => BookMasters {
            stock_items: masters.stock_items
                [start.min(masters.stock_items.len())..end_of(masters.stock_items.len())]
                .to_vec(),
            ..Default::default()
        },
    }
}

// ---------------------------------------------------------------------------
// Explicit Tally-rejection reporting (2026-09-14 rehearsal: 17 ledgers sent,
// Tally answered CREATED=0 ERRORS=0 EXCEPTIONS=17, no mutation). A batch
// whose response reports ERRORS or EXCEPTIONS was rejected outright -- that
// must be reported as such, with whatever LINEERROR text Tally attached,
// instead of proceeding to the mandatory read-back and reporting only
// "not found on readback" (indistinguishable from a request that was never
// sent at all).
// ---------------------------------------------------------------------------

fn tally_import_counters_json(counters: &bridge_tally_protocol::TallyImportResult) -> Value {
    json!({
        "created": counters.created,
        "altered": counters.altered,
        "deleted": counters.deleted,
        "ignored": counters.ignored,
        "errors": counters.errors,
        "cancelled": counters.cancelled,
        "exceptions": counters.exceptions,
    })
}

/// What a `lab_import_masters` call has recorded about its Create batches:
/// the per-batch reports, the result's `mismatches`, and the masters created.
/// The loop calls [`Self::record_rejected`] and [`Self::record_read_back`] and
/// reads nothing else of a batch's outcome, so the decision of what a batch
/// adds to the result is these two methods, and tests drive them.
#[derive(Default)]
struct CreateBatchLog {
    batches: Vec<Value>,
    mismatches: Vec<String>,
    created_masters: Vec<String>,
}

impl CreateBatchLog {
    /// A batch Tally refused. The call stops after it.
    ///
    /// The result is not `ok` (the rejection is a mismatch), and every
    /// requested name the read after the rejection showed is a mismatch too:
    /// a refused master that is on the read-back is held somewhere
    /// (bridge#692, bridge#974). `readback_after_rejection` is
    /// [`rejected_batch_readback`]'s report and names.
    fn record_rejected(
        &mut self,
        kind: MasterKind,
        requested: usize,
        outcome: &bridge_tally_protocol::TallyImportOutcome,
        readback_after_rejection: (Value, Vec<String>),
    ) {
        let (report, present) = readback_after_rejection;
        self.batches.push(json!({
            "kind": kind.tally_type(),
            "requested": requested,
            "state": "tally_rejected",
            "counters": tally_import_counters_json(outcome.counters()),
            "tally_line_errors": outcome.tally_line_errors(),
            "tally_line_errors_omitted": outcome.tally_line_errors_omitted(),
            "readback_after_rejection": report,
            "ok": false,
        }));
        self.mismatches
            .push(tally_rejection_message(kind.tally_type(), outcome));
        self.mismatches.extend(present.into_iter().map(|name| {
            format!(
                "{}:{name} is on the read-back although Tally rejected the batch",
                kind.tally_type()
            )
        }));
    }

    /// A batch Tally accepted, with its read-back compared against the book.
    /// Returns whether the call goes on.
    ///
    /// A batch is `ok` only with clean counters and a matching read-back. One
    /// that is not adds to the result's `mismatches` (so the result is not
    /// `ok`), including the case of unclean counters and a matching read-back
    /// (bridge#974: a root godown answered `CREATED 0, ALTERED 1`).
    fn record_read_back(
        &mut self,
        kind: MasterKind,
        chunk: &BookMasters,
        counters_clean: bool,
        counters: (u64, u64),
        read_back_mismatches: Vec<String>,
    ) -> bool {
        let batch_ok = counters_clean && read_back_mismatches.is_empty();
        self.batches.push(json!({
            "kind": kind.tally_type(),
            "requested": kind.count(chunk),
            "counters_clean": counters_clean,
            "mismatches": read_back_mismatches,
            "ok": batch_ok,
        }));
        if !batch_ok {
            self.mismatches.extend(created_batch_mismatches(
                kind.tally_type(),
                counters_clean,
                counters,
                read_back_mismatches,
            ));
            return false;
        }
        self.created_masters.extend(
            kind.names(chunk)
                .into_iter()
                .map(|name| format!("{}:{name}", kind.tally_type())),
        );
        true
    }
}

/// What a Create batch that is not `ok` adds to the result's `mismatches`.
///
/// A batch whose counters are not a clean created-only success but whose
/// read-back matches the book used to add nothing, so the result said `ok`
/// while the batch did not (bridge#974: a root godown answered `CREATED 0,
/// ALTERED 1` and read back as created). The counters are not taken as proof
/// either way, and the batch is not passed on them.
fn created_batch_mismatches(
    label: &str,
    counters_clean: bool,
    (created, altered): (u64, u64),
    read_back: Vec<String>,
) -> Vec<String> {
    let mut reported = Vec::new();
    if !counters_clean {
        reported.push(format!(
            "{label}: import counters are not a clean created-only success \
(CREATED={created} ALTERED={altered}); the counters are not taken as proof either way"
        ));
    }
    reported.extend(read_back);
    reported
}

/// What the read-back after a rejected master batch may say when it shows none
/// of the requested names: that the read did not show them, and where to go
/// back to. It says no more, because whether the gateway read can see a master
/// Tally holds as an import exception is unmeasured (bridge#974).
const REJECTED_BATCH_NOT_SHOWN: &str =
    "the read did not show them; the pre-import backup is the way back if Tally holds them";

/// The read after a rejected batch, by structure: which requested names the
/// rows show, and the part of the result that says so.
fn rejected_batch_readback(
    kind: MasterKind,
    chunk: &BookMasters,
    rows: &[BTreeMap<String, String>],
) -> (Value, Vec<String>) {
    let present: Vec<String> = kind
        .names(chunk)
        .into_iter()
        .filter(|name| find_readback_row(rows, name).is_some())
        .collect();
    let report = if present.is_empty() {
        json!({"state": "not_shown", "note": REJECTED_BATCH_NOT_SHOWN})
    } else {
        json!({"state": "present", "present": present})
    };
    (report, present)
}

/// A read after a rejection that itself failed says so; it is not "not
/// shown".
fn read_after_rejection_failed(code: &str) -> Value {
    json!({"state": "read_failed", "code": code})
}

/// The rejection as one line, with Tally's `LINEERROR` text as the import
/// outcome bounded it (the one reader of that text) and a count of any it
/// kept none of.
fn tally_rejection_message(
    label: &str,
    outcome: &bridge_tally_protocol::TallyImportOutcome,
) -> String {
    let counters = outcome.counters();
    // An empty LINEERROR is counted by the outcome but says nothing, so it
    // adds no empty entry to the message.
    let texts = outcome
        .tally_line_errors()
        .iter()
        .map(bridge_tally_protocol::TallyLineError::text)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>();
    let mut suffix = if texts.is_empty() {
        String::new()
    } else {
        format!(" LINEERROR: {}", texts.join("; "))
    };
    if outcome.tally_line_errors_omitted() > 0 {
        suffix.push_str(&format!(
            " ({} LINEERROR text(s) not kept)",
            outcome.tally_line_errors_omitted()
        ));
    }
    format!(
        "{label} rejected by Tally: CREATED={} ALTERED={} ERRORS={} EXCEPTIONS={}{suffix}",
        counters.created, counters.altered, counters.errors, counters.exceptions
    )
}

/// Whether the response counters signal an outright rejection: any `ERRORS`
/// or `EXCEPTIONS` -- the exact shape the 2026-09-14 rehearsal produced
/// (`CREATED=0 ERRORS=0 EXCEPTIONS=17`). Checked ahead of, and independently
/// of, `is_clean_success_for`'s exact-count comparison so a rejection is
/// reported as `tally_rejected` rather than folded into an ordinary
/// mismatch.
fn tally_rejected(counters: &bridge_tally_protocol::TallyImportResult) -> bool {
    counters.errors > 0 || counters.exceptions > 0
}

fn persist_lab_precheck_collisions(server: &Server, collisions: &[String]) {
    if let Ok(dir) = lab_evidence_dir(server) {
        let record = json!({
            "tool": "lab_import_masters.precheck",
            "at": Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            "collisions": collisions,
        });
        let _ = append_egress_line(
            &dir.join("lab-precheck-collisions.jsonl"),
            &record.to_string(),
        );
    }
}

// ---------------------------------------------------------------------------
// Voucher rendering
// ---------------------------------------------------------------------------

const BANK_SHAPE_TYPES: &[&str] = &["Payment", "Receipt", "Contra"];

fn is_bank_shape(voucher_type: &str) -> bool {
    BANK_SHAPE_TYPES.contains(&voucher_type)
}

/// `None` for Contra (moves between two of the company's own accounts, so it
/// has no counterparty leg -- §9.13).
fn bank_party_side(voucher_type: &str) -> Option<&'static str> {
    match voucher_type {
        "Payment" => Some("Dr"),
        "Receipt" => Some("Cr"),
        _ => None,
    }
}

fn signed_wire_amount(side: &str, amount: &str) -> String {
    if side == "Dr" {
        format!("-{amount}")
    } else {
        amount.to_string()
    }
}

fn render_bill_allocations_xml(side: &str, allocations: &[BookBillAllocation]) -> String {
    allocations
        .iter()
        .map(|a| {
            let name = a.name.clone().unwrap_or_default();
            format!(
                "<BILLALLOCATIONS.LIST><NAME>{}</NAME><BILLTYPE>{}</BILLTYPE><AMOUNT>{}</AMOUNT></BILLALLOCATIONS.LIST>",
                xml_escape(&name),
                xml_escape(&a.bill_type),
                signed_wire_amount(side, &a.amount)
            )
        })
        .collect()
}

fn render_ledger_entry_xml(tag: &str, line: &BookLedgerLine) -> String {
    format!(
        "<{tag}><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>{}</ISDEEMEDPOSITIVE><AMOUNT>{}</AMOUNT>{}</{tag}>",
        xml_escape(&line.ledger),
        if line.side == "Dr" { "Yes" } else { "No" },
        signed_wire_amount(&line.side, &line.amount),
        render_bill_allocations_xml(&line.side, &line.bill_allocations),
    )
}

fn narration_with_marker(narration: Option<&str>, attribution_id: Uuid) -> String {
    format!(
        "<NARRATION>{}</NARRATION>",
        xml_escape(
            format!(
                "{} [BRIDGE-LAB:{attribution_id}]",
                narration.unwrap_or("").trim()
            )
            .trim()
        )
    )
}

/// Journal, Payment/Receipt/Contra, and any accounting-mode (non-invoice)
/// Sales/Purchase/Credit-Note/Debit-Note -- every one of them renders with
/// `ALLLEDGERENTRIES.LIST` (the element every non-invoice write in
/// `TALLY_PROTOCOL_REFERENCE.md` uses). Bank-shape types additionally carry
/// `EFFECTIVEDATE` and `PARTYLEDGERNAME` and are sorted debit-first, per
/// §9.13; a Journal and an accounting-mode Sales keep the book's own line
/// order and carry neither, matching the observed accounting-mode Sales wire
/// shape (no `PARTYLEDGERNAME` element).
fn render_accounting_voucher_xml(
    voucher: &BookVoucher,
    remote_id: Uuid,
    attribution_id: Uuid,
) -> Result<String, String> {
    let date = normalized_date(&voucher.date)?;
    let date = date.as_str();
    let bank = is_bank_shape(&voucher.voucher_type);
    let mut lines: Vec<&BookLedgerLine> = voucher.ledger_lines.iter().collect();
    if bank {
        lines.sort_by_key(|line| if line.side == "Dr" { 0 } else { 1 });
    }
    let entries = lines
        .iter()
        .map(|line| render_ledger_entry_xml("ALLLEDGERENTRIES.LIST", line))
        .collect::<String>();
    let effective_date = if bank {
        format!("<EFFECTIVEDATE>{date}</EFFECTIVEDATE>")
    } else {
        String::new()
    };
    let party = bank_party_side(&voucher.voucher_type)
        .and_then(|side| lines.iter().find(|line| line.side == side))
        .map(|line| {
            format!(
                "<PARTYLEDGERNAME>{}</PARTYLEDGERNAME>",
                xml_escape(&line.ledger)
            )
        })
        .unwrap_or_default();
    let voucher_number = voucher
        .voucher_number
        .as_deref()
        .map(|v| format!("<VOUCHERNUMBER>{}</VOUCHERNUMBER>", xml_escape(v)))
        .unwrap_or_default();
    let narration = narration_with_marker(voucher.narration.as_deref(), attribution_id);
    let vt = xml_escape(&voucher.voucher_type);
    Ok(format!(
        "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER REMOTEID=\"{remote_id}\" VCHTYPE=\"{vt}\" ACTION=\"Create\" OBJVIEW=\"Accounting Voucher View\"><DATE>{date}</DATE>{effective_date}<VOUCHERTYPENAME>{vt}</VOUCHERTYPENAME>{party}{voucher_number}{narration}{entries}</VOUCHER></TALLYMESSAGE>"
    ))
}

fn render_inventory_entry_xml(line: &BookInventoryLine) -> Result<String, String> {
    let stock_item = line.stock_item.as_deref().ok_or_else(|| {
        LabImportCode::InventoryStockItemRequired
            .as_str()
            .to_string()
    })?;
    let amount = line
        .amount
        .as_deref()
        .ok_or_else(|| LabImportCode::InventoryAmountRequired.as_str().to_string())?;
    // §9.12a note 2: a service line carries an amount and no quantity --
    // omit RATE/ACTUALQTY/BILLEDQTY entirely rather than send empties.
    let rate = line
        .rate
        .as_deref()
        .map(|r| format!("<RATE>{}</RATE>", xml_escape(r)))
        .unwrap_or_default();
    let qty = line
        .qty
        .as_deref()
        .map(|qty| {
            let billed = line.billed_qty.as_deref().unwrap_or(qty);
            format!(
                "<ACTUALQTY>{}</ACTUALQTY><BILLEDQTY>{}</BILLEDQTY>",
                xml_escape(qty),
                xml_escape(billed)
            )
        })
        .unwrap_or_default();
    let godown = line
        .godown
        .as_deref()
        .map(|g| format!("<GODOWNNAME>{}</GODOWNNAME>", xml_escape(g)))
        .unwrap_or_default();
    // §9.12a note 1: each inventory line carried its own
    // ACCOUNTINGALLOCATIONS.LIST naming the sales/purchase ledger -- the
    // *observed* working shape, not a proven requirement for every line.
    let allocations = line
        .accounting_allocations
        .iter()
        .map(|a| {
            format!(
                "<ACCOUNTINGALLOCATIONS.LIST><LEDGERNAME>{}</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>{}</AMOUNT></ACCOUNTINGALLOCATIONS.LIST>",
                xml_escape(&a.ledger), xml_escape(&a.amount)
            )
        })
        .collect::<String>();
    // Batch/godown allocations, in the shape `lab_read_inventory` (Phase 3.2,
    // agent_lab.rs) already reads back: BATCHNAME/GODOWNNAME/ACTUALQTY/
    // BILLEDQTY/AMOUNT. UNVERIFIED for import -- see module doc.
    let batches = line
        .batch_allocations
        .iter()
        .map(|b| {
            let field = |key: &str| b.get(key).and_then(Value::as_str).unwrap_or("");
            format!(
                "<BATCHALLOCATIONS.LIST><BATCHNAME>{}</BATCHNAME><GODOWNNAME>{}</GODOWNNAME><ACTUALQTY>{}</ACTUALQTY><BILLEDQTY>{}</BILLEDQTY><AMOUNT>{}</AMOUNT></BATCHALLOCATIONS.LIST>",
                xml_escape(field("batch")),
                xml_escape(field("godown")),
                xml_escape(field("actual_qty")),
                xml_escape(field("billed_qty")),
                xml_escape(field("amount")),
            )
        })
        .collect::<String>();
    Ok(format!(
        "<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>{}</STOCKITEMNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE>{rate}{qty}<AMOUNT>{}</AMOUNT>{godown}{allocations}{batches}</ALLINVENTORYENTRIES.LIST>",
        xml_escape(stock_item),
        xml_escape(amount)
    ))
}

/// Sales/Purchase/Credit-Note/Debit-Note carrying `inventory_lines`. Follows
/// §9.12a's "the shape that works" byte-for-byte: `LEDGERENTRIES.LIST` (never
/// `ALLLEDGERENTRIES.LIST` -- §9.12's TRAP), `ISINVOICE=Yes`,
/// `OBJVIEW="Invoice Voucher View"`. **UNVERIFIED for the gateway** -- see
/// module doc; §9.12a itself is a UI-import capture, not a gateway one, and
/// only for Sales.
fn render_invoice_voucher_xml(
    voucher: &BookVoucher,
    remote_id: Uuid,
    attribution_id: Uuid,
) -> Result<String, String> {
    let date = normalized_date(&voucher.date)?;
    let date = date.as_str();
    let party = voucher
        .party
        .as_deref()
        .ok_or_else(|| LabImportCode::InvoicePartyRequired.as_str().to_string())?;
    let voucher_number = voucher
        .voucher_number
        .as_deref()
        .map(|v| format!("<VOUCHERNUMBER>{}</VOUCHERNUMBER>", xml_escape(v)))
        .unwrap_or_default();
    let narration = narration_with_marker(voucher.narration.as_deref(), attribution_id);
    let ledger_entries = voucher
        .ledger_lines
        .iter()
        .map(|line| render_ledger_entry_xml("LEDGERENTRIES.LIST", line))
        .collect::<String>();
    let inventory_entries = voucher
        .inventory_lines
        .iter()
        .map(render_inventory_entry_xml)
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    let vt = xml_escape(&voucher.voucher_type);
    let party_escaped = xml_escape(party);
    Ok(format!(
        "<TALLYMESSAGE xmlns:UDF=\"TallyUDF\"><VOUCHER REMOTEID=\"{remote_id}\" VCHTYPE=\"{vt}\" ACTION=\"Create\" OBJVIEW=\"Invoice Voucher View\"><DATE>{date}</DATE><EFFECTIVEDATE>{date}</EFFECTIVEDATE><VOUCHERTYPENAME>{vt}</VOUCHERTYPENAME>{voucher_number}<PARTYLEDGERNAME>{party_escaped}</PARTYLEDGERNAME><BASICBASEPARTYNAME>{party_escaped}</BASICBASEPARTYNAME><PERSISTEDVIEW>Invoice Voucher View</PERSISTEDVIEW><ISINVOICE>Yes</ISINVOICE>{narration}{ledger_entries}{inventory_entries}</VOUCHER></TALLYMESSAGE>"
    ))
}

fn render_voucher_message(
    voucher: &BookVoucher,
    remote_id: Uuid,
    attribution_id: Uuid,
) -> Result<String, String> {
    if voucher.is_invoice_mode {
        render_invoice_voucher_xml(voucher, remote_id, attribution_id)
    } else {
        render_accounting_voucher_xml(voucher, remote_id, attribution_id)
    }
}

fn render_voucher_batch_xml(
    company: &ValidatedCompanyName,
    vouchers: &[BookVoucher],
    attribution_ids: &[Uuid],
) -> Result<String, String> {
    let messages = vouchers
        .iter()
        .zip(attribution_ids)
        .map(|(voucher, id)| render_voucher_message(voucher, Uuid::new_v4(), *id))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    Ok(render_import_envelope(
        company,
        ImportReport::Vouchers,
        &messages,
    ))
}

// ---------------------------------------------------------------------------
// Voucher read-back / resume pre-check
// ---------------------------------------------------------------------------

const ACCOUNTING_VOUCHER_FETCH: &str =
    "DATE,VOUCHERNUMBER,VOUCHERTYPENAME,NARRATION,PARTYLEDGERNAME,\
GUID,ISCANCELLED,ALLLEDGERENTRIES.LEDGERNAME,ALLLEDGERENTRIES.AMOUNT,\
ALLLEDGERENTRIES.ISDEEMEDPOSITIVE,ALLLEDGERENTRIES.BILLALLOCATIONS.NAME,\
ALLLEDGERENTRIES.BILLALLOCATIONS.BILLTYPE,ALLLEDGERENTRIES.BILLALLOCATIONS.AMOUNT";

pub(in crate::agent) fn render_voucher_window_request(
    company: &str,
    from: &bridge_tally_core::TallyDate,
    to: &bridge_tally_core::TallyDate,
) -> Result<String, String> {
    let company = ValidatedCompanyName::new(company.to_string())
        .map_err(|_| CompanyReadCode::NameInvalid.as_str().to_string())?;
    // A quoted `$$Date:"…"` literal takes only a date: XML escaping cannot
    // protect it, since Tally decodes `&quot;` before evaluating (#861).
    let (from, to) = (from.as_str(), to.as_str());
    let static_variables = company.xml_static_variables(
        "<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>",
        &format!(
            "<SVFROMDATE TYPE=\"Date\">{from}</SVFROMDATE><SVTODATE TYPE=\"Date\">{to}</SVTODATE>"
        ),
    );
    Ok(format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>Bridge Lab Voucher Readback</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><SYSTEM TYPE=\"Formulae\" NAME=\"BridgeLabWindow\">$Date &gt;= $$Date:\"{from}\" AND $Date &lt;= $$Date:\"{to}\"</SYSTEM><COLLECTION NAME=\"Bridge Lab Voucher Readback\" ISMODIFY=\"No\"><TYPE>Voucher</TYPE><FETCH>{}</FETCH><FILTERS>BridgeLabWindow</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>",
        ACCOUNTING_VOUCHER_FETCH
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ObservedVoucher {
    date: String,
    voucher_number: Option<String>,
    voucher_type: Option<String>,
    narration: Option<String>,
    is_cancelled: bool,
    ledger_entries: Vec<(String, String, String)>, // (ledger, is_deemed_positive, amount)
}

/// Parses `ALLLEDGERENTRIES.LIST` per voucher, mirroring the nested-list
/// approach `parse_lab_inventory_vouchers` (agent_lab.rs) already established
/// for `ALLINVENTORYENTRIES.LIST` -- generalised here to the ledger-entry
/// list every non-invoice write in this document uses.
fn parse_voucher_readback_nested(xml: &str) -> Result<Vec<ObservedVoucher>, String> {
    let marked = mark_agent_xml(xml);
    let xml = marked.as_ref();
    validate_agent_envelope(xml).map_err(|code| code.as_str().to_string())?;
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut path: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    let mut voucher: Option<BTreeMap<String, String>> = None;
    let mut entry: Option<BTreeMap<String, String>> = None;
    let mut entries: Vec<(String, String, String)> = Vec::new();
    // Same discipline as the two parsers in `agent_lab.rs`, and for the same
    // reason (bridge#379): a real Tally response is CRLF-indented and dense
    // with self-closing elements, so tracking the last-opened tag lets one
    // stale tag absorb a whole indentation run. Here that corrupted `AMOUNT`
    // on a read-back entry, which is what the import mismatch report compares.
    let mut buffer = LabTextBuffer::default();
    const VOUCHER_PREFIX: [&str; 5] = ["ENVELOPE", "BODY", "DATA", "COLLECTION", "VOUCHER"];
    const ENTRY_PREFIX: [&str; 6] = [
        "ENVELOPE",
        "BODY",
        "DATA",
        "COLLECTION",
        "VOUCHER",
        "ALLLEDGERENTRIES.LIST",
    ];
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(event)) => {
                let tag = event.name().as_ref().to_ascii_uppercase();
                if path.len() == 4 && path == ["ENVELOPE", "BODY", "DATA", "COLLECTION"] {
                    if tag != "VOUCHER" {
                        return Err(ReadCode::ReadProtocolInvalid.as_str().to_string());
                    }
                    voucher = Some(BTreeMap::new());
                    entries.clear();
                } else if path.as_slice() == VOUCHER_PREFIX && tag == "ALLLEDGERENTRIES.LIST" {
                    entry = Some(BTreeMap::new());
                }
                path.push(tag.clone());
                buffer.open(&tag);
            }
            Ok(quick_xml::events::Event::Text(text)) => {
                buffer.push(&decoded_agent_text(text).map_err(|code| code.as_str().to_string())?);
            }
            // quick_xml delivers a general entity/character reference
            // (`&amp;`, `&#4;`, ...) as its own `GeneralRef` event, separate
            // from the surrounding `Text` events -- NOT inline within them.
            // Without this arm the reference is silently dropped by the
            // catch-all below, which is exactly the 2026-09-14 rehearsal
            // read-back bug: "Duties &amp; Taxes" arrived as two Text events
            // ("Duties " and " Taxes") with the entity between them
            // discarded, producing the false mismatch "Duties  Taxes". Every
            // other native-collection parser in this crate
            // (agent_voucher_parse.rs, agent_change_parse.rs,
            // agent_company_checkpoint.rs, source_draft_xml.rs) already
            // handles this event; the lab read-back path did not.
            Ok(quick_xml::events::Event::GeneralRef(reference)) => {
                buffer.push(
                    &decoded_agent_reference(reference)
                        .map_err(|code| code.as_str().to_string())?,
                );
            }
            // And the same CDATA gap: a scalar split across a CDATA section
            // read back short, silently. All three event kinds feed one buffer.
            Ok(quick_xml::events::Event::CData(text)) => {
                buffer.push(&text);
            }
            Ok(quick_xml::events::Event::Empty(_)) => buffer.abandon(),
            Ok(quick_xml::events::Event::End(event)) => {
                let end = event.name().as_ref().to_ascii_uppercase();
                // `path` still holds the closing element, so its parent chain
                // names the row the field belongs to.
                if let Some((field, value)) = buffer.close(&end) {
                    let parent = &path[..path.len().saturating_sub(1)];
                    if parent == ENTRY_PREFIX {
                        if let Some(row) = entry.as_mut() {
                            append_agent_text(row, &field, value);
                        }
                    } else if parent == VOUCHER_PREFIX {
                        if let Some(row) = voucher.as_mut() {
                            append_agent_text(row, &field, value);
                        }
                    }
                }
                if end == "ALLLEDGERENTRIES.LIST" && path.as_slice() == ENTRY_PREFIX {
                    if let Some(row) = entry.take() {
                        entries.push((
                            row.get("LEDGERNAME").cloned().unwrap_or_default(),
                            row.get("ISDEEMEDPOSITIVE").cloned().unwrap_or_default(),
                            row.get("AMOUNT").cloned().unwrap_or_default(),
                        ));
                    }
                }
                if end == "VOUCHER" && path.as_slice() == VOUCHER_PREFIX {
                    if let Some(row) = voucher.take() {
                        rows.push(ObservedVoucher {
                            date: row.get("DATE").cloned().unwrap_or_default(),
                            voucher_number: row.get("VOUCHERNUMBER").cloned(),
                            voucher_type: row.get("VOUCHERTYPENAME").cloned(),
                            narration: row.get("NARRATION").cloned(),
                            is_cancelled: row.get("ISCANCELLED").map(String::as_str) == Some("Yes"),
                            ledger_entries: entries.clone(),
                        });
                        entries.clear();
                    }
                }
                if path.pop().as_deref() != Some(end.as_str()) {
                    return Err(ReadCode::ReadProtocolInvalid.as_str().to_string());
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return Err(ReadCode::ReadProtocolInvalid.as_str().to_string()),
        }
    }
    Ok(rows)
}

fn narration_marker(narration: Option<&str>) -> Option<String> {
    let text = narration?;
    let start = text.rfind("[BRIDGE-LAB:")?;
    let rest = &text[start + "[BRIDGE-LAB:".len()..];
    let end = rest.find(']')?;
    Some(rest[..end].to_string())
}

/// The narration Tally stored with this module's own `[BRIDGE-LAB:...]`
/// attribution suffix (added at write time by `narration_with_marker`)
/// stripped back off -- the counterpart to `narration_marker`, and the
/// third alternate identity key `voucher_already_verified` checks below.
///
/// It exists because every voucher this rehearsal posted **before** the
/// 2026-09-14 `lab_marker_id` fix carries a marker derived from a fresh
/// `Uuid::new_v4()` minted at write time, not from `source_guid` -- so for
/// those vouchers the marker can never be recomputed and compared on a
/// later resume, and `marker_matches` below is permanently false. The
/// plain narration text is not in that position: it is not among the
/// fields protocol reference §12a.4 records Tally rewriting,
/// so it survives a write byte-for-byte, and this book's narration values
/// each carry a UPI/RTGS transaction reference or equivalent, so a
/// same-day same-type same-content collision on text alone is a materially
/// smaller risk than the bare `(type, date, amount)` tuple the comment on
/// `voucher_already_verified` originally warned about (no narration at
/// all).
fn narration_text(narration: Option<&str>) -> Option<String> {
    let text = narration?;
    let body = match text.rfind("[BRIDGE-LAB:") {
        Some(idx) => &text[..idx],
        None => text,
    };
    let trimmed = body.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Deterministic per-voucher identity marker, embedded into every write's
/// narration via `narration_with_marker` and recomputed here on any later
/// precheck or readback -- **not** a fresh random id per write attempt
/// (the pre-2026-09-14 behaviour: `Uuid::new_v4()` per batch, discarded
/// once the call returns, so it could never be reconstructed and left this
/// marker path permanently dead in practice). Derived from `source_guid`
/// alone so a resume, run from any process at any later time, recomputes
/// the exact same marker Tally is holding.
fn lab_marker_id(source_guid: &str) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_OID, source_guid.as_bytes())
}

/// A voucher counts as already-posted-and-verified for a resume pre-check
/// on (type, date, ledger lines) plus at least one of three alternate
/// identity keys: the book's own `voucher_number`, this module's
/// deterministic narration marker, or the plain narration text (see
/// `narration_text` for why a third key is needed).
///
/// `voucher_number` alone is not durable: TallyPrime silently reassigns it
/// to its own per-voucher-type sequential series on Create, not the value
/// supplied (protocol reference §9.8 records the supplied number being
/// discarded under automatic numbering). That the new numbers follow the
/// **receipt** order is UNVERIFIED here: it was seen in lab runs on both
/// Education and licensed builds that this repository does not record.
/// The 2026-09-14 rehearsal hit exactly this: batch 1 posted two same-date groups
/// (Payment 20250518 #98-106, Contra 20250609 #9-11) whose supplied
/// numbers were NOT in ascending numeric order in the request (a separate,
/// now-fixed bug -- the batch sort compared `voucher_number` as a string,
/// so "100" sorted before "98"), so Tally's receipt-order renumbering
/// landed on different values than the book's own numbers for 11 of the
/// 100 vouchers, even though every field Tally stores was otherwise
/// correct. Content alone (date/ledger/amount) is still not sufficient on
/// its own, per §9.3: a book can hold a recurring same-day payment with an
/// identical `(type, date, amount)` tuple and no narration to disambiguate
/// it -- so at least one of the three identity keys above is always
/// required before the ledger-line comparison runs.
fn voucher_already_verified(expected: &BookVoucher, observed: &[ObservedVoucher]) -> bool {
    // Compare in Tally's own wire form: `normalized_date` accepts the book
    // model's date (which may or may not already be YYYYMMDD) and the
    // observed row is always already in that form; the ledger amount must be
    // the *signed* wire amount (§9.13's Dr-negative convention), since
    // book.json stores an unsigned magnitude plus a side.
    let expected_date = normalized_date(&expected.date)
        .map(|date| date.as_str().to_string())
        .unwrap_or_else(|_| expected.date.clone());
    let expected_marker = lab_marker_id(&expected.source_guid).to_string();
    let expected_narration_text = narration_text(expected.narration.as_deref());
    observed.iter().any(|row| {
        if row.is_cancelled {
            return false;
        }
        if row.voucher_type.as_deref() != Some(expected.voucher_type.as_str()) {
            return false;
        }
        if row.date != expected_date {
            return false;
        }
        let number_matches =
            expected.voucher_number.is_some() && row.voucher_number == expected.voucher_number;
        let marker_matches =
            narration_marker(row.narration.as_deref()).as_deref() == Some(expected_marker.as_str());
        let narration_matches = expected_narration_text.is_some()
            && narration_text(row.narration.as_deref()) == expected_narration_text;
        if !number_matches && !marker_matches && !narration_matches {
            return false;
        }
        expected.ledger_lines.iter().all(|line| {
            let expected_signed = signed_wire_amount(&line.side, &line.amount);
            row.ledger_entries.iter().any(|(ledger, is_dr, amount)| {
                ledger == &line.ledger
                    && ((line.side == "Dr") == (is_dr == "Yes"))
                    && amounts_equal(amount, &expected_signed)
            })
        })
    })
}

/// Per-voucher mismatch detail for an unverified book voucher: which
/// observed voucher (if any) is the closest candidate, and exactly which
/// fields differ from what the book expects. Used by `lab_import_vouchers`
/// to report actionable detail instead of only a batch-level count, per
/// the 2026-09-14 rehearsal stop (`readback_mismatch`, no field-level
/// detail available at all).
fn voucher_mismatch_detail(expected: &BookVoucher, observed: &[ObservedVoucher]) -> Value {
    let expected_date = normalized_date(&expected.date)
        .map(|date| date.as_str().to_string())
        .unwrap_or_else(|_| expected.date.clone());
    let expected_marker = lab_marker_id(&expected.source_guid).to_string();
    let expected_narration_text = narration_text(expected.narration.as_deref());
    let expected_number = expected.voucher_number.as_deref().unwrap_or("(none)");

    // The population this voucher could be hiding inside under a
    // Tally-reassigned VOUCHERNUMBER: same voucher type, same date.
    let candidates: Vec<&ObservedVoucher> = observed
        .iter()
        .filter(|row| {
            !row.is_cancelled
                && row.voucher_type.as_deref() == Some(expected.voucher_type.as_str())
                && row.date == expected_date
        })
        .collect();

    if candidates.is_empty() {
        return json!({
            "source_guid": expected.source_guid,
            "field": "presence",
            "expected": format!("{} #{} on {}", expected.voucher_type, expected_number, expected_date),
            "observed": "no voucher of this type was found on this date on readback",
        });
    }

    // Best candidate: prefer an exact narration-text match (the field this
    // codebase's own findings say survives every Tally rewrite), then the
    // one whose ledger lines overlap the book's the most.
    let best = *candidates
        .iter()
        .max_by_key(|row| {
            let narration_hit = expected_narration_text.is_some()
                && narration_text(row.narration.as_deref()) == expected_narration_text;
            let ledger_hits = expected
                .ledger_lines
                .iter()
                .filter(|line| {
                    let expected_signed = signed_wire_amount(&line.side, &line.amount);
                    row.ledger_entries.iter().any(|(ledger, is_dr, amount)| {
                        ledger == &line.ledger
                            && ((line.side == "Dr") == (is_dr == "Yes"))
                            && amounts_equal(amount, &expected_signed)
                    })
                })
                .count();
            (narration_hit, ledger_hits)
        })
        .expect("candidates is non-empty, checked above");

    let mut fields = Vec::new();
    let observed_number = best.voucher_number.as_deref().unwrap_or("(none)");
    if expected_number != observed_number {
        fields.push(json!({
            "field": "voucher_number",
            "expected": expected_number,
            "observed": observed_number,
        }));
    }
    let observed_marker = narration_marker(best.narration.as_deref());
    if observed_marker.as_deref() != Some(expected_marker.as_str()) {
        fields.push(json!({
            "field": "narration_marker",
            "expected": expected_marker,
            "observed": observed_marker.unwrap_or_else(|| "(none)".to_string()),
        }));
    }
    let observed_narration_text = narration_text(best.narration.as_deref());
    if observed_narration_text != expected_narration_text {
        fields.push(json!({
            "field": "narration_text",
            "expected": expected_narration_text.clone().unwrap_or_default(),
            "observed": observed_narration_text.unwrap_or_default(),
        }));
    }
    for line in &expected.ledger_lines {
        let expected_signed = signed_wire_amount(&line.side, &line.amount);
        let found = best.ledger_entries.iter().any(|(ledger, is_dr, amount)| {
            ledger == &line.ledger
                && ((line.side == "Dr") == (is_dr == "Yes"))
                && amounts_equal(amount, &expected_signed)
        });
        if !found {
            fields.push(json!({
                "field": format!("ledger_line[{}]", line.ledger),
                "expected": format!("{} {}", line.side, line.amount),
                "observed": best
                    .ledger_entries
                    .iter()
                    .map(|(l, dr, a)| format!("{l} {dr} {a}"))
                    .collect::<Vec<_>>()
                    .join(", "),
            }));
        }
    }

    json!({
        "source_guid": expected.source_guid,
        "candidate_observed_voucher_number": best.voucher_number,
        "field_mismatches": fields,
    })
}

/// Sort key placing vouchers into date-ordered batches, `voucher_number`
/// compared **numerically** when it parses as an integer. The original code
/// compared `voucher_number` as a plain `&str`, so for one date "100"
/// sorted before "98" -- a batch is posted to Tally in THIS order, and
/// TallyPrime auto-numbers Payment/Receipt/Contra instead of using the
/// supplied `VOUCHERNUMBER` (protocol reference §12a.4 row 6, §9.8); if it
/// does so in receipt order (UNVERIFIED here, see `voucher_number` above), a
/// scrambled posting order produces Tally-assigned numbers that no longer
/// line up with the book's own numbers. This is what actually produced the 2026-09-14 rehearsal's
/// 11 batch-1 mismatches: two same-date groups (Payment 20250518 #98-106,
/// Contra 20250609 #9-11) whose numbers cross a power-of-10 boundary were
/// sent out of numeric order. A non-numeric or missing `voucher_number`
/// falls back to a string compare against its own kind so it still sorts
/// deterministically, just not interleaved with numeric ones by value.
fn voucher_sort_key(voucher: &BookVoucher) -> (&str, Option<i64>, &str) {
    let raw = voucher.voucher_number.as_deref().unwrap_or("");
    (voucher.date.as_str(), raw.parse::<i64>().ok(), raw)
}

// ---------------------------------------------------------------------------
// lab_import_vouchers
// ---------------------------------------------------------------------------

pub(in crate::agent) async fn lab_import_vouchers(
    server: &Server,
    args: &Value,
) -> Result<ToolOutcome, ToolFailure> {
    let mut vouchers: Vec<BookVoucher> = parse_book_value(args, "vouchers", "vouchers")?;
    vouchers.sort_by(|a, b| voucher_sort_key(a).cmp(&voucher_sort_key(b)));
    let guid = required_string(args, "company_guid")?;
    let start_batch = arg_usize(args, "start_batch", 0)?;

    let (_company, identity, mut evidence) = admit_lab_target(server).await?;
    if !identity_matches_requested_guid(&identity, guid) {
        return Err(
            ToolFailure::from(LabImportCode::TargetCompanyMismatch.as_str().to_string())
                .with_prior_evidence(evidence),
        );
    }

    let mut batch_reports = Vec::new();
    let batch_count = vouchers.len().div_ceil(MAX_VOUCHER_BATCH);
    let mut stopped_at: Option<usize> = None;

    for batch_index in start_batch..batch_count {
        let (_company, identity, admit_evidence) = admit_lab_target(server).await?;
        evidence = combine_evidence(evidence.clone(), admit_evidence);

        let start = batch_index * MAX_VOUCHER_BATCH;
        let end = (start + MAX_VOUCHER_BATCH).min(vouchers.len());
        let batch = &vouchers[start..end];
        // The window's dates go into a `$$Date:"…"` literal, so a voucher
        // date that is not a date is refused before anything is read (#861).
        let window_date = |voucher: Option<&BookVoucher>| {
            bridge_tally_core::TallyDate::parse(voucher.map(|v| v.date.clone()).unwrap_or_default())
                .map_err(|_| {
                    ToolFailure::from(ReadCode::InvalidDate.as_str().to_string())
                        .with_prior_evidence(evidence.clone())
                })
        };
        let from = window_date(batch.first())?;
        let to = window_date(batch.last())?;

        // Resume pre-check (§9.3/§12a's discipline): never blind-retry. Read
        // the window this batch would occupy and check every voucher against
        // it before sending anything.
        let probe_request = lab_voucher_window_read(identity.display_name(), &from, &to)
            .map_err(ToolFailure::from)?;
        let (probe_xml, probe_evidence) = lab_post_read(
            server,
            &identity,
            "lab_import_vouchers.precheck",
            probe_request,
        )
        .await?;
        evidence = combine_evidence(evidence.clone(), probe_evidence);
        let observed = parse_voucher_readback_nested(&probe_xml)
            .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;

        let source_guids: Vec<&str> = batch.iter().map(|v| v.source_guid.as_str()).collect();
        let verified_count = batch
            .iter()
            .filter(|v| voucher_already_verified(v, &observed))
            .count();
        if verified_count == batch.len() {
            batch_reports.push(json!({
                "batch": batch_index, "count": batch.len(), "state": "already_verified", "posted": false,
                "source_guids": source_guids,
            }));
            continue;
        }
        if verified_count > 0 {
            // Partial match on an uncertain prior attempt: stop rather than
            // guess which subset is safe to resend. Returned immediately
            // below, so this batch never reaches `stopped_at`'s summary use.
            let mismatch_details: Vec<Value> = batch
                .iter()
                .filter(|v| !voucher_already_verified(v, &observed))
                .map(|v| voucher_mismatch_detail(v, &observed))
                .collect();
            batch_reports.push(json!({
                "batch": batch_index, "count": batch.len(), "state": "partially_verified_uncertain",
                "verified": verified_count, "posted": false,
                "mismatch_details": mismatch_details,
            }));
            return Err(ToolFailure::from(
                LabImportCode::BatchPartiallyVerifiedUncertain
                    .as_str()
                    .to_string(),
            )
            .with_prior_evidence(evidence));
        }

        // Deterministic, not `Uuid::new_v4()`: the marker embedded here must
        // be reconstructible from `source_guid` alone on a later precheck or
        // readback (this run's or a resumed one's) -- see `lab_marker_id`.
        let attribution_ids: Vec<Uuid> = batch
            .iter()
            .map(|v| lab_marker_id(&v.source_guid))
            .collect();
        let xml = render_voucher_batch_xml(identity.company_name(), batch, &attribution_ids)
            .map_err(ToolFailure::from)?;
        let (response, post_evidence) =
            post_lab_batch(server, &identity, "lab_import_vouchers.write", xml).await?;
        evidence = combine_evidence(evidence.clone(), post_evidence);
        let outcome = bridge_tally_protocol::parse_import_outcome(&response)
            .map_err(|_| ToolFailure::from(LabImportCode::ResponseInvalid.as_str().to_string()))?;
        let counters = outcome.counters();

        if tally_rejected(counters) {
            // Same explicit-rejection reporting as lab_import_masters: a
            // read-back after this can only ever say "not found", so report
            // the rejection itself, with any LINEERROR text, and stop.
            batch_reports.push(json!({
                "batch": batch_index,
                "count": batch.len(),
                "state": "tally_rejected",
                "counters": tally_import_counters_json(counters),
                "tally_line_errors": outcome.tally_line_errors(),
                "tally_line_errors_omitted": outcome.tally_line_errors_omitted(),
                "posted": true,
                "source_guids": source_guids,
            }));
            stopped_at = Some(batch_index);
            break;
        }

        let clean = counters.is_clean_success_for(batch.len() as u64, 0, 0);

        // Mandatory read-back.
        let (readback_xml, readback_evidence) = lab_post_read(
            server,
            &identity,
            "lab_import_vouchers.readback",
            lab_voucher_window_read(identity.display_name(), &from, &to)
                .map_err(ToolFailure::from)?,
        )
        .await?;
        evidence = combine_evidence(evidence.clone(), readback_evidence);
        let readback = parse_voucher_readback_nested(&readback_xml)
            .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
        let posted_count = batch
            .iter()
            .filter(|v| voucher_already_verified(v, &readback))
            .count();
        let batch_ok = clean && posted_count == batch.len();
        let mismatch_details: Vec<Value> = if batch_ok {
            Vec::new()
        } else {
            batch
                .iter()
                .filter(|v| !voucher_already_verified(v, &readback))
                .map(|v| voucher_mismatch_detail(v, &readback))
                .collect()
        };

        batch_reports.push(json!({
            "batch": batch_index,
            "count": batch.len(),
            "counters_clean": clean,
            "verified_on_readback": posted_count,
            "state": if batch_ok { "posted_verified" } else { "readback_mismatch" },
            "posted": true,
            "source_guids": source_guids,
            "mismatch_details": mismatch_details,
        }));
        if !batch_ok {
            stopped_at = Some(batch_index);
            break;
        }
    }

    let ok = stopped_at.is_none();
    Ok(ToolOutcome {
        payload: json!({"result": {
            "ok": ok,
            "total_vouchers": vouchers.len(),
            "batch_count": batch_count,
            "batches": batch_reports,
            "stopped_at_batch": stopped_at,
        }}),
        evidence,
        company_guid: Some(guid.to_string()),
        truncated: false,
    })
}

// ---------------------------------------------------------------------------
// Shared write-path helper
// ---------------------------------------------------------------------------

async fn post_lab_batch(
    server: &Server,
    identity: &VerifiedCompanyIdentity,
    tool: &str,
    xml: String,
) -> Result<(String, Evidence), ToolFailure> {
    let posted = server
        .runtime
        .post_lab_import(server.tally_config(), xml.clone())
        .await;
    // Whatever the outcome, the book may have changed (#630).
    server.drop_listing_snapshots(identity.company_guid());
    let (body, runtime_evidence) =
        posted.map_err(|error| ToolFailure::from_runtime("lab_import_post_failed", error))?;
    let evidence = evidence_from_runtime_read(runtime_evidence);
    persist_lab_exchange(server, tool, &xml, &body)
        .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?;
    Ok((body, evidence))
}

#[cfg(test)]
#[path = "agent_lab_import_tests.rs"]
mod tests;
