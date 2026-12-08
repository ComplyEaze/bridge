//! A person's record that they reviewed a doubted post (#239).
//!
//! A post whose masters check found a ledger now resolving to another master
//! (`posted_under_changed_masters`) reads `reconciliation_required` on every
//! later readback, which compares by name and cannot clear it. After someone
//! has checked the voucher in Tally, that verdict still stands: this records,
//! beside it, that they did. It changes nothing in Tally, changes no verdict
//! and unblocks nothing. It is written only after the native review dialog,
//! which the model cannot answer.
//!
//! The record binds the exact doubt shown (the sha256 of its bytes) and the
//! voucher as read (GUID, MASTERID, ALTERID and a fingerprint of every field
//! the verification read returns, including its REMOTEID). The fingerprint catches an edit to any of
//! those fields whether or not it moved the ALTERID; an edit only to a field
//! that read does not return (a reference, an allocation, GST detail, the
//! party ledger) is caught only if it moves the ALTERID. On Tally's own
//! screens, saving a voucher unchanged and cancelling it moved it (VERIFIED),
//! and so did changing a bill allocation's reference, adding a cost-centre
//! allocation and setting a bank-reconciliation date (PARTIAL): one run each,
//! protocol reference §11c.5.
use super::super::failure_code::ImportAckCode;
use super::*;
use crate::tally::approved_import::{ReviewAcknowledged, ReviewKind, VoucherCount, REVIEW_BUTTON};

/// Names the fields [`voucher_fingerprint`] covers, and in which order. A new
/// field is a new version, so a record never matches a fingerprint computed
/// over different fields.
const FINGERPRINT_FIELDS: &str = "v1:guid,master_id,remote_id,date,effective_date,voucher_type,voucher_number,narration,cancelled,optional,entries(ledger,amount,is_deemed_positive)";
const RECORD_VERSION: u32 = 1;

fn masters_ack_path(imports: &Path, batch_id: &str) -> PathBuf {
    imports.join(format!("{batch_id}.masters_ack.json"))
}

/// A batch's review record format: every voucher bound (batch posting, D2b).
const BATCH_RECORD_VERSION: u32 = 2;

/// The doubts a post can record, each reviewed on its own: a review covers
/// only the doubt it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DoubtKind {
    /// The #239 masters check found a ledger now resolving to another master.
    Masters,
    /// Bridge did not confirm that a batch's voucher mark moved by exactly
    /// Tally's CREATED.
    BatchStep,
}

impl DoubtKind {
    fn name(self) -> &'static str {
        match self {
            Self::Masters => "masters",
            Self::BatchStep => "batch_step",
        }
    }

    fn parse(name: &str) -> Option<Self> {
        match name {
            "masters" => Some(Self::Masters),
            "batch_step" => Some(Self::BatchStep),
            _ => None,
        }
    }

    fn ack_path(self, imports: &Path, batch_id: &str) -> PathBuf {
        match self {
            Self::Masters => masters_ack_path(imports, batch_id),
            Self::BatchStep => imports.join(format!("{batch_id}.batch_step_ack.json")),
        }
    }

    /// The doubts a batch of `voucher_count` can hold.
    fn possible(voucher_count: usize) -> &'static [Self] {
        if voucher_count > 1 {
            &[Self::Masters, Self::BatchStep]
        } else {
            &[Self::Masters]
        }
    }

    fn read(self, imports: &Path, batch_id: &str) -> MastersRecord {
        match self {
            Self::Masters => read_masters_records(imports, batch_id),
            Self::BatchStep => read_step_records(imports, batch_id),
        }
    }
}

/// A batch's step records, read as [`read_masters_records`] reads the masters
/// ones: an observed doubt (its own file, `unmatched`), a doubt the check
/// record holds whose own file is absent, a pending step, no doubt, or
/// unreadable.
fn read_step_records(imports: &Path, batch_id: &str) -> MastersRecord {
    let Ok(doubt) = read_masters_record_raw(&batch_step_doubt_path(imports, batch_id)) else {
        return MastersRecord::Unreadable;
    };
    match doubt {
        Some((raw, doubt))
            if doubt["state"] == "unmatched" && doubt.get("target_voucher_step").is_some() =>
        {
            MastersRecord::Doubt { raw }
        }
        Some(_) => MastersRecord::Unreadable,
        None => match read_masters_record_raw(&masters_check_path(imports, batch_id)) {
            Err(()) => MastersRecord::Unreadable,
            Ok(Some((_, check))) if check["batch_step"]["state"] == MASTERS_CHECK_PENDING => {
                MastersRecord::Pending
            }
            Ok(Some((_, check))) if check["batch_step"]["state"] == "unmatched" => {
                MastersRecord::DoubtRecordUnavailable
            }
            Ok(_) => MastersRecord::NoDoubt,
        },
    }
}

/// Which doubt a review is for. Named, it must be one the batch can hold;
/// unnamed, it is the one observed doubt. A doubt the check record holds
/// without its own file is observed too (#722), so two observed doubts need a
/// name (`ack_doubt_ambiguous`). A check still pending, or a record that
/// cannot be read, is not observed: this choice is made from the records
/// before the read, which can finish a pending check. Two doubts that are
/// both held only by the check record are refused here
/// (`ack_doubt_record_unavailable`): neither can be reviewed, so the caller
/// is not asked for a name that could not help. A single chosen or named
/// doubt held that way is refused by the caller, before any recorded review
/// is consulted (#770). With none observed, the kind whose record says why
/// (pending, unreadable) is chosen, so the refusal names it.
fn select_doubt(
    requested: Option<DoubtKind>,
    states: &[(DoubtKind, MastersRecord)],
) -> Result<DoubtKind, ImportAckCode> {
    if let Some(kind) = requested {
        return if states.iter().any(|(possible, _)| *possible == kind) {
            Ok(kind)
        } else {
            Err(ImportAckCode::NoObservedDoubt)
        };
    }
    let observed = states
        .iter()
        .filter(|(_, state)| {
            matches!(
                state,
                MastersRecord::Doubt { .. } | MastersRecord::DoubtRecordUnavailable
            )
        })
        .map(|(kind, _)| *kind)
        .collect::<Vec<_>>();
    let unavailable = |kind: &DoubtKind| {
        states
            .iter()
            .any(|(held, state)| held == kind && *state == MastersRecord::DoubtRecordUnavailable)
    };
    match observed.as_slice() {
        [kind] => Ok(*kind),
        [] => Ok(states
            .iter()
            .find(|(_, state)| *state != MastersRecord::NoDoubt)
            .map_or(DoubtKind::Masters, |(kind, _)| *kind)),
        [_, ..] if observed.iter().all(unavailable) => Err(ImportAckCode::DoubtRecordUnavailable),
        _ => Err(ImportAckCode::DoubtAmbiguous),
    }
}

/// Each doubt kind a batch of `line`'s size can hold, with its records as
/// they stand now.
fn doubt_states(imports: &Path, line: &ImportLedgerLine) -> Vec<(DoubtKind, MastersRecord)> {
    DoubtKind::possible(line.vouchers.len())
        .iter()
        .map(|kind| (*kind, kind.read(imports, &line.batch_id)))
        .collect()
}

/// A doubt-choice refusal, naming the two kinds when it is the ambiguity.
fn with_doubt_cause(mut failure: ToolFailure, code: ImportAckCode) -> ToolFailure {
    if code == ImportAckCode::DoubtAmbiguous {
        failure.cause = Some("masters_and_batch_step");
    }
    failure
}

/// An unnamed review's choice, checked again against the records as each of
/// the review's reads left them (#756). A read can finish a masters check that
/// was pending when the choice was made, as a doubt beside the one chosen: the
/// review's first read, its read after the dialog, or another call's read
/// while the dialog is open. The person would then review one doubt without
/// naming it while another stands. So two observed doubts refuse as
/// [`select_doubt`] refuses them before any read. One or none leaves the
/// choice to the checks that follow, as before.
fn still_the_only_doubt(after: &[(DoubtKind, MastersRecord)]) -> Result<(), ImportAckCode> {
    let observed = after
        .iter()
        .filter(|(_, state)| {
            matches!(
                state,
                MastersRecord::Doubt { .. } | MastersRecord::DoubtRecordUnavailable
            )
        })
        .count();
    if observed > 1 {
        select_doubt(None, after).map(|_| ())
    } else {
        Ok(())
    }
}

/// A batch's masters records, read so that an unreadable file stays
/// distinguishable from a pending check (the verdict path folds the two into
/// one doubt, which is right for it and wrong here).
#[derive(Debug, PartialEq, Eq)]
enum MastersRecord {
    /// No record, or a finished check that observed no doubt.
    NoDoubt,
    Pending,
    Doubt {
        raw: Vec<u8>,
    },
    /// The check record holds a doubt whose own file is absent, so there are
    /// no doubt bytes to bind a review to (#722). Its write failed, which
    /// marks the verdict `doubt_record: unavailable`, or the file was lost or
    /// removed later, which leaves no mark: absence alone decides.
    DoubtRecordUnavailable,
    Unreadable,
}

fn read_masters_record_raw(path: &Path) -> Result<Option<(Vec<u8>, Value)>, ()> {
    let mut file = match super::super::local_file::open_local_file(path, false) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    let bytes = read_capped_record(&mut file).ok_or(())?;
    let value = serde_json::from_slice(&bytes).map_err(|_| ())?;
    Ok(Some((bytes, value)))
}

fn read_masters_records(imports: &Path, batch_id: &str) -> MastersRecord {
    let Ok(doubt) = read_masters_record_raw(&masters_doubt_path(imports, batch_id)) else {
        return MastersRecord::Unreadable;
    };
    match doubt {
        // An observed doubt outranks the check record, as it does for the
        // verdict (`read_masters_check`), which then never reads or rewrites
        // that record again: a write that failed between the two can leave it
        // pending or unreadable beside the doubt for good.
        Some((raw, doubt))
            if doubt["state"] == "posted_under_changed_masters"
                && doubt["ledgers"].as_array().is_some_and(|ledgers| {
                    !ledgers.is_empty()
                        && ledgers
                            .iter()
                            .all(|ledger| ledger.as_str().is_some_and(|name| !name.is_empty()))
                }) =>
        {
            MastersRecord::Doubt { raw }
        }
        // A doubt file holds only that verdict, naming each of its ledgers;
        // anything else is not one this build can bind to.
        Some(_) => MastersRecord::Unreadable,
        // A finished verdict outranks the pending mark the post left beside
        // it, as it does for `read_masters_check` (#911).
        None => match read_masters_record_raw(&masters_verdict_path(imports, batch_id)).and_then(
            |verdict| match verdict {
                Some(verdict) => Ok(Some(verdict)),
                None => read_masters_record_raw(&masters_check_path(imports, batch_id)),
            },
        ) {
            Err(()) => MastersRecord::Unreadable,
            Ok(Some((_, check))) if check["state"] == MASTERS_CHECK_PENDING => {
                MastersRecord::Pending
            }
            Ok(Some((_, check))) if check["state"] == "posted_under_changed_masters" => {
                MastersRecord::DoubtRecordUnavailable
            }
            Ok(_) => MastersRecord::NoDoubt,
        },
    }
}

/// The sha256 of every field the verification read returns for one voucher,
/// in [`FINGERPRINT_FIELDS`] order, as read (no normalisation).
fn voucher_fingerprint(row: &ReadVoucher) -> String {
    let entries = row
        .entries
        .iter()
        .map(|entry| json!([entry.ledger, entry.amount, entry.is_deemed_positive]))
        .collect::<Vec<_>>();
    sha256_json(&json!([
        FINGERPRINT_FIELDS,
        row.guid,
        row.master_id,
        row.remote_id,
        row.date,
        row.effective_date,
        row.voucher_type,
        row.voucher_number,
        row.narration,
        row.cancelled,
        row.optional,
        entries,
    ]))
}

/// The written record. Unknown fields refuse to parse, so a record from a
/// later format reads as unreadable, never as a match.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AckRecord {
    version: u32,
    batch_id: String,
    company_guid: String,
    voucher_guid: String,
    voucher_master_id: String,
    doubt_sha256: String,
    voucher_fingerprint_sha256: String,
    voucher_fingerprint_fields: String,
    alter_id: u64,
    shown: Value,
    reviewed_at: String,
    /// The OS account's name: a local label, not an identity. Kept in this
    /// file only, never returned or exported.
    local_account_label: Option<String>,
}

/// One reviewed voucher as read, which the record binds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewedVoucher {
    bridge_txn_id: String,
    guid: String,
    master_id: String,
    alter_id: u64,
    fingerprint_sha256: String,
}

/// A batch's written record: the doubt it covers and every voucher. Unknown
/// fields refuse to parse, as for [`AckRecord`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchAckRecord {
    version: u32,
    batch_id: String,
    company_guid: String,
    doubt: String,
    doubt_sha256: String,
    vouchers: Vec<ReviewedVoucher>,
    voucher_fingerprint_fields: String,
    shown: Value,
    reviewed_at: String,
    /// The OS account's name: a local label, not an identity. Kept in this
    /// file only, never returned or exported.
    local_account_label: Option<String>,
}

/// What the dialog was rendered from, and what the record binds: the doubt,
/// and every voucher of the batch, in batch order.
#[derive(Debug, PartialEq, Eq)]
struct ReviewSnapshot {
    doubt_raw: Vec<u8>,
    vouchers: Vec<ReviewedVoucher>,
}

/// The vouchers a native post was bound to by its own span, if the journal
/// holds that binding (`agent_import_span_identity.rs`).
pub(super) type Bindings<'a> = Option<&'a [super::span_identity::PostedVoucherIdentity]>;

/// The one row that is `line`'s first voucher, if exactly one is.
fn marked_row<'a>(
    line: &ImportLedgerLine,
    rows: &'a [ReadVoucher],
    bindings: Bindings<'_>,
) -> Option<&'a ReadVoucher> {
    marked_row_for(line, line.vouchers.first()?, rows, bindings)
}

/// The one row that is `voucher`: for a voucher bound by its post's span, the
/// row with the bound GUID and MasterID (a native post carries no tag, and a
/// tag never overrides a binding); otherwise the one row carrying its marker.
/// An untagged native post that is not bound falls to the tag here, but it
/// never reaches a recorded review: `admit_review` requires `posted_verified`,
/// which `verify_batch` never gives such a post through a tag
/// (`Attribution::Span`). `operator_review` may find a tagged copy here, and
/// only reports it.
fn marked_row_for<'a>(
    line: &ImportLedgerLine,
    voucher: &ImportVoucher,
    rows: &'a [ReadVoucher],
    bindings: Bindings<'_>,
) -> Option<&'a ReadVoucher> {
    if let Some(bound) = bindings
        .into_iter()
        .flatten()
        .find(|bound| bound.bridge_txn_id == voucher.bridge_txn_id)
    {
        let master_id = bound.master_id.to_string();
        let mut found = rows.iter().filter(|row| {
            row.guid.as_deref() == Some(bound.guid.as_str())
                && row.master_id.as_deref() == Some(master_id.as_str())
        });
        let row = found.next()?;
        return found.next().is_none().then_some(row);
    }
    let tag = line.attribution_tag(voucher);
    let mut marked = rows.iter().filter(|row| {
        row.narration
            .as_deref()
            .and_then(|narration| narration_markers(narration).next().flatten())
            == Some(tag.as_str())
    });
    let row = marked.next()?;
    marked.next().is_none().then_some(row)
}

/// Admit a review only when the named doubt is observed and is the sole
/// reason the batch is not verified: the response clean and every voucher
/// read back, verified and accounting-effective. A batch read back only in
/// part is refused; it is reconciled first.
fn admit_review(
    imports: &Path,
    line: &ImportLedgerLine,
    payload: &Value,
    rows: &[ReadVoucher],
    kind: DoubtKind,
    bindings: Bindings<'_>,
) -> Result<ReviewSnapshot, ImportAckCode> {
    let doubt_raw = match kind.read(imports, &line.batch_id) {
        MastersRecord::Doubt { raw } => raw,
        MastersRecord::Pending => return Err(ImportAckCode::CheckPending),
        MastersRecord::Unreadable => {
            return Err(match kind {
                DoubtKind::Masters => ImportAckCode::MastersRecordUnreadable,
                DoubtKind::BatchStep => ImportAckCode::StepRecordUnreadable,
            })
        }
        MastersRecord::NoDoubt => return Err(ImportAckCode::NoObservedDoubt),
        MastersRecord::DoubtRecordUnavailable => return Err(ImportAckCode::DoubtRecordUnavailable),
    };
    let result = &payload["result"];
    if result["dispatch"]["response_state"] != "response_clean" {
        return Err(ImportAckCode::ResponseNotClean);
    }
    // `verify_batch` today reports `posted_verified` only for a voucher that
    // is neither cancelled nor optional. This checks it again here rather than
    // rely on that staying true.
    if verification_status(result, line.vouchers.len()) != "posted_verified" {
        return Err(ImportAckCode::ReadbackNotMatched);
    }
    let vouchers = line
        .vouchers
        .iter()
        .map(|voucher| {
            let row = marked_row_for(line, voucher, rows, bindings)
                .filter(|row| voucher_is_accounting_effective(row) == Ok(true))?;
            Some(ReviewedVoucher {
                bridge_txn_id: voucher.bridge_txn_id.clone(),
                guid: row.guid.clone()?,
                master_id: row.master_id.clone()?,
                alter_id: row.alter_id?,
                fingerprint_sha256: voucher_fingerprint(row),
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(ImportAckCode::ReadbackNotMatched)?;
    Ok(ReviewSnapshot {
        doubt_raw,
        vouchers,
    })
}

/// The review dialog's text, under the post dialog's caps and character rules.
/// `marker` is this batch's own narration marker (`[BRIDGE:<tag>]`).
fn review_preview(
    batch_id: &str,
    marker: &str,
    company_name: &str,
    doubt: &Value,
    row: &ReadVoucher,
) -> Result<String, ImportAckCode> {
    let preview = render_review_text(batch_id, marker, company_name, doubt, row)?;
    if caps_exceeded(&preview).is_empty() {
        Ok(preview)
    } else {
        Err(ImportAckCode::ReviewTooLarge)
    }
}

/// The review text before the caps: every value checked, nothing truncated.
fn render_review_text(
    batch_id: &str,
    marker: &str,
    company_name: &str,
    doubt: &Value,
    row: &ReadVoucher,
) -> Result<String, ImportAckCode> {
    let quoted = |text: &str| serde_json::to_string(text).expect("string serialization");
    let doubted = doubt["ledgers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    // Only this batch's own marker, exactly where Bridge wrote it (the
    // end), is left to the Batch line. Anything else, including text added
    // after it or another marker, is shown: the record binds all of it.
    let narration = row.narration.as_deref().map(|narration| {
        if narration == marker {
            String::new()
        } else {
            narration
                .strip_suffix(marker)
                .and_then(|text| text.strip_suffix(' '))
                .unwrap_or(narration)
                .to_string()
        }
    });
    let shown = |value: &Option<String>| {
        value
            .as_deref()
            .map(quoted)
            .unwrap_or_else(|| "(none)".into())
    };
    // Every value read from Tally or the doubt, checked on its own: the
    // preview's own line breaks are layout, a value's are not.
    let names = post::admit_review_text(
        std::iter::once(company_name)
            .chain(row.entries.iter().map(|entry| entry.amount.as_str()))
            .chain(row.narration.as_deref())
            .chain(row.voucher_number.as_deref())
            .chain(row.voucher_type.as_deref())
            .chain(std::iter::once(row.date.as_str())),
        doubted
            .iter()
            .copied()
            .chain(row.entries.iter().map(|entry| entry.ledger.as_str())),
    )
    .map_err(ack_text_refusal)?;
    let (doubted, entry_names) = names.split_at(doubted.len());
    let (narration_pointer, narration_text) =
        narration_lines(narration.as_deref(), &shown(&narration))?;
    // One per line: a changed ledger's name is as long as the book made it.
    let ledgers = doubted
        .iter()
        .map(|ledger| format!("  {}", ledger.shown()))
        .collect::<Vec<_>>()
        .join("\n");
    let note = post::line_break_note(&names)
        .map(|note| format!("\n{note}"))
        .unwrap_or_default();
    // Tally signs a debit negative. A debit is shown negated, in the digits
    // Tally sent, and a credit as it is (#730), so a debit with an unexpected
    // sign still shows as it is. Negated as #721's batch totals are, but not
    // normalised: where Tally echoes the build's figure, as it did for the
    // captured two-decimal amounts, the line reads as the post dialog's did.
    let entries = row
        .entries
        .iter()
        .zip(entry_names)
        .map(|(entry, ledger)| {
            let amount = ExactDecimal::parse(entry.amount.clone())
                .map_err(|_| ImportAckCode::ReadbackNotMatched)?;
            let (side, shown) = if entry.is_deemed_positive.eq_ignore_ascii_case("yes") {
                ("Dr", negated_as_written(&amount))
            } else {
                ("Cr", amount.as_str().to_string())
            };
            Ok(format!("{side} {shown}  {}", ledger.shown()))
        })
        .collect::<Result<Vec<_>, ImportAckCode>>()?
        .join("\n");
    let preview = format!(
        "Record that you reviewed ONE {} in {}\nComplyEaze Bridge posted it, but these ledgers no longer resolve\nto the master you approved:\n{ledgers}\n\nAs it is in Tally now:\nDate: {}  Voucher number: {}  ALTERID: {}\n{narration_pointer}\n{entries}{note}\nBatch: {}\n\nChoosing \"{REVIEW_BUTTON}\" records: \"I reviewed this voucher in Tally.\nIt is correct as it stands.\" ComplyEaze Bridge changes nothing in Tally,\nand the batch still reads reconciliation_required.\n{}\n{narration_text}",
        // Quoted like every other value read from Tally, so every Tally value
        // in this text is escaped.
        row.voucher_type
            .as_deref()
            .map(quoted)
            .unwrap_or_else(|| "voucher".into()),
        quoted(company_name),
        // A date read from Tally shows in Tally's day-month-year form (#2101); one that is
        // not a date stays quoted, like every other value read from Tally.
        bridge_tally_core::TallyDate::parse(row.date.as_str())
            .map_or_else(|_| quoted(row.date.as_str()), |date| date.shown()),
        shown(&row.voucher_number),
        row.alter_id.map(|id| id.to_string()).unwrap_or_else(|| "(none)".into()),
        batch_id,
        post::VOUCHER_TEXT_HEADING,
    );
    if !post::line_break_names_are_marked(&preview, names.iter().copied()) {
        return Err(ack_text_refusal(post::ReviewTextRefusal::Layout));
    }
    Ok(preview)
}

/// Where a one-voucher review shows the narration (#1535): the line in its
/// place says it is below the dashes, and after every line ComplyEaze Bridge
/// writes, under the approval's heading, it stands as the approval shows it,
/// on one line or in quoted parts split only at a space. A narration that
/// cannot be split stays whole on one line, and the dialog's caps refuse it
/// as before. Returns the pointer line and the lines under the heading.
fn narration_lines(
    narration: Option<&str>,
    whole: &str,
) -> Result<(String, String), ImportAckCode> {
    let lines = match post::narration_lines(narration) {
        Ok(lines) => lines,
        Err(post::VoucherTextRefusal::Layout) => {
            return Err(ack_text_refusal(post::ReviewTextRefusal::Layout))
        }
        Err(post::VoucherTextRefusal::DoesNotFit) => vec![format!("Narration: {whole}")],
    };
    let pointer = match lines.len() {
        1 => "Narration: below the dashes".to_string(),
        parts => format!("Narration: below the dashes, in {parts} parts"),
    };
    Ok((pointer, lines.join("\n")))
}

/// The code an acknowledgement dialog refuses a value with.
fn ack_text_refusal(refusal: post::ReviewTextRefusal) -> ImportAckCode {
    match refusal {
        post::ReviewTextRefusal::Layout => ImportAckCode::ReviewLayoutText,
        post::ReviewTextRefusal::Format => ImportAckCode::ReviewFormatText,
    }
}

/// The review dialog for a batch: a summary of the vouchers as read back
/// from Tally, never a listing, under the batch approval's budget. Refused,
/// never cut, when it does not fit.
fn batch_review_preview(
    line: &ImportLedgerLine,
    kind: DoubtKind,
    company_name: &str,
    doubt: &Value,
    rows: &[&ReadVoucher],
) -> Result<String, ImportAckCode> {
    let quoted = |text: &str| serde_json::to_string(text).expect("string serialization");
    let doubted_ledgers = doubt["ledgers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    let names = post::admit_review_text(
        std::iter::once(company_name).chain(rows.iter().flat_map(|row| {
            row.entries
                .iter()
                .map(|entry| entry.amount.as_str())
                .chain(std::iter::once(row.date.as_str()))
                .chain(row.voucher_type.as_deref())
        })),
        doubted_ledgers.iter().copied().chain(
            rows.iter()
                .flat_map(|row| row.entries.iter().map(|entry| entry.ledger.as_str())),
        ),
    )
    .map_err(ack_text_refusal)?;
    let (doubted_ledgers, entry_names) = names.split_at(doubted_ledgers.len());
    // A step doubt lists no doubted ledger: the names it shows are the
    // entries'.
    let shown_names = if matches!(kind, DoubtKind::Masters) {
        &names[..]
    } else {
        entry_names
    };
    let note = post::line_break_note(shown_names);
    let mut ledgers =
        BTreeMap::<post::ReviewLedgerName, (ExactDecimal, ExactDecimal, usize)>::new();
    for (entry, name) in rows.iter().flat_map(|row| &row.entries).zip(entry_names) {
        let amount = ExactDecimal::parse(entry.amount.clone())
            .map_err(|_| ImportAckCode::ReadbackNotMatched)?;
        let totals = ledgers
            .entry(*name)
            .or_insert_with(|| (ExactDecimal::zero(), ExactDecimal::zero(), 0));
        totals.2 += 1;
        // Tally signs a debit negative. The debit total is shown as the
        // negated sum, so a person reads the same figure the post dialog
        // showed, and a line with an unexpected sign still shows as it is.
        let summed = if entry.is_deemed_positive.eq_ignore_ascii_case("yes") {
            totals.0.checked_subtract(&amount).map(|dr| totals.0 = dr)
        } else {
            totals.1.checked_add(&amount).map(|cr| totals.1 = cr)
        };
        summed.map_err(|_| ImportAckCode::ReadbackNotMatched)?;
    }
    let dates = rows.iter().map(|row| row.date.as_str());
    let alter_ids = rows.iter().filter_map(|row| row.alter_id);
    let mut text = vec![format!(
        "Record that you reviewed {} vouchers in {}",
        rows.len(),
        quoted(company_name)
    )];
    match kind {
        DoubtKind::Masters => {
            text.push("ComplyEaze Bridge posted them, but these ledgers no longer resolve".into());
            text.push("to the master you approved:".into());
            text.extend(
                doubted_ledgers
                    .iter()
                    .map(|ledger| format!("  {}", ledger.shown())),
            );
        }
        DoubtKind::BatchStep => {
            // Each case in its own words: a mark never read, one that went
            // backwards, or an answer that did not parse is never shown as a
            // count. A mark never read records no CREATED, so says nothing of it.
            let step = &doubt["target_voucher_step"];
            let created = step["reported_created"].as_u64().map_or_else(
                || "Tally's answer could not be read".to_string(),
                |created| format!("Tally reported creating {created}"),
            );
            text.push("ComplyEaze Bridge posted them, but cannot confirm that only they".into());
            text.push("changed this company's vouchers:".into());
            text.push(
                match (
                    step["before"].as_u64(),
                    step["after"].as_u64(),
                    step["step"].as_u64(),
                ) {
                    (Some(before), Some(after), Some(moved)) => format!(
                        "its voucher mark moved by {moved} (from {before} to {after}); {created}."
                    ),
                    (Some(before), Some(after), None) => format!(
                        "its voucher mark went backwards (from {before} to {after}); {created}."
                    ),
                    _ => "ComplyEaze Bridge could not read its voucher mark after posting.".into(),
                },
            );
            text.push("Reviewing these vouchers covers no other voucher in this company.".into());
        }
    }
    text.push(String::new());
    text.push("As they are in Tally now:".into());
    text.push("Not shown here: narrations, voucher numbers and types.".into());
    text.push(format!(
        "Dates: {} to {}  ALTERIDs: {} to {}",
        dates
            .clone()
            .min()
            .map_or_else(|| "(none)".into(), post::shown_date),
        dates
            .max()
            .map_or_else(|| "(none)".into(), post::shown_date),
        alter_ids
            .clone()
            .min()
            .map_or("(none)".into(), |id| id.to_string()),
        alter_ids.max().map_or("(none)".into(), |id| id.to_string()),
    ));
    for (ledger, (dr, cr, count)) in &ledgers {
        text.push(format!(
            "Dr {}  Cr {}  {count} {}  {}",
            dr.as_str(),
            cr.as_str(),
            if *count == 1 { "entry" } else { "entries" },
            ledger.shown()
        ));
    }
    text.extend(note.map(str::to_string));
    text.push(format!("Batch: {}", line.batch_id));
    text.push(String::new());
    text.push(format!(
        "Choosing \"{REVIEW_BUTTON}\" records: \"I reviewed these {} vouchers in Tally.",
        rows.len()
    ));
    text.push(
        "They are correct as they stand.\" ComplyEaze Bridge changes nothing in Tally,".into(),
    );
    text.push("and the batch still reads reconciliation_required.".into());
    let preview = text.join("\n");
    if text.len() > post::BATCH_REVIEW_MAX_LINES
        || preview.chars().count() > post::BATCH_REVIEW_MAX_CHARS
        || preview.len() > post::BATCH_REVIEW_MAX_BYTES
        || text
            .iter()
            .any(|line| line.chars().count() > post::BATCH_REVIEW_MAX_LINE_CHARS)
    {
        return Err(ImportAckCode::ReviewTooLarge);
    }
    if !post::line_break_names_are_marked(&preview, shown_names.iter().copied()) {
        return Err(ack_text_refusal(post::ReviewTextRefusal::Layout));
    }
    Ok(preview)
}

/// `amount` negated without normalising it: `-1.00` reads `1.00`, not `1`,
/// so the figure keeps the digits Tally sent. A zero keeps its digits and
/// takes no sign.
fn negated_as_written(amount: &ExactDecimal) -> String {
    let text = amount.as_str();
    match text.strip_prefix('-') {
        Some(magnitude) => magnitude.to_string(),
        None if amount.is_zero() => text.to_string(),
        None => format!("-{text}"),
    }
}

/// Which of the post dialog's caps `preview` exceeds: native message boxes
/// have no scrollable review surface, so a review over any is refused.
fn caps_exceeded(preview: &str) -> Vec<&'static str> {
    let mut exceeded = Vec::new();
    if preview.chars().count() > post::ONE_VOUCHER_MAX_CHARS {
        exceeded.push("characters");
    }
    if preview.lines().count() > post::ONE_VOUCHER_MAX_LINES {
        exceeded.push("lines");
    }
    if preview.lines().any(|line| line.chars().count() > 100) {
        exceeded.push("line_width");
    }
    exceeded
}

/// A review record already on file, by the doubt it covers (#808). A record
/// this build cannot read names no doubt.
enum RecordedReview {
    Covers(String),
    Unreadable,
}

fn recorded_review(path: &Path) -> Option<RecordedReview> {
    match read_masters_record_raw(path) {
        Ok(None) => None,
        Ok(Some((_, record))) => Some(
            record["doubt_sha256"]
                .as_str()
                .map_or(RecordedReview::Unreadable, |sha256| {
                    RecordedReview::Covers(sha256.to_string())
                }),
        ),
        Err(()) => Some(RecordedReview::Unreadable),
    }
}

impl RecordedReview {
    /// Why a review of `doubt_raw` is refused while this record is on file.
    /// Records are never overwritten, so a record covering another doubt is
    /// refused as stale, never as this doubt's review.
    fn answer(&self, doubt_raw: &[u8]) -> ImportAckCode {
        match self {
            Self::Covers(sha256) if *sha256 != sha256_hex(doubt_raw) => {
                ImportAckCode::RecordedReviewStale
            }
            _ => ImportAckCode::AlreadyRecorded,
        }
    }
}

/// Place `bytes` at `path` only if nothing is there (see
/// [`persistence::write_record_once`]). Taking the approval by value means no
/// record can be written without one.
fn write_record_once(
    path: &Path,
    bytes: &[u8],
    _approval: ReviewAcknowledged,
) -> Result<(), ImportAckCode> {
    persistence::write_record_once(path, bytes).map_err(|refused| match refused {
        persistence::RecordOnce::Exists => ImportAckCode::AlreadyRecorded,
        persistence::RecordOnce::Failed => ImportAckCode::ImportFileWriteFailed,
    })
}

/// `operator_review` for a readback of a doubted batch: whether a recorded
/// review still covers this doubt and this voucher. `None` when the batch has
/// no observed doubt. It changes no verdict.
pub(super) fn operator_review(
    imports: &Path,
    line: &ImportLedgerLine,
    rows: &[ReadVoucher],
    bindings: Bindings<'_>,
) -> Option<Value> {
    if line.vouchers.len() > 1 {
        return batch_operator_review(imports, line, rows, bindings);
    }
    let masters = read_masters_records(imports, &line.batch_id);
    let record = read_masters_record_raw(&masters_ack_path(imports, &line.batch_id));
    let raw = match (masters, &record) {
        (MastersRecord::Doubt { raw }, _) => raw,
        // A doubt whose own file is absent can take no review (#722). With a
        // review already recorded, that review reads stale below instead.
        (MastersRecord::DoubtRecordUnavailable, Ok(None)) => {
            return Some(json!({"state":"doubt_record_unavailable"}))
        }
        (_, Ok(None)) => return None,
        // A record whose doubt can no longer be read answers nothing it can
        // be checked against, and says so rather than disappearing.
        (MastersRecord::Unreadable, _) => return Some(json!({"state":"unreadable"})),
        (_, _) => {
            return Some(json!({"state":"stale","covers_doubt":false,"voucher_unchanged":false}))
        }
    };
    let record = match record {
        Ok(None) => return Some(json!({"state":"absent"})),
        Ok(Some((_, value))) => serde_json::from_value::<AckRecord>(value).ok(),
        Err(()) => None,
    };
    let Some(record) = record.filter(|record| record.version == RECORD_VERSION) else {
        return Some(json!({"state":"unreadable"}));
    };
    let covers_doubt = record.batch_id == line.batch_id
        && batch_guid_matches(&line.company_guid, &record.company_guid)
        && record.doubt_sha256 == sha256_hex(&raw);
    let row = marked_row(line, rows, bindings);
    let voucher_unchanged = record.voucher_fingerprint_fields == FINGERPRINT_FIELDS
        // The fingerprint also covers the GUID and MASTERID today; they are
        // compared on their own as well, and the ALTERID only here.
        && row.is_some_and(|row| {
            row.guid.as_deref() == Some(record.voucher_guid.as_str())
                && row.master_id.as_deref() == Some(record.voucher_master_id.as_str())
                && row.alter_id == Some(record.alter_id)
                && voucher_fingerprint(row) == record.voucher_fingerprint_sha256
        });
    Some(json!({
        "state": if covers_doubt && voucher_unchanged { "current" } else { "stale" },
        "reviewed_at": record.reviewed_at,
        "covers_doubt": covers_doubt,
        "voucher_unchanged": voucher_unchanged,
    }))
}

/// `operator_review` for a batch: each kind of doubt reported on its own,
/// `pending` while that kind's verdict is not recorded,
/// `doubt_record_unavailable` where the check record holds a doubt whose own
/// file is absent (#722; a review already recorded then reads stale), and
/// `null` where no doubt of that kind is observed. A review covers only the doubt
/// it names, and only while every voucher it bound is unchanged; a stale
/// review names the vouchers that changed. `None` when no doubt is observed.
fn batch_operator_review(
    imports: &Path,
    line: &ImportLedgerLine,
    rows: &[ReadVoucher],
    bindings: Bindings<'_>,
) -> Option<Value> {
    let mut reviews = serde_json::Map::new();
    let mut any = false;
    for kind in DoubtKind::possible(line.vouchers.len()) {
        let review = match kind.read(imports, &line.batch_id) {
            MastersRecord::Doubt { raw } => {
                any = true;
                batch_review_state(imports, line, rows, *kind, &raw, bindings)
            }
            MastersRecord::Unreadable => {
                any = true;
                json!({"state":"unreadable"})
            }
            // A review whose doubt can no longer be read answers nothing, and
            // says so rather than disappearing: a review record outranks a
            // doubt file that is now absent.
            MastersRecord::Pending
            | MastersRecord::NoDoubt
            | MastersRecord::DoubtRecordUnavailable
                if kind.ack_path(imports, &line.batch_id).exists() =>
            {
                any = true;
                json!({"state":"stale","covers_doubt":false,"vouchers_unchanged":false})
            }
            MastersRecord::DoubtRecordUnavailable => {
                any = true;
                json!({"state":"doubt_record_unavailable"})
            }
            MastersRecord::Pending => {
                any = true;
                json!({"state":"pending"})
            }
            MastersRecord::NoDoubt => Value::Null,
        };
        reviews.insert(kind.name().into(), review);
    }
    any.then_some(Value::Object(reviews))
}

fn batch_review_state(
    imports: &Path,
    line: &ImportLedgerLine,
    rows: &[ReadVoucher],
    kind: DoubtKind,
    doubt_raw: &[u8],
    bindings: Bindings<'_>,
) -> Value {
    let record = match read_masters_record_raw(&kind.ack_path(imports, &line.batch_id)) {
        Ok(None) => return json!({"state":"absent"}),
        Ok(Some((_, value))) => serde_json::from_value::<BatchAckRecord>(value).ok(),
        Err(()) => None,
    };
    let Some(record) = record.filter(|record| record.version == BATCH_RECORD_VERSION) else {
        return json!({"state":"unreadable"});
    };
    let covers_doubt = record.batch_id == line.batch_id
        && batch_guid_matches(&line.company_guid, &record.company_guid)
        && record.doubt == kind.name()
        && record.doubt_sha256 == sha256_hex(doubt_raw)
        && record
            .vouchers
            .iter()
            .map(|voucher| voucher.bridge_txn_id.as_str())
            .eq(line
                .vouchers
                .iter()
                .map(|voucher| voucher.bridge_txn_id.as_str()));
    let changed = record
        .vouchers
        .iter()
        .filter(|reviewed| {
            let row = line
                .vouchers
                .iter()
                .find(|voucher| voucher.bridge_txn_id == reviewed.bridge_txn_id)
                .and_then(|voucher| marked_row_for(line, voucher, rows, bindings));
            !(record.voucher_fingerprint_fields == FINGERPRINT_FIELDS
                && row.is_some_and(|row| {
                    row.guid.as_deref() == Some(reviewed.guid.as_str())
                        && row.master_id.as_deref() == Some(reviewed.master_id.as_str())
                        && row.alter_id == Some(reviewed.alter_id)
                        && voucher_fingerprint(row) == reviewed.fingerprint_sha256
                }))
        })
        .map(|reviewed| reviewed.bridge_txn_id.clone())
        .collect::<Vec<_>>();
    let vouchers_unchanged = changed.is_empty();
    json!({
        "state": if covers_doubt && vouchers_unchanged { "current" } else { "stale" },
        "reviewed_at": record.reviewed_at,
        "covers_doubt": covers_doubt,
        "vouchers_unchanged": vouchers_unchanged,
        "changed_vouchers": changed,
    })
}

impl Server {
    pub(in crate::agent) async fn acknowledge_post_review(
        &self,
        args: &Value,
    ) -> Result<ToolOutcome, ToolFailure> {
        // The release of an invoice stop is its own act with its own record, and
        // never one of the doubts below: this review "unblocks nothing".
        if args.get("doubt").and_then(Value::as_str) == Some("invoice_stop") {
            return self.release_invoice_stop(args).await;
        }
        // A batch matched by content only has no doubt to review: its record
        // is its own, and binds no voucher (#1039).
        if args.get("doubt").and_then(Value::as_str) == Some("content_only") {
            return self.review_content_only(args).await;
        }
        // A batch Tally answered as creating none of its vouchers is settled
        // by the person, with a record of its own; nothing is sent (#1709).
        if args.get("doubt").and_then(Value::as_str) == Some("not_created") {
            return self.settle_not_created(args).await;
        }
        // A batch a restore of the book covers has its rows released by the
        // person, with a record of its own; nothing is sent (#1038).
        if args.get("doubt").and_then(Value::as_str) == Some("rolled_back") {
            return self.release_rolled_back_rows(args).await;
        }
        let batch_id = required_string(args, "batch_id")?;
        let imports = self.imports_dir()?;
        let ledger::BatchSnapshot {
            batch: line,
            dispatched,
            ..
        } = self
            .latest_import_snapshot(batch_id)?
            .ok_or(ImportAckCode::ImportBatchNotFound)?;
        // Refused before any read or dialog: nothing was posted.
        if !dispatched || line.vouchers.is_empty() {
            return Err(ImportAckCode::BatchNotPosted.into());
        }
        let requested = match args.get("doubt") {
            None | Some(Value::Null) => None,
            Some(value) => Some(
                value
                    .as_str()
                    .and_then(DoubtKind::parse)
                    .ok_or(ImportAckCode::DoubtInvalid)?,
            ),
        };
        let states = doubt_states(&imports, &line);
        let kind = select_doubt(requested, &states)
            .map_err(|code| with_doubt_cause(ToolFailure::from(code), code))?;
        let state = states
            .iter()
            .find(|(state_kind, _)| *state_kind == kind)
            .map(|(_, state)| state);
        // A doubt the check record holds without its own file can take no
        // review, so it is refused before a recorded review can answer: that
        // review is stale, and the refusal names the missing file, not the
        // stale record (#770). No read can bring the file back: a readback
        // records a masters verdict only while the check is pending, and this
        // one has its verdict. A check the read below finishes as a doubt
        // whose file cannot be written is refused after it, by `admit_review`.
        if state == Some(&MastersRecord::DoubtRecordUnavailable) {
            return Err(ImportAckCode::DoubtRecordUnavailable.into());
        }
        // A record already answers it only if it covers this doubt (#808).
        // The path is built from the journal's batch id, never the argument.
        let ack_path = kind.ack_path(&imports, &line.batch_id);
        let batch = line.vouchers.len() > 1;
        match (recorded_review(&ack_path), state) {
            (Some(recorded), Some(MastersRecord::Doubt { raw })) => {
                return Err(recorded.answer(raw).into())
            }
            // A pending masters check can finish as a doubt in the read below,
            // and the record is compared with that doubt after it. A batch's
            // pending step verdict only a post records, so no read finishes it;
            // a record beside it, or beside anything else, answers as before.
            (Some(RecordedReview::Covers(_)), Some(MastersRecord::Pending))
                if !(batch && kind == DoubtKind::BatchStep) => {}
            (None, _) => {}
            (Some(_), _) => return Err(ImportAckCode::AlreadyRecorded.into()),
        }
        // For a batch, what no read can change is refused before any read: no
        // doubt of the named kind, or a step verdict left pending, which only
        // a post records. For one voucher, no doubt and a pending check are
        // refused after the read, which can finish the check.
        if batch {
            match (kind, state) {
                (_, Some(MastersRecord::NoDoubt)) => {
                    return Err(ImportAckCode::NoObservedDoubt.into())
                }
                (DoubtKind::BatchStep, Some(MastersRecord::Pending)) => {
                    return Err(ImportAckCode::CheckPending.into())
                }
                _ => {}
            }
        }

        let mut rows = None;
        let first = self.verify_for_review(args, &mut rows).await?;
        let evidence = first.evidence.clone();
        let fail =
            |code: ImportAckCode| ToolFailure::from(code).with_prior_evidence(evidence.clone());
        let fail_string =
            |code: String| ToolFailure::from(code).with_prior_evidence(evidence.clone());
        let rows = rows.unwrap_or_default();
        // The verification just made may have bound the post to its span: read
        // the binding after it, never from the snapshot taken before.
        let bound = match self
            .latest_import_snapshot(batch_id)
            .map_err(|code| ToolFailure::from(code).with_prior_evidence(evidence.clone()))?
            .and_then(|snapshot| snapshot.span_verdict)
        {
            Some(ledger::PostSpanVerdict::Bound(bound)) => Some(bound),
            _ => None,
        };
        let bindings = bound.as_deref();
        if requested.is_none() {
            still_the_only_doubt(&doubt_states(&imports, &line))
                .map_err(|code| with_doubt_cause(fail(code), code))?;
        }
        let shown =
            admit_review(&imports, &line, &first.payload, &rows, kind, bindings).map_err(fail)?;
        // Read again, not reused: a review recorded by another call during
        // the read answers here, before the dialog.
        if let Some(recorded) = recorded_review(&ack_path) {
            return Err(fail(recorded.answer(&shown.doubt_raw)));
        }
        let doubt: Value = serde_json::from_slice(&shown.doubt_raw).unwrap_or_default();
        let company_name = line
            .company
            .as_ref()
            .map(|company| company.name.clone())
            .unwrap_or_default();
        let reviewed_rows = line
            .vouchers
            .iter()
            .filter_map(|voucher| marked_row_for(&line, voucher, &rows, bindings))
            .collect::<Vec<_>>();
        let preview = if batch {
            batch_review_preview(&line, kind, &company_name, &doubt, &reviewed_rows)
        } else {
            let marker = format!(
                "{NARRATION_MARKER_PREFIX}{}]",
                line.attribution_tag(&line.vouchers[0])
            );
            review_preview(
                &line.batch_id,
                &marker,
                &company_name,
                &doubt,
                reviewed_rows[0],
            )
        }
        .map_err(fail)?;
        let shown_vouchers = reviewed_rows
            .iter()
            .map(|row| {
                json!({
                    "date": row.date, "voucher_number": row.voucher_number, "narration": row.narration,
                    "entries": row.entries.iter().map(|entry| json!({
                        "ledger": entry.ledger, "amount": entry.amount,
                        "is_deemed_positive": entry.is_deemed_positive,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>();

        // The dialog's title names how many vouchers it shows (#746).
        let count = VoucherCount::new(reviewed_rows.len())
            .ok_or_else(|| fail(ImportAckCode::ReadbackNotMatched))?;
        let approval = ReviewAcknowledged::confirm(ReviewKind::Review, count, &preview)
            .await
            .map_err(fail_string)?;

        // What was approved must still be what Tally and the records hold.
        let mut rows_after = None;
        let second = self.verify_for_review(args, &mut rows_after).await?;
        let evidence = combine_evidence(evidence.clone(), second.evidence.clone());
        let fail =
            |code: ImportAckCode| ToolFailure::from(code).with_prior_evidence(evidence.clone());
        let rows_after = rows_after.unwrap_or_default();
        // A check that stayed pending through the first read (its catalogue
        // read failed) can finish as a second doubt now (#756).
        if requested.is_none() {
            still_the_only_doubt(&doubt_states(&imports, &line))
                .map_err(|code| with_doubt_cause(fail(code), code))?;
        }
        let again = admit_review(
            &imports,
            &line,
            &second.payload,
            &rows_after,
            kind,
            bindings,
        );
        if again.as_ref() != Ok(&shown) {
            return Err(fail(ImportAckCode::ChangedWhileReviewing));
        }
        let local_account_label = std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .ok();
        // One voucher keeps the single-voucher record exactly; a batch binds
        // every voucher and the doubt it covers.
        let bytes = if batch {
            serde_json::to_vec_pretty(&BatchAckRecord {
                version: BATCH_RECORD_VERSION,
                batch_id: line.batch_id.clone(),
                company_guid: line.company_guid.clone(),
                doubt: kind.name().into(),
                doubt_sha256: sha256_hex(&shown.doubt_raw),
                vouchers: shown.vouchers.clone(),
                voucher_fingerprint_fields: FINGERPRINT_FIELDS.to_string(),
                shown: json!(shown_vouchers),
                reviewed_at: now(),
                local_account_label,
            })
        } else {
            let voucher = &shown.vouchers[0];
            serde_json::to_vec_pretty(&AckRecord {
                version: RECORD_VERSION,
                batch_id: line.batch_id.clone(),
                company_guid: line.company_guid.clone(),
                voucher_guid: voucher.guid.clone(),
                voucher_master_id: voucher.master_id.clone(),
                doubt_sha256: sha256_hex(&shown.doubt_raw),
                voucher_fingerprint_sha256: voucher.fingerprint_sha256.clone(),
                voucher_fingerprint_fields: FINGERPRINT_FIELDS.to_string(),
                alter_id: voucher.alter_id,
                shown: shown_vouchers[0].clone(),
                reviewed_at: now(),
                local_account_label,
            })
        }
        .map_err(|_| fail(ImportAckCode::ProofSerializationFailed))?;
        write_record_once(&ack_path, &bytes, approval).map_err(fail)?;
        Ok(ToolOutcome {
            payload: json!({
                "company": second.payload["company"],
                "result": {
                    "batch_id": line.batch_id,
                    "dispatch": {"state": second.payload["result"]["dispatch"]["state"]},
                    // Read back as verify_import reports it, not asserted.
                    "operator_review": operator_review(&imports, &line, &rows_after, bindings),
                },
            }),
            evidence,
            company_guid: Some(line.company_guid.clone()),
            truncated: false,
        })
    }
}

#[cfg(test)]
#[path = "agent_import_ack_unit_tests.rs"]
mod tests;
