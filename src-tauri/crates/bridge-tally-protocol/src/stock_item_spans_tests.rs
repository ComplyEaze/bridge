use super::*;
use crate::ledger_census::{Census, CensusLimits, CensusPlan};
use crate::native_masters::{render_stock_item_span_request, NativeMasterDetail};
use crate::xml_read_profiles::ValidatedCompanyName;
use sha2::{Digest, Sha256};

const READS: StockItemSpanLimits = StockItemSpanLimits {
    rows_per_read: 4,
    max_reads: 6,
};

fn guid(alter_id: u64) -> String {
    format!("GUID-{alter_id:08x}")
}

fn item(alter_id: u64) -> NativeMasterRow {
    NativeMasterRow {
        name: format!("Item {alter_id}"),
        guid: guid(alter_id),
        master_id: alter_id,
        alter_id,
        parent: None,
        detail: NativeMasterDetail::StockItem {
            hsn: Default::default(),
            gst: Default::default(),
        },
    }
}

fn answer(alter_ids: impl IntoIterator<Item = u64>) -> NativeMasters {
    NativeMasters {
        rows: alter_ids.into_iter().map(item).collect(),
    }
}

/// A book whose items sit at `held`, counted in slices of ten.
fn censused(mark: u64, held: &[u64]) -> CensusedMasters<StockItems> {
    censused_by(10, mark, held)
}

fn censused_by(slice_width: u64, mark: u64, held: &[u64]) -> CensusedMasters<StockItems> {
    let limits = CensusLimits {
        slice_width,
        max_slices: 100,
    };
    let mut census = Census::new(CensusPlan::<StockItems>::new(mark, limits).unwrap());
    while let Some(slice) = census.next_slice() {
        let inside = held
            .iter()
            .filter(|id| **id > slice.after() && **id <= slice.through());
        census.accept(inside.map(|id| guid(*id)).collect()).unwrap();
    }
    census.finish_with_guids().unwrap()
}

/// A read of the items at `held`, begun on Tally's own count of them.
fn started_read(held: &[u64]) -> StockItemSpanRead {
    let plan = StockItemSpanPlan::new(censused(30, held), READS).unwrap();
    let count = NativeStockItemCount::Reported(held.len() as u64);
    plan.confirm(count).unwrap()
}

fn spans(mark: u64, held: &[u64]) -> Vec<(u64, u64, u64)> {
    let limits = StockItemSpanLimits {
        max_reads: 9,
        ..READS
    };
    let read = StockItemSpanPlan::new(censused(mark, held), limits).unwrap();
    let spans = read.0.spans.iter();
    spans.map(|s| (s.after, s.through, s.most_rows())).collect()
}

#[test]
fn neighbouring_slices_share_a_read_until_it_is_full() {
    // Two, two, then one: the first two fill a read of four, the third needs another.
    assert_eq!(spans(30, &[1, 2, 11, 12, 21]), [(0, 20, 4), (20, 30, 1)]);
    // An empty slice between two is spanned over, and one at either end is not read.
    assert_eq!(spans(50, &[11, 31]), [(10, 40, 2)]);
}

#[test]
fn a_slice_over_one_read_is_cut_by_width_and_shares_with_neither_neighbour() {
    assert_eq!(
        spans(30, &[1, 11, 12, 13, 14, 15, 21]),
        [
            (0, 10, 1),
            (10, 14, 4),
            (14, 18, 4),
            (18, 20, 2),
            (20, 30, 1)
        ]
    );
}

#[test]
fn every_item_counted_falls_in_exactly_one_span() {
    for held in [
        vec![1, 10, 11, 20, 21, 30],
        (1..=30).step_by(2).collect(),
        vec![30],
    ] {
        let spans = spans(30, &held);
        for id in &held {
            let holding = spans.iter().filter(|(a, t, _)| id > a && id <= t).count();
            assert_eq!(holding, 1, "item {id} of {held:?}");
        }
        for (after, through, most) in &spans {
            let inside = held.iter().filter(|id| *id > after && *id <= through);
            assert!(inside.count() as u64 <= *most && *most <= READS.rows_per_read);
        }
    }
}

/// At 489 items a read, 100 reads and 4,000 AlterIDs a slice, a book of fewer than 5,000 items can
/// need more than 100 spans. `masters` had those sizes when this was written; they are set in the
/// bridge crate, so a change there does not reach this test. The book is ten
/// slices one item over a read, nine spans each, with a slice of one item on both sides of each.
#[test]
fn fewer_than_five_thousand_bunched_items_can_need_too_many_spans() {
    let limits = StockItemSpanLimits {
        rows_per_read: 489,
        max_reads: 100,
    };
    let held: Vec<u64> = (0..21)
        .flat_map(|slice| {
            let items = if slice % 2 == 1 { 490 } else { 1 };
            (1..=items).map(move |item| slice * 4_000 + item)
        })
        .collect();
    let new = |held: &[u64]| {
        StockItemSpanPlan::new(censused_by(4_000, 84_000, held), limits)
            .map(|plan| plan.0.spans.len())
    };
    assert_eq!(held.len(), 4_911);
    assert_eq!(new(&held), Err(StockItemSpanError::TooManyReads));
    assert_eq!(new(&held[1..]), Ok(100));
}

#[test]
fn a_plan_over_the_read_limit_or_with_no_limit_is_refused() {
    let new = |held: &[u64], limits| StockItemSpanPlan::new(censused(60, held), limits).err();
    let dense: Vec<u64> = (1..=20).collect();
    // Two slices of ten, each cut into three spans: six reads fit and five do not.
    assert_eq!(new(&dense, READS), None);
    let five = StockItemSpanLimits {
        max_reads: 5,
        ..READS
    };
    assert_eq!(new(&dense, five), Some(StockItemSpanError::TooManyReads));
    for limits in [
        StockItemSpanLimits {
            rows_per_read: 0,
            ..READS
        },
        StockItemSpanLimits {
            max_reads: 0,
            ..READS
        },
    ] {
        assert_eq!(new(&[1], limits), Some(StockItemSpanError::LimitsInvalid));
    }
}

/// A slice that came back empty by mistake counts too few items, and nothing in the spans shows it.
#[test]
fn a_count_that_is_not_tallys_own_starts_no_read() {
    let plan = || StockItemSpanPlan::new(censused(30, &[1, 2, 21]), READS).unwrap();
    for (tally, refused) in [
        (NativeStockItemCount::Reported(3), None),
        (
            NativeStockItemCount::Reported(4),
            Some(StockItemSpanError::CountDiffers),
        ),
        (
            NativeStockItemCount::Reported(2),
            Some(StockItemSpanError::CountDiffers),
        ),
        (
            NativeStockItemCount::Unavailable,
            Some(StockItemSpanError::CountUnavailable),
        ),
    ] {
        assert_eq!(plan().confirm(tally).err(), refused, "{tally:?}");
    }
}

#[test]
fn the_spans_join_into_every_item_counted() {
    let held = [1, 2, 11, 12, 13, 14, 15, 21];
    let mut read = started_read(&held);
    while let Some(span) = read.next_span() {
        let inside = held
            .into_iter()
            .filter(|id| *id > span.after && *id <= span.through);
        // A GUID's letter case is not part of it, here as in the census.
        let mut rows = answer(inside);
        for row in &mut rows.rows {
            row.guid = row.guid.to_ascii_uppercase();
        }
        read.accept(rows).unwrap();
    }
    let joined = read.finish().unwrap();
    let ids: Vec<u64> = joined.rows.iter().map(|row| row.alter_id).collect();
    assert_eq!(ids, held);
}

#[test]
fn an_answer_that_is_not_the_span_asked_for_is_refused() {
    // Spans (0, 20] of four rows and (20, 30] of one.
    let held = [1, 2, 11, 12, 21];
    let started = || started_read(&held);

    let refused = |rows: NativeMasters| started().accept(rows).unwrap_err();
    assert_eq!(
        refused(answer([1, 2, 11, 12, 13])),
        StockItemSpanError::RowsOverSpan
    );
    // Item 21 was counted, but the span asked for ends at 20: an unfiltered answer.
    assert_eq!(refused(answer([1, 21])), StockItemSpanError::RowOutsideSpan);
    assert_eq!(refused(answer([1, 3])), StockItemSpanError::RowNotCounted);
    assert_eq!(refused(answer([1, 1])), StockItemSpanError::RowNotCounted);

    let mut lower_bound = started();
    lower_bound.accept(answer([1, 2, 11, 12])).unwrap();
    let mut edge = answer([21]);
    edge.rows[0].alter_id = 20;
    assert_eq!(
        lower_bound.accept(edge),
        Err(StockItemSpanError::RowOutsideSpan)
    );

    let mut same_name = started();
    same_name.accept(answer([1, 2, 11, 12])).unwrap();
    let mut renamed = answer([21]);
    renamed.rows[0].name = "ITEM 1".to_string();
    assert_eq!(
        same_name.accept(renamed),
        Err(StockItemSpanError::DuplicateName)
    );
}

#[test]
fn a_short_answer_or_an_unread_span_gives_no_list() {
    let held = [1, 2, 11, 12, 21];
    let started = || started_read(&held);

    let mut short = started();
    short.accept(answer([1, 2, 11])).unwrap();
    short.accept(answer([21])).unwrap();
    assert_eq!(short.next_span(), None);
    assert_eq!(short.finish(), Err(StockItemSpanError::RowsMissing));

    let mut empty = started();
    empty.accept(answer([])).unwrap();
    empty.accept(answer([21])).unwrap();
    assert_eq!(empty.finish(), Err(StockItemSpanError::RowsMissing));

    let mut unread = started();
    unread.accept(answer([1, 2, 11, 12])).unwrap();
    assert_eq!(unread.finish(), Err(StockItemSpanError::RowsMissing));

    let mut done = started();
    done.accept(answer([1, 2, 11, 12])).unwrap();
    done.accept(answer([21])).unwrap();
    assert_eq!(
        done.accept(answer([])),
        Err(StockItemSpanError::RowNotCounted)
    );
}

/// Each request is, byte for byte, one a lab script sent to a synthetic two-item book on TallyPrime
/// 7.2 Silver on 22 Dec 2026 (#2753). The first returned the one item in its span, the second both.
#[test]
fn the_span_request_is_the_one_sent_live() {
    for (after, sha256) in [
        (
            211,
            "3ec3cbe6fb12f5a685fbdceecc2455cc5c43fc6cd92ac51ea0bf9f6c0a9b637a",
        ),
        (
            210,
            "9425de654f5906bc8d62f57c722fee8ac70f7507c9a97b4956816bf5e93dd92b",
        ),
    ] {
        let sent = crate::encode_tally_xml_request_utf16le(&render_stock_item_span_request(
            &ValidatedCompanyName::new("BRIDGE FEATURES LAB").unwrap(),
            &StockItemSpan {
                after,
                through: 213,
                most_rows: 213 - after,
            },
        ));
        let hash: String = Sha256::digest(&sent)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!((sent.len(), hash.as_str()), (1_438, sha256));
    }
}

#[test]
fn every_refusal_has_a_code_of_its_own() {
    let codes = [
        (
            StockItemSpanError::LimitsInvalid,
            "stock_item_span_limits_invalid",
        ),
        (
            StockItemSpanError::TooManyReads,
            "stock_item_span_too_many_reads",
        ),
        (
            StockItemSpanError::CountUnavailable,
            "stock_item_span_count_unavailable",
        ),
        (
            StockItemSpanError::CountDiffers,
            "stock_item_span_count_differs",
        ),
        (
            StockItemSpanError::RowsOverSpan,
            "stock_item_span_rows_over_span",
        ),
        (
            StockItemSpanError::RowOutsideSpan,
            "stock_item_span_row_outside_span",
        ),
        (
            StockItemSpanError::RowNotCounted,
            "stock_item_span_row_not_counted",
        ),
        (
            StockItemSpanError::DuplicateName,
            "stock_item_span_duplicate_name",
        ),
        (
            StockItemSpanError::RowsMissing,
            "stock_item_span_rows_missing",
        ),
    ];
    for (error, code) in codes {
        assert_eq!(error.safe_code(), code);
        assert_eq!(
            error.to_string(),
            format!("stock item read by span refused ({code})")
        );
    }
}
