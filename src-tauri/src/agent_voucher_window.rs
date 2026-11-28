//! A pre-flight volume bound for windowed voucher reads.
//!
//! The rule is protocol reference §11c. In short: Tally builds a whole response
//! before Bridge can refuse it, and a client that gives up does not stop Tally
//! (§11b.2). Bridge's response cap and per-leg deadline are enforced on the
//! response, client-side, so they protect Bridge and never the gateway. A bound
//! that protects Tally has to be applied *before* a request is sent.
//!
//! So a windowed voucher read first establishes how many vouchers the window
//! holds, day by day, and divides it so that no single request is predicted to
//! exceed [`WINDOW_READ_BUDGET_BYTES`] at the book's own measured cost per
//! voucher. A day too heavy for one read is divided further, by AlterID ranges
//! within that day; only a single voucher predicted over the budget is refused.
//!
//! Every estimate here is a planning figure, not a bound (§12a.8). The transport
//! cap stays the final safeguard; this only stops Bridge from *asking* for a
//! response it already expects to be too large.
use super::failure_code::{CensusReuseCode, CompanyReadCode, ReadCode, VoucherReadCode};
use super::*;
use bridge_tally_core::book_presence::WindowRead;
use bridge_tally_core::{DateSpan, TallyDate};
use bridge_tally_protocol::ledger_scope::LedgerScopeName;
use chrono::NaiveDate;

/// Predicted encoded bytes one windowed read may carry.
///
/// Half the transport response cap, and the **only** margin in the plan: a
/// measured per-voucher cost is used as measured, not inflated again. The half
/// left over absorbs the error in the measurement before the cap is reached.
/// On the heaviest book measured, a one-day probe understated the year's mean
/// by a factor of 1.25 (§11c.1); this margin is sized for that with room, not
/// for a book whose vouchers differ in weight by more than 2x from the parts
/// already read (§11c.4). Encoded means on the wire: Bridge reads in UTF-16LE
/// (§1.2), which costs exactly twice a UTF-8 measurement of the same response.
pub(super) const WINDOW_READ_BUDGET_BYTES: u64 =
    bridge_tally_transport::XML_RESPONSE_MAX_BYTES as u64 / 2;

/// Encoded bytes per voucher of the census row (`GUID,ALTERID,DATE`).
///
/// §11a, §11b and §12a.8 each measured a minimal voucher `FETCH` at about
/// 1.2 KB per row in UTF-8 — Tally emits a fixed envelope whatever narrow fields
/// are named — which is about 2.4 KB on Bridge's UTF-16 wire. This leaves room
/// above that rather than assuming it. Measured live since: 2.42 to 2.72 KB per
/// row on earlier books (§11c.5), about 3.27 KB on a book with a mark of about
/// 1.03M and 3.24 to 3.38 KB on spans of up to 5,029 rows of a real book (#899);
/// `WindowReadLimits::census_capacity` gives the headroom that leaves.
const CENSUS_WIRE_BYTES_PER_VOUCHER: u64 = 4 * 1024;

/// The most census requests one window read may spend. A book whose voucher
/// mark needs more AlterID spans than this to be counted is refused as
/// [`BOOK_TOO_LARGE`] before any census is sent: at 8,192 rows a span, a mark
/// above about 2.1 million. That is a product limit of the bounded read, not
/// an estimate; see [`census_spans`].
pub(super) const MAX_CENSUS_READS: usize = 256;

/// The most planned data reads one window read may spend before it is refused
/// as needing a narrower window.
pub(super) const MAX_PLANNED_READS: usize = 128;

/// The request shapes this bound plans for, each with the per-voucher cost to
/// assume when nothing about the book has been measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum VoucherReadShape {
    /// `render_import_verification_read`: named ledger-entry fields.
    ImportVerification,
    /// `render_agent_movement_vouchers`: named ledger-entry fields.
    Movement,
    /// `render_agent_vouchers`: the `ALLLEDGERENTRIES.*` entry wildcard.
    EntryWildcard,
    /// `render_agent_class_vouchers_in_span`: the entry wildcard plus each
    /// row's voucher type resolved by Tally (bridge#625).
    ClassEntryWildcard,
    /// [`Self::EntryWildcard`] naming fields the plain list leaves out (#1378, #2027).
    NamedEntryWildcard(NamedVoucherFields),
    /// [`Self::ClassEntryWildcard`] naming them.
    NamedClassEntryWildcard(NamedVoucherFields),
    /// `render_agent_stock_line_vouchers_in_span`: `ALLINVENTORYENTRIES.*` in place of the entry
    /// wildcard, with each row's voucher type resolved by Tally (#2016).
    ClassInventoryWildcard,
}

impl VoucherReadShape {
    /// This shape as a read that names `fields`, the same shape when `fields` names none.
    pub(super) const fn asking(self, fields: NamedVoucherFields) -> Self {
        if !fields.names_any() {
            return self;
        }
        match self {
            Self::EntryWildcard => Self::NamedEntryWildcard(fields),
            Self::ClassEntryWildcard => Self::NamedClassEntryWildcard(fields),
            shape => shape,
        }
    }

    /// The fields this shape's request named beyond the plain list.
    pub(super) const fn named_fields(self) -> NamedVoucherFields {
        match self {
            Self::NamedEntryWildcard(fields) | Self::NamedClassEntryWildcard(fields) => fields,
            _ => NamedVoucherFields::NOT_ASKED,
        }
    }

    /// Whether this shape's request returns stock lines in place of ledger entries.
    pub(super) const fn stock_lines(self) -> StockLines {
        match self {
            Self::ClassInventoryWildcard => StockLines::Asked,
            _ => StockLines::NotAsked,
        }
    }

    /// Encoded bytes per voucher to assume before anything has been measured.
    ///
    /// Set above the heaviest figure measured for each shape (§11c): named entry
    /// fields averaged 35 KB per voucher in UTF-8 over a whole year of an
    /// inventory-heavy trading book, and the entry wildcard ran about 128 KB on
    /// the same book. Doubled for the UTF-16 wire, then given room: 96 KiB is
    /// 48 KiB of UTF-8, and 384 KiB is 192 KiB. It sizes only the first data
    /// part of a divided window; every part read after it is planned at the
    /// book's own measured cost.
    pub(super) const fn default_wire_bytes_per_voucher(self) -> u64 {
        match self {
            Self::ImportVerification | Self::Movement => 96 * 1024,
            // The class COMPUTEs add about 1.2 KB of UTF-16 per voucher
            // (ten elements at ~120 bytes, measured one at a time on 7.1),
            // well inside the margin above the 256 KB measured.
            // The stock-line shape measured 35.2 to 36.2 KB of UTF-16 per voucher with one or
            // two lines on one synthetic book (§11c.1), about 33 KiB a line: a voucher of more
            // than about ten lines passes this default, which sizes only the first part.
            Self::EntryWildcard
            | Self::ClassEntryWildcard
            | Self::NamedEntryWildcard(_)
            | Self::NamedClassEntryWildcard(_)
            | Self::ClassInventoryWildcard => 384 * 1024,
        }
    }

    /// Whether a part Tally cannot serve is divided and retried (#485), rather
    /// than failing the read. Only the verification read did this before the
    /// pre-flight bound existed, and it still alone does: retrying a read that
    /// timed out queues more work behind a gateway still building the abandoned
    /// response, so it is not a behaviour to extend by default.
    const fn splits_on_oversize(self) -> bool {
        matches!(self, Self::ImportVerification)
    }

    /// The refusal for a part that still cannot be served after dividing it.
    const fn day_not_readable_code(self) -> &'static str {
        match self {
            Self::ImportVerification => "verification_window_day_not_readable",
            Self::Movement
            | Self::EntryWildcard
            | Self::ClassEntryWildcard
            | Self::NamedEntryWildcard(_)
            | Self::NamedClassEntryWildcard(_)
            | Self::ClassInventoryWildcard => "voucher_window_day_not_readable",
        }
    }

    /// The request for one part. A part without a span goes through the
    /// shape's own renderer, so a window the bound leaves whole is sent exactly
    /// as it was before the bound existed.
    pub(super) fn render(
        self,
        company: &str,
        from: &TallyDate,
        to: &TallyDate,
        span: Option<AlterIdSpan>,
    ) -> Result<String, String> {
        match (self, span) {
            (Self::ImportVerification, _) => {
                let company = ValidatedCompanyName::new(company.to_string())
                    .map_err(|_| CompanyReadCode::NameInvalid.as_str().to_string())?;
                // `None` is `render_import_verification_read` byte for byte.
                Ok(super::agent_import::render_import_verification_in_span(
                    &company, from, to, span,
                ))
            }
            (Self::Movement, None) => render_agent_movement_vouchers(company, from, to),
            (Self::Movement, Some(_)) => {
                render_agent_movement_vouchers_in_span(company, from, to, span)
            }
            (Self::EntryWildcard, None) => render_agent_vouchers(company, from, to, None),
            (Self::EntryWildcard, Some(_)) => {
                render_agent_vouchers_in_span(company, from, to, span)
            }
            (Self::ClassEntryWildcard, _) => {
                render_agent_class_vouchers_in_span(company, from, to, span)
            }
            (Self::NamedEntryWildcard(fields), _) => {
                render_agent_named_vouchers_in_span(company, from, to, span, fields, false)
            }
            (Self::NamedClassEntryWildcard(fields), _) => {
                render_agent_named_vouchers_in_span(company, from, to, span, fields, true)
            }
            (Self::ClassInventoryWildcard, _) => {
                render_agent_stock_line_vouchers_in_span(company, from, to, span)
            }
        }
    }
}

/// Whose vouchers a window read plans and reads (#485): the book's, or those of one ledger.
///
/// A ledger enters only as a [`LedgerScopeName`], which `ledger_movement` and the `outstandings`
/// party detail (#1356) build once, from the catalogue's own spelling of a ledger they resolved. Everything planned from a ledger-scoped census
/// counts that ledger's vouchers alone, so such a read is never a count of the book: it earns no
/// [`BracketedCount`], and its census is not a scan of the book.
#[derive(Clone, Copy)]
pub(super) enum WindowScope<'a> {
    Book,
    Ledger(&'a LedgerScopeName),
}

/// A ledger-scoped plan that needs a part the lab has not observed ledger-scoped (an AlterID span
/// within one day, or a shape other than the movement read and the window read's fields). Refused
/// before any such request is rendered; `ledger_movement` and the `outstandings` party detail answer
/// it by reading the book's window instead.
pub(super) const LEDGER_SCOPE_NEEDS_DAY_SPLIT: &str = "ledger_scope_plan_needs_day_split";

/// An AlterID range `(after, through]`. Within one day it divides a day too
/// heavy for one read; in a census it bounds each census request by
/// construction, since with distinct AlterIDs it cannot return more than
/// `through - after` rows (see [`census_spans`]).
///
/// Dividing a day by spans predicts each span's size from the census, so that
/// prediction is only as good as the census is current: a voucher created or
/// altered after it was counted takes an AlterID above the mark the spans were
/// planned to. The spans still cover `(0, ceiling]`, and the closing
/// high-water bracket in `read_voucher_window` refuses a read during which the
/// mark moved, rather than returning one that may have missed such a voucher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct AlterIdSpan {
    pub(super) after: u64,
    pub(super) through: u64,
}

impl AlterIdSpan {
    /// The clause appended to a `$Date` window formula.
    pub(super) fn filter(self) -> String {
        format!(
            " AND $AlterID &gt; {} AND $AlterID &lt;= {}",
            self.after, self.through
        )
    }

    fn holds(self, alter_id: u64) -> bool {
        alter_id > self.after && alter_id <= self.through
    }
}

/// A window date that reaches this layer as text read from the book, not from a
/// tool argument (whose date [`normalized_date`] parses): parsed once, by its one
/// caller, the bill trail's window start (`agent_bill_trail.rs`), and carried as
/// a [`TallyDate`] into every request rendered from it (#861).
pub(super) fn parse_window_date(value: &str) -> Result<TallyDate, ToolFailure> {
    TallyDate::parse(value).map_err(|_| ToolFailure::from(ReadCode::InvalidDateRange))
}

/// One request of a divided window: a date range, and for a part of one day, the
/// AlterID span of that day it covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WindowPart {
    pub(super) from: TallyDate,
    pub(super) to: TallyDate,
    pub(super) span: Option<AlterIdSpan>,
}

/// One planned read, with the vouchers the census counted in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PlannedRead {
    pub(super) from: NaiveDate,
    pub(super) to: NaiveDate,
    pub(super) span: Option<AlterIdSpan>,
    pub(super) vouchers: u64,
}

impl PlannedRead {
    /// The request this read is: refused with [`TALLY_DATE_OVERFLOW`] when a
    /// planned day is not one Tally can be asked for, before any is rendered.
    fn part(&self) -> Result<WindowPart, ToolFailure> {
        Ok(WindowPart {
            from: stamp(self.from)?,
            to: stamp(self.to)?,
            span: self.span,
        })
    }
}

/// Why a window cannot be planned under the budget. Each is refused by name,
/// before any further data read is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlanRefusal {
    /// A single voucher is predicted over the budget, so no division of any day
    /// can bring a read within it.
    VoucherOverBudget { day: NaiveDate },
    /// The window divides, but into more reads than one call may spend:
    /// `reads` needed (at least) against the `allowed` allowance.
    TooManyReads { reads: usize, allowed: usize },
    /// Refusing at the floor, `day` holds more vouchers than any read of it
    /// can carry, so every plan divides it by AlterID span, which a read whose
    /// parts must tile its window by date cannot use (#2173).
    DayDividedBySpan { day: NaiveDate },
}

impl PlanRefusal {
    pub(super) const fn code(self) -> &'static str {
        match self {
            Self::VoucherOverBudget { .. } => "voucher_window_part_over_budget",
            Self::TooManyReads { .. } => "voucher_window_too_many_reads",
            Self::DayDividedBySpan { .. } => WINDOW_DIVIDED_BY_ALTERID,
        }
    }

    /// The refusal as a tool failure. Too many reads keeps its size beside the
    /// code, so that a caller can say how far over the allowance the window is.
    pub(super) fn into_failure(self) -> ToolFailure {
        let failure = ToolFailure::from(self.code().to_string());
        match self {
            Self::TooManyReads { reads, allowed } => failure.with_planned_reads(PlannedReads {
                needed_at_least: reads,
                allowed,
                certainly_refused: None,
            }),
            Self::VoucherOverBudget { .. } | Self::DayDividedBySpan { .. } => failure,
        }
    }
}

/// The shortest stretch of days whose counted vouchers alone are more than
/// `limits` lets one read carry (#2372): every window that contains it needs
/// more reads than allowed, since its own census counts at least these vouchers
/// on an unchanged book and day boundaries only add reads
/// ([`WindowReadLimits::reads_at_least`]). Of stretches equally short, the
/// latest. `None` when the counts fit, or the default figure fits no voucher.
///
/// It is a refusal the count proves, never a window promised to fit: a window
/// that avoids it can still hold more vouchers than the census has counted.
fn certainly_refused(
    counted: &BTreeMap<NaiveDate, u64>,
    limits: WindowReadLimits,
) -> Option<CertainlyRefused> {
    let carried = limits.vouchers_at_most()?;
    let days: Vec<(NaiveDate, u64)> = counted.iter().map(|(day, n)| (*day, *n)).collect();
    let mut best: Option<CertainlyRefused> = None;
    let mut start = 0;
    let mut sum = 0_u64;
    for end in 0..days.len() {
        sum = sum.saturating_add(days[end].1);
        // Shrink from the left while the stretch still holds more than carried,
        // so each end is paired with its shortest refused stretch.
        while start < end && sum.saturating_sub(days[start].1) > carried {
            sum -= days[start].1;
            start += 1;
        }
        if sum > carried {
            let stretch = CertainlyRefused {
                from: days[start].0,
                to: days[end].0,
                vouchers_counted: sum,
                vouchers_allowed_at_most: carried,
            };
            let span = |s: &CertainlyRefused| (s.to - s.from).num_days();
            if best
                .as_ref()
                .is_none_or(|known| span(&stretch) <= span(known))
            {
                best = Some(stretch);
            }
        }
    }
    best
}

/// Each counted day's vouchers, from census rows.
fn counted_per_day(rows: &[CensusRow]) -> BTreeMap<NaiveDate, u64> {
    let mut days = BTreeMap::new();
    for row in rows {
        *days.entry(row.day).or_insert(0) += 1;
    }
    days
}

/// A window plan that divides a day by AlterID span cannot become the tax
/// audit's read: its windows must tile the period by date (C7). Refused before
/// any data part when the census makes it certain (#2173), and after the read
/// when a measured part makes it so.
pub(super) const WINDOW_DIVIDED_BY_ALTERID: &str = "audit_window_divided_by_alterid";

/// Neither the high-water mark nor a census could describe the window, so no
/// prediction exists. Refused rather than sent: an unestimated read is exactly
/// the unbounded request this module exists to stop.
pub(super) const VOLUME_UNESTIMATED: &str = "voucher_window_volume_unestimated";

/// The voucher high-water mark moved while a divided window was being read, or
/// while a window was being counted, so its parts or its count may not describe
/// one state of the book. See `read_voucher_window` and [`count_window_only`].
pub(super) const WINDOW_CHANGED_DURING_READ: &str = "voucher_window_changed_during_read";

/// A part returned vouchers that are not the ones its plan counted for it: a row
/// outside the part's dates or AlterID span, or a population that differs from
/// the census for that part. Either Tally did not honour the part's filter or the
/// book changed after it was counted; both refuse, because a union of parts is
/// only the window's vouchers if every part holds exactly its own.
pub(super) const PART_NOT_ADMITTED: &str = "voucher_window_part_not_admitted";

/// A window read for a sealed record was refused unread: it must read the
/// company's marks itself, so the opening and closing marks it proves one
/// state of the book with are both among its own retained reads. A caller's
/// count or marks, or a replay against another read's witness, would leave the
/// record resting on a read it does not hold.
pub(super) const AUDIT_WINDOW_NEEDS_ITS_OWN_MARKS: &str = "audit_window_needs_its_own_marks";

/// Why a part was not admitted, as the `cause` beside [`PART_NOT_ADMITTED`].
/// A row whose date, or (for a counted window) AlterID, could not be read.
pub(super) const PART_ROW_UNREADABLE: &str = "part_row_unreadable";
/// A row dated outside the part it was returned for.
pub(super) const PART_ROW_OUTSIDE_DATES: &str = "part_row_outside_dates";
/// A row outside the AlterID span its part was limited to.
pub(super) const PART_ROW_OUTSIDE_ALTER_ID_SPAN: &str = "part_row_outside_alter_id_span";
/// Two rows of one part with the same AlterID.
pub(super) const PART_ROW_DUPLICATED: &str = "part_row_duplicated";
/// The part's vouchers are not the ones the census counted for it; the refusal
/// also carries `counts`, returned against counted.
pub(super) const PART_CENSUS_MISMATCH: &str = "part_census_mismatch";

/// The endpoint is in Education mode and a part of the plan starts or ends on a
/// day that mode does not honour (the 1st, 2nd and 31st are the days it does).
/// Education answers such a read with a well-formed empty collection, not an
/// error, so the part could only be read as falsely empty (bridge#581). Both
/// ends are held to the rule: the start is measured live, the end is not, and
/// an unmeasured boundary is not one Bridge admits. The same code names the
/// runtime's refusal of any single read with such a boundary.
pub(super) const EDUCATION_BOUNDARY_UNSUPPORTED: &str =
    "window_part_boundary_unsupported_in_education";

/// A replay of a divided read arrived without the witness of the read it
/// repeats. A replay of AlterID-limited parts reads only up to the first read's
/// ceilings, so without that read's marks it cannot see a voucher created above
/// them, and its responses can match the first read's exactly while both miss it.
pub(super) const REPLAY_UNWITNESSED: &str = "voucher_window_replay_unwitnessed";

/// The book's voucher mark needs more census spans than one read may spend.
/// Narrowing the window does not help — a census walks the book's AlterIDs
/// whatever the window — so this is a product limit, refused by name before any
/// census is sent.
pub(super) const BOOK_TOO_LARGE: &str = "voucher_window_book_too_large";

/// A company's two change marks (§10): `ALTVCHID` and `ALTMSTID`.
///
/// A divided read is bracketed on both. Measured live on TallyPrime 7.1 Silver
/// (2026-09-21): creating, altering, cancelling, re-dating and deleting a voucher
/// each advanced the voucher mark, but renaming a ledger advanced only the master
/// mark — while every voucher export naming that ledger changed. A read
/// bracketed on the voucher mark alone returned `complete` across a rename made
/// between two of its parts.
///
/// The voucher mark is what every comparison, census and empty-book check uses,
/// with an answer that omits `ALTVCHID` read as 0 ([`CompanyMarks::vouchers`]).
/// Whether Tally reported it is kept beside it ([`CompanyMarks::reported_vouchers`]),
/// so a caller shown the mark is told "no mark" rather than a 0 Tally never sent
/// (AGENTS.md P3). Equality is over the two marks alone, so a mark Tally omitted in
/// one read and sent as 0 in another is the same book, as it was before the flag
/// existed: no bracket, drift check or held-page reuse decides differently.
#[derive(Clone, Copy, Debug)]
pub(super) struct CompanyMarks {
    voucher_mark: Option<u64>,
    master_mark: u64,
}

impl CompanyMarks {
    /// The marks from an answer's voucher mark (`None` when the answer omitted
    /// it) and its master mark.
    pub(super) const fn new(vouchers: Option<u64>, masters: u64) -> Self {
        Self {
            voucher_mark: vouchers,
            master_mark: masters,
        }
    }

    /// The voucher mark every comparison uses: 0 when the answer omitted it.
    pub(super) const fn vouchers(self) -> u64 {
        match self.voucher_mark {
            Some(mark) => mark,
            None => 0,
        }
    }

    /// The master mark.
    pub(super) const fn masters(self) -> u64 {
        self.master_mark
    }

    /// The voucher mark as Tally answered it: `None` when it was not reported.
    pub(super) const fn reported_vouchers(self) -> Option<u64> {
        self.voucher_mark
    }
}

impl PartialEq for CompanyMarks {
    fn eq(&self, other: &Self) -> bool {
        self.vouchers() == other.vouchers() && self.masters() == other.masters()
    }
}

impl Eq for CompanyMarks {}

/// What a divided read observed that a replay of it must still hold: the marks
/// it opened and closed on (equal, or it would have been refused), and the
/// census its parts were admitted against. A replay reads no census of its own;
/// it is admitted against this one and closes against these marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WindowWitness {
    pub(super) marks: CompanyMarks,
    pub(super) census: Option<WindowCensus>,
}

/// How many bytes of censuses a server holds at once (#2399). A census row is a
/// date, an AlterID and a GUID; a census above this is not held, and the read
/// that counted it is unaffected.
const HELD_CENSUS_MAX_BYTES: usize = 32 * 1024 * 1024;

/// Memory counted for each voucher of a held census: its date entry, AlterID,
/// GUID text and the map nodes holding them. An estimate, not a measurement.
const HELD_CENSUS_BYTES_PER_VOUCHER: usize = 128;

/// What a held census answers for (#2399): all five must equal the question.
/// The window is exactly as sent, not a wider window narrowed, because nothing
/// has measured Tally's date narrowing to agree between two windows.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CensusKey {
    company_guid: String,
    from: TallyDate,
    to: TallyDate,
    /// The ledger whose vouchers were counted, or `None` for the whole book.
    ledger: Option<String>,
    /// The census capacity, which fixes the spans a census is sent in.
    capacity: u64,
}

impl CensusKey {
    fn of(
        identity: &VerifiedCompanyIdentity,
        scope: WindowScope<'_>,
        (from, to): (&TallyDate, &TallyDate),
        limits: WindowReadLimits,
    ) -> Self {
        Self {
            company_guid: identity.company_guid().to_ascii_lowercase(),
            from: from.clone(),
            to: to.clone(),
            ledger: match scope {
                WindowScope::Book => None,
                WindowScope::Ledger(ledger) => Some(ledger.as_str().to_string()),
            },
            capacity: limits.census_capacity(),
        }
    }
}

/// The company marks a window read took itself, in this call (#2399). The only
/// lookup of a held census takes one, so a census is never found by marks from
/// an earlier call or from a caller: the field is private, the type is neither
/// `Clone` nor stored, and [`FreshMarks::read`] is its only constructor.
struct FreshMarks(CompanyMarks);

impl FreshMarks {
    async fn read<R: WindowReader>(
        reader: &R,
        identity: &VerifiedCompanyIdentity,
        company: &str,
        evidence: &mut Option<Evidence>,
        boundary: &mut Option<DateBoundaryProfile>,
    ) -> Result<Self, ToolFailure> {
        read_marks(reader, identity, company, evidence, boundary)
            .await
            .map(Self)
    }
}

/// A census a finished window read may leave for the next one (#2399). The
/// only store of it takes nothing else. It is made at one place, the end of a
/// read that counted its census in that call and then stood: every part
/// admitted against the census by AlterID and GUID, the union admitted, and a
/// divided read closed on its opening marks. So a partial, refused or moved
/// census cannot be held.
struct AdmittedCensus {
    key: CensusKey,
    marks: CompanyMarks,
    census: WindowCensus,
}

impl AdmittedCensus {
    /// `None` for a census that does not name every voucher's GUID: such a
    /// census admits on AlterIDs alone, which a substituted voucher can pass.
    fn of(key: CensusKey, marks: CompanyMarks, census: &WindowCensus) -> Option<Self> {
        census.names_every_guid().then(|| Self {
            key,
            marks,
            census: census.clone(),
        })
    }
}

struct HeldCensus {
    key: CensusKey,
    marks: CompanyMarks,
    census: WindowCensus,
    read_at: String,
    taken: std::time::Instant,
    bytes: usize,
}

/// The censuses of finished window reads, held for the next read of the same
/// question while the company's two marks are unchanged (#2399). In memory
/// only. Same lifetime as the held `vouchers` windows: dropped after the TTL,
/// when a later census of the same key replaces it, when a mark differs at a
/// lookup, when a read that used it was refused, when a write through this
/// server touches the company, or when the byte cap evicts the oldest.
pub(super) struct HeldCensuses {
    held: Vec<HeldCensus>,
    ttl: std::time::Duration,
    max_bytes: usize,
}

impl Default for HeldCensuses {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            ttl: super::ledgers::LISTING_SNAPSHOT_TTL,
            max_bytes: HELD_CENSUS_MAX_BYTES,
        }
    }
}

impl HeldCensuses {
    fn purge_expired(&mut self) {
        let ttl = self.ttl;
        self.held.retain(|held| held.taken.elapsed() < ttl);
    }

    /// The census held for `key`, when the marks `fresh` read equal the marks
    /// it was counted at, with when it was read. A held census whose marks
    /// differ in either mark is dropped, whichever way they moved: equality is
    /// the test, not order, because a restore of a copy can take them back (the
    /// lab's restore did).
    fn find(&mut self, fresh: &FreshMarks, key: &CensusKey) -> Option<(WindowCensus, String)> {
        self.purge_expired();
        let position = self.held.iter().position(|held| held.key == *key)?;
        if self.held[position].marks != fresh.0 {
            self.held.remove(position);
            return None;
        }
        let held = &self.held[position];
        Some((held.census.clone(), held.read_at.clone()))
    }

    /// Whether the census was kept: one above the byte cap is not.
    fn hold(&mut self, admitted: AdmittedCensus) -> bool {
        self.drop_key(&admitted.key);
        let bytes = admitted
            .census
            .total()
            .saturating_mul(HELD_CENSUS_BYTES_PER_VOUCHER as u64);
        let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        if bytes > self.max_bytes {
            return false;
        }
        while self.held.iter().map(|held| held.bytes).sum::<usize>() + bytes > self.max_bytes {
            let oldest = self
                .held
                .iter()
                .enumerate()
                .min_by_key(|(_, held)| held.taken)
                .map(|(index, _)| index)
                .expect("a held census while over the cap");
            self.held.remove(oldest);
        }
        self.held.push(HeldCensus {
            key: admitted.key,
            marks: admitted.marks,
            census: admitted.census,
            read_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            taken: std::time::Instant::now(),
            bytes,
        });
        true
    }

    fn drop_key(&mut self, key: &CensusKey) {
        self.purge_expired();
        self.held.retain(|held| held.key != *key);
    }

    /// Drops every census of a company, as a write through this server does
    /// before it returns. The marks move on a write anyway; this is the belt.
    pub(super) fn drop_company(&mut self, company_guid: &str) {
        self.held
            .retain(|held| !held.key.company_guid.eq_ignore_ascii_case(company_guid));
    }

    #[cfg(test)]
    pub(super) fn limits_for_test(&mut self, ttl: std::time::Duration, max_bytes: usize) {
        self.ttl = ttl;
        self.max_bytes = max_bytes;
    }

    #[cfg(test)]
    pub(super) fn held_count(&self) -> usize {
        self.held.len()
    }
}

/// A census store and the question a read asks it (#2399).
struct CensusReuse<'a> {
    store: &'a std::sync::Mutex<HeldCensuses>,
    key: &'a CensusKey,
}

/// When the read that counted the census a read reused finished. The read's `timings` carry it,
/// so a reader of the answer is never told a count was taken when it was not.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct CensusReused {
    pub(super) read_at: String,
}

/// Proof that a window read made a corroborating second read of itself
/// redundant (#1241): it was divided, every part was admitted against a census
/// that names every voucher's GUID (so each part held exactly the counted
/// vouchers, by AlterID and GUID), and the company's two marks read after the
/// last part equal the marks it opened on. A change to the company between
/// those two reads moves a mark (§11c.5), so the read is one snapshot of the
/// window, and a replay could only observe a later state.
///
/// Only the paired agent reader earns one: a reader that seals single reads
/// (the audit reader) does not, since a part that was not read twice is not
/// already a stable observation.
///
/// The field is private and nothing outside [`read_voucher_window_with`] builds
/// one, so a caller can skip the second read only by holding it.
#[derive(Debug)]
pub(super) struct BracketedCount(());

/// What a window read's corroborating second read is: the replay of its
/// parts, or nothing, when the read carries a [`BracketedCount`].
pub(super) enum SecondRead {
    Replay(WindowPlanSource),
    Spared(BracketedCount),
}

impl SecondRead {
    /// The one place that decides: a read that holds the token is spared its
    /// replay, every other read replays exactly its own parts.
    pub(super) fn of(
        reads: Vec<WindowPart>,
        witness: Option<WindowWitness>,
        bracketed: Option<BracketedCount>,
    ) -> Self {
        match bracketed {
            Some(bracketed) => Self::Spared(bracketed),
            None => Self::Replay(WindowPlanSource::replay_of(reads, witness)),
        }
    }
}

/// A measured per-voucher cost may replace the shape's default, but never falls
/// below half of it.
///
/// This floor is what makes the one margin a guarantee rather than a hope. A
/// part planned within the budget at a figure no lower than half the default
/// holds at most `2 × budget / default` vouchers; if none of them is heavier
/// than the default — which is set above the heaviest cost measured for the
/// shape (§11c.1) — the part is at most twice the budget, which is the cap.
/// Without it, one light first part (bank receipts at a tenth of an inventory
/// voucher's cost) would plan the next part at ten times its safe size.
/// The cost is more, smaller parts on a light book, never a refusal.
pub(super) fn planning_figure(default_bytes_per_voucher: u64, measured: u64) -> u64 {
    measured.max(default_bytes_per_voucher.div_ceil(MEASURED_FLOOR_DIVISOR))
}

/// See [`planning_figure`].
const MEASURED_FLOOR_DIVISOR: u64 = 2;

/// What a census does with a read Tally did not serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CensusFailure {
    /// The response was over the transport cap, or the read timed out. Every
    /// census is bounded before it is sent, so neither is divided or retried:
    /// an oversized census means the per-row figure was wrong, and a timed-out
    /// one may still be building on the gateway. The window is refused as
    /// unestimated.
    Refuse,
    /// Any other failure is the caller's, unchanged.
    Propagate,
}

pub(super) fn census_failure(code: &str) -> CensusFailure {
    if code == "response_size_limit_exceeded" || is_window_too_large_code(code) {
        CensusFailure::Refuse
    } else {
        CensusFailure::Propagate
    }
}

/// Vouchers one read may carry at `bytes_per_voucher` under `budget`.
fn vouchers_per_read(budget: u64, bytes_per_voucher: u64) -> u64 {
    budget / bytes_per_voucher.max(1)
}

/// A per-day count of the vouchers in a window, with their AlterIDs.
///
/// This is the whole interface the planner needs from an estimator. Bridge's
/// own census produces it; a caller that already holds a lighter witness read
/// of the same window (`GUID`, `ALTERID` and `DATE` per voucher) can build one
/// with [`WindowCensus::from_rows`] and pass it as
/// [`WindowPlanSource::Counted`], and no census is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct WindowCensus {
    /// Ascending AlterIDs of the vouchers counted on each day.
    days: BTreeMap<NaiveDate, Vec<u64>>,
    /// The GUID counted with each AlterID, when the census carried one. Bridge's
    /// own census always does; a count built from `(day, AlterID)` alone does not,
    /// and is then admitted on AlterIDs only.
    guids: BTreeMap<u64, String>,
}

/// One voucher as a census counted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CensusRow {
    pub(super) day: NaiveDate,
    pub(super) alter_id: u64,
    pub(super) guid: String,
}

impl WindowCensus {
    pub(super) fn from_rows(rows: impl IntoIterator<Item = (NaiveDate, u64)>) -> Self {
        let mut days = BTreeMap::<NaiveDate, Vec<u64>>::new();
        for (day, alter_id) in rows {
            days.entry(day).or_default().push(alter_id);
        }
        for ids in days.values_mut() {
            ids.sort_unstable();
            ids.dedup();
        }
        Self {
            days,
            guids: BTreeMap::new(),
        }
    }

    /// A census as Bridge reads it, with each voucher's GUID. Refused when two
    /// rows claim one AlterID: AlterIDs are distinct within a company (§10), so
    /// such a count does not describe one state of the book.
    pub(super) fn from_census_rows(rows: impl IntoIterator<Item = CensusRow>) -> Option<Self> {
        let mut guids = BTreeMap::new();
        let mut days = Vec::new();
        for row in rows {
            if guids
                .insert(row.alter_id, row.guid.trim().to_ascii_lowercase())
                .is_some()
            {
                return None;
            }
            days.push((row.day, row.alter_id));
        }
        let mut census = Self::from_rows(days);
        census.guids = guids;
        Some(census)
    }

    /// The vouchers counted in `[from, to]` and inside `span`, if any, as
    /// AlterID to GUID (when counted).
    fn population(
        &self,
        from: NaiveDate,
        to: NaiveDate,
        span: Option<AlterIdSpan>,
    ) -> BTreeMap<u64, Option<&str>> {
        self.days
            .range(from..=to)
            .flat_map(|(_, ids)| ids.iter().copied())
            .filter(|id| span.is_none_or(|span| span.holds(*id)))
            .map(|id| (id, self.guids.get(&id).map(String::as_str)))
            .collect()
    }

    /// The stretch of days this count proves refused under `limits`
    /// ([`certainly_refused`]).
    fn refused_stretch(&self, limits: WindowReadLimits) -> Option<CertainlyRefused> {
        let per_day = self
            .days
            .iter()
            .map(|(day, ids)| (*day, ids.len() as u64))
            .collect();
        certainly_refused(&per_day, limits)
    }

    pub(super) fn total(&self) -> u64 {
        self.days.values().map(|ids| ids.len() as u64).sum()
    }

    /// Whether every voucher counted carries its GUID, so admission matches
    /// rows by AlterID **and** GUID. A count built from `(day, AlterID)` alone
    /// is admitted on AlterIDs only, which a substituted voucher can pass.
    fn names_every_guid(&self) -> bool {
        self.days
            .values()
            .flatten()
            .all(|alter_id| self.guids.contains_key(alter_id))
    }

    fn max_alter_id(&self) -> u64 {
        self.days
            .values()
            .filter_map(|ids| ids.last().copied())
            .max()
            .unwrap_or(0)
    }

    /// Every counted day falls inside `[from, to]`. A count describing days
    /// outside the window is not a count of this window. Used only by the
    /// test-only [`WindowPlanSource::Counted`].
    #[cfg(test)]
    fn within(&self, from: NaiveDate, to: NaiveDate) -> bool {
        self.days.keys().all(|day| *day >= from && *day <= to)
    }

    /// Whether any voucher was counted on a day in `[from, to]`.
    pub(super) fn holds_a_voucher_between(
        &self,
        from: &TallyDate,
        to: &TallyDate,
    ) -> Result<bool, ToolFailure> {
        let (from, to) = (day_of(from)?, day_of(to)?);
        if from > to {
            return Err(ToolFailure::from(ReadCode::InvalidDateRange));
        }
        Ok(self.days.range(from..=to).next().is_some())
    }

    /// Whether the census counted no voucher at all.
    pub(super) fn is_empty(&self) -> bool {
        self.days.is_empty()
    }

    /// The day's counted AlterIDs inside `span`, or all of them.
    fn ids_on(&self, day: NaiveDate, span: Option<AlterIdSpan>) -> Vec<u64> {
        self.days
            .get(&day)
            .map(|ids| {
                ids.iter()
                    .copied()
                    .filter(|id| span.is_none_or(|span| span.holds(*id)))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Divide `[from, to]` into reads, each predicted within `budget` at
/// `bytes_per_voucher`.
///
/// Days are packed greedily, in order, into contiguous date ranges. A day with
/// more vouchers than one read may carry is read alone, in AlterID spans of that
/// day that together cover `(0, ceiling]` — every AlterID the book can hold
/// while the high-water mark stays at `ceiling`. A day without vouchers joins
/// whichever range it falls in. The reads tile the window exactly, so reading
/// every one observes the same vouchers one undivided read would.
///
/// `resume_after` continues a day already partly read: on `from`, only
/// AlterIDs above it remain, and they are read in spans starting there.
///
/// A window predicted within budget as a whole is returned as a single read
/// equal to the window, which is how a small window keeps its original request.
#[allow(clippy::too_many_arguments)]
pub(super) fn plan_window_reads(
    from: NaiveDate,
    to: NaiveDate,
    census: &WindowCensus,
    resume_after: Option<u64>,
    ceiling: u64,
    bytes_per_voucher: u64,
    budget: u64,
    max_reads: usize,
) -> Result<Vec<PlannedRead>, PlanRefusal> {
    let capacity = vouchers_per_read(budget, bytes_per_voucher);
    let mut reads = Vec::new();
    let mut start = from;
    let mut carried = 0_u64;
    for (&day, ids) in census.days.range(from..=to) {
        let resumed = if day == from { resume_after } else { None };
        let ids = match resumed {
            Some(after) => ids.iter().copied().filter(|id| *id > after).collect(),
            None => ids.clone(),
        };
        let vouchers = ids.len() as u64;
        if vouchers == 0 && resumed.is_none() {
            continue;
        }
        if vouchers > 0 && capacity == 0 {
            return Err(PlanRefusal::VoucherOverBudget { day });
        }
        if vouchers > capacity || resumed.is_some() {
            if day > start {
                let end = day.pred_opt().expect("a later day has a predecessor");
                reads.push(PlannedRead {
                    from: start,
                    to: end,
                    span: None,
                    vouchers: carried,
                });
            }
            day_spans(
                day,
                &ids,
                resumed.unwrap_or(0),
                ceiling,
                capacity,
                &mut reads,
            );
            start = match day.succ_opt() {
                Some(next) => next,
                None => return finish(reads, max_reads),
            };
            carried = 0;
            if day >= to {
                return finish(reads, max_reads);
            }
            continue;
        }
        if carried.saturating_add(vouchers) > capacity {
            // `carried > 0` here, because `vouchers <= capacity`, so an earlier
            // day in `[start, day)` holds vouchers and `day > start`.
            let end = day.pred_opt().expect("a later day has a predecessor");
            reads.push(PlannedRead {
                from: start,
                to: end,
                span: None,
                vouchers: carried,
            });
            start = day;
            carried = 0;
        }
        carried = carried.saturating_add(vouchers);
    }
    if start <= to {
        reads.push(PlannedRead {
            from: start,
            to,
            span: None,
            vouchers: carried,
        });
    }
    finish(reads, max_reads)
}

/// Where the rest of a window starts after a part that ended on `end_day`:
/// inside the same day when the part was a span short of the ceiling, with the
/// AlterID it resumes after, otherwise the next day. `None` at the last date
/// Tally can hold.
fn rest_after(
    end_day: NaiveDate,
    span: Option<AlterIdSpan>,
    ceiling: u64,
) -> Option<(NaiveDate, Option<u64>)> {
    match span {
        Some(span) if span.through < ceiling => Some((end_day, Some(span.through))),
        _ => end_day.succ_opt().map(|next_day| (next_day, None)),
    }
}

/// The plan a counted window is read on before anything is measured: every
/// part at the default figure. Refused before any data part when it needs more
/// reads than the limits allow at their refusal point. Refusing at the floor,
/// the plan at the default figure is only how the first part is read, and the
/// read count is admitted against the plan that follows it (#2173).
///
/// With the plan comes how many of its parts may be sent before one is
/// measured: the whole allowance at the default; at the floor, only the parts
/// the admission counted up to the first that holds vouchers.
fn first_plan(
    first: NaiveDate,
    last: NaiveDate,
    census: &WindowCensus,
    ceiling: u64,
    limits: WindowReadLimits,
) -> Result<(Vec<PlannedRead>, usize), PlanRefusal> {
    let allowed = match limits.read_count_refusal {
        ReadCountRefusal::AtTheDefault => limits.max_reads,
        ReadCountRefusal::AtTheFloor => usize::MAX,
    };
    let plan = plan_window_reads(
        first,
        last,
        census,
        None,
        ceiling,
        limits.default_bytes_per_voucher,
        limits.budget_bytes,
        allowed,
    )?;
    let unmeasured = match limits.read_count_refusal {
        ReadCountRefusal::AtTheDefault => limits.max_reads,
        ReadCountRefusal::AtTheFloor => {
            admit_at_the_floor(&plan, (first, last), census, ceiling, limits)?
        }
    };
    Ok((plan, unmeasured))
}

/// Refusing at the floor (#2173): admit a window planned at the default figure
/// (`plan`) only if the read it makes after its first measured part, re-planned
/// at the floor, the lightest figure it can ever use, fits what is left of the
/// allowance. The first measured part is the first that holds vouchers: a part
/// of empty days before it returns no row to measure. That is exactly the
/// re-plan a first measurement at or under the floor makes, so a refusal here
/// is certain. A window admitted here can still be refused later, when a part
/// measures heavier than the floor.
///
/// Before the count, a day certain to be divided by AlterID span is refused:
/// the first day that holds vouchers, over what one read holds at the default
/// figure, or any later day over what one holds at the floor. Returns how many
/// parts are sent up to and including the first measured one.
fn admit_at_the_floor(
    plan: &[PlannedRead],
    (first, last): (NaiveDate, NaiveDate),
    census: &WindowCensus,
    ceiling: u64,
    limits: WindowReadLimits,
) -> Result<usize, PlanRefusal> {
    let at_default = vouchers_per_read(limits.budget_bytes, limits.default_bytes_per_voucher);
    let at_floor = vouchers_per_read(
        limits.budget_bytes,
        planning_figure(limits.default_bytes_per_voucher, 0),
    );
    let mut voucher_days = census
        .days
        .range(first..=last)
        .filter(|(_, ids)| !ids.is_empty())
        .map(|(day, ids)| (*day, ids.len() as u64));
    let first_day = voucher_days.next();
    if let Some((day, _)) = first_day
        .filter(|(_, vouchers)| *vouchers > at_default)
        .or_else(|| voucher_days.find(|(_, vouchers)| *vouchers > at_floor))
    {
        return Err(PlanRefusal::DayDividedBySpan { day });
    }
    let Some(measured) = plan.iter().position(|read| read.vouchers > 0) else {
        return Ok(plan.len());
    };
    let sent = measured + 1;
    let first = &plan[measured];
    let Some((rest, resume_after)) =
        rest_after(first.to, first.span, ceiling).filter(|(rest, _)| *rest <= last)
    else {
        return finish(plan[..sent].to_vec(), limits.max_reads).map(|_| sent);
    };
    plan_window_reads(
        rest,
        last,
        census,
        resume_after,
        ceiling,
        planning_figure(limits.default_bytes_per_voucher, 0),
        limits.budget_bytes,
        limits.max_reads.saturating_sub(sent),
    )
    .map(|_| sent)
    .map_err(|refusal| match refusal {
        PlanRefusal::TooManyReads { reads, .. } => PlanRefusal::TooManyReads {
            reads: sent + reads,
            allowed: limits.max_reads,
        },
        other => other,
    })
}

fn finish(reads: Vec<PlannedRead>, max_reads: usize) -> Result<Vec<PlannedRead>, PlanRefusal> {
    if reads.len() > max_reads {
        return Err(PlanRefusal::TooManyReads {
            reads: reads.len(),
            allowed: max_reads,
        });
    }
    Ok(reads)
}

/// Spans of one day, each holding at most `capacity` of its counted vouchers,
/// that together cover `(after, ceiling]`.
fn day_spans(
    day: NaiveDate,
    ids: &[u64],
    after: u64,
    ceiling: u64,
    capacity: u64,
    reads: &mut Vec<PlannedRead>,
) {
    let capacity = usize::try_from(capacity.max(1)).unwrap_or(usize::MAX);
    let chunks = ids.chunks(capacity).collect::<Vec<_>>();
    let mut lower = after;
    for (index, chunk) in chunks.iter().enumerate() {
        let through = if index + 1 == chunks.len() {
            ceiling.max(*chunk.last().expect("chunks are non-empty"))
        } else {
            *chunk.last().expect("chunks are non-empty")
        };
        reads.push(PlannedRead {
            from: day,
            to: day,
            span: Some(AlterIdSpan {
                after: lower,
                through,
            }),
            vouchers: chunk.len() as u64,
        });
        lower = through;
    }
    if chunks.is_empty() && ceiling > after {
        reads.push(PlannedRead {
            from: day,
            to: day,
            span: Some(AlterIdSpan {
                after,
                through: ceiling,
            }),
            vouchers: 0,
        });
    }
}

/// Divide a part Tally could not serve (#485): a date range in halves by date,
/// a single day in halves of its counted AlterIDs. `None` when neither is
/// possible — one day with fewer than two counted vouchers.
fn halve_part(
    part: &WindowPart,
    census: Option<&WindowCensus>,
    ceiling: u64,
) -> Result<Option<(WindowPart, WindowPart)>, ToolFailure> {
    if part.span.is_none() {
        if let Some(((left_from, left_to), (right_from, right_to))) =
            split_verification_window(&part.from, &part.to)
        {
            return Ok(Some((
                WindowPart {
                    from: left_from,
                    to: left_to,
                    span: None,
                },
                WindowPart {
                    from: right_from,
                    to: right_to,
                    span: None,
                },
            )));
        }
    }
    let Some(census) = census else {
        return Ok(None);
    };
    let ids = census.ids_on(day_of(&part.from)?, part.span);
    if ids.len() < 2 || part.from != part.to {
        return Ok(None);
    }
    let Some(&last) = ids.last() else {
        return Ok(None);
    };
    let outer = part.span.unwrap_or(AlterIdSpan {
        after: 0,
        through: ceiling.max(last),
    });
    let mid = ids[ids.len() / 2 - 1];
    let side = |span| WindowPart {
        from: part.from.clone(),
        to: part.to.clone(),
        span: Some(span),
    };
    Ok(Some((
        side(AlterIdSpan {
            after: outer.after,
            through: mid,
        }),
        side(AlterIdSpan {
            after: mid,
            through: outer.through,
        }),
    )))
}

/// Where a window read's parts come from.
pub(super) enum WindowPlanSource {
    /// Estimate the window's volume and plan it. `known_marks` are the company's
    /// marks the caller has just read itself, which saves reading them again;
    /// they open the bracket exactly as a mark read here would.
    Estimate { known_marks: Option<CompanyMarks> },
    /// Test-only: plan from a count the test holds for exactly this window, and
    /// send no census. See [`WindowCensus`]. No high-water mark is read, so a
    /// divided read is not bracketed: the caller answers for the count being
    /// current. A shipped build has no such form (#2399): a census is reused
    /// only through [`Self::EstimateReusing`], which reads the marks itself.
    #[cfg(test)]
    Counted(WindowCensus),
    /// [`Self::Estimate`] with no marks given, which may take its census from
    /// `store` when the marks it reads equal the marks the census was counted
    /// at (#2399), and leaves the census it counts there when it stands. Refused
    /// for a reader that seals its reads.
    EstimateReusing(Arc<std::sync::Mutex<HeldCensuses>>),
    /// Read exactly these parts again, as a corroborating second read of a
    /// window already planned and read once. A replay of a divided read must
    /// carry that read's [`WindowWitness`]: its parts are admitted against the
    /// witness's census and it closes against the witness's marks, so a voucher
    /// created above the first read's ceilings refuses the replay instead of
    /// being missed by both reads alike. Without one it is refused unread.
    Replay {
        parts: Vec<WindowPart>,
        witness: Option<WindowWitness>,
    },
}

impl WindowPlanSource {
    /// The corroborating replay of a read: exactly its parts, with its witness.
    pub(super) fn replay_of(parts: Vec<WindowPart>, witness: Option<WindowWitness>) -> Self {
        Self::Replay { parts, witness }
    }
}

/// What one window read cost Tally, for a caller that must later send the same
/// window as one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WindowServed {
    pub(super) divided: bool,
    /// Tally refused one of the read's data requests as too large or timed out.
    pub(super) refused_a_part: bool,
    /// One copy of every data response, summed: `post_read` reports both bodies
    /// of a paired read, so half of its evidence bytes. Valid only for a read
    /// through [`AgentReader`], the paired reader; the one caller (import
    /// verification) reads through it.
    pub(super) data_bytes: u64,
}

impl WindowServed {
    pub(super) fn of(reads: &[WindowPart], data: &Evidence, refused_a_part: bool) -> Self {
        Self {
            divided: is_divided(reads),
            refused_a_part,
            data_bytes: u64::try_from(data.bytes / 2).unwrap_or(u64::MAX),
        }
    }

    /// Whether one request of the whole window is within the budget, on what the
    /// read measured rather than on the pre-flight's prediction: an undivided
    /// read was that request, and a divided read's parts together were the
    /// window's whole response — unless Tally refused one of the read's
    /// requests as too large or timed out. A request that timed out has no
    /// size to sum, and one Tally refused may be the whole window itself, so
    /// such a read never admits the whole request.
    pub(super) fn fits_one_request(self) -> bool {
        !self.refused_a_part && (!self.divided || self.data_bytes <= WINDOW_READ_BUDGET_BYTES)
    }
}

/// Whether a window read counts a book whose high-water mark alone shows it
/// fits one request (#1029).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SmallBooks {
    /// Read the window as one request without a census: the mark bounds the
    /// book, and the read says nothing about what the window holds beyond its
    /// rows.
    Skip,
    /// Count the window like a large book, so a read can report the window
    /// complete and a presence question can be answered absent. Costs the
    /// census requests a small book otherwise avoids. A mark of zero, a
    /// company that has never held a voucher, is still not counted.
    Count,
}

/// When a counted window is refused for needing more data reads than one read
/// may spend (#2173). Either way every part is planned the same: the first at
/// the shape's default figure, the rest at the measured one, never below the
/// floor ([`planning_figure`]). Only the moment of the refusal differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadCountRefusal {
    /// As soon as a plan at the default figure needs too many reads, before any
    /// data part: a caller that can narrow its window is told to at once, and
    /// a paired read is not sent towards a size it may not finish in time.
    AtTheDefault,
    /// Before any data part only when even the plan the read would make after
    /// a first part measured at the floor needs too many; otherwise after the
    /// first measured part, when its re-plan does. For a window that cannot be
    /// narrowed: the tax audit's period. That read's parts must also tile it by
    /// date, so a day no read can carry whole is refused before any data part
    /// too ([`PlanRefusal::DayDividedBySpan`]).
    AtTheFloor,
}

/// The per-call limits a window read plans under.
#[derive(Clone, Copy, Debug)]
pub(super) struct WindowReadLimits {
    pub(super) budget_bytes: u64,
    pub(super) default_bytes_per_voucher: u64,
    /// The most data requests one read may dispatch. [`MAX_PLANNED_READS`] in
    /// production.
    pub(super) max_reads: usize,
    /// Whether a book small enough to read whole is counted first (#1029).
    pub(super) small_books: SmallBooks,
    /// When a window needing too many reads is refused (#2173).
    pub(super) read_count_refusal: ReadCountRefusal,
}

impl WindowReadLimits {
    pub(super) const fn for_shape(shape: VoucherReadShape) -> Self {
        Self {
            budget_bytes: WINDOW_READ_BUDGET_BYTES,
            default_bytes_per_voucher: shape.default_wire_bytes_per_voucher(),
            max_reads: MAX_PLANNED_READS,
            small_books: SmallBooks::Skip,
            read_count_refusal: ReadCountRefusal::AtTheDefault,
        }
    }

    /// These limits, refusing a window for its read count only when no
    /// measurement could fit it (#2173). Only the tax audit's read asks for it.
    pub(super) const fn refusing_at_the_floor(self) -> Self {
        Self {
            read_count_refusal: ReadCountRefusal::AtTheFloor,
            ..self
        }
    }

    /// The fewest data reads that can carry `vouchers` counted vouchers under
    /// these limits: all at the default figure, or, refusing at the floor, the
    /// first part at the default and the rest at the floor. Day boundaries only
    /// add reads, so a count above `max_reads` is a certain refusal. `None` when
    /// the default figure fits no voucher in a read.
    fn reads_at_least(self, vouchers: u64) -> Option<u64> {
        let first = vouchers_per_read(self.budget_bytes, self.default_bytes_per_voucher);
        if first == 0 {
            return None;
        }
        Some(match self.read_count_refusal {
            ReadCountRefusal::AtTheDefault => vouchers.div_ceil(first),
            ReadCountRefusal::AtTheFloor => {
                let later = vouchers_per_read(
                    self.budget_bytes,
                    planning_figure(self.default_bytes_per_voucher, 0),
                );
                1 + vouchers.saturating_sub(first).div_ceil(later.max(1))
            }
        })
    }

    /// The most vouchers `max_reads` reads can carry under these limits: the
    /// largest count [`Self::reads_at_least`] admits. `None` when the default
    /// figure fits no voucher in a read.
    fn vouchers_at_most(self) -> Option<u64> {
        let first = vouchers_per_read(self.budget_bytes, self.default_bytes_per_voucher);
        if first == 0 {
            return None;
        }
        let reads = self.max_reads as u64;
        Some(match self.read_count_refusal {
            ReadCountRefusal::AtTheDefault => reads.saturating_mul(first),
            ReadCountRefusal::AtTheFloor if reads == 0 => 0,
            ReadCountRefusal::AtTheFloor => {
                let later = vouchers_per_read(
                    self.budget_bytes,
                    planning_figure(self.default_bytes_per_voucher, 0),
                );
                first.saturating_add((reads - 1).saturating_mul(later.max(1)))
            }
        })
    }

    /// These limits, counting a small book as well (#1029). Only the reads
    /// that report a window complete or a voucher absent ask for it.
    pub(super) const fn counting_small_books(self) -> Self {
        Self {
            small_books: SmallBooks::Count,
            ..self
        }
    }

    /// Rows one census request may be asked for. A census is bounded by
    /// construction — an AlterID span of this width cannot return more rows —
    /// so it is sized against the whole transport cap (twice the budget), not
    /// the half-budget that absorbs the error in an estimated data part. Its
    /// only uncertainty is the per-row figure: 4 KiB is assumed against 2.42 to
    /// 2.72 KB measured live on earlier books (§11c.5) and about 3.27 KB on a
    /// book with a mark of about 1.03M (#899), so a full census is about 22 to
    /// 27 MB of the 33.5 MB cap, about 1.25x headroom on the heaviest row seen.
    pub(super) fn census_capacity(self) -> u64 {
        vouchers_per_read(
            self.budget_bytes.saturating_mul(2),
            CENSUS_WIRE_BYTES_PER_VOUCHER,
        )
        .max(1)
    }
}

/// The identity of one voucher row as a window read admits it. Every read shape
/// Bridge sends fetches `DATE`, `GUID`, `ALTERID` and `MASTERID`.
pub(super) trait WindowRow {
    fn window_date(&self) -> Option<&str>;
    fn window_alter_id(&self) -> Option<u64>;
    fn window_guid(&self) -> Option<&str>;
    /// `Err` when a master ID is present but not a number.
    fn window_master_id(&self) -> Result<Option<u64>, String>;
}

impl WindowRow for Value {
    fn window_date(&self) -> Option<&str> {
        self["date"].as_str()
    }
    fn window_alter_id(&self) -> Option<u64> {
        self["alter_id"].as_u64()
    }
    fn window_guid(&self) -> Option<&str> {
        self["guid"].as_str()
    }
    fn window_master_id(&self) -> Result<Option<u64>, String> {
        master_id_of(match &self["master_id"] {
            Value::String(value) => Some(value.as_str()),
            Value::Number(value) => return Ok(value.as_u64()),
            _ => None,
        })
    }
}

/// A master ID as Tally renders it, padded with a leading space.
pub(super) fn master_id_of(value: Option<&str>) -> Result<Option<u64>, String> {
    value
        .map(|value| {
            value
                .trim()
                .parse::<u64>()
                .map_err(|_| VoucherReadCode::MasterIdInvalid.as_str().to_string())
        })
        .transpose()
}

pub(super) struct WindowReadOutcome<T> {
    pub(super) rows: Vec<T>,
    /// The data reads alone, folded in order.
    pub(super) evidence: Evidence,
    /// The opening pre-flight reads (the marks and the census), when any were
    /// sent. Kept apart so that a proof committing to the data read does not
    /// silently start committing to a planning estimate.
    pub(super) preflight_evidence: Option<Evidence>,
    /// The closing bracket, read after the last data part. Kept apart from the
    /// opening reads so that every fold of this read's evidence can keep the
    /// order the requests were sent in.
    pub(super) closing_evidence: Option<Evidence>,
    /// The parts actually read, in order.
    pub(super) reads: Vec<WindowPart>,
    /// What a replay of this read must carry. `None` only when no marks were
    /// read, which is the caller-counted source alone.
    pub(super) witness: Option<WindowWitness>,
    /// Held when a corroborating second read would add nothing
    /// ([`BracketedCount`]).
    pub(super) bracketed: Option<BracketedCount>,
    /// Whether Tally refused a data request of this read as too large or timed
    /// out, and the read went on in smaller parts. The parts' sizes then say
    /// nothing about the request Tally refused.
    pub(super) refused_a_part: bool,
    /// What each request of this read cost in wall time (#595).
    pub(super) timings: WindowReadTimings,
}

impl<T> WindowReadOutcome<T> {
    /// Whether every row was admitted against a census of the window: a
    /// second request, counted apart from the data, that the rows matched
    /// voucher for voucher, by AlterID and GUID. A count without GUIDs does
    /// not qualify, because it admits on AlterIDs alone. See [`window_read`].
    pub(super) fn counted(&self) -> bool {
        self.witness
            .as_ref()
            .and_then(|witness| witness.census.as_ref())
            .is_some_and(WindowCensus::names_every_guid)
    }
}

/// Why a non-empty window is `partial`: nothing outside its own response
/// counted its rows.
pub(super) const NONEMPTY_WINDOW_UNQUALIFIED: &str = "nonempty_window_unqualified";

/// The one completeness rule for a voucher window, shared by `vouchers` and
/// `voucher_presence` so they cannot label the same read differently (#985).
///
/// `empty_window` is the empty-window control's `(partial, reason)`, present
/// only when the window held no rows. A non-empty window is complete only when
/// it was [`counted`](WindowReadOutcome::counted): ADR 0017 takes the census
/// as the source-side control total. A census shares the data read's date
/// filter, so a voucher that filter drops is missed by both alike; that
/// residual is the ADR's.
pub(super) fn window_read(
    counted: bool,
    empty_window: Option<(bool, Option<&'static str>)>,
) -> (WindowRead, Option<&'static str>) {
    match empty_window {
        Some((true, reason)) => (WindowRead::Partial, reason),
        Some((false, reason)) => (WindowRead::Complete, reason),
        None if counted => (WindowRead::Complete, None),
        None => (WindowRead::Partial, Some(NONEMPTY_WINDOW_UNQUALIFIED)),
    }
}

/// The wall time of every request a window read sent, by what it was for:
/// the marks and census reads as totals, the data parts one by one in the
/// order sent, a part Tally could not serve included. Measured around the
/// reader's own call, so a paired read counts both of its bodies and its
/// identity bracket. Data-free: dates the caller asked for, counts, bytes and
/// milliseconds.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct WindowReadTimings {
    /// The window this read was asked for, so that timings from a read of a
    /// different window (the empty-window corroboration's wider one) identify
    /// themselves.
    pub(super) from: TallyDate,
    pub(super) to: TallyDate,
    pub(super) marks: RequestTally,
    pub(super) census: RequestTally,
    /// Set when the read took its census from the store instead of counting it
    /// (#2399): `census.requests` is then 0 and this says when it was counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) census_reused: Option<CensusReused>,
    pub(super) parts: Vec<PartTiming>,
    /// On a failed read only: the last request sent, when it failed — a
    /// deadline, a transport refusal. `None` on a read that stands, and on a
    /// failure found after the last request succeeded (a parse refusal, a
    /// moved bracket).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) failed: Option<FailedRequest>,
}

impl WindowReadTimings {
    /// The timings of a read of `[from, to]` before any request is sent.
    pub(super) fn new(from: TallyDate, to: TallyDate) -> Self {
        Self {
            from,
            to,
            marks: RequestTally::default(),
            census: RequestTally::default(),
            census_reused: None,
            parts: Vec::new(),
            failed: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct FailedRequest {
    /// `marks`, `census` or `part`.
    pub(super) kind: &'static str,
    pub(super) ms: u128,
}

/// `timings` as JSON, its per-part list replaced by a count when the whole
/// would take more than `max_bytes`.
pub(super) fn window_timings_within(timings: &WindowReadTimings, max_bytes: usize) -> Value {
    let mut value = serde_json::to_value(timings).unwrap_or(Value::Null);
    if value.to_string().len() > max_bytes {
        if let Some(object) = value.as_object_mut() {
            object.remove("parts");
            object.insert("parts_omitted".to_string(), json!(timings.parts.len()));
        }
    }
    value
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(super) struct RequestTally {
    pub(super) requests: u64,
    pub(super) ms: u128,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct PartTiming {
    pub(super) from: TallyDate,
    pub(super) to: TallyDate,
    /// The part's AlterID span, when it was divided by AlterID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) after: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) through: Option<u64>,
    /// Whether Tally served it. A part it could not serve is divided and its
    /// halves follow as parts of their own.
    pub(super) served: bool,
    /// One response body's length as the reader counted it: its evidence
    /// bytes over [`WindowReader::evidence_copies`]. `None` when not served.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) bytes: Option<u64>,
    /// The rows the part parsed to. `None` when not served or not parsed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) rows: Option<usize>,
    pub(super) ms: u128,
}

/// Times every request of one window read around its reader, and changes
/// nothing else: each call is passed through as it is.
struct TimedReader<'r, R> {
    inner: &'r R,
    timings: std::sync::Mutex<WindowReadTimings>,
}

impl<'r, R: WindowReader> TimedReader<'r, R> {
    fn new(inner: &'r R, from: &TallyDate, to: &TallyDate) -> Self {
        Self {
            inner,
            timings: std::sync::Mutex::new(WindowReadTimings::new(from.clone(), to.clone())),
        }
    }

    fn timings(&self) -> std::sync::MutexGuard<'_, WindowReadTimings> {
        self.timings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Record the rows the last part sent parsed to.
    fn note_rows(&self, rows: usize) {
        if let Some(part) = self.timings().parts.last_mut() {
            part.rows = Some(rows);
        }
    }

    fn into_timings(self) -> WindowReadTimings {
        self.timings
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl<R: WindowReader> WindowReader for TimedReader<'_, R> {
    fn evidence_copies(&self) -> u64 {
        self.inner.evidence_copies()
    }

    fn seals_its_reads(&self) -> bool {
        self.inner.seals_its_reads()
    }

    fn begin_window(&self) {
        self.inner.begin_window();
    }

    async fn read(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
        kind: WindowReadKind,
    ) -> Result<(String, Evidence, DateBoundaryProfile), ToolFailure> {
        let started = std::time::Instant::now();
        let result = self.inner.read(identity, request, kind.clone()).await;
        let ms = started.elapsed().as_millis();
        let mut timings = self.timings();
        timings.failed = result.is_err().then_some(FailedRequest {
            kind: match kind {
                WindowReadKind::Marks => "marks",
                WindowReadKind::Census => "census",
                WindowReadKind::Part(_) => "part",
            },
            ms,
        });
        let tally = |tally: &mut RequestTally| {
            tally.requests += 1;
            tally.ms += ms;
        };
        match kind {
            WindowReadKind::Marks => tally(&mut timings.marks),
            WindowReadKind::Census => tally(&mut timings.census),
            WindowReadKind::Part(part) => timings.parts.push(PartTiming {
                from: part.from,
                to: part.to,
                after: part.span.map(|span| span.after),
                through: part.span.map(|span| span.through),
                served: result.is_ok(),
                bytes: result.as_ref().ok().map(|(_, evidence, _)| {
                    evidence.bytes as u64 / self.inner.evidence_copies().max(1)
                }),
                rows: None,
                ms,
            }),
        }
        drop(timings);
        result
    }
}

impl<T> WindowReadOutcome<T> {
    /// Every read this window cost, in the order it was sent: the opening
    /// pre-flight, the data parts, then the closing bracket.
    pub(super) fn all_evidence(&self) -> Evidence {
        chronological(
            &self.preflight_evidence,
            &Some(self.evidence.clone()),
            &self.closing_evidence,
        )
        .unwrap_or_else(|| self.evidence.clone())
    }
}

/// Fold opening, data and closing evidence in the order the requests were sent.
fn chronological(
    opening: &Option<Evidence>,
    data: &Option<Evidence>,
    closing: &Option<Evidence>,
) -> Option<Evidence> {
    [opening, data, closing]
        .into_iter()
        .flatten()
        .cloned()
        .reduce(combine_evidence)
}

fn fold_evidence(target: &mut Option<Evidence>, next: Evidence) {
    *target = Some(match target.take() {
        Some(current) => combine_evidence(current, next),
        None => next,
    });
}

/// A planned day is past what a `YYYYMMDD` date can name; the code
/// `TallyDate::next_day` refuses the same overflow with.
const TALLY_DATE_OVERFLOW: &str = "tally_date_overflow";

/// A date as a planning day. A [`TallyDate`] is a valid Gregorian date in years
/// 1 to 9999, all inside `NaiveDate`'s range, so this does not fail; it keeps
/// the typed refusal rather than a panic should that ever change.
fn day_of(date: &TallyDate) -> Result<NaiveDate, ToolFailure> {
    NaiveDate::parse_from_str(date.as_str(), "%Y%m%d")
        .map_err(|_| ToolFailure::from(ReadCode::InvalidDateRange))
}

/// A planning day as the date a request carries. `NaiveDate` reaches far
/// past 9999-12-31 and before year 1, and `%Y` then renders a date that is
/// not eight digits, so such a day is refused as [`TALLY_DATE_OVERFLOW`]
/// rather than rendered or panicked on (#861).
fn stamp(day: NaiveDate) -> Result<TallyDate, ToolFailure> {
    TallyDate::parse(day.format("%Y%m%d").to_string())
        .map_err(|_| ToolFailure::from(TALLY_DATE_OVERFLOW.to_string()))
}

/// A test's date literal as the typed date the window layer carries.
#[cfg(test)]
pub(super) fn tally_date(value: &str) -> TallyDate {
    TallyDate::parse(value).expect("a test's date literal is a valid YYYYMMDD date")
}

/// A plan as a stack whose pops come out in order.
fn stack_of(plan: &[PlannedRead]) -> Result<Vec<WindowPart>, ToolFailure> {
    plan.iter().rev().map(PlannedRead::part).collect()
}

/// A failure carrying every read made before it, in the order sent.
fn with_prior(
    failure: ToolFailure,
    preflight: &Option<Evidence>,
    data: &Option<Evidence>,
) -> ToolFailure {
    with_prior_closed(failure, preflight, data, &None)
}

/// [`with_prior`] for a failure at or after the closing bracket.
fn with_prior_closed(
    failure: ToolFailure,
    preflight: &Option<Evidence>,
    data: &Option<Evidence>,
    closing: &Option<Evidence>,
) -> ToolFailure {
    match chronological(preflight, data, closing) {
        Some(prior) => failure.with_prior_evidence(prior),
        None => failure,
    }
}

/// What the pre-flight established before any data read.
enum Preflight {
    /// Read undivided: nothing the book or the window holds can exceed the budget.
    Whole {
        /// The census that showed the window small enough, when one was read.
        /// The undivided read is admitted against it (#985); `None` when the
        /// marks alone bounded the book, so nothing counted the window.
        census: Option<WindowCensus>,
        /// The marks the census was bounded by, when they were read.
        marks: Option<CompanyMarks>,
    },
    /// Counted per day; plan it.
    Counted {
        census: WindowCensus,
        /// The marks the census was bounded by, when they were read.
        marks: Option<CompanyMarks>,
    },
}

/// What one request of a window read is for. A reader may label, retain or
/// time a request by it; admission never depends on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum WindowReadKind {
    /// The company's high-water marks, before or after the window.
    Marks,
    /// One span of the pre-flight census.
    Census,
    /// One planned part of the window.
    Part(WindowPart),
}

/// How a window read reaches Tally. [`read_voucher_window_with`] plans,
/// admits and brackets; a reader only sends one request and returns its
/// decoded response, evidence and observed date-boundary profile. A reader
/// changes transport and retention, never admission: every part still passes
/// the same census witness, `admit_part`, union and bracket checks.
pub(super) trait WindowReader {
    /// How many copies of each response body the reader's evidence `bytes`
    /// count: 2 for a paired read, 1 for a single read. The executor divides by
    /// this to measure one response, so a single reader is never planned at
    /// half its real cost (and so at twice a safe part size).
    fn evidence_copies(&self) -> u64;

    /// Whether this reader's reads become a sealed record. Such a window must
    /// read its own marks ([`AUDIT_WINDOW_NEEDS_ITS_OWN_MARKS`]).
    fn seals_its_reads(&self) -> bool {
        false
    }

    /// Called once at the start of every window read, before any request: a
    /// reader that retains reads starts each window empty.
    fn begin_window(&self) {}

    async fn read(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
        kind: WindowReadKind,
    ) -> Result<(String, Evidence, DateBoundaryProfile), ToolFailure>;
}

/// The agent tools' reader: the paired, identity-bracketed agent read, exactly
/// as the window read sent before readers existed.
pub(super) struct AgentReader<'a>(pub(super) &'a Server);

impl WindowReader for AgentReader<'_> {
    /// `post_read_observing_boundary` reports both accepted bodies of the pair.
    fn evidence_copies(&self) -> u64 {
        2
    }

    async fn read(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
        _kind: WindowReadKind,
    ) -> Result<(String, Evidence, DateBoundaryProfile), ToolFailure> {
        self.0.post_read_observing_boundary(identity, request).await
    }
}

/// One admitted request of an audit window read, kept as it arrived.
#[derive(Debug, Clone)]
pub(super) struct RetainedWindowRead {
    pub(super) kind: WindowReadKind,
    /// SHA-256 of the UTF-16LE request Bridge sent.
    pub(super) request_sha256: String,
    pub(super) part: crate::tally::runtime::AuditPart,
}

/// The audit_read reader: every request is one [`fetch_audit_part`] (single,
/// unpaired, identity-bracketed, Education-guarded), and every
/// admitted response is retained byte for byte, in order. A failed read keeps
/// its typed kind for [`audit_window_failure`].
///
/// Nothing retained is meaningful unless the whole window read succeeds, so
/// [`AuditWindowReader::into_retained`] yields it only then: part of a window
/// is never sealed.
///
/// [`fetch_audit_part`]: crate::tally::runtime::TallyRuntime::fetch_audit_part
pub(super) struct AuditWindowReader<'a> {
    runtime: &'a TallyRuntime,
    config: TallyConfig,
    retained: std::sync::Mutex<Vec<RetainedWindowRead>>,
    failure: std::sync::Mutex<Option<crate::tally::runtime::AuditPartFailureKind>>,
}

impl<'a> AuditWindowReader<'a> {
    pub(super) fn new(runtime: &'a TallyRuntime, config: TallyConfig) -> Self {
        Self {
            runtime,
            config,
            retained: std::sync::Mutex::default(),
            failure: std::sync::Mutex::default(),
        }
    }

    /// Read one window for a sealed record. The reader is consumed, so it can
    /// serve neither a second window nor two windows at once, and the retained
    /// reads come back only beside the outcome they belong to. The window
    /// always reads its own marks ([`AUDIT_WINDOW_NEEDS_ITS_OWN_MARKS`]).
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn read_window<T, P>(
        self,
        identity: &VerifiedCompanyIdentity,
        company: &str,
        from: &TallyDate,
        to: &TallyDate,
        shape: VoucherReadShape,
        limits: WindowReadLimits,
        parse: P,
    ) -> AuditWindowRead<T>
    where
        T: WindowRow,
        P: FnMut(&str) -> Result<Vec<T>, String>,
    {
        let outcome = read_voucher_window_with(
            &self,
            identity,
            company,
            from,
            to,
            shape,
            WindowPlanSource::Estimate { known_marks: None },
            limits,
            parse,
        )
        .await;
        let failure = outcome
            .as_ref()
            .err()
            .map(|failure| audit_window_failure(failure, &self));
        let retained = self.into_retained(&outcome);
        AuditWindowRead {
            outcome,
            retained,
            failure,
        }
    }

    /// Every read of the window, in the order sent, but only when `outcome`,
    /// the result of this reader's window read, succeeded. A read is retained
    /// when its response arrives, before the executor admits it, so a failed
    /// window can hold a refused part. Returning nothing on any failure is what
    /// keeps part of a failed window from ever being sealed. Private: only
    /// [`Self::read_window`] pairs it with its own window's outcome.
    fn into_retained<T>(
        self,
        outcome: &Result<WindowReadOutcome<T>, ToolFailure>,
    ) -> Option<Vec<RetainedWindowRead>> {
        if outcome.is_err() || self.failure_kind().is_some() {
            return None;
        }
        Some(
            self.retained
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        )
    }

    fn failure_kind(&self) -> Option<crate::tally::runtime::AuditPartFailureKind> {
        *self
            .failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl WindowReader for AuditWindowReader<'_> {
    /// Each audit part is read once ([`AuditPartShape::Single`]).
    ///
    /// [`AuditPartShape::Single`]: crate::tally::runtime::AuditPartShape::Single
    fn evidence_copies(&self) -> u64 {
        1
    }

    fn seals_its_reads(&self) -> bool {
        true
    }

    /// A reader reused for another window, say a retry after
    /// [`AuditWindowFailure::WindowChanged`], must not carry the earlier
    /// attempt's reads or failure into it.
    fn begin_window(&self) {
        self.retained
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        *self
            .failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    async fn read(
        &self,
        identity: &VerifiedCompanyIdentity,
        request: ReadRequest,
        kind: WindowReadKind,
    ) -> Result<(String, Evidence, DateBoundaryProfile), ToolFailure> {
        let xml = request.into_xml();
        let request_sha256 = sha256_hex(&bridge_tally_protocol::encode_tally_xml_request_utf16le(
            &xml,
        ));
        let admitted = crate::tally::agent_read_request::AgentReadRequest::parse(xml)
            .map_err(|error| ToolFailure::from(error.to_string()))?;
        match self
            .runtime
            .fetch_audit_part(
                self.config.clone(),
                identity,
                admitted,
                crate::tally::runtime::AuditPartShape::Single,
            )
            .await
        {
            Ok(part) => {
                let evidence = Evidence {
                    request_sha256: request_sha256.clone(),
                    response_sha256: part.encoded_sha256.clone(),
                    // One unpaired body: the audit part is read once.
                    bytes: part.encoded_body.len(),
                    state: "complete",
                    read_at: None,
                    duration_ms: Some(part.elapsed.as_millis()),
                    reason_code: None,
                };
                let body = part.body.clone();
                let boundary = part.boundary_profile;
                self.retained
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(RetainedWindowRead {
                        kind,
                        request_sha256,
                        part,
                    });
                Ok((body, evidence, boundary))
            }
            Err(failure) => {
                *self
                    .failure
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(failure.kind);
                Err(ToolFailure::from(failure.kind.code().to_string()))
            }
        }
    }
}

/// One audit window read: its outcome, and, only when that outcome succeeded,
/// every read it made; on failure, why ([`AuditWindowReader::read_window`]).
pub(super) struct AuditWindowRead<T> {
    pub(super) outcome: Result<WindowReadOutcome<T>, ToolFailure>,
    pub(super) retained: Option<Vec<RetainedWindowRead>>,
    pub(super) failure: Option<AuditWindowFailure>,
}

/// Why an audit window read failed, typed for the audit_read orchestrator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AuditWindowFailure {
    /// One of the window's requests failed as a part, with its typed kind.
    Part(crate::tally::runtime::AuditPartFailureKind),
    /// The company's marks moved across a divided window: someone else was
    /// writing. The parts no longer describe one state of the book.
    WindowChanged,
    /// A refusal of the window itself (plan, census or admission), by code.
    Refused(String),
}

impl AuditWindowFailure {
    /// Whether the orchestrator may read the same window again later. Someone
    /// else writing is the normal case on a multi-user book, so a window that
    /// changed under the read is retryable; a refused plan or admission is not.
    ///
    /// A part that ran past its deadline is not retryable as the same window:
    /// the executor never divides an audit part, so the same plan would send
    /// the same request and owe another drain. Such a window needs smaller
    /// parts, not another attempt.
    pub(super) fn retryable(&self) -> bool {
        match self {
            Self::Part(crate::tally::runtime::AuditPartFailureKind::Deadline) => false,
            Self::Part(kind) => kind.retryable(),
            Self::WindowChanged => true,
            Self::Refused(_) => false,
        }
    }
}

/// Classify a failed audit window read. A failed request is named by the
/// reader's retained kind, since the window stops at the first one; otherwise
/// the executor's own refusal code decides.
fn audit_window_failure(
    failure: &ToolFailure,
    reader: &AuditWindowReader<'_>,
) -> AuditWindowFailure {
    if let Some(kind) = reader.failure_kind() {
        return AuditWindowFailure::Part(kind);
    }
    if failure.code == WINDOW_CHANGED_DURING_READ {
        return AuditWindowFailure::WindowChanged;
    }
    AuditWindowFailure::Refused(failure.code.clone())
}

impl Server {
    /// Read a voucher window through the agent's own paired read. See
    /// [`read_voucher_window_with`].
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn read_voucher_window<T, P>(
        &self,
        identity: &VerifiedCompanyIdentity,
        company: &str,
        from: &TallyDate,
        to: &TallyDate,
        shape: VoucherReadShape,
        source: WindowPlanSource,
        limits: WindowReadLimits,
        parse: P,
    ) -> Result<WindowReadOutcome<T>, ToolFailure>
    where
        T: WindowRow,
        P: FnMut(&str) -> Result<Vec<T>, String>,
    {
        self.read_scoped_voucher_window(
            identity,
            WindowScope::Book,
            company,
            from,
            to,
            shape,
            source,
            limits,
            parse,
        )
        .await
    }

    /// [`Self::read_voucher_window`] for the vouchers of `scope`. See
    /// [`read_scoped_voucher_window_with`].
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn read_scoped_voucher_window<T, P>(
        &self,
        identity: &VerifiedCompanyIdentity,
        scope: WindowScope<'_>,
        company: &str,
        from: &TallyDate,
        to: &TallyDate,
        shape: VoucherReadShape,
        source: WindowPlanSource,
        limits: WindowReadLimits,
        parse: P,
    ) -> Result<WindowReadOutcome<T>, ToolFailure>
    where
        T: WindowRow,
        P: FnMut(&str) -> Result<Vec<T>, String>,
    {
        read_scoped_voucher_window_with(
            &AgentReader(self),
            identity,
            scope,
            company,
            from,
            to,
            shape,
            source,
            limits,
            parse,
        )
        .await
    }
}

/// Read a voucher window of `shape`, divided so that no request is
/// predicted over the budget (protocol reference §11c).
///
/// `parse` turns one response into rows. Rows from every part are returned
/// together in order, so a caller sees what one undivided read would have
/// produced.
///
/// A divided read is admitted part by part and as a whole:
///
/// - every row of a part must lie in that part's dates and AlterID span, and
///   when the window was counted, a part's vouchers must be exactly the ones
///   the census counted for it ([`PART_NOT_ADMITTED`]);
/// - GUIDs and master IDs must be unique across the union of parts, not
///   only within each response;
/// - it is bracketed: both company marks are read again after the last part,
///   and marks that moved refuse the read. Parts read at different moments
///   describe one state of the book only if nothing changed between them,
///   and a day read in AlterID spans covers only the AlterIDs that existed
///   when it was counted.
///
/// Every data request counts against the read allowance when it is
/// dispatched, including a part divided after Tally could not serve it.
#[allow(clippy::too_many_arguments)]
pub(super) async fn read_voucher_window_with<R, T, P>(
    reader: &R,
    identity: &VerifiedCompanyIdentity,
    company: &str,
    from: &TallyDate,
    to: &TallyDate,
    shape: VoucherReadShape,
    source: WindowPlanSource,
    limits: WindowReadLimits,
    parse: P,
) -> Result<WindowReadOutcome<T>, ToolFailure>
where
    R: WindowReader,
    T: WindowRow,
    P: FnMut(&str) -> Result<Vec<T>, String>,
{
    read_scoped_voucher_window_with(
        reader,
        identity,
        WindowScope::Book,
        company,
        from,
        to,
        shape,
        source,
        limits,
        parse,
    )
    .await
}

/// [`read_voucher_window_with`] for the vouchers of `scope`: the book's, or one ledger's (#485).
/// A ledger-scoped read plans from a census of that ledger's vouchers and sends only parts the lab
/// has observed ledger-scoped; a plan that needs another is refused with
/// [`LEDGER_SCOPE_NEEDS_DAY_SPLIT`], never sent. Every admission and the closing bracket are the
/// book-wide read's.
#[allow(clippy::too_many_arguments)]
pub(super) async fn read_scoped_voucher_window_with<R, T, P>(
    reader: &R,
    identity: &VerifiedCompanyIdentity,
    scope: WindowScope<'_>,
    company: &str,
    from: &TallyDate,
    to: &TallyDate,
    shape: VoucherReadShape,
    source: WindowPlanSource,
    limits: WindowReadLimits,
    parse: P,
) -> Result<WindowReadOutcome<T>, ToolFailure>
where
    R: WindowReader,
    T: WindowRow,
    P: FnMut(&str) -> Result<Vec<T>, String>,
{
    reader.begin_window();
    if reader.seals_its_reads()
        && !matches!(source, WindowPlanSource::Estimate { known_marks: None })
    {
        return Err(AUDIT_WINDOW_NEEDS_ITS_OWN_MARKS.to_string().into());
    }
    // The store and the question this read asks of it (#2399).
    let held = match &source {
        WindowPlanSource::EstimateReusing(store) => Some((
            Arc::clone(store),
            CensusKey::of(identity, scope, (from, to), limits),
        )),
        _ => None,
    };
    let timed = TimedReader::new(reader, from, to);
    let read = read_voucher_window_timed(
        &timed, identity, scope, company, from, to, shape, source, limits, parse,
    )
    .await;
    let timings = timed.into_timings();
    match read {
        Ok(mut outcome) => {
            // The one place a census is left for the next read: this read
            // counted it itself, and it stood (every part admitted against it,
            // the union admitted, a divided read closed on its opening marks).
            if let (Some((store, key)), None, Some(witness)) =
                (&held, &timings.census_reused, &outcome.witness)
            {
                if let Some(admitted) = witness
                    .census
                    .as_ref()
                    .and_then(|census| AdmittedCensus::of(key.clone(), witness.marks, census))
                {
                    store
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .hold(admitted);
                }
            }
            // `failed` is already `None`: a read that stands ended on a request
            // that succeeded, a part or the closing marks. A part Tally could
            // not serve and the read divided is in `parts`, not in `failed`.
            outcome.timings = timings;
            Ok(outcome)
        }
        Err(mut failure) => {
            // A read that took a held census and was refused leaves none
            // behind. One refused for a part the census did not describe says
            // so: the census was not current, and the next call counts afresh.
            if let (Some((store, key)), Some(_)) = (&held, &timings.census_reused) {
                store
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .drop_key(key);
                // Only the census disagreement is relabelled; a row outside its
                // part or a repeated row says Tally did not honour a filter, and
                // keeps saying so.
                if failure.code == PART_NOT_ADMITTED && failure.cause == Some(PART_CENSUS_MISMATCH)
                {
                    failure.code = CensusReuseCode::Mismatch.as_str().to_string();
                }
            }
            failure.window_timings = Some(Box::new(timings));
            Err(failure)
        }
    }
}

/// [`read_voucher_window_with`] once admitted, every request timed.
#[allow(clippy::too_many_arguments)]
async fn read_voucher_window_timed<R, T, P>(
    reader: &TimedReader<'_, R>,
    identity: &VerifiedCompanyIdentity,
    scope: WindowScope<'_>,
    company: &str,
    from: &TallyDate,
    to: &TallyDate,
    shape: VoucherReadShape,
    source: WindowPlanSource,
    limits: WindowReadLimits,
    mut parse: P,
) -> Result<WindowReadOutcome<T>, ToolFailure>
where
    R: WindowReader,
    T: WindowRow,
    P: FnMut(&str) -> Result<Vec<T>, String>,
{
    let first = day_of(from)?;
    let last = day_of(to)?;
    if first > last {
        return Err(ReadCode::InvalidDateRange.into());
    }
    let mut preflight = None;
    let mut opening: Option<CompanyMarks> = None;
    // Observed by every read this window makes, at no request of its own.
    let mut boundary: Option<DateBoundaryProfile> = None;
    let mut census = None;
    // When the census was counted, if this read took it from the store (#2399).
    let mut reused: Option<String> = None;
    let mut ceiling = 0;
    // How many parts may be sent before one is measured ([`first_plan`]).
    let mut unmeasured = limits.max_reads;
    let mut bytes_per_voucher = limits.default_bytes_per_voucher;
    // A stack whose pops are in order and whose parts always tile the part
    // of the window not yet read, so the rows arrive in order.
    // A replay reads exactly the parts it was given: it never re-plans from
    // a measurement, which could merge parts back into a request the first
    // read already found Tally could not serve.
    let replaying = matches!(source, WindowPlanSource::Replay { .. });
    let mut pending: Vec<WindowPart> = match source {
        WindowPlanSource::Replay { parts, witness } => {
            for part in &parts {
                if part.from > part.to {
                    return Err(ReadCode::InvalidDateRange.into());
                }
                if part.from < *from || part.to > *to {
                    return Err(ReadCode::WindowNotHonoured.into());
                }
            }
            match witness {
                Some(witness) => {
                    opening = Some(witness.marks);
                    ceiling = witness.marks.vouchers().max(
                        witness
                            .census
                            .as_ref()
                            .map_or(0, WindowCensus::max_alter_id),
                    );
                    census = witness.census;
                }
                None if is_divided(&parts) => {
                    return Err(REPLAY_UNWITNESSED.to_string().into());
                }
                None => {}
            }
            parts.into_iter().rev().collect()
        }
        source => {
            let estimate = match source {
                #[cfg(test)]
                WindowPlanSource::Counted(counted) => {
                    if !counted.within(first, last) {
                        return Err(ReadCode::WindowNotHonoured.into());
                    }
                    whole_or_counted(counted, None, limits)
                }
                WindowPlanSource::Estimate { known_marks } => estimate_window_volume(
                    reader,
                    identity,
                    scope,
                    company,
                    (from, to),
                    (first, last),
                    known_marks,
                    limits,
                    None,
                    &mut preflight,
                    &mut opening,
                    &mut boundary,
                )
                .await
                .map_err(|failure| with_prior(failure, &preflight, &None))?,
                WindowPlanSource::EstimateReusing(store) => {
                    let key = CensusKey::of(identity, scope, (from, to), limits);
                    let estimated = estimate_window_volume(
                        reader,
                        identity,
                        scope,
                        company,
                        (from, to),
                        (first, last),
                        None,
                        limits,
                        Some((
                            CensusReuse {
                                store: &store,
                                key: &key,
                            },
                            &mut reused,
                        )),
                        &mut preflight,
                        &mut opening,
                        &mut boundary,
                    )
                    .await;
                    // Recorded before anything can refuse the plan, so a refusal
                    // of a read that took a held census drops it and says so.
                    if let Some(read_at) = &reused {
                        reader.timings().census_reused = Some(CensusReused {
                            read_at: read_at.clone(),
                        });
                    }
                    estimated.map_err(|failure| with_prior(failure, &preflight, &None))?
                }
                WindowPlanSource::Replay { .. } => unreachable!("handled above"),
            };
            match estimate {
                Preflight::Whole {
                    census: counted,
                    marks,
                    ..
                } => {
                    if let Some(counted) = &counted {
                        ceiling = marks
                            .map_or(0, |marks| marks.vouchers())
                            .max(counted.max_alter_id());
                    }
                    census = counted;
                    vec![WindowPart {
                        from: from.clone(),
                        to: to.clone(),
                        span: None,
                    }]
                }
                Preflight::Counted {
                    census: counted,
                    marks,
                    ..
                } => {
                    ceiling = marks
                        .map_or(0, |marks| marks.vouchers())
                        .max(counted.max_alter_id());
                    let (plan, admitted) = first_plan(first, last, &counted, ceiling, limits)
                        .map_err(|refusal| with_prior(refusal.into_failure(), &preflight, &None))
                        .map_err(|f| f.with_certainly_refused(counted.refused_stretch(limits)))?;
                    unmeasured = admitted;
                    census = Some(counted);
                    stack_of(&plan).map_err(|failure| with_prior(failure, &preflight, &None))?
                }
            }
        }
    };
    let mut rows = Vec::new();
    let mut evidence: Option<Evidence> = None;
    let mut reads: Vec<WindowPart> = Vec::new();
    let mut measured = false;
    let mut dispatched = 0_usize;
    let mut refused_a_part = false;
    // #485: the smallest span already known to be unservable on THIS call,
    // so a sibling of the same size is split without spending a deadline.
    let mut smallest_failed_days: Option<i64> = None;
    let outcome: Result<(), ToolFailure> = async {
        while let Some(part) = pending.pop() {
            if shape.splits_on_oversize()
                && part.span.is_none()
                && must_split_before_reading(
                    window_span_days(&part.from, &part.to),
                    smallest_failed_days,
                )
            {
                // Known too big. Split without spending a deadline to confirm it.
                if let Some((left, right)) = halve_part(&part, census.as_ref(), ceiling)? {
                    pending.push(right);
                    pending.push(left);
                    continue;
                }
            }
            admit_plan_boundaries(boundary, &part, &pending)?;
            // The allowance is spent when a request is dispatched, not when a
            // plan is made: a part divided after Tally could not serve it, or
            // split because a sibling could not be served, costs a request
            // no plan counted.
            // Refusing at the floor, a read sends no more than its admission
            // counted before a part is measured (#2173).
            if dispatched >= limits.max_reads || (!measured && dispatched >= unmeasured) {
                return Err(PlanRefusal::TooManyReads {
                    reads: dispatched + 1 + pending.len(),
                    allowed: limits.max_reads,
                }
                .into_failure());
            }
            dispatched += 1;
            let request = match scope {
                WindowScope::Book => {
                    voucher_window_part_read(shape, company, &part.from, &part.to, part.span)?
                }
                WindowScope::Ledger(ledger) => {
                    ledger_part_read(shape, company, ledger, &part.from, &part.to, part.span)?
                }
            };
            match reader
                .read(identity, request, WindowReadKind::Part(part.clone()))
                .await
            {
                Ok((xml, read_evidence, observed_boundary)) => {
                    observe_boundary(&mut boundary, observed_boundary);
                    let parsed = parse(&xml);
                    if let Ok(parsed) = &parsed {
                        reader.note_rows(parsed.len());
                    }
                    let observed = measured_bytes_per_voucher(
                        &read_evidence,
                        reader.evidence_copies(),
                        parsed.as_ref().map_or(0, Vec::len),
                    );
                    // Account for this part before anything below can refuse.
                    fold_evidence(&mut evidence, read_evidence);
                    let parsed = parsed.map_err(ToolFailure::from)?;
                    admit_part(&part, (from, to), &parsed, census.as_ref())?;
                    rows.extend(parsed);
                    reads.push(part.clone());
                    // Plan the rest at the book's own measured cost: the
                    // first measurement replaces the default, and a later,
                    // heavier part raises it. A lighter part never lowers
                    // it again, so one light part cannot loosen the plan.
                    if replaying {
                        continue;
                    }
                    let (Some(counted), Some(observed)) = (census.as_ref(), observed) else {
                        continue;
                    };
                    let next = if measured {
                        bytes_per_voucher.max(observed)
                    } else {
                        planning_figure(limits.default_bytes_per_voucher, observed)
                    };
                    // Refusing at the floor, the first measurement re-plans even
                    // at the same figure: no plan at the default figure was
                    // admitted beyond its first part (#2173).
                    let must_replan =
                        !measured && limits.read_count_refusal == ReadCountRefusal::AtTheFloor;
                    measured = true;
                    if next == bytes_per_voucher && !must_replan {
                        continue;
                    }
                    bytes_per_voucher = next;
                    let Some((rest, resume_after)) =
                        rest_after(day_of(&part.to)?, part.span, ceiling)
                            .filter(|(rest, _)| *rest <= last)
                    else {
                        continue;
                    };
                    let allowance = limits.max_reads.saturating_sub(dispatched);
                    let plan = plan_window_reads(
                        rest,
                        last,
                        counted,
                        resume_after,
                        ceiling,
                        bytes_per_voucher,
                        limits.budget_bytes,
                        allowance,
                    )
                    .map_err(|refusal| match refusal {
                        // Planned against what is left of the allowance: the
                        // read as a whole needs those already sent as well.
                        PlanRefusal::TooManyReads { reads, .. } => PlanRefusal::TooManyReads {
                            reads: dispatched + reads,
                            allowed: limits.max_reads,
                        }
                        .into_failure(),
                        other => other.into_failure(),
                    })?;
                    // `pending` tiles exactly what follows this part, so
                    // replacing it with a plan of the same stretch loses none.
                    pending = stack_of(&plan)?;
                }
                Err(failure) if shape.splits_on_oversize() && window_is_too_large(&failure) => {
                    // Record the span so sibling branches do not pay a
                    // deadline to learn the same thing. `min` because a
                    // later, smaller failure is the tighter bound.
                    if part.span.is_none() {
                        if let Some(span) = window_span_days(&part.from, &part.to) {
                            smallest_failed_days =
                                Some(smallest_failed_days.map_or(span, |known| known.min(span)));
                        }
                    }
                    refused_a_part = true;
                    // The failed attempt was a request; keep what it observed.
                    if let Some(attempt) = failure.evidence.clone() {
                        fold_evidence(&mut evidence, *attempt);
                    }
                    // A part that cannot be divided further is not something
                    // splitting can fix, and returning the parts that did work
                    // would be a read over an incomplete window. Refuse.
                    let (left, right) =
                        halve_part(&part, census.as_ref(), ceiling)?.ok_or_else(|| {
                            ToolFailure::from(shape.day_not_readable_code().to_string())
                        })?;
                    pending.push(right);
                    pending.push(left);
                }
                Err(failure) => return Err(failure),
            }
        }
        Ok(())
    }
    .await;
    if let Err(failure) = outcome {
        return Err(with_prior(failure, &preflight, &evidence));
    }
    // The union of parts must hold each voucher once. Each response is
    // admitted on its own by its parser; only here can a voucher returned by
    // two parts — re-dated between them, or served by a filter Tally did not
    // honour — be seen.
    //
    // Import verification admits its own union under its own refusal code
    // (`ImportReadSource::admit`), which is kept rather than preempted here.
    if shape != VoucherReadShape::ImportVerification {
        admit_union(&rows).map_err(|code| with_prior(code.into(), &preflight, &evidence))?;
    }
    // Close the bracket on a divided read, whether it was planned divided,
    // divided after Tally could not serve a part, or replayed. One undivided
    // request is one observation, exactly as before the bound, except for a
    // reader that seals its reads: its record states the marks it read, so an
    // undivided window must also show they did not move.
    let mut closing = None;
    let mut closed_on_opening_marks = false;
    if let (true, Some(opened)) = (is_divided(&reads) || reader.seals_its_reads(), opening) {
        let closed = read_marks(reader, identity, company, &mut closing, &mut boundary)
            .await
            .map_err(|failure| with_prior_closed(failure, &preflight, &evidence, &closing))?;
        if closed != opened {
            return Err(with_prior_closed(
                WINDOW_CHANGED_DURING_READ.to_string().into(),
                &preflight,
                &evidence,
                &closing,
            ));
        }
        closed_on_opening_marks = true;
    }
    // The only place a `BracketedCount` is made (#1241). A replay never earns
    // one: it is itself the second read. A reader that does not seal closes
    // only a divided read, so closing the marks is what says the read was divided.
    // A read that took its census from the store earns none: its census was not
    // counted by this read, so the agreement the proof rests on is not two
    // observations of this read (#2399).
    let bracketed = (!replaying
        && reused.is_none()
        && matches!(scope, WindowScope::Book)
        && !reader.seals_its_reads()
        && closed_on_opening_marks
        && census.as_ref().is_some_and(WindowCensus::names_every_guid))
    .then_some(BracketedCount(()));
    // Unreachable while every plan holds at least one part; kept total
    // rather than panicking on a future change to that.
    let evidence =
        evidence.unwrap_or_else(|| super::agent_import::local_evidence("voucher_window_empty"));
    Ok(WindowReadOutcome {
        rows,
        evidence,
        preflight_evidence: preflight,
        closing_evidence: closing,
        reads,
        witness: opening.map(|marks| WindowWitness { marks, census }),
        bracketed,
        refused_a_part,
        // Filled in by `read_voucher_window_with`, which owns the timer.
        timings: WindowReadTimings::new(from.clone(), to.clone()),
    })
}

impl Server {
    /// One paired, identity-bracketed read of the company's two marks, for a
    /// later page of a held `vouchers` window (#485): the same read, and the same
    /// [`CompanyMarks`], the window read opened and closed on.
    pub(super) async fn read_company_marks_once(
        &self,
        identity: &VerifiedCompanyIdentity,
        company: &str,
    ) -> Result<(CompanyMarks, Evidence), ToolFailure> {
        let mut evidence = None;
        let mut boundary = None;
        let marks = read_marks(
            &AgentReader(self),
            identity,
            company,
            &mut evidence,
            &mut boundary,
        )
        .await?;
        Ok((marks, evidence.expect("a marks read leaves its evidence")))
    }
}

/// What a count-only read of a window established.
pub(super) enum WindowCount {
    /// The book holds no voucher, or fits one request, so its window is not
    /// counted: a caller that needs the rows reads the window whole. `marks` are
    /// the company marks this read took, or the ones it was given; `evidence` is
    /// the read that took them, if it took any.
    NotCounted {
        marks: Option<CompanyMarks>,
        evidence: Option<Evidence>,
    },
    /// Every voucher the window holds, counted per day, bracketed by the voucher
    /// mark read before and after. No data part was sent. `voucher_mark` is the
    /// one read after, when it was read. A book is counted only when its mark is
    /// above 0, so this mark never makes an empty window `company_has_no_vouchers`:
    /// only [`Self::NotCounted`] can.
    Counted {
        census: WindowCensus,
        evidence: Evidence,
        voucher_mark: Option<u64>,
    },
}

/// Count `window` with a census of its own and send no data part (#1240). A
/// caller that needs only to know whether, and on which days, the window holds
/// vouchers has what it needs from the census: its rows carry each voucher's
/// day. Nothing is admitted against the count. Every count is bracketed: the
/// company marks are read again after the last census request, and a voucher
/// mark that moved refuses it ([`WINDOW_CHANGED_DURING_READ`]). A count taken in
/// one request is bracketed too: its census is spanned to the mark read before
/// it (#2145), so a voucher saved after that read lies outside the span, and
/// only the mark read again can show it. The master mark is not compared: a
/// census counts vouchers, so a master saved during the count does not change
/// it.
pub(super) async fn count_window_only<R: WindowReader>(
    reader: &R,
    identity: &VerifiedCompanyIdentity,
    company: &str,
    (from, to): (&TallyDate, &TallyDate),
    known_marks: Option<CompanyMarks>,
    limits: WindowReadLimits,
) -> Result<WindowCount, ToolFailure> {
    reader.begin_window();
    if reader.seals_its_reads() {
        // A sealed record admits its data against a census; this reads none.
        return Err(AUDIT_WINDOW_NEEDS_ITS_OWN_MARKS.to_string().into());
    }
    let days = (day_of(from)?, day_of(to)?);
    if days.0 > days.1 {
        return Err(ReadCode::InvalidDateRange.into());
    }
    let mut preflight = None;
    let mut opening = None;
    let mut boundary = None;
    let estimate = estimate_window_volume(
        reader,
        identity,
        WindowScope::Book,
        company,
        (from, to),
        days,
        known_marks,
        limits,
        // A count-only read, and so the empty-window corroboration, is given no
        // store: a census that corroborated itself would undercount twice (#2399).
        None,
        &mut preflight,
        &mut opening,
        &mut boundary,
    )
    .await
    .map_err(|failure| with_prior(failure, &preflight, &None))?;
    let census = match estimate {
        Preflight::Whole { census: None, .. } => {
            return Ok(WindowCount::NotCounted {
                marks: opening,
                evidence: preflight,
            })
        }
        Preflight::Whole {
            census: Some(census),
            ..
        }
        | Preflight::Counted { census, .. } => census,
    };
    let mut closing = None;
    let mut closing_marks = None;
    if let Some(opened) = opening {
        let closed = read_marks(reader, identity, company, &mut closing, &mut boundary)
            .await
            .map_err(|failure| with_prior_closed(failure, &preflight, &None, &closing))?;
        closing_marks = Some(closed);
        if closed.vouchers() != opened.vouchers() {
            return Err(with_prior_closed(
                WINDOW_CHANGED_DURING_READ.to_string().into(),
                &preflight,
                &None,
                &closing,
            ));
        }
    }
    let voucher_mark = closing_marks.map(CompanyMarks::vouchers);
    let evidence = chronological(&preflight, &None, &closing)
        .unwrap_or_else(|| super::agent_import::local_evidence("voucher_window_count_empty"));
    Ok(WindowCount::Counted {
        census,
        evidence,
        voucher_mark,
    })
}

impl Server {
    /// [`count_window_only`] through the agent's own paired read.
    pub(super) async fn count_voucher_window(
        &self,
        identity: &VerifiedCompanyIdentity,
        company: &str,
        window: (&TallyDate, &TallyDate),
        known_marks: Option<CompanyMarks>,
        limits: WindowReadLimits,
    ) -> Result<WindowCount, ToolFailure> {
        count_window_only(
            &AgentReader(self),
            identity,
            company,
            window,
            known_marks,
            limits,
        )
        .await
    }
}

async fn read_marks<R: WindowReader>(
    reader: &R,
    identity: &VerifiedCompanyIdentity,
    company: &str,
    evidence: &mut Option<Evidence>,
    boundary: &mut Option<DateBoundaryProfile>,
) -> Result<CompanyMarks, ToolFailure> {
    let (xml, read, observed) = reader
        .read(
            identity,
            company_high_water_read(company),
            WindowReadKind::Marks,
        )
        .await?;
    fold_evidence(evidence, read);
    observe_boundary(boundary, observed);
    Ok(company_marks(&xml, identity.company_guid())?)
}

/// Establish what `window` holds, cheapest first: the company's voucher
/// high-water mark bounds every window of the book at once; the window itself
/// is counted when that bound is not enough, or when the caller asks for a
/// small book to be counted too (`SmallBooks::Count`).
#[allow(clippy::too_many_arguments)]
async fn estimate_window_volume<R: WindowReader>(
    reader: &R,
    identity: &VerifiedCompanyIdentity,
    scope: WindowScope<'_>,
    company: &str,
    window: (&TallyDate, &TallyDate),
    days: (NaiveDate, NaiveDate),
    known_marks: Option<CompanyMarks>,
    limits: WindowReadLimits,
    reuse: Option<(CensusReuse<'_>, &mut Option<String>)>,
    preflight: &mut Option<Evidence>,
    observed_marks: &mut Option<CompanyMarks>,
    boundary: &mut Option<DateBoundaryProfile>,
) -> Result<Preflight, ToolFailure> {
    // Marks the caller gave are no `FreshMarks`, so a read given marks never
    // finds a held census (#2399).
    let (marks, fresh) = match known_marks {
        Some(marks) => (marks, None),
        None => {
            let fresh = FreshMarks::read(reader, identity, company, preflight, boundary).await?;
            (fresh.0, Some(fresh))
        }
    };
    *observed_marks = Some(marks);
    let high_water = marks.vouchers();
    // Every voucher carries a distinct AlterID no greater than the high-water
    // mark (§10), so the book — and therefore any window of it — holds at
    // most `high_water` vouchers. A mark of zero is a company that has never
    // held a voucher: there is nothing to count, whatever the limits say. A
    // read that reports completeness or absence counts any other mark however
    // small the book, so a small or new company can have a window checked
    // complete and a presence question answered absent (#1029).
    if skips_census(high_water, limits) {
        return Ok(Preflight::Whole {
            census: None,
            marks: None,
        });
    }
    let held = match (reuse, &fresh) {
        (Some((reuse, reused)), Some(fresh)) => reuse
            .store
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .find(fresh, reuse.key)
            .inspect(|(_, read_at)| *reused = Some(read_at.clone()))
            .map(|(census, _)| census),
        _ => None,
    };
    let census = match held {
        Some(census) => census,
        None => {
            let rows = census_window(
                reader, identity, scope, company, window, days, high_water, limits, preflight,
                boundary,
            )
            .await?;
            WindowCensus::from_census_rows(rows)
                .ok_or_else(|| ToolFailure::from(VOLUME_UNESTIMATED.to_string()))?
        }
    };
    // A sealed record admits its data against the census it seals beside it,
    // even when the whole window would fit one request.
    if reader.seals_its_reads() {
        return Ok(Preflight::Counted {
            census,
            marks: Some(marks),
        });
    }
    Ok(whole_or_counted(census, Some(marks), limits))
}

/// Whether a window read of a book whose voucher mark is `high_water` sends no
/// census: the mark bounds the book and it fits one request, or the book has never
/// held a voucher. [`census_read_count`] states the same rule beforehand.
fn skips_census(high_water: u64, limits: WindowReadLimits) -> bool {
    let fits_one_request =
        high_water.saturating_mul(limits.default_bytes_per_voucher) <= limits.budget_bytes;
    high_water == 0 || (fits_one_request && limits.small_books == SmallBooks::Skip)
}

/// How many census requests a window read of a book whose voucher mark is
/// `high_water` sends under `limits`, or [`BOOK_TOO_LARGE`] when it is refused
/// before the first. The same two rules the read applies ([`skips_census`] and
/// [`census_spans`]), so what is stated before a read cannot differ from what the
/// read does. It depends on the mark and the limits, never on the window.
pub(super) fn census_read_count(
    high_water: u64,
    limits: WindowReadLimits,
) -> Result<u64, &'static str> {
    if skips_census(high_water, limits) {
        return Ok(0);
    }
    CensusPlan::new(high_water, limits).map(|plan| plan.requests())
}

/// Count the window's vouchers per day, every census request bounded
/// before it is sent ([`CensusPlan`]).
#[allow(clippy::too_many_arguments)]
async fn census_window<R: WindowReader>(
    reader: &R,
    identity: &VerifiedCompanyIdentity,
    scope: WindowScope<'_>,
    company: &str,
    (from, to): (&TallyDate, &TallyDate),
    days: (NaiveDate, NaiveDate),
    high_water: u64,
    limits: WindowReadLimits,
    preflight: &mut Option<Evidence>,
    boundary: &mut Option<DateBoundaryProfile>,
) -> Result<Vec<CensusRow>, ToolFailure> {
    let unestimated = || ToolFailure::from(VOLUME_UNESTIMATED.to_string());
    let plan =
        CensusPlan::new(high_water, limits).map_err(|code| ToolFailure::from(code.to_string()))?;
    // A census that has already counted more vouchers than the fewest reads
    // the limits allow can carry is a certain refusal
    // ([`WindowReadLimits::reads_at_least`]): it is refused there, before the
    // census spans left. After the last span the plan itself decides.
    let mut spans = plan.spans().peekable();
    let mut rows = Vec::new();
    while let Some(span) = spans.next() {
        let request = match scope {
            WindowScope::Ledger(ledger) => ledger_census_read(company, ledger, from, to, span)?,
            WindowScope::Book => voucher_census_read(company, from, to, span)?,
        };
        let (xml, evidence) = match reader.read(identity, request, WindowReadKind::Census).await {
            Ok((xml, evidence, observed)) => {
                observe_boundary(boundary, observed);
                (xml, evidence)
            }
            Err(failure) if census_failure(&failure.code) == CensusFailure::Refuse => {
                // A census bounded by construction that Tally still could not
                // serve is not divided further or retried: the gateway may
                // still be building it. Keep what the attempt observed, and
                // which of the two it was.
                let mut refused = unestimated();
                refused.cause = census_refusal_cause(&failure.code);
                refused.evidence = failure.evidence;
                return Err(refused);
            }
            Err(failure) => return Err(failure),
        };
        fold_evidence(preflight, evidence);
        rows.extend(
            parse_voucher_census(&xml, days, Some(span)).map_err(|code| {
                let mut refused = unestimated();
                refused.cause = census_refusal_cause(&code);
                refused
            })?,
        );
        let needed = limits.reads_at_least(rows.len() as u64);
        if let Some(needed) = needed.filter(|needed| *needed > limits.max_reads as u64) {
            if spans.peek().is_some() {
                // The caller adds the census's evidence, as for any refusal here.
                return Err(PlanRefusal::TooManyReads {
                    reads: usize::try_from(needed).unwrap_or(usize::MAX),
                    allowed: limits.max_reads,
                }
                .into_failure()
                .with_certainly_refused(certainly_refused(&counted_per_day(&rows), limits)));
            }
        }
    }
    Ok(rows)
}

/// Why a census refused its window as unestimated, as a data-free cause beside
/// [`VOLUME_UNESTIMATED`].
fn census_refusal_cause(code: &str) -> Option<&'static str> {
    match code {
        "window_not_honoured" => Some("census_window_not_honoured"),
        "agent_read_protocol_invalid" => Some("census_protocol_invalid"),
        "response_size_limit_exceeded" => Some("census_response_too_large"),
        _ if is_window_too_large_code(code) => Some("census_deadline_exceeded"),
        _ => None,
    }
}

/// Record the boundary profile one read observed. Education seen on any read
/// holds for the rest of the window: a mode that changes during a read is held
/// to the stricter rule, never relaxed by a later licensed observation.
fn observe_boundary(target: &mut Option<DateBoundaryProfile>, observed: DateBoundaryProfile) {
    if target.is_none() || observed == DateBoundaryProfile::EducationRestricted {
        *target = Some(observed);
    }
}

/// Refuse the plan before `part` is sent when any part still to be read has a
/// boundary the observed profile cannot serve ([`EDUCATION_BOUNDARY_UNSUPPORTED`]).
/// Checked over the whole remaining plan, so a divided read is refused before
/// its first part rather than after the parts that happen to precede the
/// unservable one.
fn admit_plan_boundaries(
    boundary: Option<DateBoundaryProfile>,
    part: &WindowPart,
    pending: &[WindowPart],
) -> Result<(), ToolFailure> {
    let Some(profile) = boundary else {
        return Ok(());
    };
    let honoured = |date: &TallyDate| profile.accepts_boundary(date);
    if std::iter::once(part)
        .chain(pending)
        .all(|part| honoured(&part.from) && honoured(&part.to))
    {
        Ok(())
    } else {
        Err(EDUCATION_BOUNDARY_UNSUPPORTED.to_string().into())
    }
}

/// Whether a set of parts is a divided read: more than one request, or a part
/// limited to an AlterID span.
fn is_divided(parts: &[WindowPart]) -> bool {
    parts.len() > 1 || parts.iter().any(|part| part.span.is_some())
}

/// The census requests for a book whose voucher mark is `high_water`, each with
/// a cardinality bound fixed before it is sent (§11c.3).
///
/// A date census alone is bounded only by the whole book: a date range can
/// hold every voucher the book has. So every census is an AlterID span across
/// `(0, mark]`, narrowed to the window's dates and bounded by construction
/// because AlterIDs are distinct: one span `(0, mark]` for a book whose mark
/// fits one census, spans of `capacity` for a larger one, and none for a book
/// that has never held a voucher. A single census is spanned too, so a voucher
/// saved after the mark was read cannot raise its count past the mark (#2145;
/// byte-equal to the unspanned census in every window live whose unspanned
/// census held no row above the mark). A voucher saved between the marks read
/// and a whole read's census therefore lies outside the span: a part that
/// returns it is refused as [`PART_CENSUS_MISMATCH`], as on a divided read, and
/// the read fails safe. The spans are produced one at a time, and a mark
/// needing more of them than [`MAX_CENSUS_READS`] is refused before any is.
///
/// The spans are cut at multiples of `capacity` from 0 and produced from the
/// mark down (#2372): the span holding the mark first, `(0, capacity]` last. A
/// recent window's vouchers carry the book's highest AlterIDs, so a recent
/// window that no allowed read count can carry is refused within its first
/// spans ([`census_window`]) rather than after the whole walk. The census is
/// the same set of rows in either order ([`WindowCensus::from_census_rows`]
/// sorts each day), so a window that is read plans exactly as it would
/// counted upward. A window of old, unaltered vouchers is still counted late.
///
/// The cost is a census count proportional to the book, not the window: a
/// mark of 250,000 is 31 census requests however short the window. That is a
/// cost in elapsed time, not in gateway safety: every request stays bounded,
/// so a caller that abandons the read leaves at most one bounded request in
/// Tally. A request that returns only a count per range would avoid the walk,
/// but no such shape is qualified live.
pub(super) fn census_spans(high_water: u64, capacity: u64) -> Result<CensusSpans, &'static str> {
    let capacity = capacity.max(1);
    let requests = high_water.div_ceil(capacity);
    if requests > MAX_CENSUS_READS as u64 {
        return Err(BOOK_TOO_LARGE);
    }
    // A book that has never held a voucher has nothing to count: a top of 0
    // yields no span.
    Ok(CensusSpans {
        through: high_water,
        capacity,
    })
}

/// The census requests of one window read, fixed before the first is sent: the
/// spans of [`census_spans`]. [`Self::requests`] is the one count of them: what
/// the read states beforehand ([`census_read_count`]) and what decides
/// afterwards whether the marks are read again ([`count_window_only`]).
#[derive(Clone, Debug)]
pub(super) struct CensusPlan {
    spans: CensusSpans,
    requests: u64,
}

impl CensusPlan {
    /// The plan for a book whose voucher mark is `high_water`, or
    /// [`BOOK_TOO_LARGE`] before any request.
    pub(super) fn new(high_water: u64, limits: WindowReadLimits) -> Result<Self, &'static str> {
        let spans = census_spans(high_water, limits.census_capacity())?;
        Ok(Self {
            requests: spans.clone().count() as u64,
            spans,
        })
    }

    /// The number of census requests the plan sends.
    pub(super) fn requests(&self) -> u64 {
        self.requests
    }

    /// The span of each request, in the order sent: from the mark down.
    pub(super) fn spans(&self) -> impl Iterator<Item = AlterIdSpan> {
        self.spans.clone()
    }
}

/// See [`census_spans`].
#[derive(Clone, Debug)]
pub(super) struct CensusSpans {
    /// The top of the next span; 0 once `(0, capacity]` has been produced.
    through: u64,
    capacity: u64,
}

impl Iterator for CensusSpans {
    type Item = AlterIdSpan;

    fn next(&mut self) -> Option<Self::Item> {
        if self.through == 0 {
            return None;
        }
        let after = (self.through - 1) / self.capacity * self.capacity;
        let span = AlterIdSpan {
            after,
            through: self.through,
        };
        self.through = after;
        Some(span)
    }
}

/// Admit one part's rows against the part and, when the window was counted,
/// against the census. See [`PART_NOT_ADMITTED`].
fn admit_part<T: WindowRow>(
    part: &WindowPart,
    (first, last): (&TallyDate, &TallyDate),
    rows: &[T],
    census: Option<&WindowCensus>,
) -> Result<(), ToolFailure> {
    let whole_window =
        part.span.is_none() && census.is_none() && part.from == *first && part.to == *last;
    // An undivided read is admitted by its caller against the window, exactly
    // as before the bound; nothing here narrows it further.
    if whole_window {
        return Ok(());
    }
    let refused = |cause: &'static str| {
        let mut failure = ToolFailure::from(PART_NOT_ADMITTED.to_string());
        failure.cause = Some(cause);
        failure
    };
    let (from, to) = (day_of(&part.from)?, day_of(&part.to)?);
    let mut observed = BTreeMap::new();
    for row in rows {
        let day = row
            .window_date()
            .and_then(|value| NaiveDate::parse_from_str(value.trim(), "%Y%m%d").ok())
            .ok_or_else(|| refused(PART_ROW_UNREADABLE))?;
        if day < from || day > to {
            return Err(refused(PART_ROW_OUTSIDE_DATES));
        }
        let alter_id = row.window_alter_id();
        if let Some(span) = part.span {
            if !alter_id.is_some_and(|id| span.holds(id)) {
                return Err(refused(PART_ROW_OUTSIDE_ALTER_ID_SPAN));
            }
        }
        if census.is_some() {
            let alter_id = alter_id.ok_or_else(|| refused(PART_ROW_UNREADABLE))?;
            let guid = row
                .window_guid()
                .map(|guid| guid.trim().to_ascii_lowercase());
            if observed.insert(alter_id, guid).is_some() {
                return Err(refused(PART_ROW_DUPLICATED));
            }
        }
    }
    let Some(census) = census else {
        return Ok(());
    };
    let expected = census.population(from, to, part.span);
    let matches = expected.len() == observed.len()
        && expected.iter().all(|(id, counted)| {
            observed.get(id).is_some_and(|guid| match counted {
                Some(counted) => guid.as_deref() == Some(*counted),
                None => true,
            })
        });
    if matches {
        Ok(())
    } else {
        // The counts say which way it failed: fewer rows than counted is what
        // an unhonoured filter or a deletion looks like, more is a creation,
        // and equal counts mean the part returned different vouchers.
        let mut failure = refused(PART_CENSUS_MISMATCH);
        failure.counts = Some(Box::new(RowCounts {
            returned: observed.len() as u64,
            counted: expected.len() as u64,
        }));
        Err(failure)
    }
}

/// GUIDs and master IDs must be unique across every part of a window.
fn admit_union<T: WindowRow>(rows: &[T]) -> Result<(), String> {
    let mut identities = VoucherSourceIdentities::default();
    for row in rows {
        identities.admit(row.window_guid(), row.window_master_id()?)?;
    }
    Ok(())
}

/// Plan a counted window: whole when its count fits one read, divided
/// otherwise. Either way the census is kept, so every part, the single whole
/// one included, is admitted against it (#985).
fn whole_or_counted(
    census: WindowCensus,
    marks: Option<CompanyMarks>,
    limits: WindowReadLimits,
) -> Preflight {
    if census
        .total()
        .saturating_mul(limits.default_bytes_per_voucher)
        <= limits.budget_bytes
    {
        Preflight::Whole {
            census: Some(census),
            marks,
        }
    } else {
        Preflight::Counted { census, marks }
    }
}

/// Bytes per voucher of one response. The reader's evidence counts `copies`
/// bodies ([`WindowReader::evidence_copies`]: 2 for the paired agent read, 1
/// for a single audit read), so one response is that share of it.
fn measured_bytes_per_voucher(evidence: &Evidence, copies: u64, rows: usize) -> Option<u64> {
    let rows = u64::try_from(rows).ok().filter(|rows| *rows > 0)?;
    let body = u64::try_from(evidence.bytes).ok()? / copies.max(1);
    Some(body.div_ceil(rows))
}

fn window_is_too_large(failure: &ToolFailure) -> bool {
    is_window_too_large_code(&failure.code)
}

/// Inclusive span of a window in days, or `None` when it ends before it
/// starts. A one-day window spans 1.
pub(super) fn window_span_days(from: &TallyDate, to: &TallyDate) -> Option<i64> {
    DateSpan::new(from, to).map(|span| i64::from(span.days()) + 1)
}

/// Whether a window is already known to be unservable at this size, so it can be
/// split without spending a deadline to confirm it.
///
/// Only ever an optimisation. Answering `false` wrongly costs one extra read;
/// answering `true` wrongly costs one extra split, and a split never narrows the
/// window — both halves stay in the queue. Neither answer can change the set of
/// vouchers observed, which is why an unparseable span (`None`) simply falls
/// through to reading rather than being treated as a failure.
pub(super) fn must_split_before_reading(span: Option<i64>, smallest_failed: Option<i64>) -> bool {
    match (span, smallest_failed) {
        (Some(span), Some(failed)) => span >= failed && span > 1,
        _ => false,
    }
}

/// Split an inclusive window into two inclusive halves that exactly
/// partition it, or `None` when it is already a single day.
///
/// Exactness is the whole point. The verification read filters on
/// `$Date >= from AND $Date <= to`, so `[from, mid]` and `[mid + 1, to]` cover
/// every date the undivided window covered, once each. A gap would silently drop
/// vouchers from an attribution check and an overlap would double-count them —
/// either turns a read that got smaller into a verification that got weaker.
pub(super) fn split_verification_window(
    from: &TallyDate,
    to: &TallyDate,
) -> Option<((TallyDate, TallyDate), (TallyDate, TallyDate))> {
    let days = DateSpan::new(from, to)?.days();
    if days == 0 {
        return None;
    }
    // `mid` equals `from` on a two-day window, which is correct and still
    // shrinks both halves. It cannot reach `to`, because `floor(n / 2) < n` for
    // every `n >= 1` — so the right half is always a proper subset and the loop
    // in `read_voucher_window` terminates. Both steps stay inside `[from, to]`,
    // so neither can overflow; were one ever to, the window is reported
    // unsplittable, which refuses the part rather than reading less of it.
    let mid = from.add_days(days / 2).ok()?;
    let right = mid.next_day().ok()?;
    debug_assert!(mid < *to, "midpoint must shrink both halves");
    Some(((from.clone(), mid), (right, to.clone())))
}

/// The company's marks, with a company that has never held a voucher read as a
/// voucher mark of zero (Tally omits `ALTVCHID` for it; see
/// `pre_import_mark_refusal`) and recorded as not reported. A response the marks cannot be read from is
/// refused with the parser's own code — never read as an empty book, and never
/// folded into a planning or bracket outcome that would hide which it was.
pub(super) fn company_marks(xml: &str, company_guid: &str) -> Result<CompanyMarks, String> {
    parse_company_marks_as_answered(xml, company_guid)
        .map(|(vouchers, masters)| CompanyMarks::new(vouchers, masters))
}

/// Parse a census response into a [`CensusRow`] per voucher.
///
/// Counts `VOUCHER` start elements inside `BODY/DATA/COLLECTION` only, and
/// takes only the two direct child fields it needs: §12.7 records an empty
/// response whose `CMPINFO` carries a bare `<VOUCHER>0</VOUCHER>`, which a
/// document-wide count reads as a row. Every row must fall inside the window
/// and the span it was asked for, if any, and carry its GUID, or the census is
/// not describing what was asked and is refused.
pub(super) fn parse_voucher_census(
    xml: &str,
    (first, last): (NaiveDate, NaiveDate),
    span: Option<AlterIdSpan>,
) -> Result<Vec<CensusRow>, String> {
    use quick_xml::events::Event;
    validate_agent_envelope(xml)?;
    let invalid = || ReadCode::ReadProtocolInvalid.as_str().to_string();
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut scope = NativeCollectionScope::default();
    let mut current: Option<BTreeMap<String, String>> = None;
    let mut tag = String::new();
    let mut rows = Vec::new();
    let wanted = |name: &str| matches!(name, "DATE" | "ALTERID" | "GUID");
    loop {
        match reader.read_event() {
            Ok(event @ (Event::Start(_) | Event::Empty(_))) => {
                let empty = matches!(event, Event::Empty(_));
                let (Event::Start(event) | Event::Empty(event)) = event else {
                    unreachable!("matched as Start or Empty above")
                };
                let name = event.name().as_ref().to_ascii_uppercase();
                if name == "VOUCHER" && scope.collection() {
                    if empty {
                        return Err(invalid());
                    }
                    current = Some(BTreeMap::new());
                }
                // `row` is true directly inside a VOUCHER, before this child is
                // pushed, so only the voucher's own DATE, ALTERID and GUID are
                // claimed.
                if scope.row("VOUCHER") && wanted(&name) {
                    claim_agent_scalar(current.as_mut().ok_or_else(invalid)?, &name)?;
                }
                scope.start(name.clone());
                if empty {
                    scope.end(&name)?;
                    tag.clear();
                } else {
                    tag = name;
                }
            }
            Ok(Event::Text(text)) => {
                if let Some(row) = current
                    .as_mut()
                    .filter(|_| scope.field("VOUCHER") && wanted(&tag))
                {
                    append_agent_text(row, &tag, decoded_agent_text(text)?);
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if let Some(row) = current
                    .as_mut()
                    .filter(|_| scope.field("VOUCHER") && wanted(&tag))
                {
                    append_agent_text(row, &tag, decoded_agent_reference(reference)?);
                }
            }
            Ok(Event::End(event)) => {
                let end = event.name().as_ref().to_ascii_uppercase();
                scope.end(&end)?;
                if end == "VOUCHER" && scope.collection() {
                    let row = current.take().ok_or_else(invalid)?;
                    let day = row
                        .get("DATE")
                        .and_then(|value| NaiveDate::parse_from_str(value.trim(), "%Y%m%d").ok())
                        .ok_or_else(invalid)?;
                    let alter_id = row
                        .get("ALTERID")
                        .and_then(|value| value.trim().parse::<u64>().ok())
                        // AlterID 0 is below every span's exclusive lower bound,
                        // so a day divided by AlterID could never read it. No
                        // such voucher has been observed; refuse rather than
                        // plan around one.
                        .filter(|alter_id| *alter_id > 0)
                        .ok_or_else(invalid)?;
                    let guid = row
                        .get("GUID")
                        .map(|guid| guid.trim().to_string())
                        .filter(|guid| !guid.is_empty())
                        .ok_or_else(invalid)?;
                    if day < first || day > last || span.is_some_and(|span| !span.holds(alter_id)) {
                        return Err(ReadCode::WindowNotHonoured.as_str().to_string());
                    }
                    rows.push(CensusRow {
                        day,
                        alter_id,
                        guid,
                    });
                }
                tag.clear();
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(invalid()),
            _ => {}
        }
    }
    scope.finish()?;
    Ok(rows)
}

#[cfg(test)]
#[path = "agent_voucher_window_tests.rs"]
mod tests;
