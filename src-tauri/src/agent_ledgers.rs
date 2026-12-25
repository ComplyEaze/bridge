//! Ledgers for the local MCP adapter.
use crate::tally::connection::ComplianceRead;
use crate::tally::runtime::MastersKind;
use bridge_tally_core::TallyDate;
use bridge_tally_protocol::group_ancestry::{AncestryChain, AncestryGap, GroupIndex};
use bridge_tally_protocol::gst_registration::GstRegistrationHistory;
use bridge_tally_protocol::PartyLedgerMasterFields;

use super::failure_code::{ArgumentRefusal, FailureCode, LedgerMastersCode, ListingSnapshotCode};
use super::*;

/// The `group` filter's match scope. `Immediate` is the tool's original,
/// still-default behaviour (match the ledger's own `PARENT` exactly); it is
/// unchanged for every existing caller. `Ancestry` is new and opt-in: it
/// matches when `group` names *any* group in the ledger's resolved ancestry
/// chain, not only the nearest one — e.g. a `group_scope: "ancestry"` filter
/// for `"Loans (Liability)"` also admits a ledger whose immediate parent is
/// `"Bank OD A/c"`, because that group's own ancestry reaches `"Loans
/// (Liability)"`. A gap in a ledger's chain never counts as a match: an
/// unresolved tail must never be silently guessed into agreement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupScope {
    Immediate,
    Ancestry,
}

fn group_scope(args: &Value) -> Result<GroupScope, ArgumentRefusal> {
    match optional_string(args, "group_scope")?.as_deref() {
        None | Some("immediate") => Ok(GroupScope::Immediate),
        Some("ancestry") => Ok(GroupScope::Ancestry),
        Some(_) => Err(ArgumentRefusal::Invalid("group_scope")),
    }
}

/// The gap variant as a stable, caller-facing string. Kept separate from
/// `Debug` so the wire vocabulary does not silently change if the enum's
/// variant names or ordering do.
fn ancestry_gap_code(gap: AncestryGap) -> &'static str {
    match gap {
        AncestryGap::NoParent => "no_parent",
        AncestryGap::ReachedRoot => "reached_root",
        AncestryGap::GroupAbsent => "group_absent",
        AncestryGap::GroupNameRepeated => "group_name_repeated",
        AncestryGap::ReservedNameMissing => "reserved_name_missing",
        AncestryGap::Cycle => "cycle",
        AncestryGap::Exhausted => "exhausted",
    }
}

/// One ledger's `compliance` object: the master fields as serialised, with the
/// party names marked. `gst_details` and `mailing_details` are in the object only
/// when the caller asked for them (`include_gst_details`,
/// `include_mailing_details`): without the flag no request asks for the list, so
/// every row would carry `{"observation":"not_observed"}` (bridge#1520). They are
/// removed here and not on the type, because a read that asked for one must report
/// "asked, none returned" as `not_observed`.
fn compliance_json(
    fields: PartyLedgerMasterFields,
    gst_details: bool,
    mailing_details: bool,
) -> Value {
    let mut compliance = serde_json::to_value(fields).unwrap_or_default();
    if let Value::Object(object) = &mut compliance {
        if !gst_details {
            object.remove("gst_details");
        }
        if !mailing_details {
            object.remove("mailing_details");
        }
    }
    mark_compliance_party_names(compliance)
}

/// Renders one ledger's resolved ancestry for the wire. `hops` is always the
/// true resolved prefix -- never padded past where resolution stopped -- and
/// `complete`/`gap` say plainly whether the caller is looking at the whole
/// chain or an incomplete one. A tax-classification caller must check
/// `complete` before treating `chain` as exhaustive.
fn ancestry_json(chain: &AncestryChain) -> Value {
    json!({
        "chain": chain.hops.iter().map(|hop| json!({
            "name": hop.name,
            "reserved_name": hop.reserved_name,
        })).collect::<Vec<_>>(),
        "complete": chain.is_complete(),
        "gap": chain.gap.map(ancestry_gap_code),
    })
}

/// A party's GSTIN on one date, where it came from, and both sources as read
/// (bridge#624). The dated registration history decides `gstin`; the flat
/// `PARTYGSTIN` decides it only when the history holds no entries, and never
/// beside an unreadable history. Which source Tally treats as authoritative
/// when they differ is unmeasured, so both are reported and a difference is
/// flagged rather than resolved.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PartyGstin {
    pub(super) gstin: Option<String>,
    pub(super) status: &'static str,
    /// The in-force entry's `GSTREGISTRATIONTYPE`, so "Regular with no GSTIN"
    /// is not read as unregistered.
    pub(super) registration_type: Option<String>,
    flat: Option<String>,
    /// The flat field names a GSTIN and a readable history says something
    /// else on that date: another GSTIN, or none.
    pub(super) sources_disagree: bool,
}

/// The row keys a [`PartyGstin`] answer is reported under.
fn party_gstin_fields(gstin: PartyGstin, as_of: &str) -> serde_json::Map<String, Value> {
    let Value::Object(fields) = json!({
        "party_gstin": gstin.gstin,
        "party_gstin_status": gstin.status,
        "party_gstin_registration_type": gstin.registration_type,
        "party_gstin_as_of": as_of,
        "party_gstin_flat": gstin.flat,
        "gstin_sources_disagree": gstin.sources_disagree,
    }) else {
        unreachable!("a json object literal")
    };
    fields
}

pub(super) fn party_gstin_on(
    flat: Option<&str>,
    history: &GstRegistrationHistory,
    as_of: &str,
) -> PartyGstin {
    // `flat` is the field as returned, so an explicit `<PARTYGSTIN/>` is
    // `Some("")`: reported as read, but it names no GSTIN.
    let named = flat.filter(|value| !value.is_empty()).map(str::to_string);
    let flat = flat.map(str::to_string);
    let from_flat = |named: Option<String>, flat: Option<String>| PartyGstin {
        status: if named.is_some() {
            "flat_field"
        } else {
            "not_reported"
        },
        gstin: named,
        registration_type: None,
        flat,
        sources_disagree: false,
    };
    match history {
        GstRegistrationHistory::Unreadable { .. } => PartyGstin {
            gstin: None,
            status: "history_unreadable",
            registration_type: None,
            flat,
            sources_disagree: false,
        },
        GstRegistrationHistory::Entries { entries } if !entries.is_empty() => {
            let in_force = history.in_force(as_of);
            let gstin = in_force.and_then(|entry| entry.gstin.clone());
            PartyGstin {
                status: if gstin.is_some() {
                    "in_force"
                } else {
                    "no_gstin_in_force"
                },
                registration_type: in_force.and_then(|entry| entry.registration_type.clone()),
                sources_disagree: named.is_some() && named != gstin,
                gstin,
                flat,
            }
        }
        GstRegistrationHistory::Entries { .. } | GstRegistrationHistory::NotObserved => {
            from_flat(named, flat)
        }
    }
}

/// Whether `group` matches this ledger under the requested scope. `parent` is
/// the ledger's own observed `PARENT`, matched exactly under either scope --
/// this is the tool's original behaviour and stays the whole answer under
/// `GroupScope::Immediate`. `hop_names` (every group name in the ledger's
/// resolved ancestry chain, nearest first) is consulted only under
/// `GroupScope::Ancestry`, and only past that immediate-parent check. A gap
/// in the chain simply means `hop_names` ends early: an unresolved tail is
/// never guessed into a match.
fn group_matches(
    scope: GroupScope,
    group: &str,
    parent: Option<&str>,
    hop_names: &[String],
) -> bool {
    parent == Some(group)
        || (scope == GroupScope::Ancestry && hop_names.iter().any(|name| name == group))
}

/// At most this many sub-group names are listed in a filter report. The
/// report is not paged with the rows, so it is bounded where it is built;
/// `group_count` still says how many there were.
const EXCLUDED_SUBGROUPS_NAMED: usize = 20;

/// Applies the `group` filter to rendered rows and reports what it left out
/// (#631), so a narrower answer than "the ledgers in this group" is never
/// silent. Each row's `parent` is the exact returned text the ancestry walk
/// starts from.
///
/// * `excluded_subgroup_ledgers`: rows whose resolved chain reaches `group`
///   through a sub-group, which the immediate scope does not match. Always
///   zero under ancestry scope, which admits them.
/// * `unresolved_ancestry_ledgers`: rows not admitted whose chain stops (a
///   gap) before reaching `group`; Bridge cannot say whether they sit under
///   it, so they are counted rather than treated as outside. The count is
///   book-wide: a gap in a subtree unrelated to `group` is counted too,
///   because Bridge cannot tell whether `group` lies above the point where
///   the walk stopped.
fn apply_group_filter<Row: std::borrow::Borrow<Value>>(
    rows: &mut Vec<Row>,
    scope: GroupScope,
    group: &str,
    index: &GroupIndex,
) -> Value {
    let mut excluded = 0usize;
    let mut excluded_groups = std::collections::BTreeSet::new();
    let mut unresolved = 0usize;
    rows.retain(|row| {
        let parent = row.borrow()["parent"].as_str();
        let chain = index.ancestry_chain(parent);
        let hop_names = chain
            .hops
            .iter()
            .map(|hop| hop.name.clone())
            .collect::<Vec<_>>();
        if group_matches(scope, group, parent, &hop_names) {
            return true;
        }
        match parent {
            Some(parent) if hop_names.iter().any(|name| name == group) => {
                excluded += 1;
                excluded_groups.insert(parent.to_string());
            }
            _ if !chain.is_complete() => unresolved += 1,
            _ => {}
        }
        false
    });
    json!({
        "group": group,
        "scope": match scope {
            GroupScope::Immediate => "immediate",
            GroupScope::Ancestry => "ancestry",
        },
        "excluded_subgroup_ledgers": {
            "count": excluded,
            "group_count": excluded_groups.len(),
            "groups": excluded_groups.into_iter().take(EXCLUDED_SUBGROUPS_NAMED).collect::<Vec<_>>(),
        },
        "unresolved_ancestry_ledgers": unresolved,
    })
}

fn basic_row(ledger: TallyLedger, opening_as_of: &TallyDate) -> Value {
    json!({
        "name": party_name(ledger.name),
        "parent": ledger.parent.returned_text(),
        "opening_balance": ledger.opening_balance,
        "opening_balance_as_of": opening_as_of,
    })
}

/// At most this many excluded ledgers are named; `count` covers them all.
/// The list is not paged with the rows, so it is bounded where it is built.
const EXCLUDED_LEDGERS_NAMED: usize = 20;

/// The foreign-currency ledgers a read left out: how many, and the first
/// [`EXCLUDED_LEDGERS_NAMED`] with their currency. A ledger name is party
/// data and is marked for redaction like every row's name.
fn excluded_ledgers_json(
    foreign: &[bridge_tally_protocol::native_outstandings::ForeignCurrencyLedger],
) -> Value {
    json!({
        "count": foreign.len(),
        "ledgers": foreign
            .iter()
            .take(EXCLUDED_LEDGERS_NAMED)
            .map(|ledger| json!({
                "ledger": party_name(ledger.ledger.clone()),
                "currency": ledger.currency,
            }))
            .collect::<Vec<_>>(),
    })
}

/// The base-currency ledgers a read left out because a balance of theirs is a
/// currency composite: how many, the reason, and the first
/// [`EXCLUDED_LEDGERS_NAMED`], each marked for redaction as party data.
fn mixed_ledgers_json(mixed: &[String]) -> Value {
    json!({
        "count": mixed.len(),
        "reason": "mixed_currency_movement",
        "ledgers": mixed
            .iter()
            .take(EXCLUDED_LEDGERS_NAMED)
            .map(|ledger| party_name(ledger.clone()))
            .collect::<Vec<_>>(),
    })
}

/// What a ledger listing reports besides its rows: for a book with several
/// Currency masters, that some ledgers were set aside and which (bridge#551);
/// otherwise nothing. Held in the listing's snapshot, so a page served from it
/// reports the same (#630).
fn currency_scope_frame(
    foreign: &[bridge_tally_protocol::native_outstandings::ForeignCurrencyLedger],
    mixed: &[String],
) -> Value {
    if foreign.is_empty() && mixed.is_empty() {
        return Value::Null;
    }
    json!({
        "ledgers_scope": "base_currency_ledgers_only",
        "foreign_currency_ledgers_excluded": excluded_ledgers_json(foreign),
        "base_currency_ledgers_mixed_excluded": mixed_ledgers_json(mixed),
    })
}

/// Adds to a listing's frame, when a census counted the book (#679), whether its
/// count was checked against the company's own ledger count (#938): `matched`,
/// `company_count_lower` (Tally's count is below the census's: the read went on)
/// or `unavailable` (Tally's answer carried no count, so the check did not run).
/// Nothing is added when no census ran.
fn count_cross_check_frame(
    frame: Value,
    check: Option<crate::tally::connection::CountCrossCheck>,
) -> Value {
    let Some(check) = check else {
        return frame;
    };
    let mut frame = match frame {
        Value::Object(frame) => frame,
        _ => serde_json::Map::new(),
    };
    frame.insert(
        "ledger_count_cross_check".to_owned(),
        json!({"status": check.code()}),
    );
    Value::Object(frame)
}

/// The caller's `as_of`, the date `party_gstin` is read as of (bridge#653);
/// `None` leaves it to the Bridge host's date, taken where the rows are built.
/// `as_of` selects only the GSTIN, so it is refused unless fields=compliance
/// rather than left to be read as the opening-balance date, which
/// `opening_balance_as_of` reports on its own.
fn requested_gstin_as_of(args: &Value) -> Result<Option<String>, ArgumentRefusal> {
    let Some(as_of) = optional_string(args, "as_of")? else {
        return Ok(None);
    };
    let fields = optional_string(args, "fields")?.unwrap_or_else(|| "basic".to_string());
    if !ledger_master_fields(&fields)? {
        return Err(FailureCode::from(LedgerMastersCode::AsOfRequiresCompliance).into());
    }
    normalized_date(&as_of)
        .map(|date| Some(date.as_str().to_string()))
        .map_err(|code| FailureCode::from(code).into())
}

/// Whether the caller asked for each ledger's dated GST details
/// (`include_gst_details`, default false). They are read only with
/// fields=compliance, so the flag is refused with any other `fields` rather
/// than quietly ignored: a caller who asked for rates must not read a result
/// without them as if none existed.
fn requested_gst_details(args: &Value) -> Result<bool, ArgumentRefusal> {
    let Some(include) = optional_bool(args, "include_gst_details")? else {
        return Ok(false);
    };
    let fields = optional_string(args, "fields")?.unwrap_or_else(|| "basic".to_string());
    if include && !ledger_master_fields(&fields)? {
        return Err(FailureCode::from(LedgerMastersCode::GstDetailsRequiresCompliance).into());
    }
    Ok(include)
}

/// Whether the caller asked for each ledger's dated mailing details
/// (`include_mailing_details`, default false): address lines, PIN code, state and
/// country, with their dates. Like the GST details they are read only with
/// fields=compliance, so the flag is refused with any other `fields`, and not
/// together with `include_gst_details`: the request naming both has not been
/// captured live (bridge#1490).
fn requested_mailing_details(args: &Value, gst_details: bool) -> Result<bool, ArgumentRefusal> {
    let Some(include) = optional_bool(args, "include_mailing_details")? else {
        return Ok(false);
    };
    let fields = optional_string(args, "fields")?.unwrap_or_else(|| "basic".to_string());
    if include && !ledger_master_fields(&fields)? {
        return Err(FailureCode::from(LedgerMastersCode::MailingDetailsRequiresCompliance).into());
    }
    if include && gst_details {
        return Err(
            FailureCode::from(LedgerMastersCode::MailingDetailsWithGstDetailsNotCaptured).into(),
        );
    }
    Ok(include)
}

/// What a result with `include_mailing_details` says about the rows it adds.
const MAILING_DETAILS_LIMITATIONS: [&str; 2] = [
    "compliance.mailing_details holds each ledger's dated mailing details as Tally sent them: every entry with its date, mailing name, address lines, PIN code, state and country, oldest first; the flat address, pin_code and state fields can be empty for a party that holds an address here. Under mask_parties the mailing name, every address line and the flat address are shortened like a party name; the PIN code, state and country are returned under every mode.",
    "Measured on one synthetic book, eight ledgers: TallyPrime 7.1 Silver with one party holding one dated entry, and TallyPrime 7.2 with that party holding two; three or more entries, an entry with no date, a book of many populated parties and other releases are not measured. The read is admitted at 5,000 bytes a ledger instead of 3,750, above the largest row measured (4,902 bytes: a party with two short dated entries), not a bound; a populated party with two entries is larger; a large book may be read in more parts or refused as too large.",
];

/// What a result with `include_gst_details` says about the rows it adds, so
/// that a caller does not read more into them than the one capture behind
/// them shows.
const GST_DETAILS_LIMITATIONS: [&str; 6] = [
    "compliance.gst_details holds Tally's ledger-level GST details as sent, per dated entry and state row; a rate is absent (the element was missing), empty, zero or a value, four different observations that are never merged.",
    "HSN/SAC and type of supply are not returned because no capture shows them; the place of supply is in the registration history (compliance.gst_registrations), not here; slab rates are only flagged (slab_rates_present), not read; other_content_skipped says an entry held content that was not read.",
    "A state_name or valuation_type that starts with U+FFFD and #4; is a Tally reserved value (written &#4; on the wire), kept as the parser returned it.",
    "ineligible_itc is Tally's GSTINELIGIBLEITC as sent under its own name: true for Yes, false for No, null when the element is absent. It is an ineligibility flag where measured: on one ledger under Purchase Accounts, with a keyed history row, the screen's Eligible for Input Tax Credit Yes read as the element absent and its No as Yes (PARTIAL: one synthetic book, one release, one ledger, one dated entry; this book is not the 14-ledger one below). Do not read true as eligible. A Yes on any other ledger says nothing either way: the Sales ledgers of one captured book carry a Yes on their keyed entries, and Tally's own default entry (source As per Company/Group) carries one with no keyed No; neither was read against the screen. With several dated entries, read the one in force on the date.",
    "Measured on one 14-ledger lab book of TallyPrime 7.1 Silver; this was not yet run through this tool on a live Tally.",
    "The read is admitted at 8,000 bytes a ledger instead of 3,750, a margin over the one capture (a ledger with an empty list 2,138 to 2,704 bytes; one dated entry 5,248 to 5,394; UTF-16 bytes of the ledger's own element), not a measured ratio; a large book may be read in more parts or refused as too large.",
];

/// The frame with the limitations of the details the rows hold added, and
/// unchanged when they hold neither.
fn details_limitations_frame(frame: Value, gst_details: bool, mailing_details: bool) -> Value {
    let limitations: &[&str] = match (gst_details, mailing_details) {
        (true, _) => &GST_DETAILS_LIMITATIONS,
        (false, true) => &MAILING_DETAILS_LIMITATIONS,
        (false, false) => return frame,
    };
    let mut frame = match frame {
        Value::Object(frame) => frame,
        _ => serde_json::Map::new(),
    };
    frame.insert("limitations".to_owned(), json!(limitations));
    Value::Object(frame)
}

/// How long a ledger listing snapshot may serve its continuation pages
/// (#630). A continuation page is served from the snapshot only while the
/// book's extent, including `ALTMSTID` and `ALTVCHID`, is unchanged. A
/// regroup, an opening change, a ledger create or delete, a voucher delete (+2),
/// a cancel and a save with no change each moved a mark in the screen-action
/// table of the protocol reference (§11c.5, one run each); a change that moves
/// neither mark is not seen, so it can leave a continuation page up to this old
/// (the limits are listed in §11c.5 and in the tool text). A first page is
/// always read fresh.
pub(super) const LISTING_SNAPSHOT_TTL: std::time::Duration = std::time::Duration::from_secs(600);

/// The most bytes all listing snapshots may hold together (#630), counted as
/// their rows and frame serialized as JSON plus their groups' names, parents
/// and reserved names. That is a proxy for the memory they take, not a bound
/// on it: a parsed value takes more than its text. The oldest snapshot is
/// dropped first; a listing larger than this is not held.
pub(super) const LISTING_SNAPSHOT_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Which read a listing snapshot holds. A `basic` listing with a `group`
/// filter also holds the group collection, so it is a different read; a
/// trial balance is keyed by its period; a masters listing by its kind; a
/// stock summary by its date; a compliance listing by the date its rows'
/// `party_gstin` was read as of (#653), since that date is rendered into the
/// rows it holds, and by whether the rows hold each ledger's GST details
/// (`include_gst_details`) or mailing details (`include_mailing_details`),
/// which a read without them cannot serve.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ListingKind {
    Basic,
    BasicWithGroups,
    Compliance {
        gstin_as_of: String,
        /// Whether the rows hold each ledger's dated GST details, which a read
        /// without them cannot serve.
        gst_details: bool,
        /// Likewise for the dated mailing details.
        mailing_details: bool,
    },
    TrialBalance {
        from: TallyDate,
        to: TallyDate,
    },
    Masters {
        kind: MastersKind,
    },
    StockSummary {
        as_of: TallyDate,
    },
}

/// A group collection held with a snapshot, and the bytes it counts toward
/// the cap: its names, parents and reserved names.
pub(super) struct HeldGroups {
    index: GroupIndex,
    bytes: usize,
}

impl HeldGroups {
    pub(super) fn build(groups: Vec<bridge_tally_protocol::TallyNamedMaster>) -> Self {
        let bytes = groups
            .iter()
            .map(|group| {
                group.name.len()
                    + group.parent.returned_text().map_or(0, str::len)
                    + group.reserved_name.as_deref().map_or(0, str::len)
            })
            .sum();
        Self {
            index: GroupIndex::build(groups),
            bytes,
        }
    }
}

/// One logical ledger listing, read once by its first page (#630). The rows
/// are unfiltered and unredacted, held in process memory only, never
/// persisted, dropped after the TTL, when a newer first page replaces them,
/// when a write through this server touches the company, or when the byte cap
/// evicts them.
pub(super) struct ListingSnapshot {
    /// Set only by [`ListingSnapshots::hold`], and only on a read it keeps: a read over the byte
    /// cap has none, so no page names a snapshot that a later page could never be served from.
    id: Option<String>,
    /// The whole observed identity: `extent` carries no company number, the one thing that can
    /// tell apart two companies sharing a GUID (reference §9.11b).
    identity: VerifiedCompanyIdentity,
    kind: ListingKind,
    extent: bridge_tally_protocol::outstandings_shared::CompanyBookExtent,
    /// The rows, rendered but unfiltered, unpaged and unredacted.
    pub(super) rows: Arc<Vec<Value>>,
    groups: Option<HeldGroups>,
    /// What a page reports besides its rows (a trial balance's period,
    /// currency and totals); null for a ledger listing.
    pub(super) frame: Value,
    /// What a trial balance read covers, for the headline of every page served
    /// from this snapshot; `None` for a ledger listing.
    pub(super) trial_balance_basis: Option<headline::TrialBalanceBasis>,
    pub(super) evidence: Evidence,
    read_at: String,
    taken: std::time::Instant,
    bytes: usize,
}

impl ListingSnapshot {
    /// A fresh read's snapshot, sized by its rendered rows, frame and groups.
    pub(super) fn new(
        identity: &VerifiedCompanyIdentity,
        kind: ListingKind,
        extent: bridge_tally_protocol::outstandings_shared::CompanyBookExtent,
        rows: Vec<Value>,
        groups: Option<HeldGroups>,
        frame: Value,
        evidence: Evidence,
    ) -> Self {
        let bytes = rows.iter().map(|row| row.to_string().len()).sum::<usize>()
            + frame.to_string().len()
            + groups.as_ref().map_or(0, |groups| groups.bytes);
        Self {
            id: None,
            identity: identity.clone(),
            kind,
            extent,
            rows: Arc::new(rows),
            groups,
            frame,
            trial_balance_basis: None,
            evidence,
            read_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            taken: std::time::Instant::now(),
            bytes,
        }
    }

    /// A trial balance read's snapshot: it cannot be built without what the
    /// read covers, so a page served from it always has a headline to state.
    pub(super) fn trial_balance(
        identity: &VerifiedCompanyIdentity,
        kind: ListingKind,
        extent: bridge_tally_protocol::outstandings_shared::CompanyBookExtent,
        rows: Vec<Value>,
        frame: Value,
        evidence: Evidence,
        basis: headline::TrialBalanceBasis,
    ) -> Self {
        let mut snapshot = Self::new(identity, kind, extent, rows, None, frame, evidence);
        snapshot.trial_balance_basis = Some(basis);
        snapshot
    }

    /// Leaves `id` out when nothing is held, so a client has no null to pass
    /// back as `snapshot_id`, which would be refused.
    pub(super) fn describe(&self, reused: bool) -> Value {
        let mut described = json!({
            "master_alter_id": self.extent.master_alter_id_high_water().map(|mark| mark.get()),
            "voucher_alter_id": self.extent.voucher_alter_id_high_water().map(|mark| mark.get()),
            "read_at": self.read_at,
            "reused": reused,
        });
        if let Some(id) = &self.id {
            described["id"] = json!(id);
        }
        described
    }
}

pub(super) struct ListingSnapshots {
    held: Vec<Arc<ListingSnapshot>>,
    ttl: std::time::Duration,
    max_bytes: usize,
    /// Every company a write dropped, so a test can see the call was made.
    #[cfg(test)]
    dropped: Vec<String>,
}

impl Default for ListingSnapshots {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            ttl: LISTING_SNAPSHOT_TTL,
            max_bytes: LISTING_SNAPSHOT_MAX_BYTES,
            #[cfg(test)]
            dropped: Vec::new(),
        }
    }
}

impl ListingSnapshots {
    /// Drops every snapshot past the TTL, so an expired read is not only
    /// skipped but no longer held.
    fn purge_expired(&mut self) {
        let ttl = self.ttl;
        self.held.retain(|held| held.taken.elapsed() < ttl);
    }

    /// Holds a first page's read, replacing any earlier one for the same
    /// company and kind, and evicting the oldest until the cap holds. A read
    /// over the cap by itself is not held, and comes back without an id.
    fn hold(&mut self, mut snapshot: ListingSnapshot) -> Arc<ListingSnapshot> {
        self.drop_kind(snapshot.identity.company_guid(), &snapshot.kind);
        if snapshot.bytes > self.max_bytes {
            return Arc::new(snapshot);
        }
        while self.held.iter().map(|held| held.bytes).sum::<usize>() + snapshot.bytes
            > self.max_bytes
        {
            let oldest = self
                .held
                .iter()
                .enumerate()
                .min_by_key(|(_, held)| held.taken)
                .map(|(index, _)| index)
                .expect("a held snapshot while over the cap");
            self.held.remove(oldest);
        }
        snapshot.id = Some(uuid::Uuid::new_v4().to_string());
        let snapshot = Arc::new(snapshot);
        self.held.push(snapshot.clone());
        snapshot
    }

    /// Drops the snapshot of one company and kind, if one is held.
    fn drop_kind(&mut self, company_guid: &str, kind: &ListingKind) {
        self.purge_expired();
        self.held.retain(|held| {
            !(held
                .identity
                .company_guid()
                .eq_ignore_ascii_case(company_guid)
                && held.kind == *kind)
        });
    }

    /// The unexpired snapshot for this company and kind, if one is held.
    fn current(
        &mut self,
        identity: &VerifiedCompanyIdentity,
        kind: &ListingKind,
    ) -> Option<Arc<ListingSnapshot>> {
        self.purge_expired();
        self.held
            .iter()
            .find(|held| held.identity == *identity && held.kind == *kind)
            .cloned()
    }

    /// Drops every snapshot of a company, as a write through this server does
    /// before it returns.
    pub(super) fn drop_company(&mut self, company_guid: &str) {
        self.purge_expired();
        self.held.retain(|held| {
            !held
                .identity
                .company_guid()
                .eq_ignore_ascii_case(company_guid)
        });
        #[cfg(test)]
        self.dropped.push(company_guid.to_string());
    }

    #[cfg(test)]
    pub(super) fn dropped_companies(&self) -> &[String] {
        &self.dropped
    }
}

/// Why a continuation page that named its snapshot could not be served from
/// it: the book moved, or the snapshot is no longer held (expired, replaced
/// by a newer first page, evicted, or never held).
pub(super) fn snapshot_refusal(cause: &'static str) -> ToolFailure {
    let mut failure = ToolFailure::from(ListingSnapshotCode::Changed);
    failure.cause = Some(cause);
    failure
}

impl Server {
    pub(super) async fn ledger_masters(&self, args: &Value) -> Result<ToolOutcome, ToolFailure> {
        let guid = required_string(args, "company_guid")?;
        // Before any read: a refused `as_of` costs no Tally request.
        let requested_as_of = requested_gstin_as_of(args)?;
        let gst_details = requested_gst_details(args)?;
        let mailing_details = requested_mailing_details(args, gst_details)?;
        let (company, identity, mut evidence) = self.verified_company(guid).await?;
        let result: Result<ToolOutcome, ToolFailure> = async {
            let fields = optional_string(args, "fields")?.unwrap_or_else(|| "basic".to_string());
            let compliance = ledger_master_fields(&fields)?;
            let scope = group_scope(args)?;
            let group = optional_string(args, "group")?;
            let offset = arg_usize(args, "offset", 0)?;
            let limit =
                arg_positive_usize(args, "limit", self.settings.max_rows)?.min(self.settings.max_rows);
            let snapshot_id = optional_string(args, "snapshot_id")?;
            let kind = match (compliance, group.is_some()) {
                (true, _) => ListingKind::Compliance {
                    gstin_as_of: requested_as_of.clone().unwrap_or_else(tally_host_today),
                    gst_details,
                    mailing_details,
                },
                (false, true) => ListingKind::BasicWithGroups,
                (false, false) => ListingKind::Basic,
            };
            let reused = self
                .continued_listing(&identity, &kind, offset, snapshot_id.as_deref(), &mut evidence)
                .await?;
            // A page served from a snapshot records only what it sent: the
            // identity and extent reads, not its first page's read again.
            let snapshot = match reused.clone() {
                Some(held) => held,
                None => {
                    let fresh = self.hold_listing(self.read_ledger_listing(&identity, kind).await?)?;
                    evidence = combine_evidence(evidence.clone(), fresh.evidence.clone());
                    fresh
                }
            };
            let mut ledgers = snapshot.rows.iter().collect::<Vec<_>>();
            let group_filter = match (group.as_deref(), snapshot.groups.as_ref().map(|groups| &groups.index)) {
                (Some(group), Some(index)) => Some(apply_group_filter(&mut ledgers, scope, group, index)),
                (Some(_), None) => return Err(LedgerMastersCode::SnapshotGroupsMissing.into()),
                (None, _) => None,
            };
            let total = ledgers.len();
            let page = ledgers
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|ledger| {
                    let mut row = ledger.clone();
                    show_root_parent(&mut row);
                    redact_value(row, self.settings.redaction)
                })
                .collect::<Vec<_>>();
            let truncated = offset.saturating_add(page.len()) < total;
            let mut result = json!({"items": page, "offset": offset, "total": total, "fields": fields, "compliance": if compliance {"paired_party_ledger_master_source"} else {"not_requested"}});
            if let Some(group_filter) = group_filter {
                result["group_filter"] = group_filter;
            }
            // A book with several Currency masters: its foreign-currency
            // ledgers, and its rupee ledgers with a composite balance, are left
            // out and named, never read as rupees (bridge#551).
            if let Value::Object(frame) = &snapshot.frame {
                for (key, value) in frame {
                    result[key] = value.clone();
                }
            }
            result["snapshot"] = snapshot.describe(reused.is_some());
            Ok(ToolOutcome {
                payload: json!({"company": company_json(&company, std::slice::from_ref(&company)), "result": result}),
                evidence: evidence.clone(),
                company_guid: Some(guid.to_string()),
                truncated,
            })
        }
        .await;
        result.map_err(|failure| failure.with_prior_evidence(evidence))
    }

    /// The held snapshot a continuation page may be served from (#630), or
    /// `None` when the page must read fresh. A first page always reads fresh.
    /// A later page sends one bracketed extent read, and is served from the
    /// snapshot only while the extent equals the one the snapshot was read
    /// under. When the caller names its snapshot, anything else refuses.
    pub(super) async fn continued_listing(
        &self,
        identity: &VerifiedCompanyIdentity,
        kind: &ListingKind,
        offset: usize,
        snapshot_id: Option<&str>,
        evidence: &mut Evidence,
    ) -> Result<Option<Arc<ListingSnapshot>>, ToolFailure> {
        if offset == 0 {
            return Ok(None);
        }
        let (extent, read) = self
            .runtime
            .fetch_listing_extent(self.tally_config(), identity)
            .await
            .map_err(|error| ToolFailure::from_runtime("listing_extent_read_failed", error))?;
        *evidence = combine_evidence(evidence.clone(), evidence_from_runtime_read(read));
        let held = self
            .listings
            .lock()
            .map_err(|_| ListingSnapshotCode::StoreUnavailable)?
            .current(identity, kind);
        match (held, snapshot_id) {
            (Some(held), Some(id)) if held.id.as_deref() == Some(id) => {
                if held.extent != extent {
                    return Err(snapshot_refusal("book_changed_since_first_page"));
                }
                Ok(Some(held))
            }
            (_, Some(_)) => Err(snapshot_refusal("snapshot_not_held")),
            (Some(held), None) if held.extent == extent => Ok(Some(held)),
            (_, None) => Ok(None),
        }
    }

    /// Holds a first page's fresh read as its listing's snapshot, unless it is
    /// over the byte cap: its later pages then read afresh.
    pub(super) fn hold_listing(
        &self,
        snapshot: ListingSnapshot,
    ) -> Result<Arc<ListingSnapshot>, ToolFailure> {
        Ok(self
            .listings
            .lock()
            .map_err(|_| ListingSnapshotCode::StoreUnavailable)?
            .hold(snapshot))
    }

    /// Drops the held snapshot of one listing. A read that may end without
    /// holding anything calls it before reading afresh, so that an earlier
    /// answer is never served after a newer read gave a different one.
    pub(super) fn drop_listing(
        &self,
        identity: &VerifiedCompanyIdentity,
        kind: &ListingKind,
    ) -> Result<(), ToolFailure> {
        self.listings
            .lock()
            .map_err(|_| ListingSnapshotCode::StoreUnavailable)?
            .drop_kind(identity.company_guid(), kind);
        Ok(())
    }

    /// Drops every ledger listing snapshot of a company. Every write this
    /// server dispatches calls it before returning, whatever the outcome. A
    /// write from anywhere else (the desktop app's own server, another MCP
    /// process, Tally's screens) never reaches this store: a later page then
    /// relies on the extent check alone.
    pub(super) fn drop_listing_snapshots(&self, company_guid: &str) {
        // Recovered even from a poisoned store: a drop that silently did
        // nothing would let a snapshot outlive the write that made it stale.
        self.listings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .drop_company(company_guid);
        self.drop_voucher_pages(company_guid);
    }

    /// One fresh read of a ledger listing: the rows unfiltered and unredacted,
    /// the group collection when the kind needs it, and the extent the read
    /// was pinned under.
    async fn read_ledger_listing(
        &self,
        identity: &VerifiedCompanyIdentity,
        kind: ListingKind,
    ) -> Result<ListingSnapshot, ToolFailure> {
        let (rows, groups, extent, read_evidence, frame) = match &kind {
            ListingKind::Compliance {
                gstin_as_of,
                gst_details,
                mailing_details,
            } => {
                let (gst_details, mailing_details) = (*gst_details, *mailing_details);
                let today = TallyDate::parse(tally_host_today()).map_err(|_| {
                    ToolFailure::from(super::failure_code::ReadCode::CurrentDateInvalid)
                })?;
                let listing = self
                    .runtime
                    .fetch_agent_party_ledger_masters_with_evidence(
                        self.tally_config(),
                        identity,
                        today,
                        match (gst_details, mailing_details) {
                            (true, _) => ComplianceRead::WithGstDetails,
                            (false, true) => ComplianceRead::WithMailingDetails,
                            (false, false) => ComplianceRead::Standard,
                        },
                    )
                    .await
                    .map_err(|error| {
                        ToolFailure::from_runtime("party_ledger_master_read_failed", error)
                    })?;
                // Built once per read, not per ledger: the same group
                // collection classifies every row.
                let groups = HeldGroups::build(listing.groups);
                let opening_as_of = listing.opening_as_of;
                // The kind carries the date, so a snapshot of these rows is only
                // ever served to a page asking for the same one (#653).
                let gstin_as_of = gstin_as_of.as_str();
                let rows = listing
                    .records
                    .into_iter()
                    .map(|record| {
                        let parent = record.ledger.parent.returned_text().map(str::to_string);
                        let chain = groups.index.ancestry_chain(parent.as_deref());
                        let gstin = party_gstin_on(
                            record.ledger.party_gstin.returned_text(),
                            &record.fields.gst_registrations,
                            gstin_as_of,
                        );
                        let mut row = json!({
                            "name": party_name(record.ledger.name),
                            "parent": parent,
                            "opening_balance": record.ledger.opening_balance,
                            "opening_balance_as_of": &opening_as_of,
                            "compliance": compliance_json(record.fields, gst_details, mailing_details),
                            "ancestry": ancestry_json(&chain),
                        });
                        if let Value::Object(fields) = &mut row {
                            fields.extend(party_gstin_fields(gstin, gstin_as_of));
                        }
                        row
                    })
                    .collect::<Vec<_>>();
                let frame = count_cross_check_frame(
                    currency_scope_frame(
                        &listing.foreign_currency_ledgers_excluded,
                        &listing.mixed_currency_ledgers_excluded,
                    ),
                    listing.count_cross_check,
                );
                let frame = details_limitations_frame(frame, gst_details, mailing_details);
                (rows, Some(groups), listing.extent, listing.evidence, frame)
            }
            ListingKind::BasicWithGroups => {
                let (listing, groups) = self
                    .runtime
                    .fetch_ledgers_and_groups_with_opening_as_of_evidence(
                        self.tally_config(),
                        identity,
                    )
                    .await
                    .map_err(|error| ToolFailure::from_runtime("ledger_export_invalid", error))?;
                let rows = listing
                    .ledgers
                    .into_iter()
                    .map(|ledger| basic_row(ledger, &listing.opening_as_of))
                    .collect::<Vec<_>>();
                (
                    rows,
                    Some(HeldGroups::build(groups)),
                    listing.extent,
                    listing.evidence,
                    Value::Null,
                )
            }
            ListingKind::Basic => {
                let listing = self
                    .runtime
                    .fetch_ledgers_with_opening_as_of_evidence(self.tally_config(), identity)
                    .await
                    .map_err(|error| ToolFailure::from_runtime("ledger_export_invalid", error))?;
                let rows = listing
                    .ledgers
                    .into_iter()
                    .map(|ledger| basic_row(ledger, &listing.opening_as_of))
                    .collect::<Vec<_>>();
                (rows, None, listing.extent, listing.evidence, Value::Null)
            }
            ListingKind::TrialBalance { .. }
            | ListingKind::Masters { .. }
            | ListingKind::StockSummary { .. } => {
                return Err(LedgerMastersCode::KindNotALedgerListing.into());
            }
        };
        Ok(ListingSnapshot::new(
            identity,
            kind,
            extent,
            rows,
            groups,
            frame,
            evidence_from_runtime_read(read_evidence),
        ))
    }
}

#[cfg(test)]
#[path = "agent_ledgers_tests.rs"]
mod tests;
