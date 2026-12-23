//! A post approval that outlives the MCP call which asked for it (#725).
//!
//! `post_import` waits for the person at the native dialog only while the call
//! can afford to: an MCP host abandons a call after about a minute (#485,
//! #703). A dialog still open when the call returns stays open, held here, and
//! a later `post_import` of the same batch joins it or redeems its approval.
//!
//! Everything here is in memory, in the one process that showed the dialog. A
//! restarted process holds nothing, so no approval can be redeemed that a
//! person did not give to this process. An approval is bound to what the
//! person was shown, must be taken for posting within a fixed time of the
//! click, is redeemed once, and is spent under the import admission lock before
//! the dispatch intent is written. A cancelled call, a refused redemption, or a
//! redemption that ends before its intent lapses it. An approval that lapses
//! unredeemed leaves a note saying so, and nothing can post from a note. A No,
//! a timeout or an unanswered end is kept as its refusal and returned once to its
//! batch's next call, which does not ask the person again: for as long as an
//! approval would be kept, at most `MAX_KEPT_REFUSALS` at once, and not across
//! a withdrawal of the batch or a restart.
//!
//! A batch whose box with the voucher lines did not fit the screen (#1832) is
//! refused as before, and remembered in the same way: its next ask shows the
//! totals only, as an ordinary ask of that text. Nothing is shown twice in one
//! call, and no call chooses the form.
use super::super::failure_code::{FailureCode, ImportApprovalCode, ToolRequestCode};
use super::master_post::MasterPostRequest;
use super::master_review::HeldStockItem;
use super::post::NativePostRequest;
use super::{sha256_hex, write_private, ImportCompanyTuple, ImportLedgerLine};
use crate::tally::approved_import::{
    Answered, ApprovedImport, DialogRefusal, PendingPostApproval, PostKind, UnderLockRefusal,
};
use crate::tally::ledger_create_item::LedgerCreateBatch;
use crate::tally::stock_item_create::{
    render_stock_item_create, PreparedStockItem, StockItemWrites,
};
use crate::tally::VerifiedCompanyIdentity;
use bridge_tally_protocol::StandardLedgerCatalogBinding;
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use uuid::Uuid;

/// How long a call waits on its dialog, counted from the call's start, before
/// returning `pending`. Unit tests wait on scripted dialogs, where a long
/// budget only slows them.
#[cfg(not(test))]
pub(super) const CALL_BUDGET: Duration = Duration::from_secs(40);
#[cfg(test)]
pub(super) const CALL_BUDGET: Duration = Duration::from_millis(300);
/// The most a call that answers and posts may take in all: three quarters of
/// the roughly 60-second host timeout observed once (#485, #703).
pub(super) const CALL_CEILING: Duration = Duration::from_secs(45);
/// What a post took from its approval to its result at the largest batch
/// measured live: 200 Journals (D4, 26 Sep 2026, bridge#725), from the answer
/// to the end of the call, 20.95 s: the queue's re-checks 3.0 s, the POST 5.2 s,
/// the readback 12.1 s, and the spacing between them. A concurrent build ran,
/// so it overstates a quiet book; it is not measured above 200.
pub(super) const MEASURED_POST: Duration = Duration::from_millis(20_950);
pub(super) const MEASURED_POST_VOUCHERS: usize = 200;

/// What a redeem took from the start of its call to its result: the call that
/// finds an approval, checks the book afresh, posts and reads back. Measured
/// live once, 50 Journals on a small synthetic book (L1-a, 28 Sep 2026,
/// bridge#725): 18.09 s. A joining call redeems only a click it finds already
/// made, so it starts the redeem within moments of its own start: this check
/// then limits the batch to the size measured, and bounds nothing on a large
/// book, where a redeem costs what a fresh redeeming call does (#852).
pub(super) const MEASURED_REDEEM: Duration = Duration::from_millis(18_090);
pub(super) const MEASURED_REDEEM_VOUCHERS: usize = 50;

/// Whether work that costs `measured`, measured live at up to
/// `measured_vouchers`, fits under the ceiling when it starts `elapsed` into
/// its call.
fn fits_within(
    measured: Duration,
    measured_vouchers: usize,
    elapsed: Duration,
    vouchers: usize,
) -> bool {
    vouchers <= measured_vouchers
        && elapsed
            .checked_add(measured)
            .is_some_and(|total| total <= CALL_CEILING)
}

/// Whether an approval answered `elapsed` into its call may be posted in that
/// same call, as before #725: only when a post that costs `measured` still fits
/// under the ceiling. Otherwise the next call redeems it, after checking the
/// book again.
fn fits_with(measured: Duration, elapsed: Duration, vouchers: usize) -> bool {
    fits_within(measured, MEASURED_POST_VOUCHERS, elapsed, vouchers)
}

/// How long an answered approval may wait to be taken for posting, from the
/// click. The owner approved 15 minutes (#725) after it was compared with 5, 10
/// and 30 minutes, a limit scaled by voucher count, and one renewed per chunk
/// (bridge#792): a late take re-runs every check, and 15 is the smallest round
/// value the projected chunked runs also fit.
pub(super) const APPROVAL_TTL: Duration = Duration::from_secs(15 * 60);
/// A dialog is given at least this long in the call that starts it, so the
/// dialog is up before the call returns even when the checks used the budget.
#[cfg(not(test))]
pub(super) const MIN_DIALOG_WAIT: Duration = Duration::from_secs(1);
#[cfg(test)]
pub(super) const MIN_DIALOG_WAIT: Duration = Duration::from_millis(50);
/// How long a caller is asked to wait before calling again about a dialog
/// still open, so that no agent calls in a tight loop.
pub(super) const RETRY_AFTER: Duration = Duration::from_secs(15);
/// A lapse note is a few hundred bytes; anything larger is not one.
const MAX_LAPSE_NOTE_BYTES: u64 = 4_096;

/// Whether the calling tool call has been withdrawn (#554, #725).
fn call_withdrawn() -> bool {
    crate::tally::runtime::TOOL_CANCELLATION
        .try_with(|token| token.is_cancelled())
        .unwrap_or(false)
}

/// What the person was shown and what it is about, fixed when the dialog is
/// asked. A redemption whose fresh checks produce a different binding is
/// refused: the approval covered something else.
///
/// It is for one kind of post, and the kind is part of what is compared: a
/// voucher binding and a master binding are never equal, whatever else they
/// share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ApprovalBinding {
    form: PreviewForm,
    batch_sha256: String,
    endpoint_origin: Option<String>,
    preview_sha256: String,
    subject: BindingSubject,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum BindingSubject {
    Vouchers {
        company: Option<ImportCompanyTuple>,
        voucher_count: usize,
        ledgers: Vec<(String, String)>,
    },
    /// One request of ledger `Create`s: the verified company's tuple and the
    /// whole batch, whose every item holds the name, the kind with its side,
    /// GSTIN, duty head and bill-by-bill flag, and so the parent derived from it.
    Masters {
        company: MasterCompanyTuple,
        batch: LedgerCreateBatch,
    },
    /// One stock item `Create`: the verified company's tuple and every value
    /// it writes, owned. A post of the masters kind, never equal to a ledger
    /// binding, whose subject is the other variant. Boxed: the writes are
    /// many times the size of the other subjects.
    StockItem {
        company: MasterCompanyTuple,
        writes: Box<StockItemWrites>,
    },
}

/// The verified company a master approval is for, as the person was shown it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MasterCompanyTuple {
    name: String,
    guid: String,
    company_number: String,
    books_from: String,
}

impl MasterCompanyTuple {
    fn of(company: &VerifiedCompanyIdentity) -> Self {
        Self {
            name: company.display_name().to_string(),
            guid: company.company_guid().to_string(),
            company_number: company.company_number().to_string(),
            books_from: company.books_from_yyyymmdd().to_string(),
        }
    }
}

impl ApprovalBinding {
    pub(super) fn new(
        line: &ImportLedgerLine,
        preview: &str,
        ledgers: &StandardLedgerCatalogBinding,
        form: PreviewForm,
    ) -> Self {
        Self {
            form,
            batch_sha256: line.sha256.clone(),
            endpoint_origin: line.endpoint_origin.clone(),
            preview_sha256: sha256_hex(preview.as_bytes()),
            subject: BindingSubject::Vouchers {
                company: line.company.clone(),
                voucher_count: line.vouchers.len(),
                ledgers: ledgers
                    .pairs()
                    .map(|(name, guid)| (name.to_string(), guid.to_ascii_lowercase()))
                    .collect(),
            },
        }
    }

    /// The binding of one request of ledger `Create`s: the batch digest, the
    /// endpoint, the verified company tuple, every field of every item, and
    /// the preview the person was shown.
    pub(super) fn masters(
        batch_sha256: &str,
        endpoint_origin: &str,
        company: &VerifiedCompanyIdentity,
        batch: &LedgerCreateBatch,
        preview: &str,
    ) -> Self {
        Self {
            // A ledger create has the one form: its box lists every item.
            form: PreviewForm::Listed,
            batch_sha256: batch_sha256.to_string(),
            endpoint_origin: Some(endpoint_origin.to_string()),
            preview_sha256: sha256_hex(preview.as_bytes()),
            subject: BindingSubject::Masters {
                company: MasterCompanyTuple::of(company),
                batch: batch.clone(),
            },
        }
    }

    /// The binding of one stock item `Create`: the digest of the bytes its one
    /// renderer gives, the endpoint, the verified company tuple the item was
    /// prepared for, every value it writes, and the preview the person was
    /// shown. The digest is the prepared value's own, so no caller supplies it.
    pub(super) fn stock_item(
        endpoint_origin: &str,
        prepared: &PreparedStockItem,
        preview: &str,
    ) -> Self {
        Self {
            // One item has the one form: its box shows every copied field.
            form: PreviewForm::Listed,
            batch_sha256: sha256_hex(render_stock_item_create(prepared).as_bytes()),
            endpoint_origin: Some(endpoint_origin.to_string()),
            preview_sha256: sha256_hex(preview.as_bytes()),
            subject: BindingSubject::StockItem {
                company: MasterCompanyTuple::of(prepared.company()),
                writes: Box::new(prepared.writes().clone()),
            },
        }
    }

    /// The digest this binding names, for tests that tie it to the bytes.
    #[cfg(test)]
    pub(super) fn digest_for_test(&self) -> &str {
        &self.batch_sha256
    }

    pub(super) fn kind(&self) -> PostKind {
        match self.subject {
            BindingSubject::Vouchers { .. } => PostKind::Vouchers,
            BindingSubject::Masters { .. } | BindingSubject::StockItem { .. } => PostKind::Masters,
        }
    }

    /// The vouchers this binding covers; masters have none.
    fn voucher_count(&self) -> Option<usize> {
        match self.subject {
            BindingSubject::Vouchers { voucher_count, .. } => Some(voucher_count),
            BindingSubject::Masters { .. } | BindingSubject::StockItem { .. } => None,
        }
    }
}

/// The request an approval is held with, by kind. An approval taken for a post
/// returns this, so the caller cannot receive a voucher request for a master
/// approval or the reverse without matching on it.
pub(super) enum HeldRequest {
    Vouchers(NativePostRequest),
    Masters(MasterPostRequest),
    /// One stock item `Create`, held as prepared: its bytes are rendered from
    /// it by the one renderer whenever they are compared. Only
    /// `ShownStockItem::ask` can make a [`HeldStockItem`], beside the binding
    /// and the dialog of the same item, so no other code can hold one.
    StockItem(HeldStockItem),
}

impl HeldRequest {
    pub(super) fn kind(&self) -> PostKind {
        match self {
            Self::Vouchers(_) => PostKind::Vouchers,
            Self::Masters(_) | Self::StockItem(_) => PostKind::Masters,
        }
    }
}

impl From<NativePostRequest> for HeldRequest {
    fn from(native: NativePostRequest) -> Self {
        Self::Vouchers(native)
    }
}

impl From<MasterPostRequest> for HeldRequest {
    fn from(request: MasterPostRequest) -> Self {
        Self::Masters(request)
    }
}

enum Held {
    /// The dialog is open, or answered with no call yet to collect it.
    /// `dialog` is `None` while a call waits on it.
    Pending {
        binding: ApprovalBinding,
        dialog: Option<PendingPostApproval>,
        held: HeldRequest,
    },
    /// The person approved, and no call has redeemed it yet.
    Approved {
        binding: ApprovalBinding,
        id: Uuid,
        request: Box<ApprovedImport>,
        held: HeldRequest,
        answered: Answered,
    },
    /// Taken by the call posting it; spent when that call's intent is admitted.
    Redeeming { id: Uuid, answered: Answered },
}

/// Which text of a batch an ask shows. Only [`PostApprovals::begin`] makes
/// [`PreviewForm::TotalsOnly`]: a batch whose box with the voucher lines did
/// not fit the screen, asked again. It never applies to one voucher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PreviewForm {
    /// The voucher lines, when they fit the dialog's caps, else the totals.
    Listed,
    /// The totals only, the text a batch gets when its voucher lines do not fit.
    TotalsOnly,
}

/// A batch whose box with the voucher lines did not fit the screen, and when
/// it was seen not to: kept as long as an approval would be.
struct ListedDidNotFit {
    batch_id: String,
    seen: Answered,
}

/// What a `post_import` call finds held for its batch.
pub(super) enum Begin {
    /// Nothing held: check the batch and ask, showing this form.
    Ask(PreviewForm),
    /// A dialog for this batch is open and this call may wait on it.
    Join(PendingPostApproval),
    /// Another call is already waiting on this batch's dialog.
    Waiting,
    /// This batch is approved, bound to this form: check it afresh and redeem.
    Redeem(PreviewForm),
    /// Something else is held; refused with this code.
    Busy(&'static str),
    /// This batch's dialog ended in a refusal no call has read: returned now.
    Refused(KeptRefusalCode),
}

/// A kept refusal, as the one call that reads it receives it (#2516).
/// Only [`PostApprovals::take_refusal`] makes one, so only a refusal that was
/// kept between calls can carry the cause `approval_answered_earlier`; a No given to a
/// call while it waits is a plain code, as before.
pub(super) struct KeptRefusalCode(DialogRefusal);

impl KeptRefusalCode {
    /// The refusal's own code, unchanged, for tests that read it: the product
    /// only converts it into the tool's failure.
    #[cfg(test)]
    pub(super) fn code(&self) -> &'static str {
        FailureCode::from(self.0).as_str()
    }

    /// A kept `refusal`, for tests of one no scripted dialog gives, such as a
    /// timeout.
    #[cfg(test)]
    pub(in crate::agent) fn kept_for_test(refusal: DialogRefusal) -> Self {
        Self(refusal)
    }
}

impl From<KeptRefusalCode> for crate::agent::ToolFailure {
    fn from(kept: KeptRefusalCode) -> Self {
        let mut failure = Self::from(FailureCode::from(kept.0));
        failure.cause = Some(crate::agent::APPROVAL_ANSWERED_EARLIER);
        failure
    }
}

/// What waiting on a joined dialog came to.
pub(super) enum Joined {
    StillOpen { remaining: Duration },
    Approved,
    Refused(FailureCode),
}

/// An approval taken by the call about to post it. Whatever way that call
/// ends, an approval it did not spend lapses when this drops: it is never
/// offered again, and it never blocks another post.
pub(super) struct Redemption<'a> {
    approvals: &'a PostApprovals,
    batch_id: String,
    id: Uuid,
}

impl Redemption<'_> {
    pub(super) fn id(&self) -> Uuid {
        self.id
    }

    /// The batch this approval was taken for.
    pub(super) fn batch_id(&self) -> &str {
        &self.batch_id
    }

    /// Spend this approval, once: its own batch and id, through the holder
    /// that gave it, so a call can spend only what it took.
    pub(super) fn spend(&self) -> Result<(), UnderLockRefusal> {
        self.approvals.spend(&self.batch_id, self.id)
    }
}

impl Drop for Redemption<'_> {
    fn drop(&mut self) {
        self.approvals
            .release_unspent(&self.batch_id, self.id, "post_refused_before_intent");
    }
}

/// The kind of post a held approval or dialog is for. A taken approval carries
/// no binding and has none.
fn held_kind(held: &Held) -> Option<PostKind> {
    match held {
        Held::Pending { binding, .. } | Held::Approved { binding, .. } => Some(binding.kind()),
        Held::Redeeming { .. } => None,
    }
}

/// The refusal of a held dialog that ended without an approval (declined,
/// timed out, or ended with no answer), and when it was given: the click, or
/// now for a dialog that ended with no answer, which has no click.
fn refusal_of(held: &Held) -> Option<(DialogRefusal, Answered)> {
    match held {
        Held::Pending {
            dialog: Some(dialog),
            ..
        } => dialog.refusal().map(|refusal| {
            let answered = dialog.answered().unwrap_or_else(|| Answered {
                approved: false,
                at: std::time::Instant::now(),
                at_wall: SystemTime::now(),
            });
            (refusal, answered)
        }),
        _ => None,
    }
}

/// A refusal no call has read yet: the person's No, a timeout, or a dialog that
/// ended unanswered. It is only which refusal it was: it approves nothing and holds nothing.
struct KeptRefusal {
    batch_id: String,
    refusal: DialogRefusal,
    answered: Answered,
}

/// How many batches' unread refusals are kept at once. Past it the oldest is
/// dropped, and that batch's next call asks the person again.
pub(super) const MAX_KEPT_REFUSALS: usize = 32;

/// The approvals one process holds: one batch's dialog or approval at a time,
/// and the unread refusals of other batches.
pub(in crate::agent) struct PostApprovals {
    imports: PathBuf,
    held: Mutex<Option<(String, Held)>>,
    /// Refusals that landed while no call waited, one per batch, oldest first.
    /// Each is returned once, to its own batch's next call, instead of asking
    /// the person again (#725). They block no other batch. Locked only while
    /// `held` is.
    refusals: Mutex<std::collections::VecDeque<KeptRefusal>>,
    /// Batches whose listed box did not fit the screen, one per batch, oldest
    /// first, noted from the dialog's own task (#1832). The note takes only
    /// this lock; `begin` and `revoke` take it while they hold `held`, never
    /// the other way round.
    listed_did_not_fit: std::sync::Arc<Mutex<std::collections::VecDeque<ListedDidNotFit>>>,
    ttl: Duration,
    measured_post: Duration,
    measured_redeem: Duration,
}

impl PostApprovals {
    pub(in crate::agent) fn new(data_dir: &Path) -> Self {
        Self {
            imports: data_dir.join("imports"),
            held: Mutex::new(None),
            refusals: Mutex::new(std::collections::VecDeque::new()),
            listed_did_not_fit: std::sync::Arc::default(),
            ttl: APPROVAL_TTL,
            measured_post: MEASURED_POST,
            measured_redeem: MEASURED_REDEEM,
        }
    }

    /// This holder with its redeems measured at `measured`: a test drives the
    /// joined-too-late branch through a real call with it.
    #[cfg(test)]
    pub(in crate::agent) fn with_measured_redeem(mut self, measured: Duration) -> Self {
        self.measured_redeem = measured;
        self
    }

    /// Whether a joining call that finds a click already made `elapsed` into
    /// it may redeem it in that call (#725 slice 2.0): a batch no larger than
    /// the redeem measured live, whose measured cost fits under the ceiling
    /// from here. A measurement, not a bound on what the redeem then takes.
    pub(super) fn redeem_fits_in_call(&self, elapsed: Duration, vouchers: usize) -> bool {
        fits_within(
            self.measured_redeem,
            MEASURED_REDEEM_VOUCHERS,
            elapsed,
            vouchers,
        )
    }

    #[cfg(test)]
    pub(super) fn with_ttl(data_dir: &Path, ttl: Duration) -> Self {
        let mut approvals = Self::new(data_dir);
        approvals.ttl = ttl;
        approvals
    }

    /// Whether a post answered `elapsed` into its call fits in that call, at
    /// this holder's measured post cost.
    pub(super) fn fits_in_call(&self, elapsed: Duration, vouchers: usize) -> bool {
        fits_with(self.measured_post, elapsed, vouchers)
    }

    /// A holder whose posts are measured at `measured`: a test drives the
    /// answered-too-late branch through a real call with it.
    #[cfg(test)]
    pub(in crate::agent) fn with_measured_post(data_dir: &Path, measured: Duration) -> Self {
        let mut approvals = Self::new(data_dir);
        approvals.measured_post = measured;
        approvals
    }

    /// An approval for `batch_id` already taken by a posting call, with no
    /// dialog or request behind it: enough for the cancellation path's tests.
    #[cfg(test)]
    pub(in crate::agent) fn redeeming_for_test(&self, batch_id: &str) -> Uuid {
        let id = Uuid::new_v4();
        *self.slot() = Some((
            batch_id.to_string(),
            Held::Redeeming {
                id,
                answered: Answered {
                    approved: true,
                    at: std::time::Instant::now(),
                    at_wall: SystemTime::now(),
                },
            },
        ));
        id
    }

    /// Whether anything is held for `batch_id`.
    #[cfg(test)]
    pub(in crate::agent) fn holds(&self, batch_id: &str) -> bool {
        self.slot()
            .as_ref()
            .is_some_and(|(held_batch, _)| held_batch == batch_id)
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, Option<(String, Held)>> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn refusals(&self) -> std::sync::MutexGuard<'_, std::collections::VecDeque<KeptRefusal>> {
        let mut refusals = self
            .refusals
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A refusal is kept as long as an approval would be, from the click,
        // on both clocks.
        refusals.retain(|kept| !self.expired(&kept.answered));
        refusals
    }

    /// The batches whose listed box did not fit, those still in their time.
    fn listed_did_not_fit(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::VecDeque<ListedDidNotFit>> {
        let mut facts = self
            .listed_did_not_fit
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        facts.retain(|fact| !self.expired(&fact.seen));
        facts
    }

    /// What the dialog task of an ask of `batch_id`'s listed form calls if its
    /// box did not fit the screen: the batch's next ask shows the totals. Given
    /// only for a batch asked in its listed form; the totals form has none.
    pub(super) fn note_listed_did_not_fit(&self, batch_id: &str) -> Box<dyn FnOnce() + Send> {
        let facts = std::sync::Arc::clone(&self.listed_did_not_fit);
        let batch_id = batch_id.to_string();
        Box::new(move || {
            let mut facts = facts
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            facts.retain(|fact| fact.batch_id != batch_id);
            facts.push_back(ListedDidNotFit {
                batch_id,
                seen: Answered {
                    approved: false,
                    at: std::time::Instant::now(),
                    at_wall: SystemTime::now(),
                },
            });
            while facts.len() > MAX_KEPT_REFUSALS {
                facts.pop_front();
            }
        })
    }

    /// Keep `batch_id`'s refusal, given at `answered`, for its next call, in
    /// place of any earlier one. One already past its time is not kept, so it
    /// never pushes a live one out.
    fn keep_refusal(&self, batch_id: String, refusal: DialogRefusal, answered: Answered) {
        let mut refusals = self.refusals();
        refusals.retain(|kept| kept.batch_id != batch_id);
        if self.expired(&answered) {
            return;
        }
        refusals.push_back(KeptRefusal {
            batch_id,
            refusal,
            answered,
        });
        while refusals.len() > MAX_KEPT_REFUSALS {
            refusals.pop_front();
        }
    }

    /// `batch_id`'s kept refusal, removed: it is returned once.
    fn take_refusal(&self, batch_id: &str) -> Option<KeptRefusalCode> {
        let mut refusals = self.refusals();
        let at = refusals.iter().position(|kept| kept.batch_id == batch_id)?;
        refusals
            .remove(at)
            .map(|kept| KeptRefusalCode(kept.refusal))
    }

    fn expired(&self, answered: &Answered) -> bool {
        self.remaining(answered).is_zero()
    }

    /// How long an approval given at `answered` may still be redeemed: the
    /// less of what either clock leaves.
    fn remaining(&self, answered: &Answered) -> Duration {
        let wall_age = SystemTime::now()
            .duration_since(answered.at_wall)
            .unwrap_or(Duration::ZERO);
        let age = answered.at.elapsed().max(wall_age);
        self.ttl.saturating_sub(age)
    }

    /// How long `batch_id`'s held approval may still be redeemed, counted from
    /// the click; `None` when no approval of it is held.
    pub(super) fn approval_remaining(&self, batch_id: &str) -> Option<Duration> {
        match self.slot().as_ref() {
            Some((held_batch, Held::Approved { answered, .. })) if held_batch == batch_id => {
                Some(self.remaining(answered))
            }
            _ => None,
        }
    }

    /// Whether `batch_id`'s held dialog has an answer stamped, for tests that
    /// must wait for a person's scripted click to land.
    #[cfg(test)]
    pub(in crate::agent) fn answered_for_test(&self, batch_id: &str) -> bool {
        matches!(
            self.slot().as_ref(),
            Some((held_batch, Held::Pending { dialog: Some(dialog), .. }))
                if held_batch == batch_id && dialog.answered().is_some()
        )
    }

    /// Whether a call is waiting on `batch_id`'s held dialog: it has taken the
    /// dialog out of the slot to wait on it.
    #[cfg(test)]
    pub(in crate::agent) fn joined_for_test(&self, batch_id: &str) -> bool {
        matches!(
            self.slot().as_ref(),
            Some((held_batch, Held::Pending { dialog: None, .. })) if held_batch == batch_id
        )
    }

    /// What a call re-entered to redeem a joined approval finds (#725 slice
    /// 2.0). Only this batch's approval, still in its time, lets it go on:
    /// anything else is refused, and nothing is asked, so such a call can
    /// never show a second dialog.
    pub(super) fn begin_redeem(&self, batch_id: &str) -> Result<PreviewForm, ImportApprovalCode> {
        let mut slot = self.slot();
        let expired = matches!(
            slot.as_ref(),
            Some((held_batch, Held::Approved { answered, .. }))
                if held_batch == batch_id && self.expired(answered)
        );
        self.settle(&mut slot);
        if expired {
            return Err(ImportApprovalCode::Expired);
        }
        match slot.as_ref() {
            Some((held_batch, Held::Approved { binding, .. })) if held_batch == batch_id => {
                Ok(binding.form)
            }
            Some((held_batch, Held::Redeeming { .. })) if held_batch == batch_id => {
                Err(ImportApprovalCode::InUse)
            }
            _ => Err(ImportApprovalCode::Revoked),
        }
    }

    /// The form an ask of `batch_id` shows: the totals only when its listed
    /// box did not fit the screen and that is still remembered.
    fn form_to_ask(&self, batch_id: &str) -> PreviewForm {
        if self
            .listed_did_not_fit()
            .iter()
            .any(|fact| fact.batch_id == batch_id)
        {
            PreviewForm::TotalsOnly
        } else {
            PreviewForm::Listed
        }
    }

    pub(super) fn begin(&self, batch_id: &str) -> Begin {
        let mut slot = self.slot();
        self.settle(&mut slot);
        // A No, a timeout or an unanswered end this batch has not read is
        // returned to this call, and the person is not asked again (#725).
        if let Some(code) = self.take_refusal(batch_id) {
            return Begin::Refused(code);
        }
        let Some((held_batch, held)) = slot.as_mut() else {
            return Begin::Ask(self.form_to_ask(batch_id));
        };
        if *held_batch != batch_id {
            return Begin::Busy(ImportApprovalCode::Busy.as_str());
        }
        match held {
            Held::Pending { dialog, .. } => match dialog.take() {
                Some(dialog) => Begin::Join(dialog),
                None => Begin::Waiting,
            },
            Held::Approved { binding, .. } => Begin::Redeem(binding.form),
            Held::Redeeming { .. } => Begin::Busy(ImportApprovalCode::InUse.as_str()),
        }
    }

    /// Let go of what can no longer be redeemed: a dialog that ended without
    /// an approval, and an approval past its time, whether or not a call has
    /// collected it yet. Neither blocks another batch. A refusal is
    /// kept for its own batch's next call; the dialog itself is dropped.
    fn settle(&self, slot: &mut Option<(String, Held)>) {
        if let Some((refusal, answered)) = slot.as_ref().and_then(|(_, held)| refusal_of(held)) {
            if let Some((batch_id, _dialog)) = slot.take() {
                self.keep_refusal(batch_id, refusal, answered);
            }
            return;
        }
        let finished = match slot.as_ref() {
            Some((
                _,
                Held::Pending {
                    dialog: Some(dialog),
                    ..
                },
            )) => dialog
                .answered()
                .is_some_and(|answered| self.expired(&answered)),
            Some((_, Held::Approved { answered, .. })) => self.expired(answered),
            _ => false,
        };
        if finished {
            if let Some((batch_id, held)) = slot.take() {
                self.lapse(&batch_id, held, "approval_expired");
            }
        }
    }

    /// Hold a dialog the asking call could not wait out. Refused, and the
    /// dialog closed, when that call was withdrawn meanwhile.
    pub(super) fn hold_pending(
        &self,
        batch_id: &str,
        binding: ApprovalBinding,
        dialog: PendingPostApproval,
        held: impl Into<HeldRequest>,
    ) -> Result<(), FailureCode> {
        let mut slot = self.slot();
        // Checked under the lock: a withdrawal cancels before it revokes, so
        // a hold either lands before the revocation or sees the cancellation.
        if call_withdrawn() {
            return Err(ToolRequestCode::RequestCancelled.into());
        }
        if slot.is_some() {
            // Dropping `dialog` closes it: nothing can hold two.
            return Err(ImportApprovalCode::Busy.into());
        }
        *slot = Some((
            batch_id.to_string(),
            Held::Pending {
                binding,
                dialog: Some(dialog),
                held: held.into(),
            },
        ));
        Ok(())
    }

    /// Settle a joined wait: put an open dialog back, keep an approval that
    /// has not run out, and let go of a refusal.
    pub(super) fn settle_join(
        &self,
        batch_id: &str,
        waited: Result<(Result<ApprovedImport, DialogRefusal>, Answered), PendingPostApproval>,
    ) -> Joined {
        let mut slot = self.slot();
        let Some((held_batch, Held::Pending { dialog, .. })) = slot.as_mut() else {
            // Revoked while this call waited: whatever was answered is dropped.
            return Joined::Refused(ImportApprovalCode::Revoked.into());
        };
        if *held_batch != batch_id {
            return Joined::Refused(ImportApprovalCode::Revoked.into());
        }
        match waited {
            Err(open) => {
                let remaining = open.remaining();
                *dialog = Some(open);
                Joined::StillOpen { remaining }
            }
            Ok((Err(refusal), _)) => {
                *slot = None;
                Joined::Refused(refusal.into())
            }
            Ok((Ok(request), answered)) => {
                let Some((_, Held::Pending { binding, held, .. })) = slot.take() else {
                    unreachable!("matched as pending above");
                };
                let held = approved(binding, request, held, answered);
                if self.expired(&answered) {
                    self.lapse(batch_id, held, "approval_expired");
                    return Joined::Refused(ImportApprovalCode::Expired.into());
                }
                *slot = Some((batch_id.to_string(), held));
                Joined::Approved
            }
        }
    }

    /// Keep an approval answered in the asking call for a later one, or for
    /// this call to take at once. Refused when the call was withdrawn.
    pub(super) fn hold_approved(
        &self,
        batch_id: &str,
        binding: ApprovalBinding,
        request: ApprovedImport,
        held: impl Into<HeldRequest>,
        answered: Answered,
    ) -> Result<(), FailureCode> {
        let mut slot = self.slot();
        if call_withdrawn() {
            return Err(ToolRequestCode::RequestCancelled.into());
        }
        if slot.is_some() {
            return Err(ImportApprovalCode::Busy.into());
        }
        *slot = Some((
            batch_id.to_string(),
            approved(binding, request, held.into(), answered),
        ));
        Ok(())
    }

    /// Take this batch's approval for the call about to post it. Refused, and
    /// the approval lapsed, when the fresh checks are for another kind of post
    /// than the approval is (decided by kind, never by a count), bound anything
    /// other than what the person was shown, or the approval is for another
    /// voucher count.
    pub(super) fn take_for_dispatch(
        &self,
        batch_id: &str,
        fresh: &ApprovalBinding,
    ) -> Result<(Redemption<'_>, ApprovedImport, HeldRequest), ImportApprovalCode> {
        let mut slot = self.slot();
        let expired = matches!(
            slot.as_ref(),
            Some((held_batch, Held::Approved { answered, .. }))
                if held_batch == batch_id && self.expired(answered)
        );
        self.settle(&mut slot);
        if expired {
            return Err(ImportApprovalCode::Expired);
        }
        match slot.take() {
            Some((
                held_batch,
                Held::Approved {
                    binding,
                    id,
                    request,
                    held,
                    answered,
                },
            )) if held_batch == batch_id => {
                // The kind first: the binding, the approved request and the
                // held request must each be for the kind being posted. Then
                // everything the person was shown, and for vouchers only, the
                // count they were asked about.
                let wanted = fresh.kind();
                if binding.kind() != wanted
                    || request.post_kind() != wanted
                    || held.kind() != wanted
                    || !held_matches_approved(&held, &request)
                    || binding != *fresh
                    || request.voucher_count() != fresh.voucher_count()
                {
                    self.write_lapse_note(batch_id, answered, "approval_binding_changed");
                    return Err(ImportApprovalCode::BindingChanged);
                }
                *slot = Some((batch_id.to_string(), Held::Redeeming { id, answered }));
                Ok((
                    Redemption {
                        approvals: self,
                        batch_id: batch_id.to_string(),
                        id,
                    },
                    *request,
                    held,
                ))
            }
            other => {
                // Another call already took it: in use, not revoked.
                let in_use = matches!(
                    &other,
                    Some((held_batch, Held::Redeeming { .. })) if held_batch == batch_id
                );
                *slot = other;
                Err(if in_use {
                    ImportApprovalCode::InUse
                } else {
                    ImportApprovalCode::Revoked
                })
            }
        }
    }

    /// Spend the approval, once. Called under the import admission lock just
    /// before the dispatch intent is written; a second call, or one after a
    /// revocation, is refused and writes no intent.
    pub(super) fn spend(&self, batch_id: &str, approval: Uuid) -> Result<(), UnderLockRefusal> {
        let mut slot = self.slot();
        match slot.as_ref() {
            Some((held_batch, Held::Redeeming { id, .. }))
                if held_batch == batch_id && *id == approval =>
            {
                *slot = None;
                Ok(())
            }
            _ => Err(UnderLockRefusal::ApprovalRevoked),
        }
    }

    /// An approval taken and not spent lapses; it is never offered again.
    fn release_unspent(&self, batch_id: &str, approval: Uuid, reason: &str) {
        let mut slot = self.slot();
        if let Some((held_batch, Held::Redeeming { id, answered })) = slot.as_ref() {
            if held_batch == batch_id && *id == approval {
                let answered = *answered;
                *slot = None;
                self.write_lapse_note(batch_id, answered, reason);
            }
        }
    }

    /// Withdraw whatever is held for `batch_id` as a voucher post: see
    /// [`Self::revoke_of`].
    pub(in crate::agent) fn revoke(&self, batch_id: &str, reason: &str) {
        self.revoke_of(PostKind::Vouchers, batch_id, reason);
    }

    /// Withdraw whatever is held for `batch_id` as a post of `kind`: an open
    /// dialog is closed, an approval, redeemed or not, can no longer be spent,
    /// and an unread refusal is dropped, so the next call asks again. An
    /// approval held for the other kind of post is left as it is: a call that
    /// names a batch of the other kind (a voucher batch id given to the master
    /// tool, or the reverse) cannot withdraw it.
    pub(in crate::agent) fn revoke_of(&self, kind: PostKind, batch_id: &str, reason: &str) {
        let mut slot = self.slot();
        if slot.as_ref().is_some_and(|(held_batch, held)| {
            held_batch == batch_id && held_kind(held).is_some_and(|held| held != kind)
        }) {
            return;
        }
        self.refusals().retain(|kept| kept.batch_id != batch_id);
        self.listed_did_not_fit()
            .retain(|fact| fact.batch_id != batch_id);
        if slot
            .as_ref()
            .is_some_and(|(held_batch, _)| held_batch == batch_id)
        {
            if let Some((_, held)) = slot.take() {
                self.lapse(batch_id, held, reason);
            }
        }
    }

    /// [`Self::revoke_unredeemed_of`] for a voucher post.
    pub(super) fn revoke_unredeemed(&self, batch_id: &str, reason: &str) {
        self.revoke_unredeemed_of(PostKind::Vouchers, batch_id, reason);
    }

    /// Withdraw `batch_id`'s approval of a post of `kind` if it was given and
    /// not taken: a call that was to redeem it was refused before taking it.
    /// That is an approval a call has collected (`Approved`), and one clicked
    /// while no call waited, whose dialog still sits in the slot with its
    /// answer. An open or declined dialog, one a call is waiting on, a taken
    /// approval, another batch's hold and an approval of the other kind of post
    /// are left as they are.
    pub(super) fn revoke_unredeemed_of(&self, kind: PostKind, batch_id: &str, reason: &str) {
        let mut slot = self.slot();
        if matches!(
            slot.as_ref(),
            Some((held_batch, held @ Held::Approved { .. }))
                if held_batch == batch_id && held_kind(held) == Some(kind)
        ) || matches!(
            slot.as_ref(),
            Some((held_batch, held @ Held::Pending { dialog: Some(dialog), .. }))
                if held_batch == batch_id
                    && held_kind(held) == Some(kind)
                    && dialog.answered().is_some_and(|answered| answered.approved)
        ) {
            if let Some((_, held)) = slot.take() {
                self.lapse(batch_id, held, reason);
            }
        }
    }

    /// The last approval of `batch_id` that lapsed unredeemed, if any. It is a
    /// report only: nothing reads it as an approval.
    pub(super) fn lapse_note(&self, batch_id: &str) -> Option<Value> {
        let file = std::fs::File::open(self.lapse_note_path(batch_id)?).ok()?;
        let mut bytes = Vec::new();
        file.take(MAX_LAPSE_NOTE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > MAX_LAPSE_NOTE_BYTES {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    /// Let go of `held`: a dialog is closed by dropping it; an approval that
    /// was given, collected or not, leaves a note.
    fn lapse(&self, batch_id: &str, held: Held, reason: &str) {
        let answered = match &held {
            Held::Pending {
                dialog: Some(dialog),
                ..
            } => dialog.answered().filter(|answered| answered.approved),
            Held::Pending { dialog: None, .. } => None,
            Held::Approved { answered, .. } | Held::Redeeming { answered, .. } => Some(*answered),
        };
        drop(held);
        if let Some(answered) = answered {
            self.write_lapse_note(batch_id, answered, reason);
        }
    }

    fn lapse_note_path(&self, batch_id: &str) -> Option<PathBuf> {
        let uuid = batch_id
            .strip_prefix("bridge-")
            .and_then(|id| Uuid::parse_str(id).ok())?;
        Some(
            self.imports
                .join(format!("bridge-{uuid}.approval_lapse.json")),
        )
    }

    /// Best effort: a note that cannot be written loses a report, never an
    /// approval, since none is ever read back from it.
    fn write_lapse_note(&self, batch_id: &str, answered: Answered, reason: &str) {
        let Some(path) = self.lapse_note_path(batch_id) else {
            return;
        };
        let note = json!({
            "batch_id": batch_id,
            "state": "approval_lapsed_unposted",
            "reason": reason,
            "approved_at": DateTime::<Utc>::from(answered.at_wall)
                .to_rfc3339_opts(SecondsFormat::Secs, true),
            "lapsed_at": Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
            "redeemable": false,
        });
        if self.imports.is_dir() {
            let _ = write_private(&path, note.to_string().as_bytes());
        }
    }
}

impl Drop for PostApprovals {
    fn drop(&mut self) {
        if let Some((batch_id, held)) = self.slot().take() {
            self.lapse(&batch_id, held, "process_ended");
        }
    }
}

/// A master approval is held with the request it was rendered for: the bytes
/// the approval would send are the bytes held beside it, for a stock item the
/// bytes its one renderer gives the held item. A voucher request has no such
/// pair to compare.
fn held_matches_approved(held: &HeldRequest, approved: &ApprovedImport) -> bool {
    match held {
        HeldRequest::Vouchers(_) => true,
        HeldRequest::Masters(request) => approved.sends_exactly(request.xml()),
        HeldRequest::StockItem(held) => {
            approved.sends_exactly(&render_stock_item_create(held.prepared()))
        }
    }
}

fn approved(
    binding: ApprovalBinding,
    request: ApprovedImport,
    held: HeldRequest,
    answered: Answered,
) -> Held {
    Held::Approved {
        binding,
        id: Uuid::new_v4(),
        request: Box::new(request),
        held,
        answered,
    }
}
