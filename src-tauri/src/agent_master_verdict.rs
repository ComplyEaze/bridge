//! The verdict on one master write (one request of ledger creates, judged as
//! one), decided over what was read back after the POST. Pure: it reads
//! nothing and sends nothing, so every state and every failing check is tested
//! on constructed inputs.
//!
//! The inputs are parsed values, never text: the company marks, the paired
//! ledger and group index as one list of masters, the party-ledger master rows
//! of the batch's one parent, the pre-image the intent named, the marks the intent
//! recorded, and Tally's counters when it reported them.
//!
//! **No client value reaches the verdict except the batch the person
//! approved.** [`PartyView`] has no field for a PAN, a bank detail, an e-mail
//! address, a phone number or an address, so the parser's richer row is
//! projected onto it at the boundary ([`PartyView::project`]) and nothing else
//! of the row survives to be put in an answer or a journal record.
//!
//! Order of decision, first match wins:
//!
//! 1. a read-back unavailable: `masters_after_post_unconfirmed`;
//! 2. a pre-image master's `ALTERID` changed, `ALTERED` above zero, or the name
//!    resolves to a pre-image master: `posted_into_existing_master`;
//! 3. another loaded company's `ALTMSTID` moved:
//!    `master_write_located_elsewhere`, except that with Tally's answer lost
//!    it too needs [`OrderCoverage`], and elsewhere the batch stays open with
//!    the reason; for steps 2 and 3, a batch of more than one ledger with no
//!    counters on file and any name absent stays `reconciliation_required`
//!    instead ([`WriteLocated`]);
//! 4. on a reconcile only, the name absent under every key of the index, no pre-image
//!    master changed or missing, no loaded company's mark moved and no counter
//!    claiming a create: `confirmed_absent`; the same, but with the target
//!    company's mark moved forward and no ledger or group in the index that
//!    the pre-image did not hold: `confirmed_absent_after_change`. Either is
//!    given only on a Tally where the order it rests on was measured
//!    ([`OrderCoverage`]); elsewhere the batch stays open with the reason;
//! 5. every check of [`Checks`] passed: `posted_verified`;
//! 6. on a reconcile only, with no answer from Tally on file, every other
//!    check passed and the found ledger's `ALTERID` the target company's
//!    intent mark plus one ([`FirstChangeAfterIntent`]): `posted_unattributed`;
//! 7. anything else: `reconciliation_required`, with its reasons.
use super::super::master_ledger::{
    is_canonical_guid, MasterCounters, MasterMark, MasterVerdictState,
};
use crate::tally::ledger_create_item::{AdmittedLedgerKind, LedgerCreateBatch, LedgerCreateItem};
use bridge_tally_core::master_name_index::{
    IndexedMaster, MasterKind, MasterNameIndex, NameCollision, Via,
};
use bridge_tally_protocol::{GstDutyHeadObservation, ParsedSourceRecord, PartyLedgerMasterRecord};
use serde::Serialize;
use std::collections::BTreeMap;

/// Declares a verdict's reasons as one enum, for the ledger verdict here and
/// the stock-item verdict.
macro_rules! reasons {
    ($(#[$doc:meta])* $name:ident, $($variant:ident = $text:literal,)+) => {
        $(#[$doc])*
        ///
        /// Declared once, with the text the answer's `reasons` and the journal's
        /// verdict `reason` carry.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(in crate::agent::agent_import) enum $name {
            $($variant,)+
        }

        impl $name {
            /// Every variant, for the test that pins each one's text.
            #[cfg(test)]
            pub(in crate::agent::agent_import) const ALL: &'static [$name] =
                &[$($name::$variant,)+];

            pub(in crate::agent::agent_import) const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $text,)+
                }
            }
        }
    };
}
pub(in crate::agent::agent_import) use reasons;

reasons! {
    /// Each cause a ledger verdict can give.
    Reason,
    CompanyMarksUnavailable = "company_marks_unavailable",
    MasterIndexUnavailable = "master_index_unavailable",
    PartyReadUnavailable = "party_read_unavailable",
    CompanyScopeChanged = "company_scope_changed",
    MasterIndexNotUsable = "master_index_not_usable",
    PreImageMasterChanged = "pre_image_master_changed",
    PreImageMasterMissing = "pre_image_master_missing",
    TallyReportedAltered = "tally_reported_altered",
    NameResolvesToExistingMaster = "name_resolves_to_existing_master",
    OtherCompanyMarkMoved = "other_company_mark_moved",
    BatchLedgerAbsentWithoutCounters = "batch_ledger_absent_without_counters",
    NotInBook = "not_in_book",
    MarkMovedSinceIntent = "mark_moved_since_intent",
    MasterNewSinceIntent = "master_new_since_intent",
    MarkWentBackSinceIntent = "mark_went_back_since_intent",
    LedgerMissingFromParentRead = "ledger_missing_from_parent_read",
    LedgerRepeatedInParentRead = "ledger_repeated_in_parent_read",
    PartyReadNotMade = "party_read_not_made",
    TargetMarkStepNotOne = "target_mark_step_not_one",
    LedgerGuidNotRecordable = "ledger_guid_not_recordable",
    CountersUnavailable = "counters_unavailable",
    LedgerAbsentAfterPost = "ledger_absent_after_post",
    NameCollidesWithMoreThanOneMaster = "name_collides_with_more_than_one_master",
    Unclassified = "unclassified",
    AbsentNotMeasuredInEducation = "absent_not_measured_in_education",
    AbsentNotMeasuredOnThisProduct = "absent_not_measured_on_this_product",
    AbsentNotMeasuredOnThisRelease = "absent_not_measured_on_this_release",
    AbsentTallyReleaseNotKnown = "absent_tally_release_not_known",
    LedgerAlteredSinceCreate = "ledger_altered_since_create",
    LedgerAlterIdNotAfterIntent = "ledger_alter_id_not_after_intent",
    NameNotOneLedgerInBook = "name_not_one_ledger_in_book",
    LedgerGuidInPreImage = "ledger_guid_in_pre_image",
    ParentDiffersFromSent = "parent_differs_from_sent",
    TaxFieldsDifferFromSent = "tax_fields_differ_from_sent",
    PartyGstinDiffersFromSent = "party_gstin_differs_from_sent",
    OpeningBalanceNotZero = "opening_balance_not_zero",
    CountersNotOneCreated = "counters_not_one_created",
    TargetMarkNotMoved = "target_mark_not_moved",
    PreImageUnreadable = "pre_image_unreadable",
    EndpointDispatchBusy = "endpoint_dispatch_busy",
}

/// When the verdict is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Moment {
    /// Straight after the POST answered: a ledger missing now is not yet
    /// "absent", it is a doubt for a person.
    JustPosted,
    /// A later call for a dispatched batch (or one whose POST answer was lost).
    /// Only here can a ledger be confirmed absent.
    Reconcile,
}

/// The fields of a party-ledger master row that the verdict reads, and no
/// others. A row of the parser also holds PAN, bank details, e-mail, phone and
/// address; none of them is copied here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PartyView {
    pub(super) name: String,
    /// Lower-case.
    pub(super) guid: String,
    pub(super) parent: Option<String>,
    pub(super) tax_type: Option<String>,
    /// The duty head exactly as Tally spelled it.
    pub(super) duty_head: Option<String>,
    pub(super) party_gstin: Option<String>,
    pub(super) opening_balance: Option<String>,
}

impl PartyView {
    /// Projects one parsed row. A row without a GUID cannot be matched to a
    /// ledger and is dropped by the caller, never guessed.
    pub(super) fn project(row: &ParsedSourceRecord<PartyLedgerMasterRecord>) -> Option<Self> {
        let guid = row.identities.guid.as_deref()?.to_ascii_lowercase();
        let ledger = &row.record.ledger;
        let fields = &row.record.fields;
        let duty_head = match &fields.gst_duty_head {
            GstDutyHeadObservation::Recognized { raw, .. }
            | GstDutyHeadObservation::Unrecognized { raw }
            | GstDutyHeadObservation::Contradictory { raw, .. } => Some(raw.clone()),
            GstDutyHeadObservation::NotTaxLedger { .. } | GstDutyHeadObservation::Absent => None,
        };
        Some(Self {
            name: ledger.name.clone(),
            guid,
            parent: ledger.parent.nonempty_returned_text().map(str::to_owned),
            tax_type: fields.tax_type.returned_text().map(str::to_owned),
            duty_head,
            party_gstin: ledger.party_gstin.returned_text().map(str::to_owned),
            opening_balance: ledger.opening_balance.clone(),
        })
    }
}

/// The party-ledger master read of the item's parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PartyRead {
    /// It was needed and could not be read or parsed.
    Unavailable,
    /// It was not made: the paired index showed no ledger it could describe.
    NotRead,
    Rows(Vec<PartyView>),
}

/// What was read back. `None` is an unavailable read, never an empty one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ReadBack {
    pub(super) marks: Option<Vec<MasterMark>>,
    /// The ledgers and the groups of the paired index, as one list.
    pub(super) masters: Option<Vec<IndexedMaster>>,
    pub(super) party: PartyRead,
    /// Whether the order the absent states rest on was measured on the Tally
    /// the index read went to.
    pub(super) order_coverage: OrderCoverage,
}

/// Whether the order Tally serves requests in, which both absent states rest
/// on, was measured on the Tally a read-back went to. It was measured on
/// TallyPrime 7.2, licensed (the abandoned-create rows and the order rows of
/// #1713, on Silver; Gold is the same product with multi-user access, so the
/// edition is no bound): the product must be exactly `TallyPrime`, since another
/// product of the same release and tier can open the same data folder. Built
/// only from what the read's identity brackets saw, so no caller can claim a
/// measured Tally it did not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OrderCoverage {
    Measured,
    /// Why not, which is also the reason the batch stays open.
    NotMeasured(UnmeasuredOrder),
}

/// Declares each cause once, with the reason it puts in the verdict, so that
/// `ALL`, and the next step picked from it, cannot miss one.
macro_rules! unmeasured_order {
    ($($cause:ident => $reason:ident,)+) => {
        /// Why the order was not measured on the Tally a read-back went to.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(super) enum UnmeasuredOrder {
            $($cause,)+
        }

        impl UnmeasuredOrder {
            pub(super) const ALL: &'static [Self] = &[$(Self::$cause,)+];

            pub(super) const fn reason(self) -> Reason {
                match self {
                    $(Self::$cause => Reason::$reason,)+
                }
            }
        }
    };
}

unmeasured_order! {
    Education => AbsentNotMeasuredInEducation,
    Product => AbsentNotMeasuredOnThisProduct,
    Release => AbsentNotMeasuredOnThisRelease,
    ReleaseNotKnown => AbsentTallyReleaseNotKnown,
}

impl OrderCoverage {
    pub(super) fn of(tally: &crate::tally::ObservedTally) -> Self {
        if tally.education {
            return Self::NotMeasured(UnmeasuredOrder::Education);
        }
        let product = tally.product.as_deref();
        if product.is_some_and(|product| product != "TallyPrime") {
            return Self::NotMeasured(UnmeasuredOrder::Product);
        }
        match (product, tally.release.as_deref(), tally.license_tier) {
            (Some("TallyPrime"), Some("7.2"), Some(_)) => Self::Measured,
            (Some(_), Some(_), Some(_)) => Self::NotMeasured(UnmeasuredOrder::Release),
            _ => Self::NotMeasured(UnmeasuredOrder::ReleaseNotKnown),
        }
    }
}

/// What the journal and the intent already hold.
#[derive(Clone, Debug)]
pub(super) struct Facts<'a> {
    pub(super) batch: &'a LedgerCreateBatch,
    /// Lower-case.
    pub(super) company_guid: &'a str,
    /// Every master's lower-case GUID with its `ALTERID`, before the POST.
    pub(super) pre_image: &'a BTreeMap<String, u64>,
    /// Every loaded company's `ALTMSTID`, before the POST.
    pub(super) pre_marks: &'a [MasterMark],
    /// Tally's counters when it reported all of them.
    pub(super) counters: Option<MasterCounters>,
    /// Whether Tally's answer to the POST is held, by this call or on file,
    /// with or without counters. False only on a reconcile of a batch whose
    /// answer was lost.
    pub(super) answer_held: bool,
    pub(super) moment: Moment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Check {
    Passed,
    Failed,
    /// Not decidable from what was read, or not applicable.
    NotChecked,
}

/// Each check of `posted_verified`, as the answer shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Checks {
    /// Exactly one ledger holds the item name, stored byte for byte.
    pub(super) name: Check,
    /// That ledger's GUID is not in the pre-image.
    pub(super) guid_new: Check,
    pub(super) parent: Check,
    /// TAXTYPE and GSTDUTYHEAD as sent (absent when not sent).
    pub(super) tax_fields: Check,
    pub(super) party_gstin: Check,
    pub(super) opening_balance: Check,
    /// CREATED equal to the ledgers sent and every other counter zero, by the
    /// protocol crate's `ImportCounters::are_exactly` (the reason keeps its
    /// first name, `counters_not_one_created`). `NotChecked` when Tally
    /// reported no counters: that can never be `posted_verified`, because a
    /// same-name master created between the aim read and the POST would be
    /// overwritten by the Create and every other check would still pass.
    pub(super) counters: Check,
    pub(super) target_mark_moved: Check,
    /// The target company's mark moved by this batch's creates and by no other
    /// master change: one step for each ledger sent. Straight after the POST:
    /// a step of exactly the batch's size; any other step is a doubt for a
    /// person, never a create (ADR 0004, 10 Oct amendment, condition 3). On a
    /// later read, which the book may have moved past: the found ledgers'
    /// `ALTERID`s are the intent's mark plus one up to plus the batch's size,
    /// where each measured gateway write put the master it wrote (protocol
    /// reference §9.4j). So a later read settles a larger step whose other
    /// changes came after the creates, and keeps open, with
    /// [`FirstChangeAfterIntent`]'s reasons, a batch that another change came
    /// before or a ledger changed since its create.
    pub(super) target_mark_step_one: Check,
    pub(super) other_marks_unmoved: Check,
    pub(super) pre_image_unchanged: Check,
    /// The found ledger's `ALTERID` is the target company's mark at the intent
    /// plus one. Decided only when no answer from Tally is held, where it
    /// stands in for the counters as far as it can ([`FirstChangeAfterIntent`]);
    /// never part of [`Checks::all_passed`].
    pub(super) first_change_after_intent: Check,
}

impl Checks {
    pub(super) const fn none() -> Self {
        Self {
            name: Check::NotChecked,
            guid_new: Check::NotChecked,
            parent: Check::NotChecked,
            tax_fields: Check::NotChecked,
            party_gstin: Check::NotChecked,
            opening_balance: Check::NotChecked,
            counters: Check::NotChecked,
            target_mark_moved: Check::NotChecked,
            target_mark_step_one: Check::NotChecked,
            other_marks_unmoved: Check::NotChecked,
            pre_image_unchanged: Check::NotChecked,
            first_change_after_intent: Check::NotChecked,
        }
    }

    /// Whether the write is whole: every check passed, Tally's counters
    /// included. Counters Tally did not report leave the write unverified.
    pub(super) fn all_passed(&self) -> bool {
        let passed = |check: Check| check == Check::Passed;
        passed(self.name)
            && passed(self.guid_new)
            && passed(self.parent)
            && passed(self.tax_fields)
            && passed(self.party_gstin)
            && passed(self.opening_balance)
            && passed(self.counters)
            && passed(self.target_mark_moved)
            && passed(self.target_mark_step_one)
            && passed(self.other_marks_unmoved)
            && passed(self.pre_image_unchanged)
    }

    /// Whether every check but the counters passed: what `posted_unattributed`
    /// needs besides [`FirstChangeAfterIntent`].
    fn all_but_counters_passed(&self) -> bool {
        Self {
            counters: Check::Passed,
            ..*self
        }
        .all_passed()
    }
}

/// The found ledger's `ALTERID` is the target company's `ALTMSTID` at the
/// intent plus one: the ledger was written by the first master change in that
/// company after the intent, and by none since. A same-name ledger someone made
/// between the aim read and the POST takes that first change, and the create
/// that then alters it moves it one further, so it does not build this where
/// that alteration moves the ledger's `ALTERID` (measured for every alteration
/// of §9.4j; one that changes nothing was not measured). A person keying the
/// identical ledger while Bridge's create never ran is the admitted residual:
/// that is why the state is never `posted_verified`. Private
/// to this module and built only by [`FirstChangeAfterIntent::of`], which only
/// [`judge`] calls: `posted_unattributed` cannot be reached without it.
/// Measured: each gateway write moved the mark by exactly one, to the written
/// ledger's `ALTERID` (protocol reference §9.4j).
struct FirstChangeAfterIntent(());

impl FirstChangeAfterIntent {
    /// The proof, or the reason it fails: a later `ALTERID` means the ledger
    /// was changed after the create (or another master change came first); one
    /// at or below the mark, or a mark with no successor, is not after the
    /// intent at all.
    fn of(intent_mark: u64, ledger_alter_id: u64) -> Result<Self, Reason> {
        match intent_mark.checked_add(1) {
            Some(next) if ledger_alter_id == next => Ok(Self(())),
            Some(next) if ledger_alter_id > next => Err(Reason::LedgerAlteredSinceCreate),
            _ => Err(Reason::LedgerAlterIdNotAfterIntent),
        }
    }
}

/// A verdict on a sent ledger Create. Only [`judge`], on what was read back,
/// builds one in a terminal state; [`Judgement::open`] builds the two open
/// states a caller may give without a read-back. The private field keeps any
/// other module from writing one by hand, and the journal builds a verdict
/// only from a `Judgement` ([`super::super::master_ledger::MasterVerdict::judged`]),
/// so the record that releases a held name always rests on a read-back (P2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::agent::agent_import) struct Judgement {
    state: MasterVerdictState,
    /// The ledger's GUID, when the verdict names one: a batch of one ledger.
    guid: Option<String>,
    /// Each item's GUID, in batch order, when the verdict names one; empty
    /// when it names none.
    guids: Vec<Option<String>>,
    checks: Checks,
    /// Static reasons, carrying no book data, for any verdict other than `posted_verified`.
    reasons: Vec<Reason>,
    /// A fact about the read, not a verdict: the paired index was read and was
    /// usable, and the item name collides with no master in it under any key.
    /// False where the index was not read or not usable.
    name_absent_in_read_book: bool,
    sealed: (),
}

/// The verdicts a caller may give without a read-back: neither settles the
/// batch, so neither releases the name it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OpenVerdict {
    ReconciliationRequired,
    MastersAfterPostUnconfirmed,
}

impl Judgement {
    pub(in crate::agent::agent_import) fn state(&self) -> MasterVerdictState {
        self.state
    }

    pub(in crate::agent::agent_import) fn guid(&self) -> Option<&str> {
        self.guid.as_deref()
    }

    /// The GUID of the item at `index` in batch order, when the verdict names
    /// one.
    pub(in crate::agent::agent_import) fn guid_of(&self, index: usize) -> Option<&str> {
        self.guids.get(index).and_then(Option::as_deref)
    }

    /// Each item's GUID in batch order; empty when the verdict names none.
    pub(super) fn guids(&self) -> &[Option<String>] {
        &self.guids
    }

    /// A judgement over a read-back, naming `guids` in batch order.
    fn read(
        state: MasterVerdictState,
        guids: Vec<Option<String>>,
        checks: Checks,
        reasons: Vec<Reason>,
        name_absent_in_read_book: bool,
    ) -> Self {
        Self {
            state,
            guid: match guids.as_slice() {
                [only] => only.clone(),
                _ => None,
            },
            guids,
            checks,
            reasons,
            name_absent_in_read_book,
            sealed: (),
        }
    }

    pub(super) fn checks(&self) -> &Checks {
        &self.checks
    }

    pub(in crate::agent::agent_import) fn reasons(&self) -> &[Reason] {
        &self.reasons
    }

    /// The same reasons, as the texts the answer and the journal carry.
    pub(in crate::agent::agent_import) fn reason_texts(&self) -> Vec<&'static str> {
        self.reasons.iter().map(|reason| reason.as_str()).collect()
    }

    pub(super) fn name_absent_in_read_book(&self) -> bool {
        self.name_absent_in_read_book
    }

    /// An open verdict, with nothing read back: no GUID, no check passed.
    pub(super) fn open(verdict: OpenVerdict, reason: Reason) -> Self {
        Self {
            state: match verdict {
                OpenVerdict::ReconciliationRequired => MasterVerdictState::ReconciliationRequired,
                OpenVerdict::MastersAfterPostUnconfirmed => {
                    MasterVerdictState::MastersAfterPostUnconfirmed
                }
            },
            guid: None,
            guids: Vec::new(),
            checks: Checks::none(),
            reasons: vec![reason],
            name_absent_in_read_book: false,
            sealed: (),
        }
    }

    /// `posted_unattributed`, which needs the proof that the ledger was the
    /// first master change after the intent. Its reason says why it is not
    /// `posted_verified`.
    fn unattributed(
        guids: Vec<Option<String>>,
        checks: Checks,
        name_absent_in_read_book: bool,
        _first_change: FirstChangeAfterIntent,
    ) -> Self {
        Self::read(
            MasterVerdictState::PostedUnattributed,
            guids,
            checks,
            vec![Reason::CountersUnavailable],
            name_absent_in_read_book,
        )
    }

    /// Any judgement, for a test that needs one [`judge`] would not give.
    #[cfg(test)]
    pub(super) fn for_test(
        state: MasterVerdictState,
        guid: Option<String>,
        checks: Checks,
        reasons: Vec<Reason>,
        name_absent_in_read_book: bool,
    ) -> Self {
        Self::read(state, vec![guid], checks, reasons, name_absent_in_read_book)
    }

    /// The same for a batch, naming `guids` in batch order.
    #[cfg(test)]
    pub(super) fn for_test_batch(
        state: MasterVerdictState,
        guids: Vec<Option<String>>,
        checks: Checks,
        reasons: Vec<Reason>,
        name_absent_in_read_book: bool,
    ) -> Self {
        Self::read(state, guids, checks, reasons, name_absent_in_read_book)
    }
}

/// Where the item name stands in the paired index.
struct Located {
    index: MasterNameIndex,
    collisions: Vec<NameCollision>,
    /// The lower-case GUID of the one ledger whose stored name is the item
    /// name, when the item name collides with that ledger alone.
    sole_exact_ledger: Option<String>,
    /// How many masters the item name collides with: masters, not spellings,
    /// since one ledger can match through two of its own spellings.
    masters_hit: usize,
}

fn locate(item: &LedgerCreateItem, masters: &[IndexedMaster]) -> Option<Located> {
    let index = MasterNameIndex::new(masters.to_vec()).ok()?;
    let collisions = index.collisions(item.name().as_str()).ok()?;
    let exact = collisions
        .iter()
        .filter(|hit| {
            hit.kind == MasterKind::Ledger
                && hit.via == Via::Name
                && hit.name == item.name().as_str()
        })
        .collect::<Vec<_>>();
    let masters_hit = collisions
        .iter()
        .map(|hit| hit.guid.to_ascii_lowercase())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let sole_exact_ledger = match (masters_hit, exact.as_slice()) {
        (1, [hit]) => Some(hit.guid.to_ascii_lowercase()),
        _ => None,
    };
    Some(Located {
        index,
        collisions,
        sole_exact_ledger,
        masters_hit,
    })
}

/// Whether the party-ledger master read has anything to describe: the paired
/// index shows, for some item, one ledger holding its name that the pre-image
/// did not. The reader asks this before it makes the read, so a read that no
/// verdict would use is not made.
pub(super) fn party_read_needed(
    batch: &LedgerCreateBatch,
    pre_image: &BTreeMap<String, u64>,
    masters: &[IndexedMaster],
) -> bool {
    batch.items().iter().any(|item| {
        locate(item, masters)
            .and_then(|located| located.sole_exact_ledger)
            .is_some_and(|guid| !pre_image.contains_key(&guid))
    })
}

/// Whether `text` is no amount or an amount of zero: every digit zero.
pub(super) fn is_zero_amount(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return true;
    }
    let amount = text.strip_prefix(['-', '+']).unwrap_or(text);
    amount.matches('.').count() <= 1
        && amount.contains('0')
        && amount.chars().all(|c| c == '0' || c == '.')
}

fn passed(ok: bool) -> Check {
    if ok {
        Check::Passed
    } else {
        Check::Failed
    }
}

/// The party-row checks of the one ledger found.
fn party_checks(item: &LedgerCreateItem, row: &PartyView, checks: &mut Checks) {
    checks.parent = passed(row.parent.as_deref() == Some(item.parent()));
    let absent = |value: &Option<String>| value.as_deref().is_none_or(str::is_empty);
    checks.tax_fields = match item.kind() {
        AdmittedLedgerKind::GstDuty { head } => passed(
            row.tax_type.as_deref() == Some("GST")
                && row.duty_head.as_deref() == Some(head.head().tally_spelling()),
        ),
        AdmittedLedgerKind::Party { .. } | AdmittedLedgerKind::Suspense => {
            passed(absent(&row.duty_head) && row.tax_type.as_deref() != Some("GST"))
        }
    };
    checks.party_gstin = match item.kind() {
        AdmittedLedgerKind::Party {
            gstin: Some(gstin), ..
        } => passed(row.party_gstin.as_deref() == Some(gstin.as_str())),
        AdmittedLedgerKind::Party { gstin: None, .. }
        | AdmittedLedgerKind::Suspense
        | AdmittedLedgerKind::GstDuty { .. } => passed(absent(&row.party_gstin)),
    };
    checks.opening_balance = passed(row.opening_balance.as_deref().is_none_or(is_zero_amount));
}

/// The reason each failed check gives, except the pre-image's, which `judge`
/// words itself (a changed master and a missing one are different doubts).
/// `step_reason` is what a failed [`Checks::target_mark_step_one`] says:
/// straight after the POST, that the step was not one; on a later read, why the
/// ledger's `ALTERID` is not the first change after the intent.
fn reasons_of(checks: &Checks, step_reason: Reason) -> Vec<Reason> {
    // A mark that did not move, or a ledger whose `ALTERID` already names the
    // doubt, has given its own reason for a failed step.
    let step = if checks.target_mark_moved == Check::Failed
        || checks.first_change_after_intent == Check::Failed
    {
        Check::NotChecked
    } else {
        checks.target_mark_step_one
    };
    [
        (checks.name, Reason::NameNotOneLedgerInBook),
        (checks.guid_new, Reason::LedgerGuidInPreImage),
        (checks.parent, Reason::ParentDiffersFromSent),
        (checks.tax_fields, Reason::TaxFieldsDifferFromSent),
        (checks.party_gstin, Reason::PartyGstinDiffersFromSent),
        (checks.opening_balance, Reason::OpeningBalanceNotZero),
        (checks.counters, Reason::CountersNotOneCreated),
        (checks.target_mark_moved, Reason::TargetMarkNotMoved),
        (step, step_reason),
        (checks.other_marks_unmoved, Reason::OtherCompanyMarkMoved),
    ]
    .into_iter()
    .filter(|(check, _)| *check == Check::Failed)
    .map(|(_, reason)| reason)
    .collect()
}

/// Where one item stands after the POST: its place in the index and the
/// field checks of the ledger found for it.
struct ItemRead {
    located: Located,
    /// The item's name collides with no master under any key.
    absent: bool,
    /// The lower-case GUID of the one ledger holding the item's name.
    found: Option<String>,
    /// A pre-image master the item's name resolves to.
    into_pre_image: Option<String>,
    checks: Checks,
}

/// Whether a write that steps 2 and 3 located settles the whole batch. Both
/// states are terminal, so either releases every name the batch holds.
///
/// With Tally's counters on file, the request is known to have run, and an
/// item that reads absent was not written. Without them (the answer was lost,
/// or came without counters), the evidence is one master or one company's
/// mark: it places no item that reads absent, and that item's create may
/// still be waiting in Tally. For a batch of more than one ledger with any
/// item absent, the write therefore settles nothing, and the batch stays
/// `reconciliation_required` before step 4's coverage gate is reached. A
/// batch of one is judged as before: its one item is the write located, or
/// it reads absent and the write is elsewhere, as for a single create.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WriteLocated {
    ForTheBatch,
    NotForAbsentItems,
}

impl WriteLocated {
    fn over(facts: &Facts<'_>, item_reads: &[ItemRead]) -> Self {
        if item_reads.len() > 1
            && facts.counters.is_none()
            && item_reads.iter().any(|item| item.absent)
        {
            Self::NotForAbsentItems
        } else {
            Self::ForTheBatch
        }
    }
}

/// Every check of `checks`: failed when any failed, passed when all passed,
/// otherwise not checked. An empty list is not checked.
fn all_of(checks: impl IntoIterator<Item = Check>) -> Check {
    let mut seen = false;
    let mut all_passed = true;
    for check in checks {
        seen = true;
        match check {
            Check::Failed => return Check::Failed,
            Check::NotChecked => all_passed = false,
            Check::Passed => {}
        }
    }
    if seen && all_passed {
        Check::Passed
    } else {
        Check::NotChecked
    }
}

/// The ledgers found for a batch hold exactly the `ALTERID`s that follow
/// `intent_mark`, one each: `M+1` to `M+N`, the place each measured gateway
/// write put the master it wrote (protocol reference §9.4j). Batches of three
/// and of ten in one request took `M+1` to `M+N` in request order on
/// TallyPrime 7.2 (lab captures L0 and L0b, once each); a taken name among
/// them was altered and took its own value in that order. The set is required
/// here, not the order: the order adds no ledger that the set would miss, and
/// is measured on one book and one release. For one ledger it
/// is [`FirstChangeAfterIntent`]'s test, and a failure gives its reasons: an
/// `ALTERID` past `M+N` is a ledger changed since its create (or a create that
/// another change came before); otherwise one is not after the intent. `None`
/// while any ledger is not found.
fn span_after_intent(intent_mark: u64, alter_ids: &[Option<u64>]) -> Option<Result<(), Reason>> {
    let mut found = alter_ids.iter().copied().collect::<Option<Vec<u64>>>()?;
    found.sort_unstable();
    let count = found.len() as u64;
    let expected = (1..=count)
        .map(|offset| intent_mark.checked_add(offset))
        .collect::<Option<Vec<u64>>>();
    if expected.as_deref() == Some(found.as_slice()) {
        return Some(Ok(()));
    }
    let last = intent_mark.checked_add(count);
    Some(Err(
        if found
            .iter()
            .any(|alter_id| last.is_some_and(|last| *alter_id > last))
        {
            Reason::LedgerAlteredSinceCreate
        } else {
            Reason::LedgerAlterIdNotAfterIntent
        },
    ))
}

/// Decides the verdict. See the module documentation for the order. A batch
/// is judged as one: a check passes only when it passes for every ledger.
pub(super) fn judge(facts: &Facts<'_>, read: &ReadBack) -> Judgement {
    let items = facts.batch.items();
    let count = items.len() as u64;
    let mut checks = Checks::none();
    // Tally counted one create for each ledger sent and nothing else.
    checks.counters = facts.counters.map_or(Check::NotChecked, |counters| {
        passed(counters.are_exactly(count, 0, 0))
    });
    let mut reasons = Vec::<Reason>::new();

    // 1. A read-back that could not be made leaves the outcome open.
    if read.marks.is_none() {
        reasons.push(Reason::CompanyMarksUnavailable);
    }
    if read.masters.is_none() {
        reasons.push(Reason::MasterIndexUnavailable);
    }
    if read.party == PartyRead::Unavailable {
        reasons.push(Reason::PartyReadUnavailable);
    }
    let (Some(now_marks), Some(masters), false) = (
        &read.marks,
        &read.masters,
        read.party == PartyRead::Unavailable,
    ) else {
        return Judgement::read(
            MasterVerdictState::MastersAfterPostUnconfirmed,
            Vec::new(),
            checks,
            reasons,
            false,
        );
    };

    // The marks: who moved, and whether the set of companies is the same.
    let pre = facts
        .pre_marks
        .iter()
        .map(|mark| (mark.company_guid.as_str(), mark.altmstid))
        .collect::<BTreeMap<_, _>>();
    let now = now_marks
        .iter()
        .map(|mark| (mark.company_guid.as_str(), mark.altmstid))
        .collect::<BTreeMap<_, _>>();
    let same_companies = now.len() == now_marks.len()
        && pre.len() == facts.pre_marks.len()
        && pre.keys().eq(now.keys());
    if !same_companies {
        reasons.push(Reason::CompanyScopeChanged);
    }
    let others_moved = pre
        .iter()
        .filter(|(guid, _)| **guid != facts.company_guid)
        .any(|(guid, before)| now.get(guid).is_some_and(|after| after != before));
    let target_marks = pre.get(facts.company_guid).zip(now.get(facts.company_guid));
    if let Some((before, after)) = target_marks {
        checks.target_mark_moved = passed(after > before);
        // Straight after the POST, the batch's creates are the only changes
        // the step may hold: one for each ledger sent. A later read is decided
        // by the ledgers' `ALTERID`s, below, once they are found.
        if facts.moment == Moment::JustPosted {
            checks.target_mark_step_one = passed(before.checked_add(count) == Some(*after));
        }
    }
    if others_moved {
        checks.other_marks_unmoved = Check::Failed;
    } else if same_companies {
        checks.other_marks_unmoved = Check::Passed;
    }
    let target_moved = target_marks.is_some_and(|(before, after)| before != after);

    // The index: where each name stands.
    let Some(item_reads) = items
        .iter()
        .map(|item| {
            let located = locate(item, masters)?;
            let absent = located.collisions.is_empty();
            let found = located.sole_exact_ledger.clone();
            let into_pre_image = located
                .collisions
                .iter()
                .map(|hit| hit.guid.to_ascii_lowercase())
                .find(|guid| facts.pre_image.contains_key(guid));
            let mut item_checks = Checks::none();
            item_checks.name = passed(found.is_some());
            item_checks.guid_new = found.as_ref().map_or(Check::NotChecked, |guid| {
                passed(!facts.pre_image.contains_key(guid))
            });
            Some(ItemRead {
                located,
                absent,
                found,
                into_pre_image,
                checks: item_checks,
            })
        })
        .collect::<Option<Vec<ItemRead>>>()
    else {
        reasons.push(Reason::MasterIndexNotUsable);
        return Judgement::read(
            MasterVerdictState::ReconciliationRequired,
            Vec::new(),
            checks,
            reasons,
            false,
        );
    };
    let name_absent = item_reads.iter().all(|item| item.absent);
    // Every item's index is built from the same masters: the first one's
    // pre-image is the book's.
    let current = item_reads[0].located.index.pre_image();
    let mut changed = false;
    let mut missing = false;
    for (guid, before) in facts.pre_image {
        match current.get(guid) {
            Some(after) if after != before => changed = true,
            None => missing = true,
            Some(_) => {}
        }
    }
    checks.pre_image_unchanged = passed(!changed && !missing);
    if changed {
        reasons.push(Reason::PreImageMasterChanged);
    }
    if missing {
        reasons.push(Reason::PreImageMasterMissing);
    }
    checks.name = all_of(item_reads.iter().map(|item| item.checks.name));
    checks.guid_new = all_of(item_reads.iter().map(|item| item.checks.guid_new));
    let altered = facts.counters.is_some_and(|counters| counters.altered > 0);
    let any_into_pre_image = item_reads.iter().any(|item| item.into_pre_image.is_some());

    // Either absent state is given only where its basis was measured; on any
    // other Tally the batch stays open, with the reason naming what is not.
    let uncovered = match read.order_coverage {
        OrderCoverage::Measured => None,
        OrderCoverage::NotMeasured(cause) => Some(cause.reason()),
    };

    // 2. Something that existed before was written to, by this create: Tally
    // counted an alteration, or a name resolves to a master that existed
    // before. A pre-image master that changed while nothing ties the change
    // to this create (another person's edit during the window) is not called
    // a write into it: it fails the pre-image check and is left to a person
    // below, holding the names, and it never reads absent (step 4).
    // 3. Another loaded company's master mark moved.
    let located = if altered || any_into_pre_image {
        if altered {
            reasons.push(Reason::TallyReportedAltered);
        }
        if any_into_pre_image {
            reasons.push(Reason::NameResolvesToExistingMaster);
        }
        let guids = item_reads
            .iter()
            .map(|item| {
                item.into_pre_image
                    .clone()
                    .filter(|guid| is_canonical_guid(guid))
            })
            .collect();
        Some((MasterVerdictState::PostedIntoExistingMaster, guids))
    } else if others_moved {
        reasons.push(Reason::OtherCompanyMarkMoved);
        // This verdict releases the names too, so with every name absent and
        // Tally's answer lost, when a create may still be waiting, it needs the
        // same measured order as the absent states; elsewhere the batch stays
        // open with the reason. With a name in the book the book itself refuses
        // a new create, as at steps 2 and 6.
        if let Some(uncovered) = uncovered.filter(|_| name_absent && !facts.answer_held) {
            reasons.push(uncovered);
            return Judgement::read(
                MasterVerdictState::ReconciliationRequired,
                Vec::new(),
                checks,
                reasons,
                name_absent,
            );
        }
        Some((MasterVerdictState::MasterWriteLocatedElsewhere, Vec::new()))
    } else {
        None
    };
    if let Some((state, guids)) = located {
        return match WriteLocated::over(facts, &item_reads) {
            WriteLocated::ForTheBatch => {
                Judgement::read(state, guids, checks, reasons, name_absent)
            }
            WriteLocated::NotForAbsentItems => {
                reasons.push(Reason::BatchLedgerAbsentWithoutCounters);
                Judgement::read(
                    MasterVerdictState::ReconciliationRequired,
                    Vec::new(),
                    checks,
                    reasons,
                    name_absent,
                )
            }
        };
    }

    // 4. After an unknown outcome: nothing was written anywhere we can see.
    let counters_claim_a_write = facts
        .counters
        .is_some_and(|counters| counters.created > 0 || counters.altered > 0);
    let absent_and_unchanged = facts.moment == Moment::Reconcile
        && name_absent
        && !changed
        && !missing
        && same_companies
        && !counters_claim_a_write;
    if absent_and_unchanged {
        reasons.extend(uncovered);
    }
    let settles = absent_and_unchanged && uncovered.is_none();
    if settles && target_marks.is_some() && !target_moved {
        return Judgement::read(
            MasterVerdictState::ConfirmedAbsent,
            Vec::new(),
            checks,
            vec![Reason::NotInBook],
            name_absent,
        );
    }
    // The mark moved since the intent: the create may have run and its ledger
    // been deleted, or another master changed. A ledger or group the pre-image
    // did not hold may be this create's ledger under another name, so any such
    // master keeps the batch open; a mark that went back (a restore, replaced
    // data) does too.
    let moved_forward = target_marks.is_some_and(|(before, after)| after > before);
    let master_new_since_intent = current
        .keys()
        .any(|guid| !facts.pre_image.contains_key(guid));
    if settles && moved_forward && !master_new_since_intent {
        return Judgement::read(
            MasterVerdictState::ConfirmedAbsentAfterChange,
            Vec::new(),
            checks,
            vec![Reason::NotInBook, Reason::MarkMovedSinceIntent],
            name_absent,
        );
    }
    // An absent name that stays open says why, where the read showed the
    // cause, on any Tally.
    if absent_and_unchanged {
        if moved_forward && master_new_since_intent {
            reasons.push(Reason::MasterNewSinceIntent);
        } else if target_marks.is_some_and(|(before, after)| after < before) {
            reasons.push(Reason::MarkWentBackSinceIntent);
        }
    }

    // 5. The ledgers the write should have made, each described field by
    // field from the one parent's rows.
    let mut item_reads = item_reads;
    for (item, read_item) in items.iter().zip(item_reads.iter_mut()) {
        let Some(guid) = &read_item.found else {
            continue;
        };
        match &read.party {
            PartyRead::Rows(rows) => {
                let mut matching = rows.iter().filter(|row| &row.guid == guid);
                match (matching.next(), matching.next()) {
                    (Some(row), None) => {
                        // The row's own name must be the one the index stored.
                        if row.name != item.name().as_str() {
                            read_item.checks.name = Check::Failed;
                        }
                        party_checks(item, row, &mut read_item.checks);
                    }
                    (None, _) => reasons.push(Reason::LedgerMissingFromParentRead),
                    (Some(_), Some(_)) => reasons.push(Reason::LedgerRepeatedInParentRead),
                }
            }
            PartyRead::NotRead => reasons.push(Reason::PartyReadNotMade),
            PartyRead::Unavailable => {}
        }
    }
    reasons.dedup();
    checks.name = all_of(item_reads.iter().map(|item| item.checks.name));
    checks.parent = all_of(item_reads.iter().map(|item| item.checks.parent));
    checks.tax_fields = all_of(item_reads.iter().map(|item| item.checks.tax_fields));
    checks.party_gstin = all_of(item_reads.iter().map(|item| item.checks.party_gstin));
    checks.opening_balance = all_of(item_reads.iter().map(|item| item.checks.opening_balance));
    // On a later read the step is the ledgers' own `ALTERID`s, and a failure
    // names what they show: a ledger changed since its create (by the person,
    // or after another change that came first), or one not after the intent.
    let mut step_reason = Reason::TargetMarkStepNotOne;
    if facts.moment == Moment::Reconcile {
        if let Some(intent_mark) = pre.get(facts.company_guid) {
            let alter_ids = item_reads
                .iter()
                .map(|item| {
                    item.found
                        .as_ref()
                        .and_then(|guid| current.get(guid).copied())
                })
                .collect::<Vec<_>>();
            if let Some(span) = span_after_intent(*intent_mark, &alter_ids) {
                checks.target_mark_step_one = match span {
                    Ok(()) => Check::Passed,
                    Err(reason) => {
                        step_reason = reason;
                        Check::Failed
                    }
                };
            }
        }
    }
    let found = item_reads
        .iter()
        .map(|item| item.found.clone())
        .collect::<Vec<_>>();
    let recordable = found
        .iter()
        .all(|guid| guid.as_deref().is_some_and(is_canonical_guid));
    if found.iter().any(Option::is_some) && !recordable {
        reasons.push(Reason::LedgerGuidNotRecordable);
    }
    if checks.all_passed() && recordable {
        return Judgement::read(
            MasterVerdictState::PostedVerified,
            found,
            checks,
            Vec::new(),
            name_absent,
        );
    }

    // 6. Tally's answer was lost: the one ledger is as sent, and it was
    // written by the first master change after the intent. A batch of more
    // than one is never settled this way.
    let first_change = match (
        found.as_slice(),
        pre.get(facts.company_guid),
        facts.counters,
        facts.answer_held,
    ) {
        ([Some(guid)], Some(intent_mark), None, false) => current
            .get(guid)
            .map(|alter_id| FirstChangeAfterIntent::of(*intent_mark, *alter_id)),
        _ => None,
    };
    if let Some(first_change) = &first_change {
        checks.first_change_after_intent = passed(first_change.is_ok());
    }
    let unattributed =
        facts.moment == Moment::Reconcile && checks.all_but_counters_passed() && recordable;
    let first_change = match first_change {
        Some(Ok(proof)) if unattributed => {
            return Judgement::unattributed(found, checks, name_absent, proof);
        }
        Some(Err(reason)) => Some(reason),
        Some(Ok(_)) | None => None,
    };

    // 7. Anything else is for a person.
    reasons.extend(reasons_of(&checks, step_reason));
    reasons.extend(first_change);
    if checks.counters == Check::NotChecked {
        reasons.push(Reason::CountersUnavailable);
    }
    if facts.moment == Moment::JustPosted && item_reads.iter().any(|item| item.absent) {
        reasons.push(Reason::LedgerAbsentAfterPost);
    }
    if item_reads.iter().any(|item| item.located.masters_hit > 1) {
        reasons.push(Reason::NameCollidesWithMoreThanOneMaster);
    }
    if reasons.is_empty() {
        reasons.push(Reason::Unclassified);
    }
    let guids = found
        .into_iter()
        .map(|guid| guid.filter(|guid| is_canonical_guid(guid)))
        .collect();
    Judgement::read(
        MasterVerdictState::ReconciliationRequired,
        guids,
        checks,
        reasons,
        name_absent,
    )
}

#[cfg(test)]
#[path = "agent_master_verdict_tests.rs"]
mod tests;
