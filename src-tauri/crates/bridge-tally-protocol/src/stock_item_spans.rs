//! Stock items read in AlterID spans (#2753), for a book with more of them than one read holds.
//!
//! The census says how many items each slice of `(0, mark]` holds and which they are. This module
//! turns that into spans one read each can hold, and joins the answers back into one list. Tally's
//! answer to a slice or a span with no item in it names no company, so no single answer can show
//! it was complete. Two things are required instead: Tally's own count of the company's items equals
//! the items counted, or the spans cannot be read ([`StockItemSpanPlan::confirm`]), and the joined
//! rows are exactly the items counted, or there is no list ([`StockItemSpanRead::finish`]). That
//! Tally's count is the number of its items was measured on small synthetic books only.

use crate::ledger_census::{CensusedMasters, StockItems, CENSUS_FORMULA_NAME};
use crate::native_masters::{NativeMasterRow, NativeMasters};
use crate::native_stock_summary::NativeStockItemCount;
use std::collections::HashSet;
use std::fmt;

/// The bounds a read by span must fit, chosen by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockItemSpanLimits {
    /// The most items one read is admitted for.
    pub rows_per_read: u64,
    /// The most spans one list may be read in.
    pub max_reads: usize,
}

/// Why a list could not be read by span, or why its spans did not add up to the items counted. No
/// variant carries book data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockItemSpanError {
    /// The limits allow no row or no read.
    LimitsInvalid,
    /// The items need more reads than the limit allows.
    TooManyReads,
    /// Tally's own count of the company's items was absent or not a plain number.
    CountUnavailable,
    /// Tally's own count of the company's items is not the number counted slice by slice.
    CountDiffers,
    /// A span returned more items than it was admitted for.
    RowsOverSpan,
    /// An item's own AlterID is outside the span asked for, so Tally did not apply the filter.
    RowOutsideSpan,
    /// An item that was not counted, or that an earlier span already returned.
    RowNotCounted,
    /// Two spans returned items of one name.
    DuplicateName,
    /// The spans were all read and an item counted is missing, or a span was not read.
    RowsMissing,
}

impl StockItemSpanError {
    /// A stable name for the failure, for a refusal's `cause`. It carries nothing from the book.
    pub const fn safe_code(self) -> &'static str {
        match self {
            Self::LimitsInvalid => "stock_item_span_limits_invalid",
            Self::TooManyReads => "stock_item_span_too_many_reads",
            Self::CountUnavailable => "stock_item_span_count_unavailable",
            Self::CountDiffers => "stock_item_span_count_differs",
            Self::RowsOverSpan => "stock_item_span_rows_over_span",
            Self::RowOutsideSpan => "stock_item_span_row_outside_span",
            Self::RowNotCounted => "stock_item_span_row_not_counted",
            Self::DuplicateName => "stock_item_span_duplicate_name",
            Self::RowsMissing => "stock_item_span_rows_missing",
        }
    }
}

impl fmt::Display for StockItemSpanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "stock item read by span refused ({})",
            self.safe_code()
        )
    }
}

impl std::error::Error for StockItemSpanError {}

/// One span `(after, through]` of AlterID to read stock items from. Only [`StockItemSpanRead`]
/// builds one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockItemSpan {
    after: u64,
    through: u64,
    most_rows: u64,
}

impl StockItemSpan {
    /// The most items the span can hold: what the census counted in it, or its width.
    pub fn most_rows(&self) -> u64 {
        self.most_rows
    }

    /// The `SYSTEM` formula and the collection's `FILTERS`, as the census writes them.
    pub(crate) fn formula_and_filter(&self) -> (String, String) {
        let Self { after, through, .. } = self;
        (
            format!(
                r#"<SYSTEM TYPE="Formulae" NAME="{CENSUS_FORMULA_NAME}">$AlterID &gt; {after} AND $AlterID &lt;= {through}</SYSTEM>"#
            ),
            format!("<FILTERS>{CENSUS_FORMULA_NAME}</FILTERS>"),
        )
    }
}

/// The spans of a list, not yet to be read: a slice that came back empty by mistake looks the same
/// as one with no item in it, so the items counted are first held to Tally's own count.
#[derive(Debug)]
pub struct StockItemSpanPlan(StockItemSpanRead);

/// A read by span in progress: its spans are taken in order, and each span's rows are accepted
/// before the next is offered.
#[derive(Debug)]
pub struct StockItemSpanRead {
    spans: Vec<StockItemSpan>,
    accepted: usize,
    /// The GUIDs counted and not yet read.
    unread: HashSet<String>,
    names: HashSet<String>,
    rows: Vec<NativeMasterRow>,
}

impl StockItemSpanPlan {
    /// Plans the spans. Neighbouring slices share a read while the items counted in them fit one; a
    /// slice that holds more is cut by width alone, since each item has an AlterID of its own.
    pub fn new(
        censused: CensusedMasters<StockItems>,
        limits: StockItemSpanLimits,
    ) -> Result<Self, StockItemSpanError> {
        let most = limits.rows_per_read;
        if most == 0 || limits.max_reads == 0 {
            return Err(StockItemSpanError::LimitsInvalid);
        }
        let (slices, unread) = censused.into_parts();
        let mut spans: Vec<StockItemSpan> = Vec::new();
        // Whether the last span may take the next slice too: not one cut by width.
        let mut open = false;
        for (slice, rows) in slices {
            if rows == 0 {
                continue;
            }
            if rows > most {
                let mut after = slice.after();
                while after < slice.through() {
                    let through = after.saturating_add(most).min(slice.through());
                    spans.push(StockItemSpan {
                        after,
                        through,
                        most_rows: through - after,
                    });
                    after = through;
                }
                open = false;
            } else {
                match spans.last_mut() {
                    Some(last) if open && last.most_rows + rows <= most => {
                        last.through = slice.through();
                        last.most_rows += rows;
                    }
                    _ => spans.push(StockItemSpan {
                        after: slice.after(),
                        through: slice.through(),
                        most_rows: rows,
                    }),
                }
                open = true;
            }
            if spans.len() > limits.max_reads {
                return Err(StockItemSpanError::TooManyReads);
            }
        }
        Ok(Self(StockItemSpanRead {
            spans,
            accepted: 0,
            rows: Vec::with_capacity(unread.len()),
            names: HashSet::with_capacity(unread.len()),
            unread,
        }))
    }

    /// Starts the read, once Tally's own count of the company's items is the number counted.
    pub fn confirm(
        self,
        tally_count: NativeStockItemCount,
    ) -> Result<StockItemSpanRead, StockItemSpanError> {
        match tally_count {
            NativeStockItemCount::Unavailable => Err(StockItemSpanError::CountUnavailable),
            NativeStockItemCount::Reported(count) if count != self.0.unread.len() as u64 => {
                Err(StockItemSpanError::CountDiffers)
            }
            NativeStockItemCount::Reported(_) => Ok(self.0),
        }
    }
}

impl StockItemSpanRead {
    /// The span to read next, or `None` once every span was accepted.
    pub fn next_span(&self) -> Option<StockItemSpan> {
        self.spans.get(self.accepted).copied()
    }

    /// Takes the items one span returned.
    pub fn accept(&mut self, answer: NativeMasters) -> Result<(), StockItemSpanError> {
        let span = self.next_span().ok_or(StockItemSpanError::RowNotCounted)?;
        if answer.rows.len() as u64 > span.most_rows {
            return Err(StockItemSpanError::RowsOverSpan);
        }
        for row in answer.rows {
            if row.alter_id <= span.after || row.alter_id > span.through {
                return Err(StockItemSpanError::RowOutsideSpan);
            }
            if !self.unread.remove(&row.guid.to_ascii_lowercase()) {
                return Err(StockItemSpanError::RowNotCounted);
            }
            // One answer's names are compared the same way when it is parsed.
            if !self.names.insert(row.name.to_ascii_lowercase()) {
                return Err(StockItemSpanError::DuplicateName);
            }
            self.rows.push(row);
        }
        self.accepted += 1;
        Ok(())
    }

    /// The whole list, once every span was accepted and every item counted was read.
    pub fn finish(self) -> Result<NativeMasters, StockItemSpanError> {
        if self.accepted != self.spans.len() || !self.unread.is_empty() {
            return Err(StockItemSpanError::RowsMissing);
        }
        Ok(NativeMasters { rows: self.rows })
    }
}

#[cfg(test)]
#[path = "stock_item_spans_tests.rs"]
mod tests;
