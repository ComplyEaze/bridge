//! Whether a Purchase's supplier bill is already in the books (#628, the core of #1904 narrowed
//! to one supplier). Tally accepts a supplier bill keyed twice: it warns on screen, then saves the
//! copy as an Agst Ref of the first (row 628-C0b K1, 27 Oct 2026), so a second Purchase of one bill
//! would claim its input tax credit twice. One month's answer of the supplier-bill read is judged
//! here; which months are read, and in what order, is the invoice judge's.
//!
//! A row is the supplier's when its party ledger is the Purchase's party ledger, its
//! `PARTYGSTIN` is the GSTIN the listing holds in force for that ledger, or, only when its party
//! is blank, one of its legs is the supplier's ledger: a Purchase of another supplier may carry a
//! leg to this one (freight, commission), and its bills are the other supplier's. Ledger names are
//! compared trimmed and without regard to case, as Tally holds them, everywhere here. A copy under
//! a ledger whose GST history alone names the GSTIN is not found: #1904's full proof is not built
//! here.
//!
//! Each row of the Purchase class that is not cancelled gives the bill its `REFERENCE` names, with
//! its `REFERENCEDATE`, and the bill each `New Ref` or `Agst Ref` names on its party's legs (on
//! the supplier's legs, for a row whose party is blank), with no invoice date: an allocation's
//! `BILLDATE` is the date of the voucher that opened the bill (C0's 20251202 on K1's Agst Ref,
//! against the supplier's 20251201), never the supplier's. Each is compared with the Purchase's
//! bill by `compare` as written. An optional row is a booking that may yet be made real, so a
//! match there is never more than possible.
//!
//! An answer with no copy is believed only beside a control, as the number's is: the same
//! month's number read (a narrower request the plan already makes) returns the GUID of each
//! Purchase-class voucher of the month, and each must be among this answer's Purchase-class rows.
//! A read whose filter matched nothing therefore holds no copy only when the number read of its
//! month holds no Purchase either.
//!
//! A month too large for that read ([`month_bound`]) is read narrower instead of refused: the
//! month's vouchers touching the supplier's ledger, the request the `outstandings` party detail
//! sends for a ledger (`supplier_ledger_month_read`). That answer is judged by the same rows rule,
//! with three differences, each a copy it can miss that the whole month's read would not:
//! - a row whose only tie to the supplier is its `PARTYGSTIN` (another party ledger, or a blank
//!   party, with no leg to the supplier's ledger) is not in the answer;
//! - the read holds no `REFERENCEDATE`, so a bill on `REFERENCE` is never more than possibly booked,
//!   and a bill whose number matches only loosely and whose one second signal is the supplier's
//!   date is not found;
//! - its rows carry no class computes, so each is classed by its GUID in the same month's number
//!   read, which must hold every one of them.
//!
//! Its control is stated for what it reads, never dropped: every row is in the month, is tied to
//! the supplier's ledger by its party or a leg unless it is cancelled (else Tally did not honour
//! the ledger), and is a voucher of the month's number read. That the answer holds every voucher
//! of the supplier's ledger is not controlled: no read the plan makes counts them, so an answer
//! with no row is believed. The narrower check is PARTIAL: one synthetic book, one supplier, both
//! copies it found under that supplier's own ledger (protocol reference §9.16).
use crate::agent::read_profiles::CalendarMonth;
use crate::agent::voucher_parse::parse_agent_rows;
use crate::tally::approved_import::SupplierBillSend;
use bridge_tally_core::supplier_invoice::{
    compare, BookedInvoice, IncomingInvoice, InvoiceMatch, SupplierDocument, SupplierInvoiceRef,
};
use bridge_tally_core::{ExactDecimal, TallyDate};
use serde_json::Value;

/// The supplier a booked row must belong to: the Purchase's party ledger, and the GSTIN the
/// listing holds in force for it on the Purchase's date, if it holds one.
pub(super) struct Supplier<'a> {
    pub(super) ledger: &'a str,
    pub(super) gstin: Option<&'a str>,
}

/// The voucher that holds a copy of the bill, as its row reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Holder {
    number: Option<String>,
    date: String,
}

impl Holder {
    /// The voucher's number and date, for the refusal to name.
    pub(super) fn named(&self) -> String {
        match &self.number {
            Some(number) => format!("Purchase No. {number} dated {}", self.date),
            None => format!("Purchase with no number dated {}", self.date),
        }
    }
}

/// A copy of the bill in one month's answer: the first row `compare` calls `Booked`, else the
/// first it calls `PossiblyBooked`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum BookedCopy {
    Booked(Holder),
    PossiblyBooked(Holder),
}

/// Why a month's answer could not be judged. Never read as "no copy".
pub(super) type NotChecked = &'static str;

/// The copy of `incoming` that `xml`, the supplier-bill read of `month`, holds for `supplier`, if
/// any. `control` is the GUID of each Purchase-class voucher the number read of the same month
/// returned. Refused, never passed: an answer that does not parse whole (a truncated or failed
/// answer, a row whose GUID is missing or another company's), a row without the class computes, a
/// row dated outside the month, a row the check cannot read, or an answer missing a voucher of the
/// control. A booked copy refuses as soon as its row is read, the rest of the answer unjudged: it
/// is a refusal either way.
pub(super) fn copy_in_month(
    xml: &str,
    company_guid: &str,
    month: &CalendarMonth,
    supplier: &Supplier<'_>,
    incoming: &IncomingInvoice,
    control: &[String],
) -> Result<Option<BookedCopy>, NotChecked> {
    copy_in(
        xml,
        company_guid,
        month,
        supplier,
        incoming,
        Classed::ByComputes { control },
    )
}

/// The copy of `incoming` that `xml`, the supplier's-ledger read of `month`, holds for `supplier`,
/// if any. `classes` is every voucher the number read of the same month returned, by lower-case
/// GUID, with whether it is of the Purchase class: the answer carries no class computes. Refused
/// as [`copy_in_month`] refuses, except that no control of Purchase GUIDs applies, and also for a
/// row not among `classes` (`supplier_bills_ledger_row_not_in_month`) and for a row that is not
/// cancelled and is tied to the supplier's ledger by neither its party nor a leg
/// (`supplier_bills_ledger_not_honoured`). Which copies this read can miss is the module's.
pub(super) fn copy_in_supplier_ledger_month(
    xml: &str,
    company_guid: &str,
    month: &CalendarMonth,
    supplier: &Supplier<'_>,
    incoming: &IncomingInvoice,
    classes: &std::collections::BTreeMap<String, bool>,
) -> Result<Option<BookedCopy>, NotChecked> {
    copy_in(
        xml,
        company_guid,
        month,
        supplier,
        incoming,
        Classed::ByNumberRead { classes },
    )
}

/// How the rows of a month's answer are classed, and so what controls the answer.
#[derive(Clone, Copy)]
enum Classed<'a> {
    /// Every voucher of the month, each row with its class computes; each GUID of `control` must
    /// be a Purchase-class row.
    ByComputes { control: &'a [String] },
    /// The vouchers touching the supplier's ledger, with no class computes; each row is classed by
    /// its GUID in `classes`, which must hold it.
    ByNumberRead {
        classes: &'a std::collections::BTreeMap<String, bool>,
    },
}

fn copy_in(
    xml: &str,
    company_guid: &str,
    month: &CalendarMonth,
    supplier: &Supplier<'_>,
    incoming: &IncomingInvoice,
    classed: Classed<'_>,
) -> Result<Option<BookedCopy>, NotChecked> {
    let rows = parse_agent_rows(xml, company_guid).map_err(|code| code.as_str())?;
    let mut found = None;
    let mut purchases = std::collections::BTreeSet::new();
    for row in &rows {
        let date = row["date"]
            .as_str()
            .and_then(|date| TallyDate::parse(date.trim().to_string()).ok())
            .ok_or("supplier_bills_row_date_unread")?;
        if date < *month.first() || date > *month.last() {
            return Err("supplier_bills_window_not_honoured");
        }
        let guid = row["guid"]
            .as_str()
            .map(str::trim)
            .filter(|guid| !guid.is_empty())
            .ok_or("supplier_bills_row_guid_missing")?;
        let cancelled = row["cancelled"]
            .as_bool()
            .ok_or("supplier_bills_row_unreadable")?;
        let optional = row["optional"]
            .as_bool()
            .ok_or("supplier_bills_row_unreadable")?;
        let party = row["party"].as_str().unwrap_or_default();
        let legs = || {
            row["amounts"]
                .as_array()
                .ok_or("supplier_bills_row_unreadable")
        };
        let purchase = match classed {
            Classed::ByComputes { .. } => {
                // Present only when the class computes came back: a row without them is not a
                // row of another class.
                if row.get("voucher_type_guid").is_none() {
                    return Err("supplier_bills_row_class_unread");
                }
                row["voucher_class"].as_str() == Some("Purchase")
            }
            Classed::ByNumberRead { classes } => {
                // A row the ledger read returns is the supplier's ledger's: a cancelled voucher
                // keeps no entries, so it is the one row tied by nothing.
                let tied = same_ledger(party, supplier.ledger)
                    || legs()?
                        .iter()
                        .any(|leg| same_ledger(ledger_of(leg), supplier.ledger));
                if !tied && !cancelled {
                    return Err("supplier_bills_ledger_not_honoured");
                }
                *classes
                    .get(&guid.to_lowercase())
                    .ok_or("supplier_bills_ledger_row_not_in_month")?
            }
        };
        if !purchase {
            continue;
        }
        purchases.insert(guid.to_lowercase());
        if cancelled {
            continue;
        }
        let legs = legs()?;
        let party_legs = legs
            .iter()
            .filter(|leg| same_ledger(ledger_of(leg), party))
            .collect::<Vec<_>>();
        // A row with a blank party has no party leg: its bills are named on the supplier's legs,
        // whether it is tied by its GSTIN or by a leg.
        let billed_legs = match (tie(row, party, supplier, legs), party.trim().is_empty()) {
            (None, _) => continue,
            (Some(_), true) => legs
                .iter()
                .filter(|leg| same_ledger(ledger_of(leg), supplier.ledger))
                .collect(),
            (Some(_), false) => party_legs.clone(),
        };
        for booked in booked_invoices(row, &party_legs, &billed_legs, date)? {
            let matched = match (compare(incoming, &booked), optional) {
                (InvoiceMatch::Different, _) => continue,
                (InvoiceMatch::Booked, false) => true,
                (InvoiceMatch::Booked | InvoiceMatch::PossiblyBooked, _) => false,
            };
            let holder = Holder {
                number: row["voucher_number"]
                    .as_str()
                    .map(str::trim)
                    .filter(|number| !number.is_empty())
                    .map(str::to_string),
                date: booked.voucher_date.as_str().to_string(),
            };
            match (&found, matched) {
                (_, true) => return Ok(Some(BookedCopy::Booked(holder))),
                (None, false) => found = Some(BookedCopy::PossiblyBooked(holder)),
                (Some(_), false) => {}
            }
        }
    }
    if let Classed::ByComputes { control } = classed {
        if control
            .iter()
            .any(|guid| !purchases.contains(&guid.trim().to_lowercase()))
        {
            return Err("supplier_bills_control_missing");
        }
    }
    Ok(found)
}

/// What a month's number read predicts of the same month's supplier-bill read, judged before the
/// bill read is sent. The number read returns every voucher of the month whatever its type, as
/// the bill read does, so its row count of every class is the bill read's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MonthBound {
    /// Predicted within the window read budget: the month may be read.
    Within,
    /// Predicted over that budget: the month is not read.
    TooLarge { vouchers: u64, bytes: u64 },
    /// The number answer is missing or cannot be counted: nothing is predicted, and the month is
    /// not read. Never taken as a small month.
    Unpredicted(NotChecked),
}

/// [`MonthBound`] for the month whose number read answered `number`, `None` when it has no answer.
pub(super) fn month_bound(number: Option<&str>) -> MonthBound {
    let Some(number) = number else {
        return MonthBound::Unpredicted("supplier_bills_number_month_missing");
    };
    let vouchers = match super::wire::rows(number, "VOUCHER") {
        Ok(rows) => u64::try_from(rows.len()).unwrap_or(u64::MAX),
        Err(code) => return MonthBound::Unpredicted(code.as_str()),
    };
    let bytes =
        vouchers.saturating_mul(crate::agent::read_profiles::SUPPLIER_BILL_WIRE_BYTES_PER_VOUCHER);
    if bytes > crate::agent::voucher_window::WINDOW_READ_BUDGET_BYTES {
        MonthBound::TooLarge { vouchers, bytes }
    } else {
        MonthBound::Within
    }
}

impl MonthBound {
    /// Why the month is not read, as its refusal names it; `None` when it may be read.
    pub(super) fn refused(self) -> Option<String> {
        const MIB: u64 = 1024 * 1024;
        match self {
            Self::Within => None,
            Self::TooLarge { vouchers, bytes } => Some(format!(
                "supplier_bills_month_too_large (predicted: {vouchers} vouchers, about {} MiB)",
                bytes.saturating_add(MIB / 2) / MIB
            )),
            Self::Unpredicted(code) => Some(code.to_string()),
        }
    }

    /// Which read checks the month, or why none does. A month within the bound is read whole. A
    /// month predicted too large is read for the vouchers touching the supplier's ledger when
    /// `supplier_ledger` is `Ok` (its name can be sent in that read); with the code of why it
    /// cannot, it is refused as too large, naming that code. A month nothing is predicted of is
    /// refused: the narrower read is never the answer to a count that failed.
    pub(super) fn send(
        self,
        supplier_ledger: Result<(), &'static str>,
    ) -> Result<SupplierBillSend, MonthNotRead> {
        match (self, supplier_ledger) {
            (Self::Within, _) => Ok(SupplierBillSend::Month),
            (Self::TooLarge { .. }, Ok(())) => Ok(SupplierBillSend::SupplierLedger),
            (Self::TooLarge { .. }, Err(code)) => Err(MonthNotRead {
                bound: self,
                supplier_ledger: Some(code),
            }),
            (Self::Unpredicted(_), _) => Err(MonthNotRead {
                bound: self,
                supplier_ledger: None,
            }),
        }
    }
}

/// Why a month is read neither whole nor for the supplier's ledger alone: its bound, and for a
/// month predicted too large the code of why the supplier's ledger cannot be named in that read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MonthNotRead {
    bound: MonthBound,
    supplier_ledger: Option<NotChecked>,
}

impl MonthNotRead {
    /// The refusal's detail for the month.
    pub(super) fn detail(self) -> String {
        let refused = self.bound.refused().unwrap_or_default();
        match self.supplier_ledger {
            Some(code) => format!(
                "{}; supplier's ledger not read alone: {code})",
                refused.trim_end_matches(')')
            ),
            None => refused,
        }
    }
}

/// Whether two ledger names are one ledger: Tally holds a name without regard to case, and a
/// blank name is no ledger.
fn same_ledger(held: &str, wanted: &str) -> bool {
    let (held, wanted) = (held.trim(), wanted.trim());
    !held.is_empty() && held.to_lowercase() == wanted.to_lowercase()
}

/// A leg's ledger name, blank when it has none.
fn ledger_of(leg: &Value) -> &str {
    leg["ledger"].as_str().unwrap_or_default()
}

/// Why a row is the supplier's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tie {
    /// Its party ledger is the supplier's ledger.
    Party,
    /// Its `PARTYGSTIN` is the supplier's GSTIN.
    Gstin,
    /// Its party is blank and one of its legs is the supplier's ledger. Never for a row with a
    /// party: a Purchase of another supplier may carry a leg to this one (freight, commission),
    /// and its bills are that other supplier's.
    Leg,
}

/// Why a row is the supplier's, if it is.
fn tie(row: &Value, party: &str, supplier: &Supplier<'_>, legs: &[Value]) -> Option<Tie> {
    let same_gstin = match (row["party_gstin"].as_str().map(str::trim), supplier.gstin) {
        (Some(held), Some(gstin)) => !held.is_empty() && held.eq_ignore_ascii_case(gstin.trim()),
        _ => false,
    };
    if same_ledger(party, supplier.ledger) {
        Some(Tie::Party)
    } else if same_gstin {
        Some(Tie::Gstin)
    } else if party.trim().is_empty()
        && legs
            .iter()
            .any(|leg| same_ledger(ledger_of(leg), supplier.ledger))
    {
        Some(Tie::Leg)
    } else {
        None
    }
}

/// The bills a row of the supplier books: its `REFERENCE` with its `REFERENCEDATE`, and each named
/// `New Ref` or `Agst Ref` of `billed_legs` with no invoice date. A number with nothing but
/// separators in it names no bill. The party leg's amount is each bill's value when the row has
/// exactly one party leg.
fn booked_invoices(
    row: &Value,
    party_legs: &[&Value],
    billed_legs: &[&Value],
    voucher_date: TallyDate,
) -> Result<Vec<BookedInvoice>, NotChecked> {
    let unreadable = "supplier_bills_row_unreadable";
    let value = match party_legs {
        [leg] => Some(
            leg["amount"]
                .as_str()
                .and_then(|amount| ExactDecimal::parse(amount.trim().to_string()).ok())
                .ok_or(unreadable)?,
        ),
        _ => None,
    };
    let booked = |reference: SupplierInvoiceRef, invoice_date: Option<TallyDate>| BookedInvoice {
        reference,
        invoice_date,
        voucher_date: voucher_date.clone(),
        document: Some(SupplierDocument::Invoice),
        value: value.clone(),
    };
    let mut bills = Vec::new();
    if let Some(reference) = row["reference"].as_str() {
        let invoice_date = match row["reference_date"].as_str() {
            Some(date) => Some(TallyDate::parse(date.trim().to_string()).map_err(|_| unreadable)?),
            None => None,
        };
        if let Ok(reference) = SupplierInvoiceRef::parse(reference) {
            bills.push(booked(reference, invoice_date));
        }
    }
    for leg in billed_legs {
        for allocation in leg["bill_allocations"].as_array().ok_or(unreadable)? {
            let bill_type = allocation["bill_type"].as_str().map(str::trim);
            if !matches!(bill_type, Some("New Ref" | "Agst Ref")) {
                continue;
            }
            let name = allocation["reference"]["name"].as_str().ok_or(unreadable)?;
            if let Ok(reference) = SupplierInvoiceRef::parse(name) {
                bills.push(booked(reference, None));
            }
        }
    }
    Ok(bills)
}

#[cfg(test)]
#[path = "agent_import_supplier_bills_tests.rs"]
mod tests;
