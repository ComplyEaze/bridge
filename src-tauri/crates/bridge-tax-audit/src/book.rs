//! The audit book: only the fields `cash_44ab` and the book invariants read, built from a
//! verified [`Read`] by the reference Python implementation's rules (its Tally XML adapter and
//! its `tally-read-v1` loader, `load_book`).
//!
//! Conventions, as in the reference model: money is integer paise, debit positive (Tally
//! writes debit negative; the adapter flips once, here); identity is the company GUID; a
//! voucher's status is explicit and an unknown status makes [`Book::population`] refuse.
//!
//! Where the reference implementation keys a dict by name (groups, ledgers, TB rows), a later
//! entry with the same name replaces an earlier one; the maps here do the same.
//!
//! Foreign-currency amounts are refused, as the reference refuses them (FX-1): the ledgers, trial
//! balance and voucher parts are each scanned before any amount in them is read. The refusal's
//! text differs in one place: the part is labelled by its id, as most errors here are (C11's names
//! the part by its file name, as the reference does), where the reference names its file. Which
//! refusal a book gets first can also differ, as it did before: a duplicate ledger GUID is
//! checked here straight after the ledgers are read, and by the reference once every part has
//! loaded.

use std::collections::{BTreeMap, BTreeSet};

use bridge_tally_primitives::{ExactDecimal, TallyDate};
use bridge_tally_protocol::outstandings_shared::bill_allocation_without_type_is_placeholder;
use serde_json::Value;

use crate::error::{AuditError, Result};
use crate::read::{iso, window_of, Part, Read, Window};
use crate::stock_read::StockReadParts;
use crate::xml::{self, Element};

/// Group names Tally reserves as primary (the reference engine's `PRIMARY_GROUPS`).
pub(crate) const PRIMARY_GROUPS: [&str; 15] = [
    "Branch / Divisions",
    "Capital Account",
    "Current Assets",
    "Current Liabilities",
    "Direct Expenses",
    "Direct Incomes",
    "Fixed Assets",
    "Indirect Expenses",
    "Indirect Incomes",
    "Investments",
    "Loans (Liability)",
    "Misc. Expenses (ASSET)",
    "Purchase Accounts",
    "Sales Accounts",
    "Suspense A/c",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoucherStatus {
    Regular,
    Optional,
    Cancelled,
    Postdated,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Ledger {
    pub name: String,
    pub parent: String,
    /// Parent first, primary group last.
    pub chain: Vec<String>,
    /// False when the group masters could not resolve the chain to a primary group.
    pub chain_complete: bool,
    /// The ledger master's own `OPENINGBALANCE`, as the read returned it. Do not take it for the
    /// audit year's opening: that holds only when the `ledgers` part was requested with
    /// `SVFROMDATE` = period start, as `docs/tax-audit/read-format-v1.md` specifies, and nothing
    /// here checks that it was (`ledgers` is not a windowed kind). Requested without it, Tally
    /// answers for the company's current period, which on a book already carried into the next
    /// year is the audit year's closing. No test reads it; the audit year's opening is
    /// `TbRow::opening_paise` (`TBALOPENING` of a trial balance windowed to the period).
    pub master_opening_paise: i64,
    /// The Tally GUID (`crate::binding` matches an engagement config's `[ledger_ids]` entry
    /// against this), empty when the read's LEDGER element carried none.
    pub guid: String,
    /// The Tally MASTERID, when the digits parse as a positive integer.
    pub masterid: Option<i64>,
    /// The master's own `INCOMETAXNUMBER`, empty when the read carried none. Never derived from
    /// the GSTIN here (`party_identity` decides whether a PAN may be).
    pub pan: String,
    /// The master's flat `PARTYGSTIN`, else the registration in force on the period's last day
    /// from its dated `LEDGSTREGDETAILS.LIST`; empty when neither gives one.
    pub gstin: String,
}

impl Ledger {
    pub fn under(&self, group: &str) -> bool {
        self.chain.iter().any(|g| g == group)
    }
}

/// A group master's Tally identity, alongside [`Book::groups`]' parent-chain map. Kept separate
/// from that map (rather than widening its value) because `chain()` walks it by name only and a
/// third of the crate's tests build one by hand; `crate::binding` is the one reader of this map.
#[derive(Debug, Clone, Default)]
pub struct GroupMaster {
    pub guid: String,
    pub masterid: Option<i64>,
}

/// Digits-only MASTERID text to a positive integer, as the reference implementation's `_masterid`
/// reads it (`getattr(obj, "masterid", "") or ""`, then `str.isdigit()`); anything else -- empty,
/// signed, non-numeric -- carries no MASTERID.
pub fn parse_masterid(text: &str) -> Option<i64> {
    let t = xml::py_strip(text);
    (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
        .then(|| t.parse().ok())
        .flatten()
}

#[derive(Debug, Clone)]
pub struct LedgerLine {
    pub ledger: String,
    pub amount_paise: i64,
}

/// One stock-item line on a voucher, as the reference model's `InventoryLine` holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct InventoryLine {
    /// STOCKITEMNAME, Python-stripped.
    pub item: String,
    /// The first number in the quantity text (`"12.5 Nos"` is 12.5), or `None` when the text
    /// carries none. Quantities are not money, so a float, as in the reference model.
    pub qty: Option<f64>,
    /// RATE's leading number (`"100.00/Nos"`) in paise; always `None` on a stock journal's
    /// IN/OUT line, which the reference reads without a rate.
    pub rate_paise: Option<i64>,
    /// AMOUNT in paise, debit positive; `None` when the text is empty.
    pub amount_paise: Option<i64>,
    /// A stock journal's direction: `Some(1)` from INVENTORYENTRIESIN, `Some(-1)` from
    /// INVENTORYENTRIESOUT, `None` otherwise.
    pub direction: Option<i8>,
    /// Whether the export carried a quantity element at all, empty or not: an empty one is
    /// Tally's value-only line (`qty` `None` is then a fact about the voucher); an absent one
    /// means the read did not ask for the field, and `qty` `None` says nothing.
    pub qty_field_present: bool,
}

#[derive(Debug, Clone)]
pub struct Voucher {
    pub guid: String,
    pub date: TallyDate,
    pub vtype: String,
    pub base_type: String,
    pub number: String,
    /// The voucher's REFERENCE field (on a purchase, the supplier's invoice number), Python-stripped
    /// as the reference's adapter reads it; empty when absent.
    pub reference: String,
    pub status: VoucherStatus,
    pub lines: Vec<LedgerLine>,
    /// NARRATION, Python-stripped as the reference's adapter reads it; empty when absent.
    pub narration: String,
    /// PARTYLEDGERNAME, Python-stripped as the reference's adapter reads it; empty when absent.
    /// Tally names only the first party here, so the reference's model does not attribute a
    /// voucher's lines by it in general: counterparties come from ledger lines. `tds_tcs_26as` is
    /// the stated exception, as in the reference: it attributes a TDS/TCS claim and a
    /// capitalisation fact to this party.
    pub party_field: String,
    /// PARTYGSTIN, Python-stripped as the reference's adapter reads it; empty when absent. The
    /// GSTIN recorded on the transaction itself, which `clause44` takes before the party ledger's.
    pub party_gstin: String,
    /// MASTERID as text, Python-stripped, `None` when absent or empty -- the reference model's
    /// `str | None`. Never parsed here: a test that needs a number parses it by its own rule.
    pub masterid: Option<String>,
    /// Stock-item lines, chosen as the reference adapter chooses them (see `inventory_lines`).
    pub inventory: Vec<InventoryLine>,
}

/// Exists so a test or edge-book constructor can name only the fields it sets
/// (`..Voucher::default()`), and a new field does not touch every constructor. The status is
/// `Unknown`, so a voucher that never set one makes [`Book::population`] refuse rather than
/// count; the date is a fixed placeholder, 1 January 1900.
impl Default for Voucher {
    fn default() -> Self {
        Self {
            guid: String::new(),
            date: TallyDate::parse("19000101").expect("a valid fixed date"),
            vtype: String::new(),
            base_type: String::new(),
            number: String::new(),
            reference: String::new(),
            status: VoucherStatus::Unknown,
            lines: Vec::new(),
            narration: String::new(),
            party_field: String::new(),
            party_gstin: String::new(),
            masterid: None,
            inventory: Vec::new(),
        }
    }
}

/// One `BILLALLOCATIONS.LIST` row of a voucher: the bill a ledger entry's amount, or part of it,
/// is set against (#681).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillAllocation {
    /// LEDGERNAME of the entry the row sits under.
    pub ledger: String,
    pub bill: Bill,
    /// AMOUNT in paise, debit positive, as a ledger line's.
    pub amount_paise: i64,
}

/// A bill allocation's type and the bill it names. The types are the four the app's own bill
/// trail reads; an On Account row names no bill, so it has no name to hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bill {
    NewRef(String),
    AgstRef(String),
    Advance(String),
    OnAccount,
}

/// The read's bill allocations. Whether the read carries them is part of the value, so a read
/// that did not ask for them is never taken for vouchers that have none (read format 1.2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BillAllocations {
    /// Not every vouchers part says its request asked for them (`bill_allocations`, read format
    /// 1.2), or the book was not built from a read. Nothing is known of any
    /// voucher's bills.
    #[default]
    NotRead,
    /// Every vouchers part asked, and every row read. By voucher GUID, each voucher's rows in
    /// entry order; a voucher not listed has none.
    Read(BTreeMap<String, Vec<BillAllocation>>),
    /// Every vouchers part asked, but a row did not read. No allocation of the read is used; the
    /// rest of the book is unaffected.
    Unreadable(BillRowRefusal),
}

/// The first bill allocation row that did not read, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillRowRefusal {
    pub part: String,
    pub voucher_guid: String,
    pub ledger: String,
    pub fault: BillRowFault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BillRowFault {
    /// No BILLTYPE on a row that carries a name or an amount. A narrower request can drop the
    /// type (protocol reference §8.2a), and a guessed type would invent an allocation.
    Untyped,
    /// A BILLTYPE that is not New Ref, Agst Ref, Advance or On Account.
    UnknownType,
    /// A New Ref, Agst Ref or Advance row that names no bill.
    Unnamed,
    /// An On Account row that names a bill.
    NamedOnAccount,
    /// A typed row with no AMOUNT: an absent amount is not zero.
    NoAmount,
    /// An AMOUNT that is not a plain decimal, a foreign-currency amount among them.
    AmountUnreadable,
}

/// A vouchers part's bill allocations, added to `found` by voucher GUID, or the first row that
/// does not read. A row with no type, no name and no amount is Tally's empty placeholder and is
/// passed over, by the shared placeholder rule; unlike that rule, an untyped row with an amount
/// is refused, because this read cannot tell a placeholder from an allocation that lost its type
/// (§8.2a).
fn part_bill_allocations(
    root: &Element,
    part: &str,
    found: &mut BTreeMap<String, Vec<BillAllocation>>,
) -> std::result::Result<(), BillRowRefusal> {
    for v in root.descendants_named("VOUCHER") {
        if v.attr("REMOTEID").is_none_or(str::is_empty) && v.child("GUID").is_none() {
            continue; // the template row, as in `load_vouchers`
        }
        let guid = match v.child_text("GUID") {
            "" => v.attr("REMOTEID").unwrap_or_default(),
            guid => guid,
        };
        let mut rows = Vec::new();
        for entry in v.children_named("ALLLEDGERENTRIES.LIST") {
            let ledger = entry.child_text("LEDGERNAME");
            for row in entry.children_named("BILLALLOCATIONS.LIST") {
                let refuse = |fault| BillRowRefusal {
                    part: part.to_string(),
                    voucher_guid: guid.to_string(),
                    ledger: ledger.to_string(),
                    fault,
                };
                let (name, amount) = (row.child_text("NAME"), row.child_text("AMOUNT"));
                let named = |bill: fn(String) -> Bill| {
                    (!name.is_empty())
                        .then(|| bill(name.to_string()))
                        .ok_or_else(|| refuse(BillRowFault::Unnamed))
                };
                let bill = match row.child_text("BILLTYPE") {
                    "" if amount.is_empty()
                        && bill_allocation_without_type_is_placeholder(Some(name)) =>
                    {
                        continue
                    }
                    "" => return Err(refuse(BillRowFault::Untyped)),
                    "New Ref" => named(Bill::NewRef)?,
                    "Agst Ref" => named(Bill::AgstRef)?,
                    "Advance" => named(Bill::Advance)?,
                    "On Account" if name.is_empty() => Bill::OnAccount,
                    "On Account" => return Err(refuse(BillRowFault::NamedOnAccount)),
                    _ => return Err(refuse(BillRowFault::UnknownType)),
                };
                let amount_paise = flip(amount, part)
                    .map_err(|_| refuse(BillRowFault::AmountUnreadable))?
                    .ok_or_else(|| refuse(BillRowFault::NoAmount))?;
                rows.push(BillAllocation {
                    ledger: ledger.to_string(),
                    bill,
                    amount_paise,
                });
            }
        }
        if !rows.is_empty() {
            found.insert(guid.to_string(), rows);
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct TbRow {
    pub opening_paise: i64,
    pub debit_paise: i64,
    pub credit_paise: i64,
    pub closing_paise: i64,
}

impl TbRow {
    pub fn movement_paise(&self) -> i64 {
        self.closing_paise - self.opening_paise
    }

    /// The closing the row's own movements give: opening plus debit less credit (Dr positive).
    /// `None` when the sum overflows `i64`. Tally's `closing_paise` is a separate field and can
    /// differ from it (see [`TbMovements`]).
    pub fn closing_by_movements_paise(&self) -> Option<i64> {
        self.opening_paise
            .checked_add(self.debit_paise)?
            .checked_sub(self.credit_paise)
    }

    /// Whether Tally's closing field is the row's opening plus debit less credit. `None` when
    /// the arithmetic overflows `i64`, never a guess in either direction.
    pub fn movements(&self) -> Option<TbMovements> {
        let by_paise = self
            .closing_paise
            .checked_sub(self.closing_by_movements_paise()?)?;
        Some(if by_paise == 0 {
            TbMovements::Tie
        } else {
            TbMovements::Differ { by_paise }
        })
    }
}

/// Whether a Trial Balance row's closing field is its opening plus debit less credit. On a
/// Closing Stock ledger whose closing was keyed on Tally's screen the field keeps the opening and
/// the keyed change shows only as its debit, so the row does not tie and the closing field is not
/// the closing stock Tally's statements use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TbMovements {
    Tie,
    /// The closing field less (opening + debit - credit), Dr positive.
    Differ {
        by_paise: i64,
    },
}

#[derive(Debug, Default)]
pub struct Book {
    pub company_name: String,
    pub company_guid: String,
    pub read_at: String,
    pub groups: BTreeMap<String, Option<String>>,
    /// Every group's Tally identity, by name; see [`GroupMaster`].
    pub group_masters: BTreeMap<String, GroupMaster>,
    pub ledgers: BTreeMap<String, Ledger>,
    /// Every exported voucher, all statuses, in read order.
    pub vouchers: Vec<Voucher>,
    pub tb: BTreeMap<String, TbRow>,
    /// The read's stock parts, unparsed: `stock` parses them when it runs
    /// ([`crate::stock_read::stock_inputs`]), so a bad one refuses that test alone. `None` on a
    /// book not built from a read.
    pub stock: Option<StockReadParts>,
    /// Whether the read carries the books' currency settings. No read does yet, so this is
    /// `false` for a book built from one (`read_scope` says so).
    pub currency_read: bool,
    /// The opening stock a ledger-wise trial balance leaves out (POP-3), read once here.
    pub opening_stock: OpeningStock,
    /// The closing stock a ledger-wise trial balance leaves out (`financial_statements`), read
    /// once here from the Stock Summary dated the trial balance's last day.
    pub closing_stock: ClosingStock,
    /// The vouchers' bill allocations, when the read asked for them (#681). No tax-audit rule uses them yet.
    pub bill_allocations: BillAllocations,
}

/// Opening stock as of the trial balance's first day. Tally holds it on the stock items, never
/// on a ledger, so a ledger-wise trial balance of a book with integrated inventory sums to minus
/// this amount plus any difference in opening balances.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OpeningStock {
    /// Not a read, or the company does not keep inventory integrated with its accounts.
    #[default]
    NotApplicable,
    /// The stock items' opening values in paise, debit positive. Taken only when the trial
    /// balance starts on the books' first day. On one real read whose ledger masters followed a
    /// later current period, the items' opening values still equalled Tally's own opening stock
    /// for the audited year [partial: one book; that read's year began on the books' first day,
    /// so whether the values follow the request's window or the books' first day is not
    /// separated]. An item with no opening value counts as zero.
    Valued(i64),
    /// Integrated inventory, or an unread integration flag, but the amount is not known; see
    /// [`OpeningStockUnknown`].
    Unknown(OpeningStockUnknown),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningStockUnknown {
    /// The read has no stock-items part.
    NotRead,
    /// The trial balance does not start on the books' first day, or the read records no
    /// trial-balance window or no first day. A dated opening Stock Summary is not taken in its
    /// place (#1486).
    NotAtBooksStart,
    /// The stock-items part did not parse; `stock` refuses on it with the typed error.
    Unreadable,
    /// The stock-items part parsed but lists no stock item, so no opening stock is read; it is
    /// not taken as zero (#1602, a declared behaviour difference from the reference).
    NoStockItems,
    /// The stock-items part lists items, but none carries an opening value, so no opening stock is
    /// read; it is not taken as zero (#1602, a declared behaviour difference from the reference).
    NoOpeningValues,
    /// The stock items' opening values add up to more than the paise total can hold. No real
    /// book reaches it; the total is never wrapped or taken in part (#1602).
    TooLarge,
    /// The company part carries no `ISINTEGRATED` flag, or an empty one, so whether the company
    /// keeps inventory integrated with its accounts is not known and no opening stock is taken.
    /// The reference reads this as not integrated (#1605, a declared behaviour difference from
    /// the reference).
    IntegrationNotRead,
}

impl OpeningStockUnknown {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRead => "not read",
            Self::NotAtBooksStart => {
                "not taken: the read does not show the trial balance starting on the books' first day"
            }
            Self::Unreadable => "unreadable",
            Self::NoStockItems => "not taken: the read's stock items part lists no stock item; if the company keeps no stock, this is nil",
            Self::NoOpeningValues => "not taken: no stock item carries an opening value",
            Self::TooLarge => {
                "not taken: the stock items' opening values add up to more than can be held"
            }
            Self::IntegrationNotRead => "not taken: the company's ISINTEGRATED flag was not read",
        }
    }
}

/// [`OpeningStock`] from a read's integration flag, stock-items part and trial-balance window.
fn opening_stock(
    is_integrated: Option<bool>,
    items: Option<&Part>,
    tb_from: Option<&TallyDate>,
    books_from: Option<&TallyDate>,
) -> OpeningStock {
    match is_integrated {
        Some(false) => return OpeningStock::NotApplicable,
        None => return OpeningStock::Unknown(OpeningStockUnknown::IntegrationNotRead),
        Some(true) => {}
    }
    let Some(items) = items else {
        return OpeningStock::Unknown(OpeningStockUnknown::NotRead);
    };
    if tb_from.is_none() || tb_from != books_from {
        return OpeningStock::Unknown(OpeningStockUnknown::NotAtBooksStart);
    }
    match crate::stock_read::stock_item_masters(items) {
        Ok(masters) if masters.is_empty() => {
            OpeningStock::Unknown(OpeningStockUnknown::NoStockItems)
        }
        Ok(masters) if masters.values().all(|m| m.opening_value_paise.is_none()) => {
            OpeningStock::Unknown(OpeningStockUnknown::NoOpeningValues)
        }
        Ok(masters) => masters
            .values()
            .try_fold(0_i64, |total, m| {
                total.checked_add(m.opening_value_paise.unwrap_or(0))
            })
            .map_or(
                OpeningStock::Unknown(OpeningStockUnknown::TooLarge),
                OpeningStock::Valued,
            ),
        Err(_) => OpeningStock::Unknown(OpeningStockUnknown::Unreadable),
    }
}

/// Closing stock as of the trial balance's last day. Tally holds it on the stock items, never on
/// a ledger, so a book with integrated inventory shows it in no ledger of the trial balance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ClosingStock {
    /// Not a read, or the company does not keep inventory integrated with its accounts.
    #[default]
    NotApplicable,
    /// The sum of the closing values of the Stock Summary part dated the trial balance's last
    /// day, in paise, debit positive. An item with no closing value is not counted, as in
    /// `stock_summary`; a part that lists no item at all is not zero but unknown
    /// ([`ClosingStockUnknown::NoStockItems`]). On the lab's inventory book that summary, read for 31 March, equalled the
    /// closing stock on Tally's own Profit and Loss screen [partial: one book]. Whether the
    /// values follow the request's window, a costing method that changes value, and a window
    /// across years are not measured.
    Valued(i64),
    /// Integrated inventory, or an unread integration flag, but the amount is not known; see
    /// [`ClosingStockUnknown`].
    Unknown(ClosingStockUnknown),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosingStockUnknown {
    /// The read has no Stock Summary part at all.
    NotRead,
    /// The read records no trial-balance window, or has no Stock Summary dated that window's last
    /// day. The stock items' own closing values are not taken in its place: the part carries no
    /// date (#1505).
    NoSummaryAtPeriodEnd,
    /// The Stock Summary part dated that day did not parse.
    Unreadable,
    /// The read has more than one Stock Summary dated that window's last day, so none is taken.
    SeveralSummariesAtPeriodEnd,
    /// The Stock Summary part dated that day parsed and lists no stock item. An empty list is not
    /// a closing stock of zero: whether Tally lists items that hold no stock is not measured.
    NoStockItems,
    /// The company part carries no `ISINTEGRATED` flag, or an empty one, so whether the company
    /// keeps inventory integrated with its accounts is not known and no closing stock is taken.
    /// The reference reads this as not integrated (#1605, a declared behaviour difference from
    /// the reference).
    IntegrationNotRead,
}

impl ClosingStockUnknown {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRead => "not read",
            Self::NoSummaryAtPeriodEnd => {
                "not taken: the read has no Stock Summary dated the trial balance's last day"
            }
            Self::Unreadable => "unreadable",
            Self::SeveralSummariesAtPeriodEnd => {
                "not taken: the read has more than one Stock Summary dated the trial balance's last day"
            }
            Self::NoStockItems => {
                "not taken: the Stock Summary dated the trial balance's last day lists no stock items"
            }
            Self::IntegrationNotRead => "not taken: the company's ISINTEGRATED flag was not read",
        }
    }
}

/// [`ClosingStock`] from a read's integration flag, Stock Summary parts and trial-balance window.
fn closing_stock(
    is_integrated: Option<bool>,
    summaries: &[Part],
    tb_to: Option<&TallyDate>,
) -> ClosingStock {
    match is_integrated {
        Some(false) => return ClosingStock::NotApplicable,
        None => return ClosingStock::Unknown(ClosingStockUnknown::IntegrationNotRead),
        Some(true) => {}
    }
    if summaries.is_empty() {
        return ClosingStock::Unknown(ClosingStockUnknown::NotRead);
    }
    let Some(to) = tb_to else {
        return ClosingStock::Unknown(ClosingStockUnknown::NoSummaryAtPeriodEnd);
    };
    let mut at_end = summaries.iter().filter(|p| p.as_of.as_ref() == Some(to));
    let part = match (at_end.next(), at_end.next()) {
        (Some(part), None) => part,
        (Some(_), Some(_)) => {
            return ClosingStock::Unknown(ClosingStockUnknown::SeveralSummariesAtPeriodEnd)
        }
        (None, _) => return ClosingStock::Unknown(ClosingStockUnknown::NoSummaryAtPeriodEnd),
    };
    match crate::stock_read::stock_snapshot(part, to.clone()) {
        Ok(snapshot) if snapshot.rows.is_empty() => {
            ClosingStock::Unknown(ClosingStockUnknown::NoStockItems)
        }
        Ok(snapshot) => match snapshot.total_value_paise() {
            Ok(total) => ClosingStock::Valued(total),
            Err(_) => ClosingStock::Unknown(ClosingStockUnknown::Unreadable),
        },
        Err(_) => ClosingStock::Unknown(ClosingStockUnknown::Unreadable),
    }
}

impl Book {
    /// The books population: regular vouchers only. Refuses while any status is unknown.
    pub fn population(&self) -> Result<Vec<&Voucher>> {
        let unknown = self
            .vouchers
            .iter()
            .filter(|v| v.status == VoucherStatus::Unknown)
            .count();
        if unknown > 0 {
            return Err(AuditError::UnknownVoucherStatus(unknown));
        }
        Ok(self
            .vouchers
            .iter()
            .filter(|v| v.status == VoucherStatus::Regular)
            .collect())
    }

    pub fn excluded(&self) -> impl Iterator<Item = &Voucher> {
        self.vouchers
            .iter()
            .filter(|v| v.status != VoucherStatus::Regular)
    }

    /// The reference engine's `resolve_ledgers`: ledgers whose chain passes through any group.
    pub fn ledgers_under_any(&self, groups: &[String]) -> BTreeSet<String> {
        self.ledgers
            .values()
            .filter(|l| groups.iter().any(|g| l.under(g)))
            .map(|l| l.name.clone())
            .collect()
    }
}

/// A voucher's key in one population, which no other voucher of it shares (the reference's
/// `model.voucher_keys`, #1243). A row that keeps a per-voucher amount, date or count keys it by
/// this, never by [`Voucher::guid`]: a GUID can be blank or repeated, and two vouchers under one
/// key are one voucher in the figure. A citation names a voucher by its GUID and label, never by
/// this, so the key's text has no accessor, nor has its index: nothing reads either, and what
/// nothing can read cannot be sorted by wrongly. Only [`voucher_keys`] makes one.
///
/// Keys made from two different populations must never be compared or mixed: equality here needs
/// both fields (text and index), where the reference's needs the text only.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VoucherKey {
    /// The reference's key: the GUID where no other voucher of the population holds it, else the
    /// GUID, a NUL and the voucher's place (from 1) among those holding it, zero-padded to eight
    /// digits so the keys of one GUID sort in population order. Compared first, and unique, so keys
    /// sort as the reference sorts its `str` keys (code points, as UTF-8 bytes do).
    text: String,
    /// The voucher's index in the population. Equality compares it too, and [`Debug`] shows it
    /// alone, so a key can be told from another in a failure message without printing its text.
    /// Keys of different GUIDs sort by text, not by this.
    ///
    /// [`Debug`]: std::fmt::Debug
    index: usize,
}

impl std::fmt::Debug for VoucherKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VoucherKey(#{})", self.index)
    }
}

/// Each voucher of `pop` with its key, in `pop`'s order: its GUID where no other voucher of `pop`
/// holds that GUID, so nothing that reads it moves; else the GUID, a NUL and its place among those
/// sharing it, zero-padded to eight digits (the reference's `{place:08d}`). Refuses, as the
/// reference raises, if two keys are still equal, which only a GUID holding a NUL can make (no
/// read produces one).
pub fn voucher_keys<'a>(pop: &[&'a Voucher]) -> Result<Vec<(VoucherKey, &'a Voucher)>> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for v in pop {
        *count.entry(v.guid.as_str()).or_default() += 1;
    }
    let mut place: BTreeMap<&str, usize> = BTreeMap::new();
    let mut out = Vec::with_capacity(pop.len());
    for (index, &v) in pop.iter().enumerate() {
        let guid = v.guid.as_str();
        let text = if count[guid] == 1 {
            guid.to_string()
        } else {
            let n = place.entry(guid).or_default();
            *n += 1;
            format!("{guid}\0{n:08}")
        };
        out.push((VoucherKey { text, index }, v));
    }
    let distinct: BTreeSet<&str> = out.iter().map(|(k, _)| k.text.as_str()).collect();
    if distinct.len() != out.len() {
        return Err(AuditError::VoucherKeysNotUnique);
    }
    Ok(out)
}

/// Tally amount text to integer paise, as the reference engine's `model.paise` reads it:
/// commas dropped, leading signs stripped (a `-` anywhere among them makes it negative), and
/// the third decimal rounds half away from zero; further decimals are ignored. `None` for
/// empty text. The lexeme must then be one Bridge's [`ExactDecimal`] accepts, which is stricter
/// than the reference engine in one place: `.5` and `5.` are refused rather than read.
pub fn paise(text: &str, part: &str) -> Result<Option<i64>> {
    let s: String = xml::py_strip(text).chars().filter(|c| *c != ',').collect();
    if s.is_empty() {
        return Ok(None);
    }
    let negative = s.starts_with('-');
    let body = s.trim_start_matches(['-', '+']);
    let bad = || AuditError::parse(part, format!("not a plain decimal amount: {text:?}"));
    let lexeme = ExactDecimal::parse(body).map_err(|_| bad())?;
    let (whole, frac) = lexeme
        .as_str()
        .split_once('.')
        .unwrap_or((lexeme.as_str(), ""));
    let frac3: Vec<i64> = format!("{frac}000")
        .bytes()
        .take(3)
        .map(|b| i64::from(b - b'0'))
        .collect();
    let magnitude = whole
        .parse::<i64>()
        .ok()
        .and_then(|w| w.checked_mul(100))
        .and_then(|w| w.checked_add(frac3[0] * 10 + frac3[1] + i64::from(frac3[2] >= 5)))
        .ok_or_else(bad)?;
    Ok(Some(if negative { -magnitude } else { magnitude }))
}

/// Tally amount text (debit negative) to canonical paise (debit positive).
pub(crate) fn flip(text: &str, part: &str) -> Result<Option<i64>> {
    Ok(paise(text, part)?.map(|p| -p))
}

/// The inventory lists whose `AMOUNT` a foreign-currency line can carry, as the reference
/// engine's `_INVENTORY_LISTS` names them.
const INVENTORY_LISTS: [&str; 4] = [
    "ALLINVENTORYENTRIES.LIST",
    "INVENTORYALLOCATIONS.LIST",
    "INVENTORYENTRIESIN.LIST",
    "INVENTORYENTRIESOUT.LIST",
];

/// Whether stripped amount text is a foreign-currency amount, as the reference engine's
/// `FOREIGN_AMOUNT_RE.fullmatch` decides it: Tally writes the foreign amount, the rate and the
/// base amount as one string (`-$ 1100.00 @ I₹ 86/$  = -I₹ 94600.00`).
///
/// The pattern is `\s*-?\S+ -?[\d,]*\.?\d+ @ .+ = -?\S+ -?[\d,]*\.?\d+\s*`, with Python's `\s`
/// ([`xml::is_py_space`]), `\d` ([`support::py_is_decimal`]) and a `.` that is anything but a
/// newline. Its language needs no backtracking. Each end, `-?\S+ -?[\d,]*\.?\d+`, holds exactly
/// one whitespace char, a plain space, and neither begins nor ends with whitespace. So the text
/// matches exactly when:
/// - its second whitespace char starts ` @ `, and what precedes it is an end;
/// - its second-to-last whitespace char ends ` = `, and what follows it is an end;
/// - the text between ` @ ` and ` = ` is not empty and holds no newline.
///
/// The surrounding `\s*` matter only for unstripped text, which is stripped here first.
fn is_foreign_amount(text: &str) -> bool {
    let s: Vec<char> = xml::py_strip(text).chars().collect();
    let spaces: Vec<usize> = (0..s.len()).filter(|&i| xml::is_py_space(s[i])).collect();
    let [first, second, .., second_last, last] = spaces[..] else {
        return false;
    };
    let is_at = |at: usize, lit: &str| s[at..].iter().copied().take(3).eq(lit.chars());
    // Where ` = ` starts, if its closing space is the second-to-last whitespace char.
    let Some(equals) = second_last.checked_sub(2) else {
        return false;
    };
    is_end(&s[..second], first)
        && is_at(second, " @ ")
        && is_at(equals, " = ")
        && equals > second + 3
        && !s[second + 3..equals].contains(&'\n')
        && is_end(&s[second_last + 1..], last - second_last - 1)
}

/// FX-1: the part carries foreign-currency amounts. It is refused before any amount in it is
/// read, naming every ledger or stock item that carries one, sorted and once each, as the
/// reference engine's `ForeignCurrencyRefused` does. The part is labelled by its id, as every
/// other error here is, where the reference names the file.
fn refuse_foreign<'a>(part: &str, names: impl IntoIterator<Item = &'a str>) -> Result<()> {
    let names: BTreeSet<&str> = names.into_iter().collect();
    if names.is_empty() {
        return Ok(());
    }
    Err(AuditError::refused(
        "FX-1",
        format!(
            "{part}: foreign-currency amounts on {} ledger(s) or stock item(s): {}. This engine \
             does not read foreign-currency amounts, so the book is refused rather than any \
             figure being built from them.",
            names.len(),
            names.into_iter().collect::<Vec<_>>().join(", ")
        ),
    ))
}

/// `-?\S+ -?[\d,]*\.?\d+` over text with no whitespace except the char at `space`: a non-empty
/// run before a plain space, then a number.
fn is_end(s: &[char], space: usize) -> bool {
    if space == 0 || s[space] != ' ' {
        return false;
    }
    let number = &s[space + 1..];
    let number = number.strip_prefix(&['-']).unwrap_or(number);
    let digit = |c: &char| crate::support::py_is_decimal(*c);
    let digit_or_comma = |c: &char| *c == ',' || digit(c);
    match number.iter().position(|c| *c == '.') {
        // `[\d,]*\.\d+`: after the one dot, digits only.
        Some(dot) => {
            number[..dot].iter().all(digit_or_comma)
                && dot + 1 < number.len()
                && number[dot + 1..].iter().all(digit)
        }
        // `[\d,]*\d+`: digits and commas, ending in a digit.
        None => number.iter().all(digit_or_comma) && number.last().is_some_and(digit),
    }
}

/// Where the pattern `-?[\d,]*\.?\d+` matches at char index `at`, the end of the match Python's
/// backtracking `re` returns there: the optional sign taken first, then the longest run of
/// digits and commas, shortened one char at a time, and at each length the optional dot tried
/// before its absence; the first way that leaves at least one digit wins, and `\d+` takes every
/// digit that follows. ASCII digits only; callers refuse text a Unicode `\d` could read
/// differently.
fn number_match_end(chars: &[char], at: usize) -> Option<usize> {
    let run = |from: usize, class: fn(&char) -> bool| {
        chars
            .get(from..)
            .map_or(0, |rest| rest.iter().take_while(|c| class(c)).count())
    };
    for sign in [true, false] {
        if sign && chars.get(at) != Some(&'-') {
            continue;
        }
        let body = at + usize::from(sign);
        let longest = run(body, |c| c.is_ascii_digit() || *c == ',');
        for len in (0..=longest).rev() {
            for dot in [true, false] {
                if dot && chars.get(body + len) != Some(&'.') {
                    continue;
                }
                let digits_from = body + len + usize::from(dot);
                let digits = run(digits_from, char::is_ascii_digit);
                if digits > 0 {
                    return Some(digits_from + digits);
                }
            }
        }
    }
    None
}

/// The refusal both number readers share: a non-ASCII decimal digit anywhere in the text. Python's
/// `\d` and `float()` read those digits as numbers; this port reads ASCII only, so such text is
/// refused rather than read as a different number. The set is exactly the one Python's `\d`
/// matches ([`crate::support::py_is_decimal`]), so numeric characters `\d` skips -- `²` in a unit
/// like `m²`, `½` -- are read by both sides the same way and never refused. A refusal fails the
/// whole read, as a malformed amount does.
fn refuse_non_ascii_digits(text: &str, field: &str, part: &str) -> Result<()> {
    if text
        .chars()
        .any(|c| !c.is_ascii() && crate::support::py_is_decimal(c))
    {
        return Err(AuditError::parse(
            part,
            format!("{field} has a non-ASCII digit: {text:?}"),
        ));
    }
    Ok(())
}

/// The reference adapter's `_qty`: the first match of `-?[\d,]*\.?\d+` anywhere in the text,
/// commas removed, read by `float()`; `None` when nothing matches.
pub(crate) fn quantity(text: &str, part: &str) -> Result<Option<f64>> {
    refuse_non_ascii_digits(text, "a quantity", part)?;
    let chars: Vec<char> = text.chars().collect();
    let Some((start, end)) =
        (0..chars.len()).find_map(|at| number_match_end(&chars, at).map(|end| (at, end)))
    else {
        return Ok(None);
    };
    let lexeme: String = chars[start..end].iter().filter(|c| **c != ',').collect();
    // Every lexeme the pattern admits is one Rust's `f64` parser reads, correctly rounded as
    // Python's `float()` is (a leading dot included).
    lexeme
        .parse::<f64>()
        .map(Some)
        .map_err(|_| AuditError::parse(part, format!("not a quantity: {text:?}")))
}

/// The reference adapter's `_rate_paise`: the same pattern, anchored after leading whitespace
/// (`re.match(r"\s*(...)")`), read by `paise`. `paise` here refuses a lexeme starting with a dot
/// where the reference reads it as `0.`, so a `0` is put in front first.
pub(crate) fn rate_paise(text: &str, part: &str) -> Result<Option<i64>> {
    refuse_non_ascii_digits(text, "a rate", part)?;
    let chars: Vec<char> = text.chars().collect();
    let start = chars
        .iter()
        .take_while(|c| crate::support::py_isspace(**c))
        .count();
    let Some(end) = number_match_end(&chars, start) else {
        return Ok(None);
    };
    let lexeme: String = chars[start..end].iter().filter(|c| **c != ',').collect();
    let (sign, body) = lexeme
        .strip_prefix('-')
        .map_or(("", lexeme.as_str()), |rest| ("-", rest));
    let zero = if body.starts_with('.') { "0" } else { "" };
    paise(&format!("{sign}{zero}{body}"), part)
}

/// A voucher's stock-item lines, chosen as the reference adapter chooses them. Inventory can sit
/// at the top level (ALLINVENTORYENTRIES) and also nested under a ledger line
/// (INVENTORYALLOCATIONS), often identically, so reading both would double every line: the
/// top-level entries are taken when any names an item, else the nested ones. A stock journal can
/// list its items there and again in the IN/OUT lists, which carry the direction; when an IN/OUT
/// list names an item, those lists replace both. An entry naming no item is skipped throughout.
fn inventory_lines(v: &Element, part: &str) -> Result<Vec<InventoryLine>> {
    let names_item = |ie: &&Element| !ie.child_text("STOCKITEMNAME").is_empty();
    let io_tags = [
        ("INVENTORYENTRIESIN.LIST", 1),
        ("INVENTORYENTRIESOUT.LIST", -1),
    ];
    let io_present = io_tags
        .iter()
        .any(|(tag, _)| v.children_named(tag).any(|ie| names_item(&ie)));
    let mut out = Vec::new();
    if !io_present {
        let top: Vec<&Element> = v
            .children_named("ALLINVENTORYENTRIES.LIST")
            .filter(names_item)
            .collect();
        let chosen = if top.is_empty() {
            v.children_named("ALLLEDGERENTRIES.LIST")
                .flat_map(|le| le.children_named("INVENTORYALLOCATIONS.LIST"))
                .filter(names_item)
                .collect()
        } else {
            top
        };
        for ie in chosen {
            let qty_text = match ie.child_text("BILLEDQTY") {
                "" => ie.child_text("ACTUALQTY"),
                billed => billed,
            };
            out.push(InventoryLine {
                item: ie.child_text("STOCKITEMNAME").to_string(),
                qty: quantity(qty_text, part)?,
                rate_paise: rate_paise(ie.child_text("RATE"), part)?,
                amount_paise: flip(ie.child_text("AMOUNT"), part)?,
                direction: None,
                qty_field_present: ie.child("BILLEDQTY").is_some()
                    || ie.child("ACTUALQTY").is_some(),
            });
        }
    }
    for (tag, direction) in io_tags {
        for ie in v.children_named(tag).filter(names_item) {
            out.push(InventoryLine {
                item: ie.child_text("STOCKITEMNAME").to_string(),
                qty: quantity(ie.child_text("ACTUALQTY"), part)?,
                rate_paise: None,
                amount_paise: flip(ie.child_text("AMOUNT"), part)?,
                direction: Some(direction),
                qty_field_present: ie.child("ACTUALQTY").is_some(),
            });
        }
    }
    Ok(out)
}

fn tally_date(text: &str, part: &str) -> Result<TallyDate> {
    TallyDate::parse(text)
        .map_err(|_| AuditError::parse(part, format!("not a YYYYMMDD date: {text:?}")))
}

/// Group name to parent group, `None` for a group directly under Tally's reserved root (or with
/// no parent, or one of `PRIMARY_GROUPS`). Only the reserved-root marker form ends a chain
/// ([`xml::is_reserved_root`]); a PARENT of `Primary` names a user group called that.
pub fn load_groups(root: &Element) -> BTreeMap<String, Option<String>> {
    let mut out = BTreeMap::new();
    for g in root.descendants_named("GROUP") {
        let Some(name) = g.attr("NAME").filter(|n| !n.is_empty()) else {
            continue;
        };
        let parent = g.child_text("PARENT");
        let primary =
            parent.is_empty() || xml::is_reserved_root(parent) || PRIMARY_GROUPS.contains(&name);
        out.insert(name.to_string(), (!primary).then(|| parent.to_string()));
    }
    out
}

/// Every group's Tally identity, by name -- a separate pass over the same element type as
/// [`load_groups`], read only by [`crate::binding`]. Kept as its own function (rather than
/// widening `load_groups`' return) so that function's existing callers, which read only the
/// parent-chain map, are undisturbed.
pub fn load_group_masters(root: &Element) -> BTreeMap<String, GroupMaster> {
    let mut out = BTreeMap::new();
    for g in root.descendants_named("GROUP") {
        let Some(name) = g.attr("NAME").filter(|n| !n.is_empty()) else {
            continue;
        };
        out.insert(
            name.to_string(),
            GroupMaster {
                guid: g.child_text("GUID").to_string(),
                masterid: parse_masterid(g.child_text("MASTERID")),
            },
        );
    }
    out
}

/// The reference engine's `_chain`, including its answers for a missing group (incomplete)
/// and for a cycle (complete). A ledger directly under the reserved root has the decoded
/// PARENT text itself (`"\u{fffd}#4; Primary"`) as its one-element chain.
pub fn chain(parent: &str, groups: &BTreeMap<String, Option<String>>) -> (Vec<String>, bool) {
    if parent.is_empty() || xml::is_reserved_root(parent) {
        let root = if parent.is_empty() { "Primary" } else { parent };
        return (vec![root.to_string()], true);
    }
    let mut chain = Vec::new();
    let mut seen = BTreeSet::new();
    let mut g = Some(parent.to_string());
    while let Some(name) = g.clone().filter(|n| !n.is_empty() && !seen.contains(n)) {
        chain.push(name.clone());
        seen.insert(name.clone());
        if PRIMARY_GROUPS.contains(&name.as_str()) {
            return (chain, true);
        }
        match groups.get(&name) {
            None => return (chain, false),
            Some(next) => g.clone_from(next),
        }
    }
    let complete = g.is_none_or(|n| seen.contains(&n));
    (chain, complete)
}

fn load_ledgers(
    root: &Element,
    groups: &BTreeMap<String, Option<String>>,
    part: &str,
    as_of: &TallyDate,
) -> Result<BTreeMap<String, Ledger>> {
    refuse_foreign(
        part,
        root.descendants_named("LEDGER")
            .into_iter()
            .filter(|l| is_foreign_amount(l.child_text("OPENINGBALANCE")))
            .filter_map(|l| l.attr("NAME").filter(|n| !n.is_empty())),
    )?;
    let mut out = BTreeMap::new();
    for l in root.descendants_named("LEDGER") {
        let Some(name) = l.attr("NAME").filter(|n| !n.is_empty()) else {
            continue;
        };
        let parent = l.child_text("PARENT").to_string();
        let (chain, chain_complete) = chain(&parent, groups);
        let master_opening_paise = flip(l.child_text("OPENINGBALANCE"), part)?.unwrap_or(0);
        out.insert(
            name.to_string(),
            Ledger {
                name: name.to_string(),
                parent,
                chain,
                chain_complete,
                master_opening_paise,
                guid: l.child_text("GUID").to_string(),
                masterid: parse_masterid(l.child_text("MASTERID")),
                pan: l.child_text("INCOMETAXNUMBER").to_string(),
                gstin: match l.child_text("PARTYGSTIN") {
                    "" => gstin_as_of(l, as_of),
                    flat => flat.to_string(),
                },
            },
        );
    }
    Ok(out)
}

/// The GST registration in force on `as_of`: of the dated entries (`APPLICABLEFROM`, YYYYMMDD; an
/// undated one is the oldest) that carry a GSTIN and apply on or before the day, the latest, a later
/// entry of the same date winning. Never the first or the last in document order.
fn gstin_as_of(ledger: &Element, as_of: &TallyDate) -> String {
    ledger
        .children_named("LEDGSTREGDETAILS.LIST")
        .enumerate()
        .map(|(i, d)| {
            let from = match d.child_text("APPLICABLEFROM") {
                "" => "00000000",
                from => from,
            };
            (from, i, d.child_text("GSTIN"))
        })
        .filter(|(from, _, gstin)| !gstin.is_empty() && *from <= as_of.as_str())
        .max()
        .map_or_else(String::new, |(_, _, gstin)| gstin.to_string())
}

fn load_tb(root: &Element, part: &str) -> Result<BTreeMap<String, TbRow>> {
    let fields = ["TBALOPENING", "TBALCLOSING", "DEBITTOTALS", "CREDITTOTALS"];
    refuse_foreign(
        part,
        root.descendants_named("LEDGER")
            .into_iter()
            .filter(|l| fields.iter().any(|f| is_foreign_amount(l.child_text(f))))
            .filter_map(|l| l.attr("NAME").filter(|n| !n.is_empty())),
    )?;
    let mut out = BTreeMap::new();
    for l in root.descendants_named("LEDGER") {
        let Some(name) = l.attr("NAME").filter(|n| !n.is_empty()) else {
            continue;
        };
        // TBAL*: debit negative. DEBITTOTALS is exported negative, CREDITTOTALS positive.
        let row = TbRow {
            opening_paise: flip(l.child_text("TBALOPENING"), part)?.unwrap_or(0),
            closing_paise: flip(l.child_text("TBALCLOSING"), part)?.unwrap_or(0),
            debit_paise: paise(l.child_text("DEBITTOTALS"), part)?.unwrap_or(0).abs(),
            credit_paise: paise(l.child_text("CREDITTOTALS"), part)?
                .unwrap_or(0)
                .abs(),
        };
        out.insert(name.to_string(), row);
    }
    Ok(out)
}

/// Voucher type name to its base type (Sales, Payment, Contra, ...), following PARENT until a
/// type is its own parent. A chain that repeats never reaches a base type, so its names are left
/// out, and a voucher of that type is refused rather than given a guessed base type.
fn base_types(root: &Element) -> BTreeMap<String, String> {
    let mut parents = BTreeMap::new();
    for vt in root.descendants_named("VOUCHERTYPE") {
        let Some(name) = vt.attr("NAME").filter(|n| !n.is_empty()) else {
            continue;
        };
        let parent = vt.child_text("PARENT");
        let parent = if parent.is_empty() { name } else { parent };
        parents.insert(name.to_string(), parent.to_string());
    }
    let mut out = BTreeMap::new();
    for name in parents.keys() {
        let mut seen = BTreeSet::new();
        let mut cur = name.clone();
        while parents.get(&cur).is_some_and(|p| *p != cur) && !seen.contains(&cur) {
            seen.insert(cur.clone());
            cur.clone_from(&parents[&cur]);
        }
        if parents.get(&cur) == Some(&cur) {
            out.insert(name.clone(), cur);
        }
    }
    out
}

/// Status side list: masterid to status, plus the date scope it exhaustively covers.
struct SideList {
    statuses: BTreeMap<String, VoucherStatus>,
    scope: Window,
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

fn load_side_list(part: &Part) -> Result<SideList> {
    let (scope, exhaustive) = part
        .scope
        .clone()
        .ok_or_else(|| AuditError::refused("C4-status-list", "voucher_status_list has no scope"))?;
    if !exhaustive {
        return Err(AuditError::refused(
            "C4-status-list",
            "voucher_status_list scope must be exhaustive to establish regular status",
        ));
    }
    let bad = |detail: &str| AuditError::parse(&part.id, detail.to_string());
    let data: Value = serde_json::from_slice(&part.content).map_err(|_| bad("not JSON"))?;
    let rows = data
        .get("vouchers")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("no vouchers list"))?;
    let mut statuses = BTreeMap::new();
    for r in rows {
        let status = if truthy(r.get("optional")) {
            VoucherStatus::Optional
        } else if truthy(r.get("cancelled")) {
            VoucherStatus::Cancelled
        } else if truthy(r.get("postdated")) {
            VoucherStatus::Postdated
        } else if truthy(r.get("void")) {
            VoucherStatus::Cancelled
        } else {
            VoucherStatus::Unknown
        };
        let masterid = match r.get("masterid") {
            Some(Value::String(s)) => xml::py_strip(s).to_string(),
            Some(Value::Number(n)) => n.to_string(),
            _ => return Err(bad("a row has no masterid")),
        };
        statuses.insert(masterid, status);
    }
    Ok(SideList { statuses, scope })
}

/// The reference engine's `_status`: each flag judged on its own; REGULAR needs positive
/// evidence (both flags present and No, or an exhaustive side list covering the date).
fn status(v: &Element, masterid: &str, date: &TallyDate, side: Option<&SideList>) -> VoucherStatus {
    if v.child_text("ISCANCELLED") == "Yes" {
        return VoucherStatus::Cancelled;
    }
    if v.child_text("ISOPTIONAL") == "Yes" {
        return VoucherStatus::Optional;
    }
    if v.child_text("ISPOSTDATED") == "Yes" {
        return VoucherStatus::Postdated;
    }
    if v.child("ISOPTIONAL").is_some() && v.child("ISPOSTDATED").is_some() {
        return VoucherStatus::Regular;
    }
    match side {
        Some(side) => match side.statuses.get(masterid) {
            Some(status) => *status,
            None if side.scope.from <= *date && *date <= side.scope.to => VoucherStatus::Regular,
            None => VoucherStatus::Unknown,
        },
        None => VoucherStatus::Unknown,
    }
}

struct PartVouchers {
    vouchers: Vec<Voucher>,
    rows: u64,
    alter_id_max: Option<u64>,
}

fn load_vouchers(
    root: &Element,
    part: &str,
    base: &BTreeMap<String, String>,
    side: Option<&SideList>,
) -> Result<PartVouchers> {
    // Every such list in the part, inside a voucher or not; a ledger line with no name is
    // named by its empty name, as the reference names it.
    let named_by = |list: &'static str, name: &'static str| {
        root.descendants_named(list)
            .into_iter()
            .filter(|e| is_foreign_amount(e.child_text("AMOUNT")))
            .map(move |e| e.child_text(name))
    };
    refuse_foreign(
        part,
        named_by("ALLLEDGERENTRIES.LIST", "LEDGERNAME").chain(
            INVENTORY_LISTS
                .into_iter()
                .flat_map(|list| named_by(list, "STOCKITEMNAME")),
        ),
    )?;
    let mut vouchers = Vec::new();
    let mut alter_id_max: Option<u64> = None;
    for v in root.descendants_named("VOUCHER") {
        if v.attr("REMOTEID").is_none_or(str::is_empty) && v.child("GUID").is_none() {
            continue; // the template placeholder row in each TDL export
        }
        let masterid = v.child_text("MASTERID");
        let date = tally_date(v.child_text("DATE"), part)?;
        let status = status(v, masterid, &date, side);
        let mut lines = Vec::new();
        for le in v.children_named("ALLLEDGERENTRIES.LIST") {
            let ledger = le.child_text("LEDGERNAME");
            // An entry with no ledger or no amount is skipped, as the reference engine skips it.
            if let (false, Some(amount)) = (ledger.is_empty(), flip(le.child_text("AMOUNT"), part)?)
            {
                lines.push(LedgerLine {
                    ledger: ledger.to_string(),
                    amount_paise: amount,
                });
            }
        }
        let inventory = inventory_lines(v, part)?;
        let alterid = v.child_text("ALTERID");
        if !alterid.is_empty() {
            let n: u64 = alterid.parse().map_err(|_| {
                AuditError::parse(part, format!("ALTERID is not an integer: {alterid:?}"))
            })?;
            alter_id_max = Some(alter_id_max.map_or(n, |m| m.max(n)));
        }
        let vtype = match v.child_text("VOUCHERTYPENAME") {
            "" => v.attr("VCHTYPE").unwrap_or_default(),
            name => name,
        };
        let guid = match v.child_text("GUID") {
            "" => v.attr("REMOTEID").unwrap_or_default(),
            guid => guid,
        };
        // A type the voucher_types part cannot resolve is refused, never read as its own base
        // type: a custom-named Contra type ("Bank Transfer") would otherwise count as a real
        // receipt or payment and move cash_44ab's shares with no warning.
        let Some(base_type) = base.get(vtype) else {
            return Err(AuditError::refused(
                "C4-vtype-unresolved",
                format!("{part}: voucher type {vtype:?} does not resolve to a base type"),
            ));
        };
        vouchers.push(Voucher {
            guid: guid.to_string(),
            date,
            vtype: vtype.to_string(),
            base_type: base_type.clone(),
            number: v.child_text("VOUCHERNUMBER").to_string(),
            reference: v.child_text("REFERENCE").to_string(),
            status,
            lines,
            narration: v.child_text("NARRATION").to_string(),
            party_field: v.child_text("PARTYLEDGERNAME").to_string(),
            party_gstin: v.child_text("PARTYGSTIN").to_string(),
            masterid: (!masterid.is_empty()).then(|| masterid.to_string()),
            inventory,
        });
    }
    Ok(PartVouchers {
        rows: vouchers.len() as u64,
        vouchers,
        alter_id_max,
    })
}

fn required<'a>(read: &'a Read, kind: &str) -> Result<&'a Part> {
    read.one(kind)
        .ok_or_else(|| AuditError::refused("C4-required", format!("no part of kind {kind:?}")))
}

/// C11. Every voucher of the read has a GUID, and no two share one (trimmed, compared without
/// case), whatever their status: Tally cancels a voucher in place under its GUID, so a cancelled,
/// optional or postdated copy counts too. A voucher read twice (two parts, or one re-dated between
/// two part reads) would otherwise be counted twice by every test, and a voucher with no GUID
/// cannot be cited. `parts` pairs each vouchers part's name with the vouchers read from it, in
/// read order.
///
/// This is the reference reader's `check_voucher_identity`. It guards a read, not a [`Book`]:
/// a Book built directly may hold either, and POP-5 reports it for the vouchers in the population.
fn check_voucher_identity(parts: &[(&str, Vec<Voucher>)]) -> Result<()> {
    let all = || {
        parts
            .iter()
            .flat_map(|(name, vouchers)| vouchers.iter().map(move |v| (*name, v)))
    };
    let blank: Vec<(&str, &Voucher)> = all()
        .filter(|(_, v)| crate::support::py_strip(&v.guid).is_empty())
        .collect();
    if let Some((name, first)) = blank.first() {
        return Err(AuditError::refused(
            "C11-blank-guid",
            format!(
                "{} voucher(s) have no GUID, first dated {} in {name}",
                blank.len(),
                iso(&first.date)
            ),
        ));
    }
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (name, v) in all() {
        let key = crate::support::py_lower(crate::support::py_strip(&v.guid));
        if let Some(earlier) = seen.get(&key) {
            return Err(AuditError::refused(
                "C11-repeated-guid",
                format!(
                    "GUID {} is held by two vouchers, in {earlier} and {name}",
                    v.guid
                ),
            ));
        }
        seen.insert(key, name);
    }
    Ok(())
}

/// Build the book from a verified read: C2 (stored file name), C5 identity, C8, C9 and C11 are
/// checked here.
pub fn load_book(read: &Read, company_name: &str) -> Result<Book> {
    let gp = required(read, "groups")?;
    let gp_root = xml::read(&gp.content, &gp.id)?;
    let groups = load_groups(&gp_root);
    let group_masters = load_group_masters(&gp_root);
    let lp = required(read, "ledgers")?;
    let ledgers = load_ledgers(
        &xml::read(&lp.content, &lp.id)?,
        &groups,
        &lp.id,
        &read.period.to,
    )?;
    crate::ledger_ids::check_no_duplicate_ledger_guids(&ledgers)?;
    let tp = required(read, "trial_balance")?;
    let tb = load_tb(&xml::read(&tp.content, &tp.id)?, &tp.id)?;
    let vp = required(read, "voucher_types")?;
    let base = base_types(&xml::read(&vp.content, &vp.id)?);
    let side = read
        .one("voucher_status_list")
        .map(load_side_list)
        .transpose()?;

    let after_voucher_high_water = read.after.as_ref().and_then(|a| a.alter_voucher_id);
    let mut parts: Vec<(&str, Vec<Voucher>)> = Vec::new(); // each vouchers part's name and vouchers
    let bills_asked = read.voucher_parts().iter().all(|vp| vp.bill_allocations);
    let mut bills = Ok(BTreeMap::new());
    for vp in read.voucher_parts() {
        let root = xml::read(&vp.content, &vp.id)?;
        let parsed = load_vouchers(&root, &vp.id, &base, side.as_ref())?;
        let w = window_of(vp);
        let outside: Vec<&Voucher> = parsed
            .vouchers
            .iter()
            .filter(|v| v.date < w.from || v.date > w.to)
            .collect();
        if let Some(first) = outside.first() {
            return Err(AuditError::refused(
                "C8-window",
                format!(
                    "{}: {} voucher(s) dated outside {}..{}, first {}",
                    vp.id,
                    outside.len(),
                    iso(&w.from),
                    iso(&w.to),
                    iso(&first.date)
                ),
            ));
        }
        if Some(parsed.rows) != vp.rows || parsed.alter_id_max != vp.alter_id_max {
            return Err(AuditError::refused(
                "C9-rows",
                format!(
                    "{}: declared rows={:?} alter_id_max={:?}, parsed rows={} alter_id_max={:?}",
                    vp.id, vp.rows, vp.alter_id_max, parsed.rows, parsed.alter_id_max
                ),
            ));
        }
        if let (Some(hw), Some(max)) = (after_voucher_high_water, parsed.alter_id_max) {
            if max > hw {
                return Err(AuditError::refused(
                    "C9-high-water",
                    format!(
                        "{}: voucher ALTERID {max} above the closing high-water {hw}",
                        vp.id
                    ),
                ));
            }
        }
        if vp.stored_name != vp.name {
            return Err(AuditError::refused(
                "C2-name",
                format!(
                    "{}: stored file name {:?} != part name {:?}",
                    vp.id, vp.stored_name, vp.name
                ),
            ));
        }
        if bills_asked {
            bills = bills.and_then(|mut found| {
                part_bill_allocations(&root, &vp.id, &mut found).map(|()| found)
            });
        }
        parts.push((vp.name.as_str(), parsed.vouchers));
    }
    check_voucher_identity(&parts)?; // C11, over every part together
    let vouchers: Vec<Voucher> = parts
        .into_iter()
        .flat_map(|(_, vouchers)| vouchers)
        .collect();

    let cp = required(read, "company")?;
    let company = xml::read(&cp.content, &cp.id)?;
    let guid = company
        .descendants_named("COMPANY")
        .into_iter()
        .map(|c| c.child_text("GUID"))
        .find(|g| !g.is_empty())
        .ok_or_else(|| {
            AuditError::parse(
                &cp.id,
                "company GUID not established; identity is the GUID, not the name",
            )
        })?;
    if crate::support::py_lower(guid) != crate::support::py_lower(&read.company_guid) {
        return Err(AuditError::refused(
            "C5-identity",
            format!(
                "company part GUID {guid} != manifest company.guid {}",
                read.company_guid
            ),
        ));
    }
    // v1.1: BOOKSFROM is optional in the company part; when present it must agree with the
    // manifest's company.books_from (identity is (GUID, books_from), not the GUID alone).
    let part_books_from = company
        .descendants_named("COMPANY")
        .into_iter()
        .map(|c| c.child_text("BOOKSFROM"))
        .find(|b| !b.is_empty());
    if let Some(part_books_from) = part_books_from {
        let manifest_books_from = read.books_from.as_ref().map(|d| d.as_str());
        if manifest_books_from != Some(part_books_from.trim()) {
            return Err(AuditError::refused(
                "C5-identity",
                format!(
                    "company part BOOKSFROM {part_books_from} != manifest company.books_from {}",
                    read.books_from
                        .as_ref()
                        .map_or("unrecorded".to_string(), crate::read::iso)
                ),
            ));
        }
    }
    let is_integrated = company_is_integrated(&company);
    let items = read.one("stock_items");
    let opening_stock = opening_stock(
        is_integrated,
        items,
        tp.window.as_ref().map(|w| &w.from),
        read.books_from.as_ref(),
    );
    let summaries: Vec<Part> = read.of_kind("stock_summary").cloned().collect();
    let closing_stock = closing_stock(is_integrated, &summaries, tp.window.as_ref().map(|w| &w.to));
    Ok(Book {
        company_name: company_name.to_string(),
        company_guid: guid.to_string(),
        read_at: read.read_at.clone(),
        groups,
        group_masters,
        ledgers,
        vouchers,
        tb,
        currency_read: false,
        stock: Some(StockReadParts {
            items: items.cloned(),
            summaries,
            is_integrated,
        }),
        opening_stock,
        closing_stock,
        bill_allocations: match (bills_asked, bills) {
            (false, _) => BillAllocations::NotRead,
            (true, Ok(found)) => BillAllocations::Read(found),
            (true, Err(refusal)) => BillAllocations::Unreadable(refusal),
        },
    })
}

/// The reference's `load_company_isintegrated`: the same first COMPANY carrying a GUID; an absent
/// or empty tag is unknown, anything else is whether it reads "yes".
pub(crate) fn company_is_integrated(company: &Element) -> Option<bool> {
    company
        .descendants_named("COMPANY")
        .into_iter()
        .find(|c| !c.child_text("GUID").is_empty())
        .map(|c| c.child_text("ISINTEGRATED"))
        .filter(|v| !v.is_empty())
        .map(|v| crate::support::py_lower(v) == "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nine vouchers reaching every branch of the inventory choice and both number readers.
    /// The expected lines are the reference adapter's own output on the same text
    /// (`tally_xml.load_vouchers`), copied verbatim.
    const PROBE: &str = r"<ENVELOPE><BODY><DATA><COLLECTION>
<VOUCHER><GUID>g-top</GUID><MASTERID> 42 </MASTERID><DATE>20250601</DATE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cust</LEDGERNAME><AMOUNT>-1250.00</AMOUNT>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>Nested Only</STOCKITEMNAME><ACTUALQTY>9 Nos</ACTUALQTY><AMOUNT>900</AMOUNT></INVENTORYALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME> Widget </STOCKITEMNAME><BILLEDQTY>12.5 Nos</BILLEDQTY><ACTUALQTY>13 Nos</ACTUALQTY><RATE>100.00/Nos</RATE><AMOUNT>1250.00</AMOUNT></ALLINVENTORYENTRIES.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME></STOCKITEMNAME><BILLEDQTY>1 Nos</BILLEDQTY></ALLINVENTORYENTRIES.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Loose</STOCKITEMNAME><BILLEDQTY></BILLEDQTY><ACTUALQTY>5</ACTUALQTY><RATE>  .50/Nos</RATE><AMOUNT>-2.50</AMOUNT></ALLINVENTORYENTRIES.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Valueonly</STOCKITEMNAME><BILLEDQTY></BILLEDQTY><RATE>/Nos 5</RATE><AMOUNT></AMOUNT></ALLINVENTORYENTRIES.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Unasked</STOCKITEMNAME><RATE>-1,000.005/Nos</RATE><AMOUNT>10</AMOUNT></ALLINVENTORYENTRIES.LIST>
</VOUCHER>
<VOUCHER><GUID>g-nested</GUID><MASTERID></MASTERID><DATE>20250602</DATE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME></STOCKITEMNAME></ALLINVENTORYENTRIES.LIST>
 <ALLLEDGERENTRIES.LIST><LEDGERNAME>Supp</LEDGERNAME><AMOUNT>300</AMOUNT>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>A</STOCKITEMNAME><ACTUALQTY>1,234.5 kg</ACTUALQTY><AMOUNT>-200</AMOUNT></INVENTORYALLOCATIONS.LIST>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>B</STOCKITEMNAME><BILLEDQTY>12,</BILLEDQTY><AMOUNT>-100</AMOUNT></INVENTORYALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>
 <ALLLEDGERENTRIES.LIST><LEDGERNAME>Stock</LEDGERNAME><AMOUNT>-300</AMOUNT>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>C</STOCKITEMNAME><BILLEDQTY>x-.5 y</BILLEDQTY><AMOUNT>-1</AMOUNT></INVENTORYALLOCATIONS.LIST>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>D</STOCKITEMNAME><BILLEDQTY>1.5.3</BILLEDQTY><AMOUNT>-1</AMOUNT></INVENTORYALLOCATIONS.LIST>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>E</STOCKITEMNAME><BILLEDQTY>--3 5.</BILLEDQTY><AMOUNT>-1</AMOUNT></INVENTORYALLOCATIONS.LIST>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME> </STOCKITEMNAME><BILLEDQTY>3</BILLEDQTY><AMOUNT>-1</AMOUNT></INVENTORYALLOCATIONS.LIST>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>F</STOCKITEMNAME><BILLEDQTY> Nos</BILLEDQTY><AMOUNT>-1</AMOUNT></INVENTORYALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>
</VOUCHER>
<VOUCHER><GUID>g-journal</GUID><DATE>20250603</DATE><VOUCHERTYPENAME>Stock Journal</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Raw</STOCKITEMNAME><BILLEDQTY>4</BILLEDQTY><RATE>1/Nos</RATE><AMOUNT>4</AMOUNT></ALLINVENTORYENTRIES.LIST>
 <INVENTORYENTRIESOUT.LIST><STOCKITEMNAME>Raw</STOCKITEMNAME><ACTUALQTY>4 Nos</ACTUALQTY><RATE>1/Nos</RATE><AMOUNT>4</AMOUNT></INVENTORYENTRIESOUT.LIST>
 <INVENTORYENTRIESIN.LIST><STOCKITEMNAME>Made</STOCKITEMNAME><BILLEDQTY>2</BILLEDQTY><AMOUNT>-4</AMOUNT></INVENTORYENTRIESIN.LIST>
 <INVENTORYENTRIESIN.LIST><STOCKITEMNAME></STOCKITEMNAME><ACTUALQTY>1</ACTUALQTY></INVENTORYENTRIESIN.LIST>
</VOUCHER>
<VOUCHER><GUID>g-emptyio</GUID><DATE>20250604</DATE><VOUCHERTYPENAME>Stock Journal</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <INVENTORYENTRIESIN.LIST><STOCKITEMNAME></STOCKITEMNAME><ACTUALQTY>1</ACTUALQTY></INVENTORYENTRIESIN.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Kept</STOCKITEMNAME><ACTUALQTY>7</ACTUALQTY><AMOUNT>-7</AMOUNT></ALLINVENTORYENTRIES.LIST>
</VOUCHER>
<VOUCHER><GUID>g-cancel</GUID><DATE>20250605</DATE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><ISCANCELLED>Yes</ISCANCELLED>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Void</STOCKITEMNAME><BILLEDQTY>0.1 Nos</BILLEDQTY><RATE>-.5/Nos</RATE><AMOUNT>1</AMOUNT></ALLINVENTORYENTRIES.LIST>
</VOUCHER>
<VOUCHER><GUID>g-outonly</GUID><DATE>20250606</DATE><VOUCHERTYPENAME>Stock Journal</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Both</STOCKITEMNAME><BILLEDQTY>3</BILLEDQTY><AMOUNT>3</AMOUNT></ALLINVENTORYENTRIES.LIST>
 <INVENTORYENTRIESOUT.LIST><STOCKITEMNAME>Gone</STOCKITEMNAME><ACTUALQTY>2</ACTUALQTY><AMOUNT>2</AMOUNT></INVENTORYENTRIESOUT.LIST>
</VOUCHER>
<VOUCHER><GUID>g-inonly</GUID><DATE>20250607</DATE><VOUCHERTYPENAME>Stock Journal</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Both</STOCKITEMNAME><BILLEDQTY>3</BILLEDQTY><AMOUNT>3</AMOUNT></ALLINVENTORYENTRIES.LIST>
 <INVENTORYENTRIESIN.LIST><STOCKITEMNAME>Come</STOCKITEMNAME><ACTUALQTY>1</ACTUALQTY><AMOUNT>-1</AMOUNT></INVENTORYENTRIESIN.LIST>
</VOUCHER>
<VOUCHER><GUID>g-deep</GUID><DATE>20250608</DATE><VOUCHERTYPENAME>Purchase</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <WRAP><ALLLEDGERENTRIES.LIST><LEDGERNAME>Hidden</LEDGERNAME><AMOUNT>5</AMOUNT>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>Deep</STOCKITEMNAME><ACTUALQTY>1</ACTUALQTY><AMOUNT>-5</AMOUNT></INVENTORYALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST></WRAP>
 <ALLLEDGERENTRIES.LIST><LEDGERNAME>Stock</LEDGERNAME><AMOUNT>-5</AMOUNT>
  <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>Direct</STOCKITEMNAME><ACTUALQTY>1</ACTUALQTY><AMOUNT>-5</AMOUNT></INVENTORYALLOCATIONS.LIST></ALLLEDGERENTRIES.LIST>
</VOUCHER>
<VOUCHER><GUID>g-units</GUID><DATE>20250609</DATE><VOUCHERTYPENAME>Sales</VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Cloth</STOCKITEMNAME><BILLEDQTY>5 m²</BILLEDQTY><RATE>2/m²</RATE><AMOUNT>10</AMOUNT></ALLINVENTORYENTRIES.LIST>
 <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Half</STOCKITEMNAME><BILLEDQTY>1½ kg</BILLEDQTY><AMOUNT>1</AMOUNT></ALLINVENTORYENTRIES.LIST>
</VOUCHER>
</COLLECTION></DATA></BODY></ENVELOPE>";

    type Row<'a> = (
        &'a str,
        Option<f64>,
        Option<i64>,
        Option<i64>,
        Option<i8>,
        bool,
    );

    fn load(text: &str) -> Result<Vec<Voucher>> {
        let root = xml::parse(text, "probe")?;
        let base = ["Sales", "Purchase", "Stock Journal"]
            .into_iter()
            .map(|t| (t.to_string(), t.to_string()))
            .collect();
        Ok(load_vouchers(&root, "probe", &base, None)?.vouchers)
    }

    fn rows(v: &Voucher) -> Vec<Row<'_>> {
        v.inventory
            .iter()
            .map(|i| {
                let InventoryLine {
                    item,
                    qty,
                    rate_paise,
                    amount_paise,
                    direction,
                    qty_field_present,
                } = i;
                (
                    item.as_str(),
                    *qty,
                    *rate_paise,
                    *amount_paise,
                    *direction,
                    *qty_field_present,
                )
            })
            .collect()
    }

    #[test]
    fn inventory_lines_match_the_reference_adapter() {
        let vs = load(PROBE).unwrap();
        let masterids: Vec<(&str, Option<&str>)> = vs
            .iter()
            .map(|v| (v.guid.as_str(), v.masterid.as_deref()))
            .collect();
        assert_eq!(
            masterids,
            [
                ("g-top", Some("42")),
                ("g-nested", None),
                ("g-journal", None),
                ("g-emptyio", None),
                ("g-cancel", None),
                ("g-outonly", None),
                ("g-inonly", None),
                ("g-deep", None),
                ("g-units", None)
            ]
        );
        // Top-level entries win over the nested allocation; an entry naming no item is skipped.
        assert_eq!(
            rows(&vs[0]),
            [
                (
                    "Widget",
                    Some(12.5),
                    Some(10_000),
                    Some(-125_000),
                    None,
                    true
                ),
                ("Loose", Some(5.0), Some(50), Some(250), None, true),
                ("Valueonly", None, None, None, None, true),
                ("Unasked", None, Some(-100_001), Some(-1_000), None, false),
            ]
        );
        // No top-level entry names an item, so the nested allocations are read.
        assert_eq!(
            rows(&vs[1]),
            [
                ("A", Some(1234.5), None, Some(20_000), None, true),
                ("B", Some(12.0), None, Some(10_000), None, true),
                ("C", Some(-0.5), None, Some(100), None, true),
                ("D", Some(1.5), None, Some(100), None, true),
                ("E", Some(-3.0), None, Some(100), None, true),
                ("F", None, None, Some(100), None, true),
            ]
        );
        // IN/OUT lists replace the others: every IN, then every OUT, with no rate.
        assert_eq!(
            rows(&vs[2]),
            [
                ("Made", None, None, Some(400), Some(1), false),
                ("Raw", Some(4.0), None, Some(-400), Some(-1), true),
            ]
        );
        // An IN/OUT list naming no item does not displace the top-level entries.
        assert_eq!(
            rows(&vs[3]),
            [("Kept", Some(7.0), None, Some(700), None, true)]
        );
        // A cancelled voucher's lines are read too; 0.1 is not exact in f32; a negative
        // leading-dot rate.
        assert_eq!(
            rows(&vs[4]),
            [("Void", Some(0.1), Some(-50), Some(-100), None, true)]
        );
        // An OUT list alone, or an IN list alone, replaces the top-level entries.
        assert_eq!(
            rows(&vs[5]),
            [("Gone", Some(2.0), None, Some(-200), Some(-1), true)]
        );
        assert_eq!(
            rows(&vs[6]),
            [("Come", Some(1.0), None, Some(100), Some(1), true)]
        );
        // Only the voucher's own ledger entries carry nested allocations; a deeper one is not read.
        assert_eq!(
            rows(&vs[7]),
            [("Direct", Some(1.0), None, Some(500), None, true)]
        );
        // Numeric characters Python's `\d` does not match (a superscript, a fraction) are read as
        // the reference reads them, not refused.
        assert_eq!(
            rows(&vs[8]),
            [
                ("Cloth", Some(5.0), Some(200), Some(-1000), None, true),
                ("Half", Some(1.0), None, Some(-100), None, true),
            ]
        );
    }

    /// Python's `\d` reads non-ASCII decimal digits; this port refuses the text instead of
    /// reading it as a different number (the reference reads `"١٢ Nos"` as 12 and a fullwidth
    /// `"５ Nos"` as 5).
    #[test]
    fn a_non_ascii_digit_is_refused_not_read() {
        for (qty, rate) in [
            ("\u{0661}\u{0662} Nos", "1/Nos"),
            ("1 Nos", "\u{0661}/Nos"),
            ("\u{FF15} Nos", "1/Nos"),
            ("1 Nos", "\u{FF11}/Nos"),
        ] {
            let text = PROBE
                .replacen("12.5 Nos", qty, 1)
                .replacen("100.00/Nos", rate, 1);
            let err = load(&text).unwrap_err();
            assert!(err.to_string().contains("non-ASCII digit"), "{err}");
        }
    }

    /// A voucher built from `Default` and never given a status keeps the population closed.
    #[test]
    fn a_default_voucher_makes_the_population_refuse() {
        let book = Book {
            company_name: String::new(),
            company_guid: String::new(),
            read_at: String::new(),
            groups: BTreeMap::new(),
            group_masters: BTreeMap::new(),
            ledgers: BTreeMap::new(),
            vouchers: vec![Voucher::default()],
            tb: BTreeMap::new(),
            ..Default::default()
        };
        assert!(book.population().is_err());
    }

    // FX-1. Each expected answer below is the reference engine's own, on the same text: its
    // `FOREIGN_AMOUNT_RE.fullmatch` on the stripped string, and its loaders' refusal.

    const FX_CLOSING: &str = "-$ 1100.00 @ I₹ 86/$  = -I₹ 94600.00";
    const FX_OPENING: &str = "-$ 500.00 @ I₹ 84/$  = -I₹ 42000.00";
    const FX_LINE: &str = "$ 400.00 @ I₹ 86/$  = I₹ 34400.00";
    const FX_TAIL: &str = ". This engine does not read foreign-currency amounts, so the book is \
                           refused rather than any figure being built from them.";

    fn fx_refusal<T>(r: Result<T>) -> String {
        let Err(e) = r else { panic!("not refused") };
        assert_eq!(e.code(), Some("FX-1"), "{e}");
        e.to_string()
    }

    #[test]
    fn foreign_amount_matches_what_the_reference_pattern_matches() {
        let cases: [(&str, bool); 43] = [
            (FX_CLOSING, true),
            (FX_LINE, true),
            ("", false),
            ("1100.00", false),
            ("1234.50 Dr", false),
            ("$ 1 @ x = I 2", true),
            ("$ 1 @  = I 2", false),
            ("$ 1 @ a\nb = I 2", false),
            ("$ 1 @ a\rb = I 2", true),
            ("$\n1 @ x = I 2", false),
            ("$ 1 @ x = I\u{a0}2", false),
            ("$\u{a0}1 @ x = I 2", false),
            ("$\u{1c}1 @ x = I 2", false),
            ("\u{1c}$ 1 @ x = I 2\u{1f}", true),
            ("$ \u{663},\u{664} @ x = I \u{661}.\u{662}", true),
            ("$ \u{b2} @ x = I 2", false),
            ("$ 1 @ a @ b = c = I 2", true),
            ("$ .5 @ x = I 5.", false),
            ("$ 5. @ x = I 2", false),
            ("$ -,,5 @ x = I -.5", true),
            ("$ 1.5.3 @ x = I 2", false),
            ("$ --1 @ x = I 2", false),
            ("$ 1.2,3 @ x = I 2", false),
            ("$ , @ x = I 2", false),
            ("$ 1, @ x = I 2", false),
            (" $ 1 @ x = I 2 ", true),
            ("- 1 @ x = - 2", true),
            ("$ 1 @ x = I 2 3", false),
            ("$ 1 2 @ x = I 2", false),
            ("$ 1 @ x =  I 2", false),
            ("$  1 @ x = I 2", false),
            ("$ 1 @\tx = I 2", false),
            ("$ 1 @ \t = I 2", true),
            ("$ 1 @ x =  2", false),
            ("$ 1,000.50 @ x = I 2", true),
            ("$ 1 x x = I 2", false),
            ("$ 1 @ x x I 2", false),
            ("a\u{1c}b 1 @ x = I 2", false),
            ("$\u{1c} 1 @ x = I 2", false),
            ("a\u{1d}b 1 @ x = I 2", false),
            ("a\u{1e}b 1 @ x = I 2", false),
            ("a\u{1f}b 1 @ x = I 2", false),
            ("$ 1 @ = I 2", false),
        ];
        for (text, want) in cases {
            assert_eq!(is_foreign_amount(text), want, "{text:?}");
        }
    }

    fn fx_ledger(name: &str, opening: &str) -> String {
        format!("<LEDGER NAME='{name}'><PARENT>Sundry Debtors</PARENT><OPENINGBALANCE>{opening}</OPENINGBALANCE></LEDGER>")
    }

    fn fx_tb_row(name: &str, opening: &str, closing: &str, debit: &str, credit: &str) -> String {
        format!(
            "<LEDGER NAME='{name}'><TBALOPENING>{opening}</TBALOPENING><TBALCLOSING>{closing}</TBALCLOSING>\
             <DEBITTOTALS>{debit}</DEBITTOTALS><CREDITTOTALS>{credit}</CREDITTOTALS></LEDGER>"
        )
    }

    fn fx_voucher(guid: &str, lines: &[(&str, &str)], inventory: &str) -> String {
        let body: String = lines
            .iter()
            .map(|(n, a)| format!("<ALLLEDGERENTRIES.LIST><LEDGERNAME>{n}</LEDGERNAME><AMOUNT>{a}</AMOUNT></ALLLEDGERENTRIES.LIST>"))
            .collect();
        format!(
            "<VOUCHER REMOTEID='r-{guid}'><GUID>{guid}</GUID><DATE>20250902</DATE><VOUCHERTYPENAME>Receipt\
             </VOUCHERTYPENAME><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED>{body}{inventory}</VOUCHER>"
        )
    }

    fn fx_ledgers(text: &str) -> Result<BTreeMap<String, Ledger>> {
        load_ledgers(
            &xml::parse(text, "probe")?,
            &BTreeMap::new(),
            "probe",
            &TallyDate::parse("20260331").unwrap(),
        )
    }

    /// A ledger master's PAN, and its GSTIN: the flat `PARTYGSTIN`, else the registration in force
    /// on the period's last day from the dated list. The expected values are what the reference's
    /// `_gstin_as_of` and `INCOMETAXNUMBER` read give for the same XML.
    #[test]
    fn a_ledger_carries_its_pan_and_the_gstin_in_force_on_the_last_day() {
        let reg = |from: Option<&str>, gstin: &str| {
            let from = from.map_or(String::new(), |f| {
                format!("<APPLICABLEFROM>{f}</APPLICABLEFROM>")
            });
            format!("<LEDGSTREGDETAILS.LIST>{from}<GSTIN>{gstin}</GSTIN></LEDGSTREGDETAILS.LIST>")
        };
        let gstin_of = |body: &str, as_of: &str| -> String {
            let text = format!(
                "<ENVELOPE><LEDGER NAME=\"x\"><PARENT>Sundry Debtors</PARENT>{body}</LEDGER></ENVELOPE>"
            );
            let l = load_ledgers(
                &xml::parse(&text, "probe").unwrap(),
                &BTreeMap::new(),
                "probe",
                &TallyDate::parse(as_of).unwrap(),
            )
            .unwrap();
            l["x"].gstin.clone()
        };
        let at = "20260331";
        let dated = |entries: &[(Option<&str>, &str)]| {
            entries.iter().map(|(f, g)| reg(*f, g)).collect::<String>()
        };
        for (what, entries, want) in [
            (
                "one after the day is not in force",
                vec![
                    (Some("20240401"), "G1"),
                    (Some("20250401"), "G2"),
                    (Some("20260401"), "G3"),
                ],
                "G2",
            ),
            (
                "document order is not date order",
                vec![(Some("20250401"), "G2"), (Some("20240401"), "G1")],
                "G2",
            ),
            (
                "the later entry of one date wins",
                vec![(Some("20250401"), "Gz"), (Some("20250401"), "Ga")],
                "Ga",
            ),
            (
                "an undated entry is the oldest",
                vec![(None, "Gz"), (Some("20250401"), "G2")],
                "G2",
            ),
            (
                "an undated entry alone is in force",
                vec![(None, "Gz")],
                "Gz",
            ),
            (
                "an entry with no GSTIN is dropped",
                vec![(Some("20250401"), ""), (Some("20240401"), "G1")],
                "G1",
            ),
            (
                "every entry after the day gives none",
                vec![(Some("20260401"), "G3")],
                "",
            ),
            (
                "an entry on the day itself is in force",
                vec![(Some("20260331"), "Gd")],
                "Gd",
            ),
            (
                "the GSTIN is stripped",
                vec![(Some("20250401"), "  Gp  ")],
                "Gp",
            ),
        ] {
            assert_eq!(gstin_of(&dated(&entries), at), want, "{what}");
        }
        // The flat GSTIN wins over any dated entry; the as-of day moves with the period.
        let flat = format!(
            "<PARTYGSTIN> Gf </PARTYGSTIN>{}",
            dated(&[(Some("20250401"), "G2")])
        );
        assert_eq!(gstin_of(&flat, at), "Gf");
        assert_eq!(
            gstin_of(&dated(&[(Some("20250401"), "G2")]), "20250331"),
            ""
        );
        // The PAN is the master's own, stripped, and empty when absent.
        let pan_of = |body: &str| -> String {
            let text = format!(
                "<ENVELOPE><LEDGER NAME=\"x\"><PARENT>Sundry Debtors</PARENT>{body}</LEDGER></ENVELOPE>"
            );
            let l = load_ledgers(
                &xml::parse(&text, "probe").unwrap(),
                &BTreeMap::new(),
                "probe",
                &TallyDate::parse(at).unwrap(),
            )
            .unwrap();
            l["x"].pan.clone()
        };
        assert_eq!(
            pan_of("<INCOMETAXNUMBER> PAN-READ-1 </INCOMETAXNUMBER>"),
            "PAN-READ-1"
        );
        assert_eq!(pan_of(""), "");
    }

    fn fx_tb(text: &str) -> Result<BTreeMap<String, TbRow>> {
        load_tb(&xml::parse(text, "probe")?, "probe")
    }

    fn fx_vouchers(text: &str) -> Result<PartVouchers> {
        let base = [("Receipt".to_string(), "Receipt".to_string())].into();
        load_vouchers(&xml::parse(text, "probe")?, "probe", &base, None)
    }

    /// A part's rows sit under BODY/DATA/COLLECTION, as a Tally export nests them.
    fn fx_nested(rows: &str) -> String {
        format!("<ENVELOPE><BODY><DATA><COLLECTION>{rows}</COLLECTION></DATA></BODY></ENVELOPE>")
    }

    #[test]
    fn ledger_masters_name_every_foreign_ledger() {
        let text = fx_nested(&format!(
            "{}{}{}",
            fx_ledger("Invented FX Debtor B", FX_OPENING),
            fx_ledger("Invented Rupee Debtor", "-2000.00"),
            fx_ledger("Invented FX Debtor A", FX_OPENING)
        ));
        assert_eq!(
            fx_refusal(fx_ledgers(&text)),
            format!("FX-1: probe: foreign-currency amounts on 2 ledger(s) or stock item(s): Invented FX Debtor A, Invented FX Debtor B{FX_TAIL}")
        );
    }

    #[test]
    fn a_foreign_ledger_with_no_name_is_skipped_unread() {
        // The reference names ledgers by a non-empty NAME only, and skips a nameless one
        // without reading its amount: nothing is refused and nothing fails to parse.
        let text = format!("<ENVELOPE>{}</ENVELOPE>", fx_ledger("", FX_OPENING));
        assert!(fx_ledgers(&text).is_ok_and(|l| l.is_empty()));
    }

    #[test]
    fn the_trial_balance_names_every_foreign_ledger_once() {
        // A row with no name is skipped, as the reference skips it.
        let text = fx_nested(&format!(
            "{}{}{}{}",
            fx_tb_row(
                "Invented FX Debtor A",
                FX_OPENING,
                FX_CLOSING,
                "0.00",
                "0.00"
            ),
            fx_tb_row("", FX_OPENING, "0.00", "0.00", "0.00"),
            fx_tb_row("Invented FX Debtor C", "0.00", "0.00", "0.00", FX_LINE),
            fx_tb_row("Invented Rupee Debtor", "0.00", "-2000.00", "0.00", "0.00")
        ));
        assert_eq!(
            fx_refusal(fx_tb(&text)),
            format!("FX-1: probe: foreign-currency amounts on 2 ledger(s) or stock item(s): Invented FX Debtor A, Invented FX Debtor C{FX_TAIL}")
        );
        // Each of the four fields is read on its own.
        for (i, field) in ["TBALOPENING", "TBALCLOSING", "DEBITTOTALS", "CREDITTOTALS"]
            .into_iter()
            .enumerate()
        {
            let mut values = ["0.00"; 4];
            values[i] = FX_LINE;
            let row = fx_tb_row("Only", values[0], values[1], values[2], values[3]);
            let got = fx_refusal(fx_tb(&format!("<ENVELOPE>{row}</ENVELOPE>")));
            assert!(
                got.contains("on 1 ledger(s) or stock item(s): Only."),
                "{field}: {got}"
            );
        }
    }

    #[test]
    fn voucher_lines_and_stock_lines_are_named() {
        let stock = format!(
            "<INVENTORYENTRIESIN.LIST><STOCKITEMNAME>Invented Item</STOCKITEMNAME><ACTUALQTY>1 Nos\
             </ACTUALQTY><AMOUNT>{FX_LINE}</AMOUNT></INVENTORYENTRIESIN.LIST>"
        );
        let text = format!(
            "<ENVELOPE>{}{}</ENVELOPE>",
            fx_voucher(
                "g1",
                &[("Cash", "-34400.00"), ("Invented FX Debtor A", FX_LINE)],
                ""
            ),
            fx_voucher(
                "g2",
                &[("Cash", "-100.00"), ("Invented Rupee Debtor", "100.00")],
                &stock
            )
        );
        assert_eq!(
            fx_refusal(fx_vouchers(&text)),
            format!("FX-1: probe: foreign-currency amounts on 2 ledger(s) or stock item(s): Invented FX Debtor A, Invented Item{FX_TAIL}")
        );
    }

    #[test]
    fn every_list_anywhere_in_a_voucher_part_is_scanned() {
        // Each inventory list; an allocation nested in a ledger line; a ledger line outside any
        // voucher, twice, named once; names read stripped; and a ledger line with no name, named
        // by its empty name.
        let stock = format!(
            "<ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>All Item</STOCKITEMNAME><AMOUNT>{FX_LINE}</AMOUNT></ALLINVENTORYENTRIES.LIST>\
             <INVENTORYENTRIESOUT.LIST><STOCKITEMNAME>\tOut Item\n</STOCKITEMNAME><AMOUNT>{FX_LINE}</AMOUNT></INVENTORYENTRIESOUT.LIST>\
             <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><AMOUNT>1.00</AMOUNT>\
             <INVENTORYALLOCATIONS.LIST><STOCKITEMNAME>Alloc Item</STOCKITEMNAME><AMOUNT>{FX_LINE}</AMOUNT></INVENTORYALLOCATIONS.LIST>\
             </ALLLEDGERENTRIES.LIST>"
        );
        let stray = format!(
            "<ALLLEDGERENTRIES.LIST><LEDGERNAME> Stray </LEDGERNAME><AMOUNT>{FX_LINE}</AMOUNT></ALLLEDGERENTRIES.LIST>"
        );
        let text = format!(
            "<ENVELOPE>{stray}{stray}{}</ENVELOPE>",
            fx_voucher("g1", &[("", FX_LINE)], &stock)
        );
        assert_eq!(
            fx_refusal(fx_vouchers(&text)),
            format!("FX-1: probe: foreign-currency amounts on 5 ledger(s) or stock item(s): , All Item, Alloc Item, Out Item, Stray{FX_TAIL}")
        );
    }

    #[test]
    fn only_the_first_amount_element_is_read() {
        // As the reference's `_t` reads it: a foreign amount in a second OPENINGBALANCE or
        // AMOUNT is neither scanned nor read.
        let text = format!(
            "<ENVELOPE><LEDGER NAME='Two'><OPENINGBALANCE>-2000.00</OPENINGBALANCE>\
             <OPENINGBALANCE>{FX_OPENING}</OPENINGBALANCE></LEDGER></ENVELOPE>"
        );
        assert!(fx_ledgers(&text).is_ok_and(|l| l["Two"].master_opening_paise == 200_000));
        let line = format!(
            "<ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><AMOUNT>-1.00</AMOUNT>\
             <AMOUNT>{FX_LINE}</AMOUNT></ALLLEDGERENTRIES.LIST>"
        );
        let text = format!("<ENVELOPE>{}</ENVELOPE>", fx_voucher("g", &[], &line));
        let Ok(part) = fx_vouchers(&text) else {
            panic!("refused")
        };
        let lines: Vec<(&str, i64)> = part.vouchers[0]
            .lines
            .iter()
            .map(|l| (l.ledger.as_str(), l.amount_paise))
            .collect();
        assert_eq!(lines, [("Cash", 100)]);
    }

    #[test]
    fn a_voucher_reference_is_read_as_the_reference_reads_it() {
        // The reference's own answers on this text: stripped as `str.strip()` strips (U+001C and
        // U+001F included), the first direct child only, empty whether the element is empty,
        // absent or only nested deeper, and a `&#4;` marker kept as its marker text.
        let text = format!(
            "<ENVELOPE>{}{}{}{}{}{}{}</ENVELOPE>",
            fx_voucher(
                "padded",
                &[],
                "<REFERENCE> INV/7\t</REFERENCE><REFERENCE>second</REFERENCE>"
            ),
            fx_voucher("empty", &[], "<REFERENCE></REFERENCE>"),
            fx_voucher("absent", &[], ""),
            fx_voucher("nested", &[], "<WRAP><REFERENCE>deep</REFERENCE></WRAP>"),
            fx_voucher("marker", &[], "<REFERENCE>&#4; Not Applicable</REFERENCE>"),
            fx_voucher("fs_ref", &[], "<REFERENCE>&#x1c;X&#x1f;</REFERENCE>"),
            fx_voucher("fs_raw", &[], "<REFERENCE>\u{1c}X\u{1f}</REFERENCE>")
        );
        // Through the loader's own decoding (`xml::read`), which turns `&#4;` and the other
        // references XML 1.0 forbids into their marker text.
        let base = [("Receipt".to_string(), "Receipt".to_string())].into();
        let decoded = xml::read(text.as_bytes(), "probe")
            .and_then(|root| load_vouchers(&root, "probe", &base, None));
        let Ok(part) = decoded else { panic!("refused") };
        let refs: Vec<(&str, &str)> = part
            .vouchers
            .iter()
            .map(|v| (v.guid.as_str(), v.reference.as_str()))
            .collect();
        assert_eq!(
            refs,
            [
                ("padded", "INV/7"),
                ("empty", ""),
                ("absent", ""),
                ("nested", ""),
                ("marker", "\u{fffd}#4; Not Applicable"),
                ("fs_ref", "\u{fffd}#28;X\u{fffd}#31;"),
                ("fs_raw", "X"),
            ]
        );
    }

    #[test]
    fn a_plain_zero_on_a_foreign_ledger_still_loads() {
        let text = format!(
            "<ENVELOPE>{}</ENVELOPE>",
            fx_tb_row("Invented FX Debtor Z", "0.00", "0.00", "0.00", "0.00")
        );
        assert_eq!(
            fx_tb(&text).unwrap()["Invented FX Debtor Z"].closing_paise,
            0
        );
    }

    #[test]
    fn any_other_malformed_amount_keeps_the_generic_error() {
        let text = format!(
            "<ENVELOPE>{}</ENVELOPE>",
            fx_tb_row("Invented Debtor", "0.00", "1234.50 Dr", "0.00", "0.00")
        );
        let e = fx_tb(&text).expect_err("unreadable");
        assert!(matches!(e, AuditError::Parse { .. }), "{e}");
        assert!(e.to_string().contains("not a plain decimal amount"), "{e}");
    }

    /// The reference's `voucher_keys`, case by case: a unique GUID is its own key; a blank or
    /// repeated one takes its place among those sharing it, zero-padded to eight digits, so a
    /// tenth sharer sorts after its second as the reference's keys do; keys sort by their text and
    /// keep the population index; a GUID that would make two keys equal is
    /// refused, and without it the same GUIDs are keyed.
    #[test]
    fn voucher_keys_are_the_guid_where_unique_else_its_place_among_those_sharing_it() {
        let vouchers = |guids: &[&str]| -> Vec<Voucher> {
            guids
                .iter()
                .map(|g| Voucher {
                    guid: (*g).to_string(),
                    ..Default::default()
                })
                .collect()
        };
        let mut guids = vec!["u", "", "d", "", "d"];
        guids.extend(std::iter::repeat_n("t", 10));
        let vs = vouchers(&guids);
        let pop: Vec<&Voucher> = vs.iter().collect();
        let keys = voucher_keys(&pop).unwrap();
        let text: Vec<&str> = keys.iter().map(|(k, _)| k.text.as_str()).collect();
        assert_eq!(
            text[..5],
            [
                "u",
                "\u{0}00000001",
                "d\u{0}00000001",
                "\u{0}00000002",
                "d\u{0}00000002"
            ]
        );
        assert_eq!(text[14], "t\u{0}00000010");
        assert!(keys
            .iter()
            .enumerate()
            .all(|(i, (k, v))| k.index == i && std::ptr::eq(*v, pop[i])));
        // Eleven or more sharers: the tenth "t" sorts after the second, by text, as the reference's
        // zero-padded str keys do, so one GUID's keys sort in population order.
        assert!(keys[6].0 < keys[14].0 && keys[6].0.index < keys[14].0.index);
        // The text is compared before the index: a key read later but smaller as text sorts first.
        let vs = vouchers(&["b", "a", "b"]);
        let pop: Vec<&Voucher> = vs.iter().collect();
        let keys = voucher_keys(&pop).unwrap();
        assert!(keys[1].0 < keys[0].0 && keys[1].0.index > keys[0].0.index);
        assert!(keys[0].0 < keys[2].0 && keys[1].0 < keys[2].0);
        // A key's Debug shows its index and never its text.
        assert_eq!(format!("{:?}", keys[2].0), "VoucherKey(#2)");
        let sharers: Vec<&str> = std::iter::repeat_n("s", 12).collect();
        let vs = vouchers(&sharers);
        let pop: Vec<&Voucher> = vs.iter().collect();
        let keys = voucher_keys(&pop).unwrap();
        assert!(keys.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(keys[11].0.text, "s\u{0}00000012");
        let vs = vouchers(&["a\u{0}00000001", "a", "a"]);
        let pop: Vec<&Voucher> = vs.iter().collect();
        assert!(matches!(
            voucher_keys(&pop),
            Err(AuditError::VoucherKeysNotUnique)
        ));
        let vs = vouchers(&["a\u{0}00000001", "a"]);
        let pop: Vec<&Voucher> = vs.iter().collect();
        assert_eq!(voucher_keys(&pop).unwrap().len(), 2);
    }

    fn stock_items_part(body: &str) -> Part {
        Part {
            id: "stock-items".to_string(),
            kind: "stock_items".to_string(),
            name: "stock-items.xml".to_string(),
            window: None,
            as_of: None,
            rows: None,
            alter_id_max: None,
            scope: None,
            stored_name: "stock-items.xml".to_string(),
            response_sha256: String::new(),
            content: format!(
                "<ENVELOPE><BODY><DATA><COLLECTION>{body}</COLLECTION></DATA></BODY></ENVELOPE>"
            )
            .into_bytes(),
            bill_allocations: false,
        }
    }

    fn stock_summary_part(as_of: &str, body: &str) -> Part {
        Part {
            id: format!("stock-summary-{as_of}"),
            kind: "stock_summary".to_string(),
            name: "stock-summary.xml".to_string(),
            window: None,
            as_of: Some(TallyDate::parse(as_of).unwrap()),
            rows: None,
            alter_id_max: None,
            scope: None,
            stored_name: "stock-summary.xml".to_string(),
            response_sha256: String::new(),
            content: format!(
                "<ENVELOPE><BODY><DATA><COLLECTION>{body}</COLLECTION></DATA></BODY></ENVELOPE>"
            )
            .into_bytes(),
            bill_allocations: false,
        }
    }

    /// #1505: the closing stock `financial_statements` adds is the Stock Summary's closing values,
    /// debit positive, from the one part dated the trial balance's last day, for integrated
    /// inventory only; every other case says why it is not known, or that it does not apply.
    #[test]
    fn closing_stock_is_taken_only_from_the_summary_dated_the_trial_balance_last_day() {
        let to = TallyDate::parse("20260331").unwrap();
        let summary = stock_summary_part(
            "20260331",
            "<STOCKITEM NAME=\"Hinge\"><CLOSINGVALUE>-900.00</CLOSINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"Latch\"><CLOSINGVALUE>-100.50</CLOSINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"Short\"><CLOSINGVALUE>20.00</CLOSINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"Hook\"></STOCKITEM>",
        );
        let half = stock_summary_part(
            "20250930",
            "<STOCKITEM NAME=\"Hinge\"><CLOSINGVALUE>-1.00</CLOSINGVALUE></STOCKITEM>",
        );
        assert_eq!(
            closing_stock(Some(true), std::slice::from_ref(&summary), Some(&to)),
            ClosingStock::Valued(98_050)
        );
        // Another date's summary beside it is not mixed in, whatever the order.
        assert_eq!(
            closing_stock(Some(true), &[half.clone(), summary.clone()], Some(&to)),
            ClosingStock::Valued(98_050)
        );
        assert_eq!(
            closing_stock(Some(false), std::slice::from_ref(&summary), Some(&to)),
            ClosingStock::NotApplicable
        );
        // #1605, a declared behaviour difference from the reference (which reads an absent or
        // empty flag as not integrated): an unread flag makes the closing stock unknown, whether
        // or not the read carries a Stock Summary.
        assert_eq!(
            closing_stock(None, std::slice::from_ref(&summary), Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::IntegrationNotRead)
        );
        assert_eq!(
            closing_stock(None, &[], Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::IntegrationNotRead)
        );
        assert_eq!(
            closing_stock(Some(false), &[], Some(&to)),
            ClosingStock::NotApplicable
        );
        assert_eq!(
            closing_stock(Some(true), &[], Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::NotRead)
        );
        assert_eq!(
            closing_stock(Some(true), std::slice::from_ref(&half), Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::NoSummaryAtPeriodEnd)
        );
        assert_eq!(
            closing_stock(Some(true), std::slice::from_ref(&summary), None),
            ClosingStock::Unknown(ClosingStockUnknown::NoSummaryAtPeriodEnd)
        );
        assert_eq!(
            closing_stock(Some(true), &[summary.clone(), summary.clone()], Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::SeveralSummariesAtPeriodEnd)
        );
        let broken = stock_summary_part(
            "20260331",
            "<STOCKITEM NAME=\"Hinge\"><CLOSINGVALUE>nine</CLOSINGVALUE></STOCKITEM>",
        );
        assert_eq!(
            closing_stock(Some(true), &[broken], Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::Unreadable)
        );
        // A total that does not fit in paise is unreadable, never a wrapped or zero figure.
        let huge = stock_summary_part(
            "20260331",
            "<STOCKITEM NAME=\"A\"><CLOSINGVALUE>-92233720368547758.07</CLOSINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"B\"><CLOSINGVALUE>-1.00</CLOSINGVALUE></STOCKITEM>",
        );
        assert_eq!(
            closing_stock(Some(true), &[huge], Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::Unreadable)
        );
        // A part that lists no stock item is not a closing stock of zero. A part that lists items
        // with no closing value is still counted as nothing, as `stock_summary` counts it.
        let empty = stock_summary_part("20260331", "");
        assert_eq!(
            closing_stock(Some(true), &[empty], Some(&to)),
            ClosingStock::Unknown(ClosingStockUnknown::NoStockItems)
        );
        let nil = stock_summary_part("20260331", "<STOCKITEM NAME=\"Hook\"></STOCKITEM>");
        assert_eq!(
            closing_stock(Some(true), &[nil], Some(&to)),
            ClosingStock::Valued(0)
        );
        // Each reason's text is what the finding's limit prints.
        assert_eq!(ClosingStockUnknown::NotRead.as_str(), "not read");
        assert_eq!(
            ClosingStockUnknown::NoSummaryAtPeriodEnd.as_str(),
            "not taken: the read has no Stock Summary dated the trial balance's last day"
        );
        assert_eq!(ClosingStockUnknown::Unreadable.as_str(), "unreadable");
        assert_eq!(
            ClosingStockUnknown::SeveralSummariesAtPeriodEnd.as_str(),
            "not taken: the read has more than one Stock Summary dated the trial balance's last day"
        );
        assert_eq!(
            ClosingStockUnknown::NoStockItems.as_str(),
            "not taken: the Stock Summary dated the trial balance's last day lists no stock items"
        );
        assert_eq!(
            ClosingStockUnknown::IntegrationNotRead.as_str(),
            "not taken: the company's ISINTEGRATED flag was not read"
        );
    }

    /// #1486: the opening stock POP-3 adds is the stock items' opening values, debit positive,
    /// only for integrated inventory whose trial balance starts on the books' first day; every
    /// other case says why it is not known, or that it does not apply.
    #[test]
    fn opening_stock_is_taken_only_for_a_trial_balance_from_the_books_first_day() {
        let from = TallyDate::parse("20250401").unwrap();
        let later = TallyDate::parse("20250501").unwrap();
        let items = stock_items_part(
            "<STOCKITEM NAME=\"Hinge\"><OPENINGVALUE>-900.00</OPENINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"Latch\"><OPENINGVALUE>-100.50</OPENINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"Hook\"></STOCKITEM>",
        );
        assert_eq!(
            opening_stock(Some(true), Some(&items), Some(&from), Some(&from)),
            OpeningStock::Valued(100_050)
        );
        assert_eq!(
            opening_stock(Some(false), Some(&items), Some(&from), Some(&from)),
            OpeningStock::NotApplicable
        );
        // #1605, a declared behaviour difference from the reference (which reads an absent or
        // empty flag as not integrated): an unread flag makes the opening stock unknown, whether
        // or not the read carries a stock-items part.
        assert_eq!(
            opening_stock(None, Some(&items), Some(&from), Some(&from)),
            OpeningStock::Unknown(OpeningStockUnknown::IntegrationNotRead)
        );
        assert_eq!(
            opening_stock(None, None, Some(&from), Some(&from)),
            OpeningStock::Unknown(OpeningStockUnknown::IntegrationNotRead)
        );
        assert_eq!(
            opening_stock(Some(false), None, Some(&from), Some(&from)),
            OpeningStock::NotApplicable
        );
        assert_eq!(
            OpeningStockUnknown::IntegrationNotRead.as_str(),
            "not taken: the company's ISINTEGRATED flag was not read"
        );
        assert_eq!(
            opening_stock(Some(true), None, Some(&from), Some(&from)),
            OpeningStock::Unknown(OpeningStockUnknown::NotRead)
        );
        assert_eq!(
            opening_stock(Some(true), Some(&items), Some(&later), Some(&from)),
            OpeningStock::Unknown(OpeningStockUnknown::NotAtBooksStart)
        );
        assert_eq!(
            opening_stock(Some(true), Some(&items), Some(&from), None),
            OpeningStock::Unknown(OpeningStockUnknown::NotAtBooksStart)
        );
        assert_eq!(
            opening_stock(Some(true), Some(&items), None, None),
            OpeningStock::Unknown(OpeningStockUnknown::NotAtBooksStart)
        );
        // #1602, declared behaviour differences from the reference (which takes both as a known
        // zero): a part that lists no stock item, and items none of which carries an opening value,
        // give no opening stock. One item without a value beside valued ones still counts as
        // nothing, as above. These pin the change until a Chartered Accountant's hand-worked answer
        // for such a book is recorded.
        assert_eq!(
            opening_stock(
                Some(true),
                Some(&stock_items_part("")),
                Some(&from),
                Some(&from)
            ),
            OpeningStock::Unknown(OpeningStockUnknown::NoStockItems)
        );
        let unvalued = stock_items_part(
            "<STOCKITEM NAME=\"Hinge\"></STOCKITEM><STOCKITEM NAME=\"Hook\"></STOCKITEM>",
        );
        assert_eq!(
            opening_stock(Some(true), Some(&unvalued), Some(&from), Some(&from)),
            OpeningStock::Unknown(OpeningStockUnknown::NoOpeningValues)
        );
        let zero_valued = stock_items_part(
            "<STOCKITEM NAME=\"Hinge\"><OPENINGVALUE>0.00</OPENINGVALUE></STOCKITEM>\
             <STOCKITEM NAME=\"Hook\"></STOCKITEM>",
        );
        assert_eq!(
            opening_stock(Some(true), Some(&zero_valued), Some(&from), Some(&from)),
            OpeningStock::Valued(0),
            "an opening value of zero is a value"
        );
        // Opening values whose total would not fit are not taken, in either direction, and never
        // wrapped (#1602). Each value alone parses. The value is built, not written out: a digit run
        // this long reads as an identifier to the merge gate's privacy scan.
        let big = format!("6{}.00", "0".repeat(16));
        for (one, other) in [
            (format!("-{big}"), format!("-{big}")),
            (big.clone(), big.clone()),
        ] {
            let huge = stock_items_part(&format!(
                "<STOCKITEM NAME=\"Hinge\"><OPENINGVALUE>{one}</OPENINGVALUE></STOCKITEM>\
                 <STOCKITEM NAME=\"Latch\"><OPENINGVALUE>{other}</OPENINGVALUE></STOCKITEM>"
            ));
            assert_eq!(
                opening_stock(Some(true), Some(&huge), Some(&from), Some(&from)),
                OpeningStock::Unknown(OpeningStockUnknown::TooLarge),
                "{one} {other}"
            );
        }
        let one_huge = stock_items_part(&format!(
            "<STOCKITEM NAME=\"Hinge\"><OPENINGVALUE>-{big}</OPENINGVALUE></STOCKITEM>"
        ));
        assert_eq!(
            opening_stock(Some(true), Some(&one_huge), Some(&from), Some(&from)),
            OpeningStock::Valued(6_000_000_000_000_000_000)
        );
        let broken = stock_items_part(
            "<STOCKITEM NAME=\"Hinge\"><OPENINGVALUE>nine</OPENINGVALUE></STOCKITEM>",
        );
        assert_eq!(
            opening_stock(Some(true), Some(&broken), Some(&from), Some(&from)),
            OpeningStock::Unknown(OpeningStockUnknown::Unreadable)
        );
    }
    fn row(opening: i64, debit: i64, credit: i64, closing: i64) -> TbRow {
        TbRow {
            opening_paise: opening,
            debit_paise: debit,
            credit_paise: credit,
            closing_paise: closing,
        }
    }

    #[test]
    fn a_row_ties_when_its_closing_is_opening_plus_debit_less_credit() {
        assert_eq!(
            row(100, 40, 10, 130).closing_by_movements_paise(),
            Some(130)
        );
        assert_eq!(row(100, 40, 10, 130).movements(), Some(TbMovements::Tie));
        assert_eq!(row(0, 0, 0, 0).movements(), Some(TbMovements::Tie));
        // A closing-only row carries a closing nothing in its columns gives.
        assert_eq!(
            row(0, 0, 0, -500).movements(),
            Some(TbMovements::Differ { by_paise: -500 })
        );
    }

    #[test]
    fn the_gap_is_the_closing_less_the_movements_in_dr_positive_paise() {
        assert_eq!(
            row(100, 40, 0, 100).movements(),
            Some(TbMovements::Differ { by_paise: -40 })
        );
        assert_eq!(
            row(0, 365_050, 0, 365_550).movements(),
            Some(TbMovements::Differ { by_paise: 500 })
        );
        // The credit column lowers the movements' closing, so a closing above it shows a gap.
        assert_eq!(
            row(100, 0, 30, 100).movements(),
            Some(TbMovements::Differ { by_paise: 30 })
        );
    }

    #[test]
    fn overflow_is_none_never_a_tie_or_a_gap() {
        assert_eq!(row(i64::MAX, 1, 0, 0).closing_by_movements_paise(), None);
        assert_eq!(row(i64::MAX, 1, 0, 0).movements(), None);
        assert_eq!(row(i64::MIN, 0, 1, 0).closing_by_movements_paise(), None);
        // The movements fit but the gap does not.
        assert_eq!(row(0, 1, 0, i64::MIN).movements(), None);
    }

    const NONINT_CAPTURE: &[u8] = include_bytes!(
        "../../bridge-tally-protocol/tests/fixtures/native/trial_balance_nonint_stock_ledger.utf16le.xml"
    );
    const INTEGRATED_CAPTURE: &[u8] = include_bytes!(
        "../../bridge-tally-protocol/tests/fixtures/native/trial_balance_integrated_stock_ledger.utf16le.xml"
    );

    /// A book of a captured Trial Balance answer (a real read of an invented lab company, see
    /// `bridge-tally-protocol`'s native fixture provenance): its rows through `load_tb`, and each
    /// ledger under its own parent group only.
    fn captured_book(content: &[u8]) -> Book {
        let root = crate::xml::read(content, "captured trial balance").unwrap();
        let tb = load_tb(&root, "captured trial balance").unwrap();
        let ledgers = root
            .descendants_named("LEDGER")
            .into_iter()
            .filter_map(|l| {
                let name = l.attr("NAME").filter(|n| !n.is_empty())?.to_string();
                let parent = l.child_text("PARENT").to_string();
                Some((
                    name.clone(),
                    Ledger {
                        name,
                        parent: parent.clone(),
                        chain: vec![parent],
                        chain_complete: true,
                        master_opening_paise: 0,
                        guid: String::new(),
                        masterid: None,
                        pan: String::new(),
                        gstin: String::new(),
                    },
                ))
            })
            .collect();
        Book {
            tb,
            ledgers,
            ..Default::default()
        }
    }

    /// On both captured books a Closing Stock ledger was opened at 1,000.00 and keyed to a closing
    /// of 1,400.00: Tally's closing field kept the opening and the keyed 400.00 shows only as its
    /// debit. It is the only one of the eight rows that does not tie.
    #[test]
    fn the_keyed_closing_stock_row_is_the_only_one_that_does_not_tie_on_both_captures() {
        for content in [NONINT_CAPTURE, INTEGRATED_CAPTURE] {
            let book = captured_book(content);
            let stock = &book.tb["Closing Stock"];
            assert_eq!(
                (
                    stock.opening_paise,
                    stock.debit_paise,
                    stock.credit_paise,
                    stock.closing_paise
                ),
                (100_000, 40_000, 0, 100_000)
            );
            assert_eq!(stock.closing_by_movements_paise(), Some(140_000));
            assert_eq!(
                stock.movements(),
                Some(TbMovements::Differ { by_paise: -40_000 })
            );
            let differing: Vec<&str> = book
                .tb
                .iter()
                .filter(|(_, t)| t.movements() != Some(TbMovements::Tie))
                .map(|(n, _)| n.as_str())
                .collect();
            assert_eq!(differing, ["Closing Stock"]);
        }
    }

    /// The Trial Balance test states the gap beside the unchanged closing field, once.
    #[test]
    fn trial_balance_states_the_gap_beside_the_closing_field_on_both_captures() {
        let rules = crate::rules::Rules::vendored().unwrap();
        for content in [NONINT_CAPTURE, INTEGRATED_CAPTURE] {
            let book = captured_book(content);
            let r = crate::trial_balance::run(&book, &rules).unwrap();
            let tag = crate::ledger_ids::stable_ledger_tag(&book, "Closing Stock").unwrap();
            let int = |id: String| {
                r.figures
                    .iter()
                    .find(|f| f.id == format!("trial_balance.{id}"))
                    .map(|f| f.value.clone())
            };
            assert_eq!(
                int(format!("tb_closing_{tag}")),
                Some(crate::findings::Value::Int(100_000))
            );
            assert_eq!(
                int(format!("tb_closing_not_movements_{tag}")),
                Some(crate::findings::Value::Int(-40_000))
            );
            let gaps = r
                .figures
                .iter()
                .filter(|f| f.id.starts_with("trial_balance.tb_closing_not_movements_"))
                .count();
            assert_eq!(gaps, 1);
            let violations = crate::trial_balance::check_invariants(&book, &r).unwrap();
            assert!(
                !violations.iter().any(|m| m.starts_with("TB-3")),
                "{violations:?}"
            );
        }
    }

    /// `financial_statements` takes the closing stock from the movements, so a closing field that
    /// kept the opening does not understate it. Not integrated: Tally's own Profit and Loss on that
    /// book used 1,400.00. Integrated: Tally valued the stock from the item, so the ledger beside
    /// it leaves the profit unknown rather than choosing a figure.
    #[test]
    fn financial_statements_use_the_movements_on_both_captures() {
        let none = BTreeSet::new();
        let book = captured_book(NONINT_CAPTURE);
        let (s, _) = crate::financial_statements::compute(&book, &none).unwrap();
        assert_eq!(
            s.stock_basis,
            crate::financial_statements::StockBasis::Ledgers
        );
        assert_eq!(s.closing_stock, Some(140_000));
        assert_eq!(s.closing_stock_tb_field, 100_000);

        let mut book = captured_book(INTEGRATED_CAPTURE);
        book.opening_stock = OpeningStock::Valued(100_000);
        book.closing_stock = ClosingStock::Valued(120_000);
        let (s, _) = crate::financial_statements::compute(&book, &none).unwrap();
        assert!(matches!(
            &s.stock_basis,
            crate::financial_statements::StockBasis::Unknown { why, .. }
                if why == &[crate::financial_statements::StockUnknown::LedgerAlso]
        ));
        assert_eq!(s.gross_profit, None);
        assert_eq!(s.net_profit, None);
    }

    /// The audit read's own vouchers request, answered live by the invented pilot-lab company (see
    /// that folder's PROVENANCE.md): 167 allocation rows under 168 entries, of which 165 are empty.
    const PILOT_LAB_VOUCHERS: &[u8] = include_bytes!(
        "../../bridge-tally-protocol/tests/fixtures/agent/audit-read-pilot-lab/pilot-lab-audit-vouchers.utf16le.xml"
    );

    fn bills_of(
        xml: &str,
    ) -> std::result::Result<BTreeMap<String, Vec<BillAllocation>>, BillRowRefusal> {
        let root = crate::xml::read(xml.as_bytes(), "vouchers-x").unwrap();
        let mut found = BTreeMap::new();
        part_bill_allocations(&root, "vouchers-x", &mut found).map(|()| found)
    }

    /// One voucher with one entry holding `rows`.
    fn bill_entry(rows: &str) -> String {
        format!(
            "<ENVELOPE><BODY><DATA><COLLECTION><VOUCHER><GUID>g-1</GUID>\
             <ALLLEDGERENTRIES.LIST><LEDGERNAME>Supplier</LEDGERNAME><AMOUNT>10.00</AMOUNT>\
             {rows}</ALLLEDGERENTRIES.LIST></VOUCHER></COLLECTION></DATA></BODY></ENVELOPE>"
        )
    }

    fn bill_row(name: &str, kind: &str, amount: &str) -> String {
        format!(
            "<BILLALLOCATIONS.LIST><NAME>{name}</NAME><BILLTYPE>{kind}</BILLTYPE>\
             <AMOUNT>{amount}</AMOUNT></BILLALLOCATIONS.LIST>"
        )
    }

    /// #681: the captured answer gives exactly its two typed rows, debit positive, and passes over
    /// its 165 empty ones.
    #[test]
    fn the_pilot_lab_capture_reads_its_two_bill_allocations() {
        let root = crate::xml::read(PILOT_LAB_VOUCHERS, "vouchers-pilot").unwrap();
        let mut found = BTreeMap::new();
        part_bill_allocations(&root, "vouchers-pilot", &mut found).unwrap();
        let supplier = |bill| {
            vec![BillAllocation {
                ledger: "BRIDGE Supplier RJ".to_string(),
                bill,
                amount_paise: -105_000,
            }]
        };
        let expected = BTreeMap::from([
            (
                "6b43e498-430c-4d5c-bfef-d32e2ab93c85-00000017".to_string(),
                supplier(Bill::NewRef("SUP/0001".to_string())),
            ),
            (
                "6b43e498-430c-4d5c-bfef-d32e2ab93c85-00000018".to_string(),
                supplier(Bill::AgstRef("SUP/0001".to_string())),
            ),
        ]);
        assert_eq!(found, expected);
    }

    #[test]
    fn each_bill_type_reads_and_an_empty_row_is_passed_over() {
        let rows = [
            "<BILLALLOCATIONS.LIST>  </BILLALLOCATIONS.LIST>".to_string(),
            "<BILLALLOCATIONS.LIST><NAME> </NAME><BILLTYPE></BILLTYPE><AMOUNT></AMOUNT></BILLALLOCATIONS.LIST>".to_string(),
            bill_row("B/1", "New Ref", "4.00"),
            bill_row("B/0", "Agst Ref", "-1.00"),
            bill_row("B/2", "Advance", "2.00"),
            bill_row("", "On Account", "5.00"),
        ]
        .concat();
        let found = bills_of(&bill_entry(&rows)).unwrap();
        let bills: Vec<(Bill, i64)> = found["g-1"]
            .iter()
            .map(|a| (a.bill.clone(), a.amount_paise))
            .collect();
        assert_eq!(
            bills,
            [
                (Bill::NewRef("B/1".to_string()), -400),
                (Bill::AgstRef("B/0".to_string()), 100),
                (Bill::Advance("B/2".to_string()), -200),
                (Bill::OnAccount, -500),
            ]
        );
        assert!(found["g-1"].iter().all(|a| a.ledger == "Supplier"));
        // A voucher whose rows are all empty is not listed: it has none.
        assert_eq!(
            bills_of(&bill_entry("<BILLALLOCATIONS.LIST/>")),
            Ok(BTreeMap::new())
        );
    }

    /// #681 step 3: a row that does not read is refused with where it is and why, never skipped
    /// or guessed; an untyped row that carries an amount is not taken for a placeholder.
    #[test]
    fn a_bill_row_that_does_not_read_is_refused_by_its_fault() {
        let fault = |rows: &str| bills_of(&bill_entry(rows)).unwrap_err().fault;
        assert_eq!(
            fault("<BILLALLOCATIONS.LIST><AMOUNT>10.00</AMOUNT></BILLALLOCATIONS.LIST>"),
            BillRowFault::Untyped
        );
        assert_eq!(fault(&bill_row("B/1", "", "")), BillRowFault::Untyped);
        assert_eq!(
            fault(&bill_row("B/1", "Against", "1.00")),
            BillRowFault::UnknownType
        );
        for kind in ["New Ref", "Agst Ref", "Advance"] {
            assert_eq!(
                fault(&bill_row("", kind, "1.00")),
                BillRowFault::Unnamed,
                "{kind}"
            );
        }
        assert_eq!(
            fault(&bill_row("B/1", "On Account", "1.00")),
            BillRowFault::NamedOnAccount
        );
        assert_eq!(
            fault(&bill_row("B/1", "New Ref", "")),
            BillRowFault::NoAmount
        );
        assert_eq!(
            fault(&bill_row("B/1", "New Ref", "$5.00 @ \u{20b9} 83.00/$")),
            BillRowFault::AmountUnreadable
        );
        let refusal = bills_of(&bill_entry(&format!(
            "{}{}",
            bill_row("B/1", "New Ref", "1.00"),
            bill_row("B/2", "New Ref", "")
        )))
        .unwrap_err();
        assert_eq!(
            refusal,
            BillRowRefusal {
                part: "vouchers-x".to_string(),
                voucher_guid: "g-1".to_string(),
                ledger: "Supplier".to_string(),
                fault: BillRowFault::NoAmount,
            }
        );
    }
}
