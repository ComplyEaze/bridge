//! The AlterID census: how many rows a book's collection holds, counted from
//! their GUIDs by AlterID span instead of read whole. First the ledger census
//! (#679), described below.
//!
//! A book's ledger count decides how its compliance master is read (whole, in
//! parent parts, or refused). Until now the count came from reading the whole
//! catalogue (name, GUID, parent of every ledger) in one response, which is
//! bounded only by the book's master-alteration mark (`ALTMSTID`), an upper
//! bound that every master of every type and every alteration raises. A book
//! whose mark is large but whose ledgers are few was refused unread.
//!
//! The census asks for the ledgers in slices `(after, through]` of AlterID,
//! fetching each row's GUID only. AlterIDs are taken to be distinct (PARTIAL:
//! no two ledgers shared one on any book read, which is not a proof; two that
//! did would both fall in one slice and could push it over its span, which is
//! refused, never undercounted), so a slice holds at most `through - after`
//! ledgers, and the rows of the slices, taken together,
//! are the book's ledgers if the slices cover `(0, mark]` and the book did not
//! change while they were read (the caller brackets the census with the
//! opening and closing company extent; nothing here proves that).
//!
//! The plan and the census are generic over the collection counted
//! ([`CensusCollection`]): [`Ledgers`], which the compliance read sends, and
//! the master kinds of [`MasterCensus`], which the `masters` and stock summary
//! reads send past the mark one read admits (#1233, #2753). The ledger names
//! (`LedgerCensus` and the rest) are that collection's instances, and the
//! ledger census's codes, texts and request bytes are as they were.
//!
//! The rules are types rather than reminders (AGENTS.md P2):
//! - a [`CensusSlice`] can only come from a [`CensusPlan`], so a slice with
//!   `after >= through`, or one past the width the caller bounded, is not
//!   constructible, and a slice of one collection's plan is not accepted by
//!   another collection's request;
//! - a [`Census`] hands out its slices in order, one at a time, and
//!   [`Census::finish`] is the only way to obtain a [`CensusCount`]: it
//!   refuses a census that stopped early, that saw a GUID twice, or that saw
//!   no row at all.
//!
//! What is measured (docs/tally/TALLY_PROTOCOL_REFERENCE_MEASUREMENTS_AND_OPEN_QUESTIONS.md,
//! section 11e, PARTIAL): the `$AlterID > a AND $AlterID <= b` formula, on three
//! books (marks 5,547, 102,161 and 316,028; slices of 800, 1,000, 4,000 and
//! 8,000 AlterIDs), returned rows only within the slice, and the union of the
//! slices' GUIDs equalled the whole catalogue's, with no GUID twice. Nothing
//! else about the slice is measured; every bound here is a [`CensusLimits`]
//! argument chosen by the caller.

use std::collections::HashSet;
use std::fmt;
use std::marker::PhantomData;

use crate::native_masters::NativeMasterKind;
use crate::xml_read_profiles::ValidatedCompanyName;

/// The name of the `SYSTEM` formula a census slice request adds.
pub const CENSUS_FORMULA_NAME: &str = "BridgeSpan";

/// What a census counts: the rows its slices ask for. Each collection names its rows in its
/// refusals and has its own codes, so a refusal says which census refused. A slice of one
/// collection's plan cannot be passed to another collection's request.
pub trait CensusCollection {
    /// The row's name in a refusal's text, singular.
    const NOUN: &'static str;
    /// The refusal codes.
    const CODES: CensusCodes;
}

/// A census of one kind of master the `masters` read lists. Its rows are asked for by the very
/// `TYPE` that kind's list request names, so the count and the list are of the same masters.
pub trait MasterCensus: CensusCollection {
    /// The kind counted.
    const KIND: NativeMasterKind;
    /// The request's own collection name.
    const COLLECTION: &'static str;
    /// The code of a slice's answer that did not read as this census's rows.
    const SLICE_INVALID: &'static str;
}

/// One code per [`CensusError`] variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CensusCodes {
    pub plan_invalid: &'static str,
    pub too_many_slices: &'static str,
    pub slice_over_bound: &'static str,
    pub duplicate_identity: &'static str,
    pub census_empty: &'static str,
    pub incomplete: &'static str,
}

/// The ledgers of `List of Ledgers` (#679).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ledgers {}

impl CensusCollection for Ledgers {
    const NOUN: &'static str = "ledger";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "ledger_span_plan_invalid",
        too_many_slices: "ledger_span_too_many_slices",
        slice_over_bound: "ledger_span_slice_over_bound",
        duplicate_identity: "ledger_span_duplicate_identity",
        census_empty: "ledger_span_census_empty",
        incomplete: "ledger_span_incomplete",
    };
}

/// A company's stock items (#1233), counted by the stock summary read past the mark one read
/// admits. Its request's answers were captured by a lab script (`STOCK_CAPTURE_PROVENANCE.md`); a
/// read past that mark has run through Bridge once, on one real book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockItems {}

impl CensusCollection for StockItems {
    const NOUN: &'static str = "stock item";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "stock_item_span_plan_invalid",
        too_many_slices: "stock_item_span_too_many_slices",
        slice_over_bound: "stock_item_span_slice_over_bound",
        duplicate_identity: "stock_item_span_duplicate_identity",
        census_empty: "stock_item_span_census_empty",
        incomplete: "stock_item_span_incomplete",
    };
}

impl MasterCensus for StockItems {
    const KIND: NativeMasterKind = NativeMasterKind::StockItems;
    const COLLECTION: &'static str = "BridgeStockItemCensus";
    const SLICE_INVALID: &'static str = "stock_census_slice_invalid";
}

/// A company's stock groups (#1233), counted to size the Stock Summary report before it is read:
/// its top-level lines are at most the stock items and stock groups together. What was
/// captured and what was read live is said at [`render_master_census_slice_request`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockGroups {}

impl CensusCollection for StockGroups {
    const NOUN: &'static str = "stock group";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "stock_group_span_plan_invalid",
        too_many_slices: "stock_group_span_too_many_slices",
        slice_over_bound: "stock_group_span_slice_over_bound",
        duplicate_identity: "stock_group_span_duplicate_identity",
        census_empty: "stock_group_span_census_empty",
        incomplete: "stock_group_span_incomplete",
    };
}

impl MasterCensus for StockGroups {
    const KIND: NativeMasterKind = NativeMasterKind::StockGroups;
    const COLLECTION: &'static str = "BridgeStockGroupCensus";
    const SLICE_INVALID: &'static str = "stock_census_slice_invalid";
}

/// A company's godowns (#2753).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Godowns {}

impl CensusCollection for Godowns {
    const NOUN: &'static str = "godown";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "godown_span_plan_invalid",
        too_many_slices: "godown_span_too_many_slices",
        slice_over_bound: "godown_span_slice_over_bound",
        duplicate_identity: "godown_span_duplicate_identity",
        census_empty: "godown_span_census_empty",
        incomplete: "godown_span_incomplete",
    };
}

impl MasterCensus for Godowns {
    const KIND: NativeMasterKind = NativeMasterKind::Godowns;
    const COLLECTION: &'static str = "BridgeGodownCensus";
    const SLICE_INVALID: &'static str = "godown_census_slice_invalid";
}

/// A company's units of measure (#2753).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {}

impl CensusCollection for Units {
    const NOUN: &'static str = "unit";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "unit_span_plan_invalid",
        too_many_slices: "unit_span_too_many_slices",
        slice_over_bound: "unit_span_slice_over_bound",
        duplicate_identity: "unit_span_duplicate_identity",
        census_empty: "unit_span_census_empty",
        incomplete: "unit_span_incomplete",
    };
}

impl MasterCensus for Units {
    const KIND: NativeMasterKind = NativeMasterKind::Units;
    const COLLECTION: &'static str = "BridgeUnitCensus";
    const SLICE_INVALID: &'static str = "unit_census_slice_invalid";
}

/// A company's cost categories (#2753).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostCategories {}

impl CensusCollection for CostCategories {
    const NOUN: &'static str = "cost category";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "cost_category_span_plan_invalid",
        too_many_slices: "cost_category_span_too_many_slices",
        slice_over_bound: "cost_category_span_slice_over_bound",
        duplicate_identity: "cost_category_span_duplicate_identity",
        census_empty: "cost_category_span_census_empty",
        incomplete: "cost_category_span_incomplete",
    };
}

impl MasterCensus for CostCategories {
    const KIND: NativeMasterKind = NativeMasterKind::CostCategories;
    const COLLECTION: &'static str = "BridgeCostCategoryCensus";
    const SLICE_INVALID: &'static str = "cost_category_census_slice_invalid";
}

/// A company's cost centres (#2753); Tally keeps payroll's employees and employee groups among
/// them, and the list read returns those too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostCentres {}

impl CensusCollection for CostCentres {
    const NOUN: &'static str = "cost centre";
    const CODES: CensusCodes = CensusCodes {
        plan_invalid: "cost_centre_span_plan_invalid",
        too_many_slices: "cost_centre_span_too_many_slices",
        slice_over_bound: "cost_centre_span_slice_over_bound",
        duplicate_identity: "cost_centre_span_duplicate_identity",
        census_empty: "cost_centre_span_census_empty",
        incomplete: "cost_centre_span_incomplete",
    };
}

impl MasterCensus for CostCentres {
    const KIND: NativeMasterKind = NativeMasterKind::CostCentres;
    const COLLECTION: &'static str = "BridgeCostCentreCensus";
    const SLICE_INVALID: &'static str = "cost_centre_census_slice_invalid";
}

pub type LedgerCensusError = CensusError<Ledgers>;
pub type LedgerCensusSlice = CensusSlice<Ledgers>;
pub type LedgerCensusPlan = CensusPlan<Ledgers>;
pub type LedgerCensus = Census<Ledgers>;
pub type LedgerCount = CensusCount<Ledgers>;

/// The bounds a census plan must fit. The caller chooses them from what it has
/// measured; nothing in this module knows a response size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CensusLimits {
    /// The most AlterIDs one slice spans, hence the most rows it may return.
    pub slice_width: u64,
    /// The most slices one census may make.
    pub max_slices: usize,
}

/// Why a census could not be planned, or why its slices did not add up to a
/// count. No variant carries book data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CensusError<C> {
    /// The plan was asked for a mark of zero or a slice width of zero.
    PlanInvalid,
    /// The mark needs more slices than the limit allows.
    TooManySlices { slices: u64 },
    /// A slice returned more rows than its span can hold, so Tally did not
    /// apply the slice's filter.
    SliceOverBound { rows: u64 },
    /// A GUID came back twice, in one slice or in two.
    DuplicateIdentity,
    /// Every slice answered with no row. A collection with no rows is not
    /// distinguishable here from a company that is closed or absent (both
    /// answer an empty slice with the same body), so it is refused.
    CensusEmpty,
    /// `finish` was called before every slice was accepted.
    Incomplete,
    /// Never built: it carries the collection's type.
    #[doc(hidden)]
    Collection(std::convert::Infallible, PhantomData<C>),
}

impl<C: CensusCollection> CensusError<C> {
    /// A stable, data-free name for the failure, for a refusal's `cause`.
    pub fn safe_code(self) -> &'static str {
        let codes = C::CODES;
        match self {
            Self::PlanInvalid => codes.plan_invalid,
            Self::TooManySlices { .. } => codes.too_many_slices,
            Self::SliceOverBound { .. } => codes.slice_over_bound,
            Self::DuplicateIdentity => codes.duplicate_identity,
            Self::CensusEmpty => codes.census_empty,
            Self::Incomplete => codes.incomplete,
            Self::Collection(never, _) => match never {},
        }
    }
}

impl<C: CensusCollection> fmt::Display for CensusError<C> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let noun = C::NOUN;
        match self {
            Self::PlanInvalid => write!(formatter, "the {noun} census plan was invalid"),
            Self::TooManySlices { .. } => {
                write!(
                    formatter,
                    "the {noun} census needs more slices than allowed"
                )
            }
            Self::SliceOverBound { .. } => write!(
                formatter,
                "a {noun} census slice returned more rows than it spans"
            ),
            Self::DuplicateIdentity => write!(formatter, "the {noun} census saw one {noun} twice"),
            Self::CensusEmpty => write!(formatter, "the {noun} census found no {noun}"),
            Self::Incomplete => {
                write!(formatter, "the {noun} census stopped before its last slice")
            }
            Self::Collection(never, _) => match *never {},
        }
    }
}

impl<C: CensusCollection + fmt::Debug> std::error::Error for CensusError<C> {}

/// One slice `(after, through]` of AlterID. Only a [`CensusPlan`] builds one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CensusSlice<C> {
    after: u64,
    through: u64,
    collection: PhantomData<C>,
}

impl<C> CensusSlice<C> {
    /// The AlterID the slice starts after (exclusive).
    pub fn after(&self) -> u64 {
        self.after
    }

    /// The last AlterID the slice includes.
    pub fn through(&self) -> u64 {
        self.through
    }

    /// The most rows the slice can return: AlterIDs are distinct.
    pub fn width(&self) -> u64 {
        self.through - self.after
    }
}

/// The slices that cover `(0, mark]`, each at most the limit's width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CensusPlan<C> {
    slices: Vec<CensusSlice<C>>,
}

impl<C: Copy> CensusPlan<C> {
    pub fn new(mark: u64, limits: CensusLimits) -> Result<Self, CensusError<C>> {
        if mark == 0 || limits.slice_width == 0 || limits.max_slices == 0 {
            return Err(CensusError::PlanInvalid);
        }
        // Whole slices plus a remainder, without the `mark + width - 1` that
        // could overflow.
        let slices =
            mark / limits.slice_width + u64::from(!mark.is_multiple_of(limits.slice_width));
        if slices > limits.max_slices as u64 {
            return Err(CensusError::TooManySlices { slices });
        }
        let mut planned = Vec::with_capacity(slices as usize);
        let mut after = 0_u64;
        while after < mark {
            let through = after.saturating_add(limits.slice_width).min(mark);
            planned.push(CensusSlice {
                after,
                through,
                collection: PhantomData,
            });
            after = through;
        }
        Ok(Self { slices: planned })
    }

    pub fn slices(&self) -> &[CensusSlice<C>] {
        &self.slices
    }
}

/// A count that only a complete census, with no GUID seen twice and at least one row, produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CensusCount<C>(u64, PhantomData<C>);

impl<C> CensusCount<C> {
    pub fn get(self) -> u64 {
        self.0
    }
}

/// A complete census kept whole: how many rows each slice returned, and every row's GUID in lower
/// case. A read by span is planned from the first and held to the second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CensusedMasters<C> {
    slices: Vec<(CensusSlice<C>, u64)>,
    guids: HashSet<String>,
}

impl<C> CensusedMasters<C> {
    pub fn count(&self) -> CensusCount<C> {
        CensusCount(self.guids.len() as u64, PhantomData)
    }

    pub(crate) fn into_parts(self) -> (Vec<(CensusSlice<C>, u64)>, HashSet<String>) {
        (self.slices, self.guids)
    }
}

/// A census in progress: its slices are taken in order and each slice's GUIDs
/// are accepted before the next is offered.
#[derive(Debug)]
pub struct Census<C> {
    plan: CensusPlan<C>,
    /// The rows of each slice accepted so far, in the plan's order.
    accepted: Vec<u64>,
    seen: HashSet<String>,
}

impl<C: Copy> Census<C> {
    pub fn new(plan: CensusPlan<C>) -> Self {
        Self {
            plan,
            accepted: Vec::new(),
            seen: HashSet::new(),
        }
    }

    /// The slice to ask for next, or `None` once every slice was accepted.
    pub fn next_slice(&self) -> Option<CensusSlice<C>> {
        self.plan.slices.get(self.accepted.len()).copied()
    }

    /// Takes the GUIDs one slice returned. A slice holding more rows than its
    /// span, or a GUID already seen, refuses the census; nothing is kept from a
    /// refused slice.
    pub fn accept(&mut self, guids: Vec<String>) -> Result<(), CensusError<C>> {
        let slice = self.next_slice().ok_or(CensusError::Incomplete)?;
        let rows = guids.len() as u64;
        if rows > slice.width() {
            return Err(CensusError::SliceOverBound { rows });
        }
        let mut fresh = HashSet::with_capacity(guids.len());
        for guid in guids {
            let guid = guid.to_ascii_lowercase();
            if self.seen.contains(&guid) || !fresh.insert(guid) {
                return Err(CensusError::DuplicateIdentity);
            }
        }
        self.seen.extend(fresh);
        self.accepted.push(rows);
        Ok(())
    }

    /// The count, once every slice was accepted and at least one row was seen.
    pub fn finish(self) -> Result<CensusCount<C>, CensusError<C>> {
        self.finish_with_guids().map(|censused| censused.count())
    }

    /// As [`Self::finish`], keeping what each slice returned.
    pub fn finish_with_guids(self) -> Result<CensusedMasters<C>, CensusError<C>> {
        if self.accepted.len() != self.plan.slices.len() {
            return Err(CensusError::Incomplete);
        }
        if self.seen.is_empty() {
            return Err(CensusError::CensusEmpty);
        }
        Ok(CensusedMasters {
            slices: self.plan.slices.into_iter().zip(self.accepted).collect(),
            guids: self.seen,
        })
    }
}

/// The census request for one slice: the `List of Ledgers` collection fetching
/// each ledger's GUID and the company's GUID, restricted to the slice's AlterID
/// span. These are the bytes measured on the synthetic book (section 11e,
/// PARTIAL); the request has no period variables because AlterID is not
/// period-scoped.
///
/// The formula holds only digits and `$AlterID`, no `$$` function, so section
/// 6.1's space hazard does not apply. Tally's row still carries the ledger's
/// name twice whatever is fetched; the response's size is what the caller's
/// `slice_width` bounds.
pub fn render_ledger_census_slice_request(
    company: &ValidatedCompanyName,
    slice: &LedgerCensusSlice,
) -> String {
    format!(
        r#"<ENVELOPE>
    <HEADER>
        <VERSION>1</VERSION>
        <TALLYREQUEST>EXPORT</TALLYREQUEST>
        <TYPE>COLLECTION</TYPE>
        <ID>List of Ledgers</ID>
    </HEADER>
    <BODY>
        <DESC>
            {static_variables}
            <TDL>
                <TDLMESSAGE>
                    <SYSTEM TYPE="Formulae" NAME="{formula}">$AlterID &gt; {after} AND $AlterID &lt;= {through}</SYSTEM>
                    <COLLECTION NAME="List of Ledgers" ISMODIFY="Yes">
                        <NATIVEMETHOD>GUID</NATIVEMETHOD>
                        <COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE>
                        <FILTERS>{formula}</FILTERS>
                    </COLLECTION>
                </TDLMESSAGE>
            </TDL>
        </DESC>
    </BODY>
</ENVELOPE>"#,
        static_variables = company.xml_static_variables(
            "\n                <SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>\n                ",
            "\n            ",
        ),
        formula = CENSUS_FORMULA_NAME,
        after = slice.after,
        through = slice.through,
    )
}

/// The census request for one slice of a master kind (#1233, #2753): a collection of that kind's
/// `TYPE` fetching each row's GUID, with the company's GUID computed on every row, restricted to
/// the slice's AlterID span by the ledger census's formula. The collection's name and type are
/// constants of the kind, never data; the company is escaped once and the span is two integers.
/// Like the ledger census, it has no period variables: AlterID is not period-scoped.
///
/// These bytes were sent to lab books by a lab script and their answers captured, for stock items
/// and stock groups (`STOCK_CAPTURE_PROVENANCE.md`). A read past the mark has run through Bridge
/// once, for those two, on one real book. For godowns, units, cost categories and cost centres the
/// bytes were sent by a lab script to one synthetic book on 22 Dec 2026, whose one or two masters of
/// each kind they returned. The same day Bridge's own `masters` read sent them to that book past the
/// mark in two runs: one slice for each of the six kinds, each holding one to three rows, then, on a
/// later build, two slices each for cost centres and stock groups.
pub fn render_master_census_slice_request<C: MasterCensus>(
    company: &ValidatedCompanyName,
    slice: &CensusSlice<C>,
) -> String {
    let collection = C::COLLECTION;
    let master_type = C::KIND.master_type();
    format!(
        r#"<ENVELOPE><HEADER><VERSION>1</VERSION><TALLYREQUEST>Export</TALLYREQUEST><TYPE>Collection</TYPE><ID>{collection}</ID></HEADER><BODY><DESC>{static_variables}<TDL><TDLMESSAGE><SYSTEM TYPE="Formulae" NAME="{formula}">$AlterID &gt; {after} AND $AlterID &lt;= {through}</SYSTEM><COLLECTION NAME="{collection}" ISMODIFY="No"><TYPE>{master_type}</TYPE><FETCH>GUID</FETCH><COMPUTE>BRIDGECOMPANYGUID:$GUID:Company:##SVCurrentCompany</COMPUTE><FILTERS>{formula}</FILTERS></COLLECTION></TDLMESSAGE></TDL></DESC></BODY></ENVELOPE>"#,
        static_variables =
            company.xml_static_variables("<SVEXPORTFORMAT>$$SysName:XML</SVEXPORTFORMAT>", "",),
        formula = CENSUS_FORMULA_NAME,
        after = slice.after,
        through = slice.through,
    )
}

#[cfg(test)]
#[path = "ledger_census_tests.rs"]
mod tests;
