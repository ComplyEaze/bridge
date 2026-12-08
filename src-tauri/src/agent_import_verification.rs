//! Read-back verification of an imported batch.
//!
//! Parses the verification collection, corroborates its window, attributes each
//! observed voucher to the batch by narration marker or accounting fingerprint,
//! classifies every expected voucher, finds duplicates, and renders the proof.
//! Moved out of `agent_import.rs` with only visibility and `super::` paths changed;
//! nothing here dispatches to Tally.
use super::super::failure_code::{
    FailureCode, ImportBuildCode, ImportVerificationCode, ImportVerifyCode, ReadCode,
    VoucherReadCode,
};
use super::*;

pub(super) fn parse_import_vouchers(
    xml: &str,
    company_guid: &str,
) -> Result<ImportReadSource, FailureCode> {
    ImportReadSource::admit(parse_import_voucher_rows(xml, company_guid)?)
}

/// Parse one verification response into rows **without admitting them.**
///
/// `ImportReadSource::admit` enforces identity uniqueness across the whole row
/// set, so a window read in parts must be admitted **once over the union** — not
/// per part. Admitting each part separately would check uniqueness only within
/// each part and let a voucher duplicated across two sub-windows through, which
/// is exactly the kind of thing this read exists to catch.
pub(super) fn parse_import_voucher_rows(
    xml: &str,
    company_guid: &str,
) -> Result<Vec<ReadVoucher>, FailureCode> {
    let parsed =
        super::super::parse_import_verification_rows(xml, company_guid).map_err(|code| {
            let any_of = |codes: &[FailureCode]| codes.contains(&code);
            // Preserve the import error contract while sharing scalar admission.
            if code == ReadCode::ReadProtocolInvalid.into()
                && super::super::validate_agent_envelope(xml).is_err()
            {
                ImportVerificationCode::ProtocolInvalid.into()
            } else if any_of(&[
                ReadCode::ReadProtocolInvalid.into(),
                VoucherReadCode::ChangeRowCoreFieldInvalid.into(),
                VoucherReadCode::DateInvalid.into(),
                VoucherReadCode::EffectiveDateInvalid.into(),
                VoucherReadCode::ReferenceDateInvalid.into(),
                VoucherReadCode::AccountingStateNotObserved.into(),
            ]) {
                ImportVerificationCode::ExportInvalid.into()
            } else if any_of(&[
                VoucherReadCode::SourceIdentityInvalid.into(),
                VoucherReadCode::CompanyIdentityInvalid.into(),
            ]) {
                ImportVerifyCode::IdentityInvalid.into()
            } else if code == ReadCode::VoucherAmountInvalid.into() {
                ImportVerificationCode::AmountInvalid.into()
            } else if code == VoucherReadCode::MasterIdInvalid.into() {
                ImportVerificationCode::MasterIdInvalid.into()
            } else {
                code
            }
        })?;
    let mut rows: Vec<ReadVoucher> = parsed
        .into_iter()
        .map(|row| serde_json::from_value(row).map_err(|_| ImportVerificationCode::ExportInvalid))
        .collect::<Result<_, _>>()?;
    // The shared parser has validated these lexemes; comparisons use canonical
    // Yes/No while preserving original amount strings for proof output.
    for entry in rows.iter_mut().flat_map(|row| &mut row.entries) {
        entry.is_deemed_positive = entry.is_deemed_positive.trim().to_string();
    }
    Ok(rows)
}

// File preflight and later verification require the same window and row identities.
pub(super) fn verification_window_identities(
    observed: &ImportReadSource,
    from: &str,
    to: &str,
) -> Result<BTreeSet<(String, u64)>, String> {
    if observed.rows.iter().any(|voucher| {
        let date = voucher.date.as_str();
        date < from || date > to
    }) {
        return Err(ReadCode::WindowNotHonoured.as_str().to_string());
    }
    observed
        .rows
        .iter()
        .map(|voucher| {
            Ok((
                voucher
                    .guid
                    .clone()
                    .ok_or_else(|| "verification_incomplete:window_not_corroborated".to_string())?,
                voucher
                    .alter_id
                    .ok_or_else(|| "verification_incomplete:window_not_corroborated".to_string())?,
            ))
        })
        .collect()
}

pub(super) fn corroborate_verification_window(
    observed: &ImportReadSource,
    corroboration: &ImportReadSource,
    from: &str,
    to: &str,
) -> Result<(), String> {
    // This collection request has no row limit. The MCP output-page setting
    // cannot establish source truncation; corroborate the observed identity set
    // independently of that presentation cap.
    if verification_window_identities(observed, from, to)?
        != verification_window_identities(corroboration, from, to)?
    {
        return Err("verification_incomplete:window_not_corroborated".to_string());
    }
    Ok(())
}

pub(super) fn canonical_verification_amount(value: &str) -> Result<String, ImportVerificationCode> {
    ExactDecimal::parse(value.to_string())
        .and_then(|amount| amount.checked_add(&ExactDecimal::zero()))
        .map(|amount| amount.as_str().to_string())
        .map_err(|_| ImportVerificationCode::AmountInvalid)
}

/// What a batch voucher and a book row are matched by. Every voucher but a
/// numbered invoice is matched by its content (date, type, entries) and
/// serialises as that triple always has, so the duplicate report's hash of
/// such a row does not change. An invoice is matched by its date, type and
/// number (owner decision of 7 Oct 2026, ADR 0004): two invoices that differ
/// only by number are two documents.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum VerificationFingerprint {
    Content(Option<String>, Option<String>, Vec<String>),
    Numbered(Option<String>, Option<String>, String),
}

impl Serialize for VerificationFingerprint {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Content(date, voucher_type, entries) => {
                (date, voucher_type, entries).serialize(serializer)
            }
            Self::Numbered(date, voucher_type, number) => {
                json!({"numbered": [date, voucher_type, number]}).serialize(serializer)
            }
        }
    }
}

/// How a batch's invoice is recognised among the rows of its voucher type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InvoiceIdentity {
    /// By its number: a row with another number is another document, even
    /// with the same figures.
    ByNumber,
    /// By its number, and by its figures whatever the number. Used while this
    /// machine's journal holds another batch with the same figures that was
    /// sent and has not been read back as posted: a post whose answer was lost
    /// may be this invoice under the number it was first given.
    ByNumberOrFigures,
}

impl InvoiceIdentity {
    /// The identity to use beside `unsettled_twin`, the batch of this machine
    /// with the invoice's figures that was sent and whose latest status is not
    /// a verified post.
    pub(super) fn beside(unsettled_twin: Option<&str>) -> Self {
        match unsettled_twin {
            Some(_) => Self::ByNumberOrFigures,
            None => Self::ByNumber,
        }
    }
}

/// The batch's one invoice, as the rows of its type are compared with it.
pub(super) struct InvoiceKey<'a> {
    voucher_type: &'a str,
    key: VerificationFingerprint,
    content: VerificationFingerprint,
    identity: InvoiceIdentity,
}

/// A voucher number as two numbers are compared for absence: trimmed, ASCII
/// case ignored, and the leading zeros of each run of digits dropped (a run of
/// zeros alone keeps one), so `bp/0051` and `BP/51` fold alike. Tally's own
/// duplicate guard and its number filter ignore case but not a dropped zero
/// (row 2162-S4), so a person reading the two as one invoice is what this
/// guards; the rule was decided for #2162 on 4 Nov 2026. Each run is folded
/// on its own, so `1.05` and `1.5` fold alike too, which only refuses more.
/// Spaces inside a
/// number are kept: what Tally does with them is not measured. `None` for a
/// number that is absent, empty or blank. Looser than the comparison after a
/// post (`voucher_diffs`), so it refuses more.
pub(super) fn folded_number(number: &str) -> Option<String> {
    let number = number.trim();
    if number.is_empty() {
        return None;
    }
    let mut folded = String::with_capacity(number.len());
    let mut run = String::new();
    // Each character, then one `None` that ends the last run of digits.
    for character in number.chars().map(Some).chain(std::iter::once(None)) {
        if let Some(digit) = character.filter(char::is_ascii_digit) {
            run.push(digit);
            continue;
        }
        if !run.is_empty() {
            let kept = run.trim_start_matches('0');
            folded.push_str(if kept.is_empty() { "0" } else { kept });
            run.clear();
        }
        if let Some(character) = character {
            folded.push(character.to_ascii_uppercase());
        }
    }
    Some(folded)
}

/// The number an invoice is matched by; `None` for every other voucher and for
/// an invoice that carries none, which is then matched by content like them.
fn invoice_number(voucher: &ImportVoucher) -> Option<String> {
    voucher
        .voucher_type
        .invoice_class()
        .is_some()
        .then(|| voucher.voucher_number.as_deref().and_then(folded_number))
        .flatten()
}

fn entries_match(expected: &ImportVoucher, matched: &ReadVoucher) -> bool {
    canonical_entry_fingerprint(expected) == actual_entry_fingerprint(matched)
}

#[derive(Default)]
struct VerificationCandidates {
    remaining: BTreeSet<usize>,
    after_mark: BTreeSet<usize>,
    consumed: bool,
}

impl VerificationCandidates {
    fn insert(&mut self, index: usize, after_mark: bool) {
        self.remaining.insert(index);
        if after_mark {
            self.after_mark.insert(index);
        }
    }
    fn consume(&mut self, index: usize) {
        self.consumed |= self.remaining.remove(&index);
        self.after_mark.remove(&index);
    }
}

/// A batch voucher's date, type and entries, the amounts in canonical form.
fn expected_content(voucher: &ImportVoucher) -> VerificationFingerprint {
    VerificationFingerprint::Content(
        Some(voucher.date.as_str().to_owned()),
        Some(voucher.filed_type_name().to_string()),
        canonical_entry_fingerprint(voucher),
    )
}

/// The fingerprint a batch voucher is matched by: an invoice's date, type and
/// number, every other voucher's date, type and entries. One function, so the
/// copy search for a cancelled voucher (#806) and the matching use the same
/// key.
pub(super) fn expected_fingerprint(voucher: &ImportVoucher) -> VerificationFingerprint {
    match invoice_number(voucher) {
        Some(number) => VerificationFingerprint::Numbered(
            Some(voucher.date.as_str().to_owned()),
            Some(voucher.filed_type_name().to_string()),
            number,
        ),
        None => expected_content(voucher),
    }
}

/// At most this many effective copies of one cancelled voucher are listed;
/// the count is exact (#806).
const MAX_EFFECTIVE_COPIES_LISTED: usize = 5;

fn observed_content(voucher: &ReadVoucher) -> VerificationFingerprint {
    VerificationFingerprint::Content(
        Some(voucher.date.as_str().to_owned()),
        voucher.voucher_type.clone(),
        actual_entry_fingerprint(voucher),
    )
}

/// The fingerprint a book row is matched by. A row of the batch invoice's
/// voucher type takes the invoice's own key when it is the same document: it
/// carries no number and has the invoice's figures (so a read that dropped the
/// number never makes an invoice look absent), or, under
/// `InvoiceIdentity::ByNumberOrFigures`, it has the invoice's figures whatever
/// its number. Otherwise such a row is keyed by its own number. Every other
/// row, and every row when the batch holds no invoice, is keyed by content.
pub(super) fn observed_fingerprint(
    voucher: &ReadVoucher,
    invoice: Option<&InvoiceKey<'_>>,
) -> VerificationFingerprint {
    let content = observed_content(voucher);
    let Some(invoice) =
        invoice.filter(|invoice| voucher.voucher_type.as_deref() == Some(invoice.voucher_type))
    else {
        return content;
    };
    let same_figures = content == invoice.content;
    match voucher.voucher_number.as_deref().and_then(folded_number) {
        None if same_figures => invoice.key.clone(),
        None => content,
        Some(_) if same_figures && invoice.identity == InvoiceIdentity::ByNumberOrFigures => {
            invoice.key.clone()
        }
        Some(number) => VerificationFingerprint::Numbered(
            Some(voucher.date.as_str().to_owned()),
            voucher.voucher_type.clone(),
            number,
        ),
    }
}

/// How a batch's vouchers can be attributed to rows of the book.
#[derive(Clone, Copy, Debug)]
pub(super) enum Attribution<'a> {
    /// By the `[BRIDGE:...]` narration tag: the hand-import file, a native
    /// post made before the pre-POST mark was recorded, and the check made
    /// before a native POST.
    Tag,
    /// A native post that sent no tag, attributed only by the vouchers its own
    /// POST was bound to by its AlterID span (`agent_import_span_identity.rs`),
    /// if it was bound. A row carrying the batch's tag cannot be one of the
    /// vouchers this POST created, so the tag attributes nothing: such a row
    /// (a hand import of the batch's file) is matched by content only.
    Span(Option<&'a [super::span_identity::PostedVoucherIdentity]>),
}

/// Verifies a batch against a window read. Bound vouchers rank first, so a
/// bound voucher is found by its GUID, not by a narration tag or its content.
/// A bound voucher the window does not hold is `bound_not_in_window`, never
/// `not_found`: it was posted, so its absence here is not evidence that it is
/// absent.
#[cfg(test)]
pub(super) fn verify_batch(
    line: &ImportLedgerLine,
    observed: &ImportReadSource,
    attribution: Attribution<'_>,
) -> Result<Value, FailureCode> {
    verify_batch_as(line, observed, attribution, InvoiceIdentity::ByNumber)
}

/// [`verify_batch`], with how the batch's invoice is recognised. Production
/// callers choose it from the journal (`unsettled_invoice_twin`); a batch
/// with no invoice reads the same either way.
pub(super) fn verify_batch_as(
    line: &ImportLedgerLine,
    observed: &ImportReadSource,
    attribution: Attribution<'_>,
    invoice_identity: InvoiceIdentity,
) -> Result<Value, FailureCode> {
    let (bindings, tags_attribute) = match attribution {
        Attribution::Tag => (None, true),
        Attribution::Span(bindings) => (bindings, false),
    };
    // Only the book's side is normalised here. A batch's amounts are compared in the canonical
    // form their type holds (`canonical_entry_fingerprint`); the batch and the XML written
    // from it keep the lexeme, so a saved batch stays bound to its bytes.
    let mut comparison_observed = observed.rows.clone();
    for entry in comparison_observed.iter_mut().flat_map(|v| &mut v.entries) {
        entry.amount = canonical_verification_amount(&entry.amount)?;
    }
    let observed = comparison_observed.as_slice();
    let observed_identities = observed
        .iter()
        .map(observed_voucher_identity)
        .collect::<Result<Vec<_>, _>>()?;
    let mut fully_verified_identities = BTreeSet::new();
    let mut rows = Vec::new();
    // An invoice is built alone, so a batch holds at most one. A batch that
    // held more than one numbered invoice is matched as every other voucher
    // is, by content: the stricter rule.
    let numbered = line
        .vouchers
        .iter()
        .filter(|voucher| invoice_number(voucher).is_some())
        .collect::<Vec<_>>();
    let invoice = match numbered.as_slice() {
        [voucher] => Some(InvoiceKey {
            voucher_type: voucher.filed_type_name(),
            key: expected_fingerprint(voucher),
            content: expected_content(voucher),
            identity: invoice_identity,
        }),
        _ => None,
    };
    let expected_fingerprints = line
        .vouchers
        .iter()
        .map(|voucher| match invoice {
            Some(_) => expected_fingerprint(voucher),
            None => expected_content(voucher),
        })
        .collect::<Vec<VerificationFingerprint>>();
    let observed_fingerprints = observed
        .iter()
        .map(|row| observed_fingerprint(row, invoice.as_ref()))
        .collect::<Vec<_>>();
    let mut expected_fingerprint_counts = BTreeMap::new();
    for fingerprint in &expected_fingerprints {
        *expected_fingerprint_counts
            .entry(fingerprint)
            .or_insert(0_usize) += 1;
    }
    let expected_markers = line
        .vouchers
        .iter()
        .map(|voucher| line.attribution_tag(voucher))
        .collect::<Vec<_>>();
    let expected_tags = expected_markers
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    // Source admission permits at most one well-formed reserved marker. Parse it
    // once, then reserve expected tags before any fingerprint fallback is used.
    let observed_tags = observed
        .iter()
        .map(|voucher| {
            narration_markers(voucher.narration.as_deref()?)
                .next()
                .flatten()
        })
        .collect::<Vec<_>>();
    // Each bound voucher's row, found by the GUID its POST created. A bound row
    // takes part in no tag or fingerprint match: it is already attributed.
    let bound_rows = line
        .vouchers
        .iter()
        .map(|voucher| {
            let identity = bindings?
                .iter()
                .find(|identity| identity.bridge_txn_id == voucher.bridge_txn_id)?;
            Some((
                identity,
                observed
                    .iter()
                    .position(|row| row.guid.as_deref() == Some(identity.guid.as_str())),
            ))
        })
        .collect::<Vec<_>>();
    let bound_indexes = bound_rows
        .iter()
        .filter_map(|bound| bound.and_then(|(_, index)| index))
        .collect::<BTreeSet<_>>();
    let mut tagged = BTreeMap::<&str, VerificationCandidates>::new();
    let mut fallback = BTreeMap::<&VerificationFingerprint, VerificationCandidates>::new();
    for (index, voucher) in observed.iter().enumerate() {
        if bound_indexes.contains(&index) {
            continue;
        }
        let after_mark = line
            .pre_import_mark
            .value
            .is_some_and(|mark| voucher.alter_id.is_some_and(|id| id > mark));
        if let Some(tag) =
            observed_tags[index].filter(|tag| tags_attribute && expected_tags.contains(tag))
        {
            tagged.entry(tag).or_default().insert(index, after_mark);
        } else {
            fallback
                .entry(&observed_fingerprints[index])
                .or_default()
                .insert(index, after_mark);
        }
    }
    let mut ambiguous_within_batch = Vec::new();
    let mut counts = BTreeMap::from([
        ("bound_not_in_window", 0_u64),
        ("posted_verified", 0_u64),
        ("matching_content_observed", 0),
        ("posted_not_effective", 0),
        ("posted_divergent", 0),
        ("not_found", 0),
        ("not_attributable", 0),
        ("duplicate_fingerprint", 0),
        ("cancelled_with_effective_copy", 0),
    ]);
    for (((expected, expected_key), marker_identity), bound) in line
        .vouchers
        .iter()
        .zip(&expected_fingerprints)
        .zip(&expected_markers)
        .zip(&bound_rows)
    {
        if let Some((identity, index)) = bound {
            let value = match index {
                None => {
                    counts
                        .entry("bound_not_in_window")
                        .and_modify(|count| *count += 1);
                    json!({"bridge_txn_id":expected.bridge_txn_id,"status":"bound_not_in_window","marker":"post_span_binding","guid":identity.guid,"master_id":identity.master_id.to_string(),"next_step":plain_next_step("bound_not_in_window")})
                }
                Some(index) => {
                    let matched = &observed[*index];
                    if matched.master_id.as_deref() != Some(identity.master_id.to_string().as_str())
                    {
                        // Refuse-only: the GUID found the row, but its MasterID
                        // is not the one bound. Nothing is attributed to it.
                        counts
                            .entry("not_attributable")
                            .and_modify(|count| *count += 1);
                        json!({"bridge_txn_id":expected.bridge_txn_id,"status":"not_attributable","marker":"post_span_binding","reason":"bound_master_id_changed"})
                    } else {
                        let mut value = attributed_status(
                            expected,
                            matched,
                            "post_span_binding",
                            entries_match(expected, matched),
                            WrittenNarration::Untagged,
                            &mut counts,
                        )?;
                        if value["status"] == "posted_verified" {
                            fully_verified_identities.insert(observed_identities[*index].clone());
                        }
                        if effective_date_not_observed(expected, matched) {
                            value["not_observed"] = json!(["effective_date"]);
                        }
                        value
                    }
                }
            };
            rows.push(value);
            continue;
        }
        let fingerprint_ambiguous_within_batch = expected_fingerprint_counts[expected_key] > 1;
        let tagged_group = tagged.get(marker_identity.as_str());
        let fingerprint_fallback = tagged_group.is_none();
        let group = tagged_group.or_else(|| fallback.get(expected_key));
        let marker = if fingerprint_fallback {
            "accounting_fingerprint"
        } else {
            "narration_tag"
        };
        let not_attributable = line.pre_import_mark.value.is_some()
            && group.is_some_and(|group| !fingerprint_fallback || !group.remaining.is_empty());
        let match_count = group.map_or(0, |group| group.after_mark.len());
        let matched_index = group.and_then(|group| group.after_mark.first().copied());
        let already_consumed = tagged_group.is_some_and(|group| group.consumed);
        let mut value = if not_attributable && match_count == 0 {
            counts
                .entry("not_attributable")
                .and_modify(|count| *count += 1);
            let reason = if already_consumed {
                "observed_voucher_already_attributed"
            } else if marker == "narration_tag" {
                "tag_precedes_pre_import_voucher_mark"
            } else {
                "fingerprint_precedes_pre_import_voucher_mark"
            };
            json!({"bridge_txn_id":expected.bridge_txn_id,"status":"not_attributable","marker":marker,"reason":reason})
        } else if match_count == 0 {
            counts.entry("not_found").and_modify(|count| *count += 1);
            json!({"bridge_txn_id":expected.bridge_txn_id,"status":"not_found"})
        } else if match_count > 1 {
            counts
                .entry("duplicate_fingerprint")
                .and_modify(|count| *count += 1);
            json!({"bridge_txn_id":expected.bridge_txn_id,"status":"duplicate_fingerprint","marker":marker,"matches":match_count})
        } else {
            let matched_index = matched_index.expect("one indexed candidate");
            if let Some(tag) = observed_tags[matched_index] {
                if let Some(group) = tagged.get_mut(tag) {
                    group.consume(matched_index);
                }
            }
            if let Some(group) = fallback.get_mut(&observed_fingerprints[matched_index]) {
                group.consume(matched_index);
            }
            let matched = &observed[matched_index];
            let effective_date_unobserved = effective_date_not_observed(expected, matched);
            // A row found by its tag, or any row of a batch tags attribute,
            // was written with the tag; a native post's row was not.
            let written = if !fingerprint_fallback || tags_attribute {
                WrittenNarration::Tagged(marker_identity.as_str())
            } else {
                WrittenNarration::Untagged
            };
            let diffs = voucher_diffs(expected, matched, entries_match(expected, matched), written);
            let mut matched_value = if !fingerprint_fallback {
                let value = attributed_status(
                    expected,
                    matched,
                    marker,
                    entries_match(expected, matched),
                    written,
                    &mut counts,
                )?;
                if value["status"] == "posted_verified" {
                    fully_verified_identities.insert(observed_identities[matched_index].clone());
                }
                value
            } else {
                counts
                    .entry("matching_content_observed")
                    .and_modify(|count| *count += 1);
                json!({"bridge_txn_id":expected.bridge_txn_id,"status":"matching_content_observed","marker":marker,"attribution":"not_established","accounting_effective":voucher_is_accounting_effective(matched)?,"diffs":diffs,"voucher_number":matched.voucher_number,"guid":matched.guid,"master_id":matched.master_id,"alter_id":matched.alter_id})
            };
            if effective_date_unobserved {
                matched_value["not_observed"] = json!(["effective_date"]);
            }
            matched_value
        };
        if fingerprint_fallback && fingerprint_ambiguous_within_batch {
            value["ambiguous_within_batch"] = Value::Bool(true);
            ambiguous_within_batch.push(expected.bridge_txn_id.clone());
        }
        rows.push(value);
    }
    // A cancelled batch voucher whose content was entered again (#806): the
    // effective rows carrying its fingerprint that no voucher of this batch
    // took and that carry no marker, so a person entered them, not a build.
    // Report-only: nothing is attributed through such a copy, since identical
    // content can be a genuine second transaction, and no verdict changes.
    // Each voucher pushed exactly one row above, in order.
    for (row, expected_key) in rows.iter_mut().zip(&expected_fingerprints) {
        if row["status"] != "posted_not_effective" || row["reason"] != "voucher_cancelled" {
            continue;
        }
        let mut copies = fallback
            .get(expected_key)
            .map(|group| {
                group
                    .remaining
                    .iter()
                    .copied()
                    .filter(|&index| {
                        observed_tags[index].is_none()
                            && observed[index].cancelled != Some(true)
                            && observed[index].optional != Some(true)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        copies.sort_by_key(|&index| observed[index].alter_id);
        if !copies.is_empty() {
            counts
                .entry("cancelled_with_effective_copy")
                .and_modify(|count| *count += 1);
        }
        let entries = copies
            .iter()
            .take(MAX_EFFECTIVE_COPIES_LISTED)
            .map(|&index| {
                let copy = &observed[index];
                let before_pre_import_mark = line
                    .pre_import_mark
                    .value
                    .zip(copy.alter_id)
                    .map(|(mark, alter_id)| alter_id <= mark);
                json!({"guid":copy.guid,"master_id":copy.master_id,"alter_id":copy.alter_id,"voucher_number":copy.voucher_number,"before_pre_import_mark":before_pre_import_mark})
            })
            .collect::<Vec<_>>();
        let mut observed_copies =
            json!({"count":copies.len(),"entries":entries,"attribution":"not_established"});
        if expected_fingerprint_counts[expected_key] > 1 {
            observed_copies["ambiguous_within_batch"] = Value::Bool(true);
        }
        row["effective_copies_observed"] = observed_copies;
    }
    // An invoice that its number does not find, or that reads cancelled: the
    // effective rows of its type with its figures and another number, as #806
    // lists a cancelled voucher's copies. Report-only: equal figures under
    // another number are another invoice unless a person says otherwise, so
    // nothing is attributed through them and no verdict changes.
    if let Some(invoice) = &invoice {
        for (row, expected) in rows.iter_mut().zip(&line.vouchers) {
            let cancelled =
                row["status"] == "posted_not_effective" && row["reason"] == "voucher_cancelled";
            if invoice_number(expected).is_none() || !(row["status"] == "not_found" || cancelled) {
                continue;
            }
            let mut others = (0..observed.len())
                .filter(|&index| {
                    !bound_indexes.contains(&index)
                        && observed_fingerprints[index] != invoice.key
                        && observed_content(&observed[index]) == invoice.content
                        && observed[index].cancelled != Some(true)
                        && observed[index].optional != Some(true)
                })
                .collect::<Vec<_>>();
            if others.is_empty() {
                continue;
            }
            others.sort_by_key(|&index| observed[index].alter_id);
            let entries = others
                .iter()
                .take(MAX_EFFECTIVE_COPIES_LISTED)
                .map(|&index| {
                    let other = &observed[index];
                    json!({"guid":other.guid,"master_id":other.master_id,"alter_id":other.alter_id,"voucher_number":other.voucher_number})
                })
                .collect::<Vec<_>>();
            row["same_figures_other_number"] =
                json!({"count":others.len(),"entries":entries,"attribution":"not_established"});
        }
    }
    let (batch_duplicates, unrelated_duplicates_in_window) = batch_duplicate_sets(
        observed,
        &observed_identities,
        &observed_fingerprints,
        &expected_fingerprint_counts,
        &observed_tags,
        &expected_tags,
        &fully_verified_identities,
    );
    Ok(
        json!({"counts":counts,"vouchers":rows,"duplicates":batch_duplicates,"unrelated_duplicates_in_window":unrelated_duplicates_in_window,"ambiguous_within_batch":ambiguous_within_batch}),
    )
}

/// What a confirmed Sales invoice row of a native post says about e-invoicing.
/// It states only what was sent: nothing here reads whether e-invoicing applies
/// to the company or the customer, or whether the voucher holds an IRN in Tally
/// (#2162).
pub(super) const NO_E_INVOICE_DETAILS_NOTE: &str = "ComplyEaze Bridge sent this invoice without e-invoice details, so it carries no IRN from this post. Where e-invoicing applies to this company and customer, generating the IRN is the CA's act; ComplyEaze Bridge does not generate one.";

/// Which e-invoice details the saved invoice detail records as sent. Only an
/// invoice sent without them gets a value (`None`); one that carried them gets
/// no note here, because the note would be false for it.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum EInvoiceDetailsSent {
    None,
}

impl EInvoiceDetailsSent {
    fn result(self) -> Value {
        match self {
            Self::None => json!({"details":self,"note":NO_E_INVOICE_DETAILS_NOTE}),
        }
    }
}

fn e_invoice_details_sent(expected: &ImportVoucher) -> Option<EInvoiceDetailsSent> {
    // Only a Sales invoice is e-invoiced by its own company. A note is
    // refused e-invoice details at the build; a Purchase's IRN, if any, is
    // the supplier's, so the note's words do not apply to it (#628).
    match expected.voucher_type {
        VoucherType::Sales => {}
        VoucherType::CreditNote
        | VoucherType::DebitNote
        | VoucherType::Purchase
        | VoucherType::Journal
        | VoucherType::Payment
        | VoucherType::Receipt
        | VoucherType::Contra => return None,
    }
    let detail = expected.invoice.as_ref()?;
    // A new field must be looked at here, because it may be e-invoice details.
    let invoice::InvoiceDetail {
        voucher_type_name: _,
        place_of_supply: _,
        round_off_ledger: _,
        original_invoice: _,
        supplier_bill_date: _,
        observed: _,
        e_invoice,
    } = detail;
    if e_invoice.is_some() {
        return None;
    }
    Some(EInvoiceDetailsSent::None)
}

/// The status of a voucher attributed to `matched` by an identity (its
/// narration tag, or the GUID its own POST was bound to), counted in `counts`.
fn attributed_status(
    expected: &ImportVoucher,
    matched: &ReadVoucher,
    marker: &str,
    entries_match: bool,
    narration: WrittenNarration<'_>,
    counts: &mut BTreeMap<&'static str, u64>,
) -> Result<Value, VoucherReadCode> {
    let diffs = voucher_diffs(expected, matched, entries_match, narration);
    let mut count = |key: &'static str| {
        counts.entry(key).and_modify(|count| *count += 1);
    };
    Ok(if matched.cancelled == Some(true) {
        // Tally drops a cancelled voucher's entries from this read
        // (measured for Journals only: protocol reference §9.14, PARTIAL,
        // for a gateway cancel; a screen cancel is captured in
        // fixtures/D3_CANCELLED_CAPTURE_PROVENANCE.md), so its entries
        // need not match: it is cancelled, not changed.
        // Only the header is compared, so a re-date before the cancel
        // still shows, if it stays inside the read window: a voucher
        // re-dated out of it is not read, so is not found unless another
        // voucher in the window has its content. The fingerprint branch
        // cannot see a cancelled row whose entries were dropped:
        // with no entries, no build's fingerprint matches.
        count("posted_not_effective");
        json!({"bridge_txn_id":expected.bridge_txn_id,"status":"posted_not_effective","marker":marker,"reason":"voucher_cancelled","diffs":voucher_diffs(expected, matched, true, narration),"voucher_number":matched.voucher_number,"guid":matched.guid,"master_id":matched.master_id,"alter_id":matched.alter_id})
    } else if diffs.is_empty() && voucher_is_accounting_effective(matched)? {
        count("posted_verified");
        let mut row = json!({"bridge_txn_id":expected.bridge_txn_id,"status":"posted_verified","marker":marker,"voucher_number":matched.voucher_number,"guid":matched.guid,"master_id":matched.master_id,"alter_id":matched.alter_id});
        if let Some(sent) = e_invoice_details_sent(expected) {
            row["e_invoice_sent"] = sent.result();
        }
        row
    } else if diffs.is_empty() {
        count("posted_not_effective");
        json!({"bridge_txn_id":expected.bridge_txn_id,"status":"posted_not_effective","marker":marker,"reason":"voucher_optional","voucher_number":matched.voucher_number,"guid":matched.guid,"master_id":matched.master_id,"alter_id":matched.alter_id})
    } else {
        count("posted_divergent");
        json!({"bridge_txn_id":expected.bridge_txn_id,"status":"posted_divergent","marker":marker,"diffs":diffs,"voucher_number":matched.voucher_number,"guid":matched.guid,"master_id":matched.master_id,"alter_id":matched.alter_id})
    })
}

/// Rewrites a verification of a post into a book that was rolled back after
/// it: a voucher the window does not hold is `book_rolled_back`, never
/// `not_found`, because it was posted and the book was then restored or
/// replaced. A rolled-back post is not evidence that its rows are absent.
pub(super) fn mark_book_rolled_back(result: &mut Value) {
    mark_not_found_as(result, "book_rolled_back");
    result["book_rolled_back"] = json!(true);
}

/// What a verified batch with no dispatch on record says of itself. It states
/// only what the journal shows: a journal replaced by an older copy, or the
/// journal of another computer, would not hold a post made elsewhere or since.
pub(super) const NOT_SENT_BY_BRIDGE_SUMMARY: &str = "Found in the book, not sent by ComplyEaze Bridge: this computer's import journal holds no dispatch for this batch. A post made from another computer, or recorded in a journal since replaced by an older copy, would not show here. This does not change the verification status.";

fn dispatch_state_is_sent(state: Option<&str>) -> bool {
    matches!(
        state,
        Some("posted_verified")
            | Some("reconciliation_required")
            | Some("previous_attempt_reconciled")
    )
}

fn remove_e_invoice_sent_without_native_dispatch(result: &mut Value) {
    if dispatch_state_is_sent(result["dispatch"]["state"].as_str()) {
        return;
    }
    if let Some(vouchers) = result["vouchers"].as_array_mut() {
        for voucher in vouchers {
            if let Some(fields) = voucher.as_object_mut() {
                fields.remove("e_invoice_sent");
            }
        }
    }
}

/// Beside the verdict, never instead of it, for a verified batch whose journal
/// records no dispatch (the same record `local_data_report` counts as sent).
/// A partly found batch is not marked. No row says what Bridge sent when the
/// batch has no native dispatch.
pub(super) fn mark_found_not_sent(result: &mut Value) {
    remove_e_invoice_sent_without_native_dispatch(result);
    result["dispatch_record"] =
        json!({"state":"none_on_record","summary":NOT_SENT_BY_BRIDGE_SUMMARY});
}

/// Rewrites a verification of a native post that carries no tag and was not
/// bound to its span: a voucher not found by its content is `sent_not_attributed`,
/// never `not_found`. It was sent, so an edit in Tally (which a tag used to
/// survive) is as likely as absence, and absence is never reported for it.
pub(super) fn mark_sent_not_attributed(result: &mut Value) {
    mark_not_found_as(result, "sent_not_attributed");
}

/// Why an untagged native post's vouchers that its content cannot find are not
/// found, as far as the post's own answer from Tally can say (bridge#1108).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UnmatchedCause {
    /// Tally's answer reported every counter, with `CREATED 0`, `EXCEPTIONS`
    /// equal to the vouchers sent and every other counter zero, and none of
    /// them is found. For a batch of two or more, the company's voucher mark
    /// was also read on both sides of the post and did not move. Only these
    /// captured shapes are read so (protocol reference §9.2; bridge#1108). A
    /// partly created batch is never read so here: a count does not say which
    /// voucher Tally rejected, and twins in one batch defeat matching by
    /// content. Its one refused voucher is named only by [`refused_in_part`].
    ReportedNotCreated,
    /// A later verification, reading the saved answer of the batch's own
    /// post: it reported every counter, `CREATED 0`, `EXCEPTIONS` equal to
    /// the vouchers sent and every other counter zero; for a batch of two
    /// or more, the post itself also recorded that the company's voucher
    /// mark moved by what Tally reported creating. That is all that is
    /// claimed. The voucher may since have been entered by hand in another
    /// form, so it is never read as not created: it stays
    /// `sent_not_attributed`, and its next step says what Tally reported
    /// when it was sent (bridge#1108).
    ReportedNotCreatedWhenSent,
    /// Anything else, including no recorded answer: an edit in Tally is as
    /// likely as absence, so the voucher is `sent_not_attributed`.
    NotEstablished,
}

/// The cause for `unmatched` vouchers of a post of `sent`, from the post's own
/// answer. Every counter must have been present in the answer: an omitted
/// counter is not an observed zero (§9.2). `voucher_step` is how far the
/// company's voucher mark moved across the post, `None` unless it was read on
/// both sides; a batch of two or more needs it measured at 0, which catches a
/// Tally that created something while answering `CREATED 0`.
pub(super) fn unmatched_cause(
    counters: Option<&bridge_tally_protocol::TallyImportResult>,
    sent: usize,
    unmatched: u64,
    voucher_step: Option<u64>,
) -> UnmatchedCause {
    let Some(counters) = counters else {
        return UnmatchedCause::NotEstablished;
    };
    let Ok(sent) = u64::try_from(sent) else {
        return UnmatchedCause::NotEstablished;
    };
    let step_confirms = sent == 1 || voucher_step == Some(0);
    if step_confirms && answer_reported_none_created(counters, sent) && unmatched == sent {
        UnmatchedCause::ReportedNotCreated
    } else {
        UnmatchedCause::NotEstablished
    }
}

/// Whether a post's answer has the captured shape of a post Tally rejected
/// whole: every counter reported, `CREATED 0`, `EXCEPTIONS` equal to the
/// `sent` vouchers and every other counter zero (§9.2; bridge#1108).
pub(super) fn answer_reported_none_created(
    counters: &bridge_tally_protocol::TallyImportResult,
    sent: u64,
) -> bool {
    sent >= 1
        && counters.counter_presence.all_reported()
        && counters.created == 0
        && counters.altered == 0
        && counters.deleted == 0
        && counters.ignored == 0
        && counters.errors == 0
        && counters.cancelled == 0
        && counters.exceptions == sent
}

/// The cause for vouchers a LATER verification of a post of `sent` cannot
/// find, from what that post left on record: the saved answer's shape and,
/// for a batch of two or more, `step_matched`, the post's own verdict that
/// the company's voucher mark moved by what Tally reported creating (the
/// same guard the post's own readback applies, read from its record because
/// the mark may have moved since for other reasons). A voucher may have been
/// entered by hand since, so nothing here is read as not created.
pub(super) fn later_unmatched_cause(
    counters: Option<&bridge_tally_protocol::TallyImportResult>,
    sent: usize,
    step_matched: bool,
) -> UnmatchedCause {
    match (counters, u64::try_from(sent)) {
        (Some(counters), Ok(sent))
            if (sent == 1 || step_matched) && answer_reported_none_created(counters, sent) =>
        {
            UnmatchedCause::ReportedNotCreatedWhenSent
        }
        _ => UnmatchedCause::NotEstablished,
    }
}

/// How far the company's voucher mark moved across the post, from the mark
/// journaled before it and the one read after it: `None` unless both were
/// read, and `None` when the later one reads lower (the book moved backwards).
pub(super) fn measured_voucher_step(before: Option<u64>, after: Option<u64>) -> Option<u64> {
    before
        .zip(after)
        .and_then(|(before, after)| after.checked_sub(before))
}

/// How many of a verification's vouchers its content found nowhere. Read only
/// where nothing is bound, so no voucher is `bound_not_in_window`.
pub(super) fn unmatched_count(result: &Value) -> u64 {
    result["counts"]["not_found"].as_u64().unwrap_or(0)
}

/// Rewrites the post's own readback when Tally's answer to that post
/// reported its voucher as not created (`UnmatchedCause::ReportedNotCreated`).
pub(super) fn mark_reported_not_created(result: &mut Value) {
    mark_not_found_as(result, "tally_reported_not_created");
}

#[cfg(test)]
#[path = "agent_import_unmatched_cause_tests.rs"]
mod unmatched_cause_tests;

/// The one plain line a person reads for each status that is never absence.
pub(super) fn plain_next_step(status: &str) -> Option<&'static str> {
    match status {
        "bound_not_in_window" => Some("This voucher was posted, but it is not in the book for these dates now: it may have been deleted or re-dated in Tally, or the company restored from a backup. Check in Tally before posting it again."),
        "book_rolled_back" => Some("This voucher was posted, but the company's books are now older than that post: they were probably restored from a backup or replaced by another copy. Check in Tally before posting it again."),
        "sent_not_attributed" => Some("This voucher was sent to Tally, but ComplyEaze Bridge cannot match it in the book now, for example because it was edited in Tally. Check in Tally before posting it again."),
        "tally_reported_not_created" => Some("Tally reported this voucher as not created. ComplyEaze Bridge will not send this saved voucher again; do not import it again through Tally's Import menu. Ask the user to check in Tally whether it is in the book. Once they say each voucher of the batch is in the book or will not be posted, call acknowledge_post_review with doubt not_created: it asks them in a dialog you cannot answer, and closes the batch."),
        _ => None,
    }
}

/// What a person does about an invoice that is in the book and did not read
/// back as built. Tally keeps the e-invoice details on the voucher's Statutory
/// Details screen (TALLY_PROTOCOL_REFERENCE section 8.2j).
pub(super) const INVOICE_DIVERGENT_NEXT_STEP: &str = "This invoice is in Tally, but it is not confirmed as built. `diffs` says why: a GST field, the reference, the entries (`legs`) or the bill allocation differs; or the invoice was not read back, because the read failed, the company is now over the size limit for that read, or this version does not read invoices of this type back; or another voucher of its type carries the same number, or a voucher of its class in another type does (`invoice_number_in_another_type` names that type); or the voucher found under that number is not the one this post created (`guid`, `alter_id`); or Tally's GST return view for the voucher's period does not list it as included (`gst_status_uncertain`, `gst_status_excluded`, `gst_status_not_in_return`; `gst_status_post_dated` when Tally marks it post-dated; `gst_status_not_reported` or `gst_status_unreadable` when its status did not come back or does not read), or a person accepted it there as it stands (`gst_status_overridden`); or Tally did not fill in the HSN/SAC of a sales or purchase line (`invoice_line_hsn_unresolved`: `invoice_lines` shows, for every such line, the code Tally used and the ledger or group it took it from). Or the e-invoice details sent with it are not confirmed: `IRN`, `IRNACKNO` or `IRNACKDATE` when Tally does not hold the IRN, ack number or ack date sent; `e_invoice_not_found` when the read-back of the invoice returned no GUID, or the read of its date found no voucher with it; `e_invoice_not_unique` when that read found more than one; `e_invoice_readback_failed` or `e_invoice_readback_unreadable` when that read failed or did not parse, so the details were not checked. For these, check the IRN, ack number and ack date on the voucher's Statutory Details screen in Tally. Open the invoice in Tally and check it against the source document before relying on it. For `invoice_line_hsn_unresolved`, that line's ledger, its group or the company has no HSN/SAC for the invoice date: set it in Tally. Correcting the master alone did not change an invoice already saved; saving the invoice again did change it on a test company. Saving an invoice that had read back as built again in Tally, unchanged, kept its identity on a test company (one run) and changed, of the fields read, only its AlterID and fields this check does not compare; a later verification judges an invoice on the fields it compares. That was not tried on an invoice that read back divergent. For a GST status, open Tally's GST return view for the voucher's period and read the reason there: none comes back with the status. Correcting a ledger or another master does not by itself change the status of an invoice already saved: on a test company a Sales invoice stayed uncertain after its sales ledger's HSN/SAC was set, until the invoice itself was saved again. Accepting it as it stands in that view leaves it not confirmed here until a person releases it in ComplyEaze Bridge's own dialog. On Sales invoices these statuses were seen only on invoices to an unregistered buyer; Purchases saved in Tally on a test company with a made-up supplier GSTIN read uncertain too, cause not read. A Purchase's uncertain status alone is not counted here: its verified row shows it as `gst_status`. Do not post it again.";

/// An invoice the standard readback matched, whose own fields did not read back
/// as built (party, GST header, reference, allocation, or the voucher could not
/// be read), is divergent: "posted_verified" means every field was checked.
/// What Tally used as each sales line's HSN/SAC is shown beside it either way
/// (`invoice_lines`), when the invoice was read back.
pub(super) fn mark_invoice_readback(
    result: &mut Value,
    bridge_txn_id: &str,
    differences: &[String],
    lines: &[Value],
) {
    let mut moved = 0_u64;
    if let Some(vouchers) = result["vouchers"].as_array_mut() {
        for voucher in vouchers {
            if voucher["bridge_txn_id"] != bridge_txn_id || voucher["status"] != "posted_verified" {
                continue;
            }
            if !lines.is_empty() {
                voucher["invoice_lines"] = json!(lines);
            }
            if !differences.is_empty() {
                if let Some(fields) = voucher.as_object_mut() {
                    fields.remove("e_invoice_sent");
                }
                voucher["status"] = json!("posted_divergent");
                voucher["diffs"] = json!([{ "invoice_fields": differences }]);
                voucher["next_step"] = json!(INVOICE_DIVERGENT_NEXT_STEP);
                moved += 1;
            }
        }
    }
    if differences.is_empty() {
        return;
    }
    let counts = &mut result["counts"];
    counts["posted_verified"] = json!(counts["posted_verified"]
        .as_u64()
        .unwrap_or(0)
        .saturating_sub(moved));
    counts["posted_divergent"] = json!(counts["posted_divergent"].as_u64().unwrap_or(0) + moved);
}

/// Beside a posted invoice's verified row, never instead of a finding: the GST
/// status its class lets stand (`invoice::gst_status_shown`, a Purchase Tally
/// marks uncertain, #628), as `gst_status`. A row the read-back moved to
/// divergent carries none.
pub(super) fn mark_invoice_gst_status(
    result: &mut Value,
    bridge_txn_id: &str,
    gst_status: Option<&Value>,
) {
    let Some(gst_status) = gst_status else {
        return;
    };
    if let Some(vouchers) = result["vouchers"].as_array_mut() {
        for voucher in vouchers {
            if voucher["bridge_txn_id"] == bridge_txn_id && voucher["status"] == "posted_verified" {
                voucher["gst_status"] = gst_status.clone();
            }
        }
    }
}

/// The invoice of a batch whose own read-back is due: the one the standard
/// readback matched, with its matched row. An invoice of a type this build
/// does not qualify (a line another build saved) is never read back by a
/// request that is not qualified either: it is marked not confirmed here
/// (`invoice_type_unqualified`) and nothing is due.
pub(super) fn invoice_readback_due<'a>(
    result: &mut Value,
    vouchers: &'a [ImportVoucher],
    qualified: &[super::VoucherType],
) -> Option<(&'a ImportVoucher, Value)> {
    let voucher = vouchers
        .iter()
        .find(|voucher| voucher.voucher_type.invoice_class().is_some())?;
    let matched = result["vouchers"]
        .as_array()?
        .iter()
        .find(|row| {
            row["bridge_txn_id"] == voucher.bridge_txn_id.as_str()
                && row["status"] == "posted_verified"
        })
        .cloned()?;
    if !qualified.contains(&voucher.voucher_type) {
        mark_invoice_readback(
            result,
            &voucher.bridge_txn_id,
            &[ImportVerificationCode::InvoiceTypeUnqualified
                .as_str()
                .to_string()],
            &[],
        );
        return None;
    }
    Some((voucher, matched))
}

/// The next step of a voucher a later verification cannot find when the saved
/// answer of its post reported it as not created
/// (`UnmatchedCause::ReportedNotCreatedWhenSent`).
pub(super) const REPORTED_NOT_CREATED_WHEN_SENT_NEXT_STEP: &str = "When ComplyEaze Bridge sent this voucher, Tally reported it as not created, and ComplyEaze Bridge does not find it in the book for these dates now. It may since have been entered in Tally with a different date, voucher type, ledger or amount: look for it there. ComplyEaze Bridge will not send this saved voucher again; do not import its file through Tally's Import menu. Once the user says each voucher of the batch is in the book or will not be posted, call acknowledge_post_review with doubt not_created: it asks them in a dialog you cannot answer, and closes the batch.";

/// The next step of an unbound post's voucher that its content cannot find when
/// the post's own answer from Tally is on record and was not clean (it did not
/// parse, created fewer or more than were sent, or reported an exception or an
/// error): the
/// shared line without its edit example, because that answer makes an edit no
/// likelier than a voucher Tally did not create (bridge#1108). Which voucher a
/// partly created post left out is not claimed: a count does not say.
pub(super) const SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP: &str = "This voucher was sent to Tally, but ComplyEaze Bridge cannot match it in the book now. Check in Tally before posting it again.";

/// Rewrites a verification of an unbound post whose answer was not clean: a
/// voucher not found by its content is `sent_not_attributed`, with
/// [`SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP`].
pub(super) fn mark_sent_not_attributed_after_unclean_answer(result: &mut Value) {
    mark_not_found_with(
        result,
        "sent_not_attributed",
        Some(SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP),
    );
}

/// How many of the `sent` vouchers of a post Tally's own answer reported as not
/// created, when the answer has the captured shape of a post that landed in
/// part: every counter reported, `CREATED` and `EXCEPTIONS` each at least 1,
/// their sum equal to `sent`, every other counter zero, and the company's
/// voucher mark confirmed to have moved by what Tally reported creating
/// (`step_confirms`, given `CREATED`). That is a count of what Tally reported,
/// not a fact about any voucher: it does not say which vouchers they were
/// (bridge#1108; protocol reference §9.2). `None` for every other answer,
/// including one Tally rejected whole, which [`unmatched_cause`] reads.
pub(super) fn reported_not_created_count(
    counters: &bridge_tally_protocol::TallyImportResult,
    sent: usize,
    step_confirms: impl FnOnce(u64) -> bool,
) -> Option<u64> {
    let sent = u64::try_from(sent).ok()?;
    let landed_in_part = counters.counter_presence.all_reported()
        && counters.created >= 1
        && counters.exceptions >= 1
        && counters.altered == 0
        && counters.deleted == 0
        && counters.ignored == 0
        && counters.errors == 0
        && counters.cancelled == 0
        && counters.created.checked_add(counters.exceptions) == Some(sent);
    (landed_in_part && step_confirms(counters.created)).then_some(counters.exceptions)
}

/// The one voucher of a post that landed in part which the post's own readback
/// names as not created (bridge#1108). Only [`refused_in_part`] builds it, so a
/// voucher is named only when every guard there held.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RefusedInPart(String);

impl RefusedInPart {
    /// The named voucher's transaction id.
    pub(super) fn bridge_txn_id(&self) -> &str {
        &self.0
    }
}

/// Whether the post's own check of the company's masters (`masters_after_post`)
/// found the master mark read on both sides of the POST and unmoved. Only that
/// verdict says so: a check that ran because the mark moved, or because either
/// read is missing, reads `unchanged` or something else, and is not this.
pub(super) fn masters_mark_unmoved(masters_after_post: Option<&Value>) -> bool {
    masters_after_post.is_some_and(|masters| {
        masters["state"] == "not_checked" && masters["reason"] == "masters_unmoved"
    })
}

/// The voucher Tally refused in a post that landed in part, named in the
/// post's own readback only when all of these hold; otherwise `None`, and the
/// voucher reads as before (bridge#1108; protocol reference §9.2):
/// - Tally's answer has the captured partly-created shape with exactly one
///   exception, and the company's voucher mark measurably stepped by exactly
///   `CREATED` ([`reported_not_created_count`] is `Some(1)` for `voucher_step`);
/// - the company's master mark was read on both sides of the POST and did not
///   move (`masters_unmoved`, see [`masters_mark_unmoved`]);
/// - the readback lists one row per voucher sent, in order: exactly one
///   `not_found`, every other `matching_content_observed` (found exactly once)
///   with no difference (`diffs` empty), each at a distinct voucher GUID;
/// - the voucher not found differs from every row the others were found at,
///   as `observed` holds it, in a field other than its ledgers' names
///   ([`super::span_identity::differs_beyond_ledger_names`]). A voucher equal
///   to one of them may be the one that landed, the other being the one
///   refused (a split content class), so it is never named; one apart only in
///   a ledger name's spelling is treated as equal. With every found row equal
///   to its voucher, this also declines whenever the voucher not found has a
///   twin in the batch.
///
/// `LINEERROR` text is never read: it names no voucher (§9.2).
pub(super) fn refused_in_part(
    counters: &bridge_tally_protocol::TallyImportResult,
    sent: &[ImportVoucher],
    voucher_step: Option<u64>,
    masters_unmoved: bool,
    result: &Value,
    observed: &[ReadVoucher],
) -> Option<RefusedInPart> {
    let one_refused = reported_not_created_count(counters, sent.len(), |created| {
        voucher_step == Some(created)
    }) == Some(1);
    if !one_refused || !masters_unmoved {
        return None;
    }
    let rows = result["vouchers"].as_array()?;
    if rows.len() != sent.len()
        || rows
            .iter()
            .zip(sent)
            .any(|(row, voucher)| row["bridge_txn_id"] != voucher.bridge_txn_id.as_str())
    {
        return None;
    }
    let mut refused = None;
    let mut found_guids = Vec::new();
    for (row, voucher) in rows.iter().zip(sent) {
        match row["status"].as_str() {
            Some("not_found") if refused.is_none() => refused = Some(voucher),
            // Found exactly once and with no difference: a row that differs
            // from the voucher it was found for may be another voucher's.
            Some("matching_content_observed") if row["diffs"] == json!([]) => {
                let guid = row["guid"].as_str()?;
                if found_guids.contains(&guid) {
                    return None;
                }
                found_guids.push(guid);
            }
            _ => return None,
        }
    }
    let refused = refused?;
    for guid in found_guids {
        let mut at = observed
            .iter()
            .filter(|read| read.guid.as_deref() == Some(guid));
        let (Some(read), None) = (at.next(), at.next()) else {
            return None;
        };
        if !super::span_identity::differs_beyond_ledger_names(refused, read) {
            return None;
        }
    }
    Some(RefusedInPart(refused.bridge_txn_id.clone()))
}

/// The next step of the one voucher [`refused_in_part`] named. It is not that
/// status's plain next step: a batch Tally created in part cannot be settled
/// with `acknowledge_post_review` doubt `not_created`, which admits only a
/// post Tally answered as creating none of its vouchers.
pub(super) const REFUSED_IN_PART_NEXT_STEP: &str = "Tally's answer to this post reported this voucher as not created, and ComplyEaze Bridge finds every other voucher of the batch in the book. Ask the user to check in Tally that this voucher is not in the book before posting it again. Do not import this batch's file through Tally's Import menu.";

/// Rewrites the post's own readback for the voucher [`refused_in_part`] named:
/// it reads `tally_reported_not_created`, with [`REFUSED_IN_PART_NEXT_STEP`].
/// Every other row is left as it is.
pub(super) fn mark_refused_in_part(result: &mut Value, refused: &RefusedInPart) {
    let status = "tally_reported_not_created";
    let mut moved = 0_u64;
    if let Some(vouchers) = result["vouchers"].as_array_mut() {
        for voucher in vouchers {
            if voucher["bridge_txn_id"] == refused.bridge_txn_id()
                && voucher["status"] == "not_found"
            {
                voucher["status"] = json!(status);
                voucher["next_step"] = json!(REFUSED_IN_PART_NEXT_STEP);
                moved += 1;
            }
        }
    }
    let counts = &mut result["counts"];
    let not_found = counts["not_found"].as_u64().unwrap_or(0);
    let already = counts[status].as_u64().unwrap_or(0);
    counts["not_found"] = json!(not_found.saturating_sub(moved));
    counts[status] = json!(already + moved);
}

/// What Tally's answer reported of a post that landed in part, said after the
/// next step of a voucher the post's readback cannot find. It names no voucher
/// and never says one was not posted: only how many of the `sent` vouchers
/// Tally reported as not created, and that which ones is not known.
pub(super) fn partly_created_sentence(not_created: u64, sent: usize) -> String {
    let which = if not_created == 1 {
        "was that one"
    } else {
        "were those"
    };
    format!(
        "Tally's answer to this post reported {not_created} of the {sent} vouchers as not created; ComplyEaze Bridge cannot say which of the vouchers it sent {which}."
    )
}

/// Rewrites a verification of an unbound post whose answer reported that it
/// landed in part: as [`mark_sent_not_attributed_after_unclean_answer`], with
/// [`partly_created_sentence`] after the next step. The status is the same
/// `sent_not_attributed`; no voucher is named or read as not created.
pub(super) fn mark_sent_not_attributed_after_partly_created_answer(
    result: &mut Value,
    not_created: u64,
    sent: usize,
) {
    let next_step = format!(
        "{SENT_NOT_ATTRIBUTED_AFTER_UNCLEAN_ANSWER_NEXT_STEP} {}",
        partly_created_sentence(not_created, sent)
    );
    mark_not_found_with(result, "sent_not_attributed", Some(&next_step));
}

/// Rewrites a later verification of a post whose saved answer reported its
/// vouchers as not created: a voucher not found by its content stays
/// `sent_not_attributed`, never `not_found`, with the next step that says
/// what Tally reported when it was sent.
pub(super) fn mark_sent_after_reported_not_created(result: &mut Value) {
    mark_not_found_with(
        result,
        "sent_not_attributed",
        Some(REPORTED_NOT_CREATED_WHEN_SENT_NEXT_STEP),
    );
}

fn mark_not_found_as(result: &mut Value, status: &str) {
    mark_not_found_with(result, status, plain_next_step(status));
}

fn mark_not_found_with(result: &mut Value, status: &str, next_step: Option<&str>) {
    let mut moved = 0_u64;
    if let Some(vouchers) = result["vouchers"].as_array_mut() {
        for voucher in vouchers {
            if voucher["status"] == "not_found" || voucher["status"] == "bound_not_in_window" {
                voucher["status"] = json!(status);
                voucher["next_step"] = json!(next_step);
                moved += 1;
            }
        }
    }
    let counts = &mut result["counts"];
    let already = counts[status].as_u64().unwrap_or(0);
    counts["not_found"] = json!(0);
    counts["bound_not_in_window"] = json!(0);
    counts[status] = json!(already + moved);
}

/// How many of a verification result's `vouchers` rows are a content-only match that is in the
/// accounts (`accounting_effective` is `true`); a row without the field, or input that is not an
/// array, counts none.
pub(super) fn content_matches_in_the_accounts(vouchers: &Value) -> usize {
    vouchers.as_array().map_or(0, |rows| {
        rows.iter()
            .filter(|row| {
                row["status"] == "matching_content_observed" && row["accounting_effective"] == true
            })
            .count()
    })
}

pub(super) fn voucher_is_accounting_effective(
    voucher: &ReadVoucher,
) -> Result<bool, VoucherReadCode> {
    match (voucher.cancelled, voucher.optional) {
        (Some(false), Some(false)) => Ok(true),
        (Some(true), _) | (_, Some(true)) => Ok(false),
        _ => Err(VoucherReadCode::AccountingStateNotObserved),
    }
}

/// Every place a verification result names a ledger, as a path from the
/// result (`*` for each element of an array). The one list that marking reads,
/// and that its test holds against the names the verifier marks.
pub(super) const VERIFICATION_NAME_FIELDS: [&[&str]; 8] = [
    &[
        "vouchers", "*", "diffs", "*", "entries", "expected", "*", "ledger",
    ],
    &[
        "vouchers", "*", "diffs", "*", "entries", "observed", "*", "ledger",
    ],
    &["vouchers", "*", "invoice_lines", "*", "ledger"],
    &["vouchers", "*", "invoice_lines", "*", "hsn_ledger_source"],
    &["vouchers", "*", "invoice_lines", "*", "hsn_group_source"],
    &["hsn_warnings", "*", "ledger"],
    &["hsn_warnings", "*", "group"],
    &["masters_after_post", "ledgers", "*"],
];

/// Marks every ledger name a verification result carries as a party name, so
/// the response's configured redaction applies to it. Names already marked are
/// left as they are; a proof saved with plain names is marked the same way.
/// A posted_under_changed_masters message is given its current text, which
/// names no ledger. A result without a native dispatch carries no statement
/// about the e-invoice details Bridge sent, including on a partly found batch
/// that does not pass through `mark_found_not_sent`.
pub(super) fn mark_verification_names(result: &mut Value) {
    remove_e_invoice_sent_without_native_dispatch(result);
    fn mark_at(value: &mut Value, path: &[&str]) {
        match path.split_first() {
            None => {
                if let Value::String(name) = value {
                    *value =
                        serde_json::to_value(party_name(std::mem::take(name))).unwrap_or_default();
                }
            }
            Some((&"*", rest)) => {
                if let Some(items) = value.as_array_mut() {
                    for item in items {
                        mark_at(item, rest);
                    }
                }
            }
            Some((key, rest)) => {
                if let Some(next) = value.get_mut(*key) {
                    mark_at(next, rest);
                }
            }
        }
    }
    for path in VERIFICATION_NAME_FIELDS {
        mark_at(result, path);
    }
    if result.pointer("/error/code") == Some(&json!("posted_under_changed_masters")) {
        if let Some(message) = result.pointer_mut("/error/message") {
            *message = json!(super::post::CHANGED_MASTERS_MESSAGE);
        }
    }
}

/// The `verify_import` response for one page of a verification (bridge#627).
///
/// Every row that is not `posted_verified`, the duplicate lists, the counts and
/// the status are always returned in full: they are what a caller must act on,
/// and the byte cap never cuts them. Only the `posted_verified` rows are paged,
/// as `items` from `offset`, which the response byte cap may shorten further
/// (it then sets `next_offset`). `proof` names the persisted proof a later
/// page is served from, so every page describes the same verification.
pub(super) fn verification_response_page(
    proof: &Value,
    proof_sha256: &str,
    offset: usize,
) -> Value {
    let (verified, unverified): (Vec<Value>, Vec<Value>) = proof["vouchers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .partition(|row| row["status"] == "posted_verified");
    let mut page = proof.clone();
    if let Some(fields) = page.as_object_mut() {
        fields.remove("vouchers");
    }
    page["unverified_vouchers"] = json!(unverified);
    page["verified_total"] = json!(verified.len());
    page["offset"] = json!(offset);
    page["items"] = json!(verified.into_iter().skip(offset).collect::<Vec<_>>());
    page["proof"] = json!({"batch_id": proof["batch_id"], "sha256": proof_sha256});
    page
}

/// The headline that says how a batch ended, voucher by voucher, from a
/// verification result's own rows and verdict (never from a tool argument).
/// `None` when the result lists no voucher row or shows no native dispatch.
pub(super) fn batch_headline(result: &Value) -> Option<super::super::headline::Headline> {
    // Only a batch that was dispatched natively has an outcome to state. A
    // built batch not yet posted, or a file not yet imported by hand, reads
    // every row as not found, and "will not send this saved batch again" would
    // be false: it can still be posted. Every dispatch state counts (`posted_verified`,
    // `reconciliation_required`, `previous_attempt_reconciled`); a refusal
    // that sent nothing says `not_dispatched`.
    match result["dispatch"]["state"].as_str() {
        None | Some("not_dispatched") => return None,
        Some(_) => {}
    }
    let rows = result["vouchers"].as_array()?;
    let outcome = super::super::headline::BatchOutcome::from_statuses(
        rows.iter()
            .map(|row| row["status"].as_str().unwrap_or_default()),
        super::super::headline::BatchVerdict::from_status(result["verification_status"].as_str()),
    )?;
    Some(outcome.headline())
}

/// Puts the batch headline of `result` beside the result in `payload`.
pub(super) fn attach_batch_headline(payload: &mut Value, result: &Value) {
    if let Some(headline) = batch_headline(result) {
        payload["headline"] = json!(headline);
    }
}

/// A verdict of `verify_import`: the only statuses a proof may carry. The
/// ledger line keeps its status as a string, which also holds non-verdicts
/// such as `built`; taking this type at the persist boundary keeps those out
/// of a proof (bridge#814).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VerificationStatus {
    PostedVerified,
    VerificationIncomplete,
}

impl VerificationStatus {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::PostedVerified => "posted_verified",
            Self::VerificationIncomplete => "verification_incomplete",
        }
    }
}

/// The verdict `verify_import` records and the proof renders. A dispatch that
/// needs reconciliation is never verified, whatever the readback shows; with no
/// dispatch record, the readback alone decides (bridge#804).
pub(super) fn final_verification_status(
    dispatch: Option<&Value>,
    result: &Value,
    expected_voucher_count: usize,
) -> VerificationStatus {
    if dispatch.is_some_and(|dispatch| dispatch["state"] == "reconciliation_required") {
        VerificationStatus::VerificationIncomplete
    } else {
        readback_verdict(result, expected_voucher_count)
    }
}

/// The readback's verdict, as the string tool results and the ledger carry.
pub(super) fn verification_status(result: &Value, expected_voucher_count: usize) -> &'static str {
    readback_verdict(result, expected_voucher_count).as_str()
}

fn readback_verdict(result: &Value, expected_voucher_count: usize) -> VerificationStatus {
    if result["counts"]["posted_verified"].as_u64() == Some(expected_voucher_count as u64)
        && result["duplicates"].as_array().is_some_and(Vec::is_empty)
    {
        VerificationStatus::PostedVerified
    } else {
        VerificationStatus::VerificationIncomplete
    }
}

pub(super) fn batch_duplicate_sets(
    observed: &[ReadVoucher],
    identities: &[String],
    fingerprints: &[VerificationFingerprint],
    expected_fingerprints: &BTreeMap<&VerificationFingerprint, usize>,
    tags: &[Option<&str>],
    expected_tags: &BTreeSet<&str>,
    fully_verified_identities: &BTreeSet<String>,
) -> (Vec<Value>, Vec<Value>) {
    // Serialize the structured vector before hashing: ledger names may contain
    // the delimiters used inside an entry, so joining entries is ambiguous.
    let duplicate_keys = fingerprints.iter().map(sha256_json).collect::<Vec<_>>();
    let all_duplicates = duplicates(observed, identities, &duplicate_keys)
        .into_iter()
        .filter(|duplicate| {
            duplicate["kind"] != "accounting_fingerprint"
                || !duplicate["voucher_ids"].as_array().is_some_and(|ids| {
                    ids.iter().all(|id| {
                        id.as_str()
                            .is_some_and(|id| fully_verified_identities.contains(id))
                    })
                })
        });
    let batch_indexes = (0..observed.len())
        .filter(|&index| {
            tags[index].is_some_and(|tag| expected_tags.contains(tag))
                || expected_fingerprints.contains_key(&fingerprints[index])
        })
        .collect::<Vec<_>>();
    let batch_remote_ids = batch_indexes
        .iter()
        .filter_map(|&index| observed[index].remote_id.as_deref())
        .collect::<BTreeSet<_>>();
    let batch_fingerprints = batch_indexes
        .iter()
        .map(|&index| duplicate_keys[index].as_str())
        .collect::<BTreeSet<_>>();
    let (batch, unrelated): (Vec<_>, Vec<_>) =
        all_duplicates.partition(|duplicate| match duplicate["kind"].as_str() {
            Some("remote_id") => duplicate["remote_id"]
                .as_str()
                .is_some_and(|id| batch_remote_ids.contains(id)),
            Some("accounting_fingerprint") => duplicate["fingerprint"]
                .as_str()
                .is_some_and(|key| batch_fingerprints.contains(key)),
            _ => false,
        });
    let safe_duplicate = |mut duplicate: Value| {
        if let Some(fields) = duplicate.as_object_mut() {
            if let Some(Value::String(fingerprint)) = fields.remove("fingerprint") {
                fields.insert("fingerprint_sha256".into(), json!(fingerprint));
            }
        }
        duplicate
    };
    (
        batch.into_iter().map(safe_duplicate).collect(),
        unrelated.into_iter().map(safe_duplicate).collect(),
    )
}

/// A bank voucher whose readback carried no `EFFECTIVEDATE`: its effective
/// date was written but could not be compared, which a clean status must not hide.
fn effective_date_not_observed(expected: &ImportVoucher, actual: &ReadVoucher) -> bool {
    expected.voucher_type != VoucherType::Journal && actual.effective_date.is_none()
}

/// How Bridge wrote a voucher's narration into Tally (`render_voucher_xml`):
/// with the batch's `[BRIDGE:…]` tag, for a file a person imports and for a
/// native post made before posts went untagged, or untagged, for a native post
/// attributed by its own AlterID span.
#[derive(Clone, Copy, Debug)]
pub(super) enum WrittenNarration<'a> {
    Tagged(&'a str),
    Untagged,
}

/// Whether the narration Tally holds differs from the one Bridge wrote for
/// `expected` (#1608): the one comparison the read-back, the span binding and
/// the amendment check share. The written side is the posted text (trimmed,
/// as sent), with the tag when it carried one; the read side is compared byte
/// for byte, as the span binding always did, so nothing Tally changes is
/// hidden. A narration Tally holds none of equals only an empty one written:
/// an absent narration is never taken for written text.
pub(super) fn narration_differs(
    expected: &ImportVoucher,
    written: WrittenNarration<'_>,
    read: Option<&str>,
) -> bool {
    let text = super::posted_narration(expected).unwrap_or("");
    let written = match written {
        WrittenNarration::Tagged(tag) => format!("{text} [BRIDGE:{tag}]").trim().to_string(),
        WrittenNarration::Untagged => text.to_string(),
    };
    match read {
        None => !written.is_empty(),
        Some(read) => read != written,
    }
}

pub(super) fn voucher_diffs(
    expected: &ImportVoucher,
    actual: &ReadVoucher,
    entries_match: bool,
    narration: WrittenNarration<'_>,
) -> Vec<Value> {
    let mut diffs = Vec::new();
    let expected_date = expected.date.as_str();
    if actual.date.as_str() != expected_date {
        diffs.push(json!("date"));
    }
    // A bank voucher is written with EFFECTIVEDATE equal to DATE (§9.13), and
    // the verification read returns it (§9.8 scoped correction). Only a value
    // that came back and differs is a diff: a response without the element
    // is reported as not observed, never refused.
    if expected.voucher_type != VoucherType::Journal
        && actual
            .effective_date
            .as_ref()
            .is_some_and(|observed| observed.as_str() != expected_date)
    {
        diffs.push(json!("effective_date"));
    }
    if actual.voucher_type.as_deref() != Some(expected.filed_type_name()) {
        diffs.push(json!("voucher_type"));
    }
    if expected.voucher_number.is_some()
        && actual.voucher_number.as_deref() != expected.voucher_number.as_deref()
    {
        diffs.push(json!("voucher_number"));
    }
    if narration_differs(expected, narration, actual.narration.as_deref()) {
        diffs.push(json!("narration"));
    }
    if !entries_match {
        let expected_entries = expected
            .entries
            .iter()
            .map(|entry| {
                json!({"ledger":party_name(&entry.ledger), "amount":entry.amount.canonical(), "side":entry.side,
                "is_deemed_positive":entry.side.tally_positive()})
            })
            .collect::<Vec<_>>();
        let actual_entries = actual
            .entries
            .iter()
            .map(|entry| {
                json!({"ledger":party_name(&entry.ledger), "amount":entry.amount,
                "is_deemed_positive":entry.is_deemed_positive})
            })
            .collect::<Vec<_>>();
        diffs.push(json!({"entries":{"expected":expected_entries,"observed":actual_entries}}));
    }
    diffs
}

/// What a batch voucher's entries are matched by: each ledger, the signed amount in canonical
/// form (`0012.50` is `-12.5` as a debit) and the deemed-positive mark. The book's side of
/// the comparison is `actual_entry_fingerprint`, over amounts the reads canonicalise.
pub(super) fn canonical_entry_fingerprint(voucher: &ImportVoucher) -> Vec<String> {
    entry_fingerprint(voucher, ImportAmount::signed_canonical)
}

/// [`canonical_entry_fingerprint`] over the amounts as they were received. No comparison
/// uses this form; it is kept so a test can hold the received form apart from the canonical
/// one (#1872).
#[cfg(test)]
pub(super) fn expected_entry_fingerprint(voucher: &ImportVoucher) -> Vec<String> {
    entry_fingerprint(voucher, ImportAmount::signed_lexeme)
}

fn entry_fingerprint(
    voucher: &ImportVoucher,
    signed: fn(&ImportAmount, &EntrySide) -> String,
) -> Vec<String> {
    let mut result = voucher
        .entries
        .iter()
        .map(|entry| {
            format!(
                "{}|{}|{}",
                entry.ledger,
                signed(&entry.amount, &entry.side),
                entry.side.tally_positive()
            )
        })
        .collect::<Vec<_>>();
    result.sort();
    result
}
pub(super) fn actual_entry_fingerprint(voucher: &ReadVoucher) -> Vec<String> {
    let mut result = voucher
        .entries
        .iter()
        .map(|entry| {
            format!(
                "{}|{}|{}",
                entry.ledger, entry.amount, entry.is_deemed_positive
            )
        })
        .collect::<Vec<_>>();
    result.sort();
    result
}

pub(super) fn observed_voucher_identity(voucher: &ReadVoucher) -> Result<String, ImportVerifyCode> {
    voucher
        .guid
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .map(|id| format!("guid:{}", id.to_ascii_lowercase()))
        .or_else(|| {
            voucher
                .master_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
                .map(|id| format!("master_id:{id}"))
        })
        .ok_or(ImportVerifyCode::IdentityInvalid)
}

pub(super) fn duplicates(
    observed: &[ReadVoucher],
    identities: &[String],
    cached_fingerprints: &[String],
) -> Vec<Value> {
    let mut remote = BTreeMap::<String, BTreeSet<String>>::new();
    let mut fingerprints = BTreeMap::<String, BTreeMap<String, Option<String>>>::new();
    for ((voucher, identity), fingerprint) in
        observed.iter().zip(identities).zip(cached_fingerprints)
    {
        if let Some(id) = voucher
            .remote_id
            .as_ref()
            .filter(|id| !id.trim().is_empty())
        {
            remote
                .entry(id.clone())
                .or_default()
                .insert(identity.clone());
        }
        // A cancel whose entries this read dropped (measured for Journals only;
        // see `verify_batch`) fingerprints as its date and type alone, which
        // says nothing of what it recorded, so every such cancel of one date
        // and type would pair (bridge#767). It is left out; a cancelled row
        // that came back with its entries keeps its fingerprint.
        if !(voucher.cancelled == Some(true) && voucher.entries.is_empty()) {
            fingerprints
                .entry(fingerprint.clone())
                .or_default()
                .insert(identity.clone(), voucher.remote_id.clone());
        }
    }
    let mut result = remote.into_iter().filter(|(_, identities)| identities.len() > 1)
        .map(|(remote_id, identities)| json!({"kind":"remote_id","remote_id":remote_id,"count":identities.len()}))
        .collect::<Vec<_>>();
    result.extend(fingerprints.into_iter().filter(|(_, identities)| identities.len() > 1)
        .map(|(fingerprint, identities)| {
            let remote_ids = identities.values().flatten().collect::<BTreeSet<_>>();
            json!({"kind":"accounting_fingerprint","fingerprint":fingerprint,"voucher_ids":identities.keys().collect::<Vec<_>>(),"remote_ids":remote_ids})
        }));
    result
}

pub(super) fn company_high_water_mark(
    high_water: &Value,
) -> Result<PreImportMark, ImportBuildCode> {
    let voucher = high_water["altvchid"]
        .as_u64()
        .ok_or(ImportBuildCode::MarkUnobserved)?;
    let master = high_water["altmstid"]
        .as_u64()
        .ok_or(ImportBuildCode::MarkUnobserved)?;
    Ok(PreImportMark {
        kind: "company_high_water".to_string(),
        value: Some(voucher),
        master_value: Some(master),
    })
}

/// The mark `alter_id_delta` measures from (#1087): the target's voucher mark
/// the dispatch intent recorded just before the POST, for a native post, or
/// the mark recorded when the batch was built, for one with no such intent (a
/// file a person imported by hand). The build mark alone counts anything
/// posted between the build and the POST as this post's.
pub(super) enum DeltaBasis<'a> {
    PrePost(u64),
    Build(&'a PreImportMark),
}

pub(super) fn alter_id_delta(basis: DeltaBasis<'_>, observed: &[ReadVoucher]) -> Value {
    let (before, from) = match basis {
        DeltaBasis::PrePost(mark) => (Some(mark), "pre_post_mark"),
        DeltaBasis::Build(mark) => (mark.value, "build_mark"),
    };
    let latest = observed.iter().filter_map(|voucher| voucher.alter_id).max();
    match (before, latest) {
        (Some(before), Some(after)) if after >= before => {
            json!({"before":before,"after_seen":after,"delta":after-before,"from":from})
        }
        _ => json!({"before":before,"after_seen":latest,"delta":"not_observed","from":from}),
    }
}

/// `text` as a code span inside a Markdown table cell. A REMOTEID comes from
/// Tally and may hold `|`, a backtick or a line break: the pipe is escaped, so
/// the row keeps its cells, and the rest is [`markdown_code`]'s.
fn markdown_table_code(text: &str) -> String {
    markdown_code(&text.replace('|', "\\|"))
}

/// `text` as a Markdown code span. Text from Tally, such as a company name
/// (bridge#807), may hold a backtick or a line break: control characters
/// become spaces, so the line stays whole; the span's fence is one backtick
/// longer than any run inside; and a text that starts and ends with a space is
/// padded, since a code span drops one from each end. An empty text is padded
/// too: a bare pair of backticks is no span.
fn markdown_code(text: &str) -> String {
    let text = text
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();
    let longest_run = text
        .split(|character| character != '`')
        .map(str::len)
        .max()
        .unwrap_or(0);
    let padded = text.is_empty()
        || longest_run > 0
        || (text.starts_with(' ')
            && text.ends_with(' ')
            && !text.chars().all(|character| character == ' '));
    let fence = "`".repeat(longest_run + 1);
    if padded {
        format!("{fence} {text} {fence}")
    } else {
        format!("{fence}{text}{fence}")
    }
}

pub(super) fn render_proof_markdown(proof: &Value) -> String {
    let mut output = format!(
        "# Voucher import verification — {}\n\n",
        proof["batch_id"].as_str().unwrap_or("unknown")
    );
    let dispatch_state = proof["dispatch"]["state"].as_str();
    // The banner follows the verdict itself, so a batch that is not verified
    // never reads clean; an absent status is not a verified one (bridge#804).
    let verification_status = proof["verification_status"].as_str();
    let not_verified = verification_status != Some("posted_verified");
    let dispatched = proof.get("dispatch").is_some();
    let banner = !proof["error"].is_null()
        || not_verified
        || (dispatched
            && !matches!(
                dispatch_state,
                Some("posted_verified" | "previous_attempt_reconciled")
            ));
    // Whether to forbid a resend depends only on whether Bridge sent the batch.
    // With no dispatch record it did not, and the batch may not be in Tally at
    // all (the readback before a post), so there is nothing to reconcile.
    if banner && dispatched {
        output.push_str("**Reconciliation required — this report does not confirm posting.**\n\nA matching voucher readback alone is insufficient. Reconcile the original saved batch; do not rebuild or resend it.\n\n");
    } else if banner {
        output.push_str("**Not verified — this report does not confirm posting.**\n\nThe verification status, the counts and any duplicates below say what the readback found.\n\n");
    }
    output.push_str(&format!(
        "- Verification status: `{}`\n",
        verification_status.unwrap_or("unknown")
    ));
    if let Some(state) = dispatch_state {
        output.push_str(&format!(
            "- Dispatch verdict: `{state}`\n- Response state: `{}`\n",
            proof["dispatch"]["response_state"]
                .as_str()
                .unwrap_or("unknown")
        ));
    }
    if proof["dispatch_record"]["state"] == "none_on_record" {
        output.push_str("- Dispatch record: none on this computer — found in the book, not sent by ComplyEaze Bridge\n");
    }
    if let Some(code) = proof["error"]["code"].as_str() {
        output.push_str(&format!("- Error: `{code}`\n"));
    }
    output.push_str(&format!("\n- Company: {}\n- Batch SHA-256: `{}`\n- Readback checked: `{}`\n- Readback counts: matching {}, divergent {}, not effective {}, not found {}\n- AlterID delta: `{}`\n- Duplicates in this batch: {}\n- Unrelated duplicates in window: {}\n- Cancelled vouchers with an effective copy (report only, not attributed): {}\n\n| Transaction | Readback status |\n| --- | --- |\n", markdown_code(proof["company"]["name"].as_str().unwrap_or("unknown")), proof["batch_sha256"].as_str().unwrap_or("unknown"), proof["verified_at"].as_str().unwrap_or("unknown"), proof["counts"]["posted_verified"], proof["counts"]["posted_divergent"], proof["counts"]["posted_not_effective"], proof["counts"]["not_found"], proof["alter_id_delta"], proof["duplicates"].as_array().map_or(0, Vec::len), proof["unrelated_duplicates_in_window"].as_array().map_or(0, Vec::len), proof["counts"]["cancelled_with_effective_copy"]));
    for row in proof["vouchers"].as_array().into_iter().flatten() {
        output.push_str(&format!(
            "| {} | {} |\n",
            row["bridge_txn_id"].as_str().unwrap_or("unknown"),
            row["status"].as_str().unwrap_or("unknown")
        ));
    }
    let batch_duplicates = proof["duplicates"].as_array().cloned().unwrap_or_default();
    if !batch_duplicates.is_empty() {
        output.push_str("\n| Duplicate in this batch | Key | Vouchers |\n| --- | --- | --- |\n");
        for duplicate in &batch_duplicates {
            let (key, vouchers) = if duplicate["kind"] == "remote_id" {
                (
                    &duplicate["remote_id"],
                    duplicate["count"].as_u64().unwrap_or(0),
                )
            } else {
                (
                    &duplicate["fingerprint_sha256"],
                    duplicate["voucher_ids"].as_array().map_or(0, Vec::len) as u64,
                )
            };
            output.push_str(&format!(
                "| {} | {} | {vouchers} |\n",
                duplicate["kind"].as_str().unwrap_or("unknown"),
                markdown_table_code(key.as_str().unwrap_or("unknown"))
            ));
        }
    }
    output.push_str(&format!(
        "\nEvidence hashes: company `{}`, voucher read `{}`.\n",
        proof["evidence"]["company"]["response_sha256"]
            .as_str()
            .unwrap_or("unknown"),
        proof["evidence"]["voucher_read_sha256"]
            .as_str()
            .unwrap_or("unknown")
    ));
    output
}
