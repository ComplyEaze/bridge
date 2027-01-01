//! What a saved batch's refusal says when the company verified now is not the
//! company the batch was built for (#2776): which recorded fields differ, and a
//! next step chosen by whether the batch may have gone to Tally.
//!
//! The company's GUID was matched before either caller gets here, and a
//! year-end split gives the new book its parent's GUID (protocol reference
//! §9.11b), so the fields that tell two such books apart are the ones to name.

use super::{ImportCompanyTuple, ToolFailure};
use crate::agent::{failure_code::MasterPostCode, CompanyField};

/// The batch has an attempt on record. Its step never suggests building it again.
pub(in crate::agent) const SENT_BATCH_COMPANY_CHANGED: &str = "sent_batch_company_changed";
/// No attempt is on record. A person may still have imported the built file, so
/// its step never says the vouchers are absent.
pub(in crate::agent) const UNSENT_BATCH_COMPANY_CHANGED: &str = "unsent_batch_company_changed";
/// The batch was saved without its company's details, so no open book can match it.
pub(in crate::agent) const BATCH_COMPANY_NOT_RECORDED: &str = "batch_company_not_recorded";
/// The cause of a saved ledger or stock item batch refused because the company verified now is
/// not the one it records. Its text says no send is on record, so an answer gives it only then
/// (#2779).
pub(in crate::agent) const MASTER_COMPANY_CHANGED: &str = "master_company_changed";

/// Refuses a batch whose recorded company is not `current`. `dispatched` is
/// whether the journal shows an attempt to send the batch.
pub(super) fn refuse_changed_company(
    recorded: Option<&ImportCompanyTuple>,
    current: &ImportCompanyTuple,
    dispatched: bool,
) -> Result<(), ToolFailure> {
    if recorded == Some(current) {
        return Ok(());
    }
    let mut failure = ToolFailure::from(MasterPostCode::CompanyIdentityMismatch);
    let Some(recorded) = recorded else {
        failure.cause = Some(BATCH_COMPANY_NOT_RECORDED);
        return Err(failure);
    };
    failure.cause = Some(if dispatched {
        SENT_BATCH_COMPANY_CHANGED
    } else {
        UNSENT_BATCH_COMPANY_CHANGED
    });
    Err(failure.with_company_differs(differing_fields(recorded, current)))
}

/// Every field is taken by name, so a field added to the tuple must be compared here.
fn differing_fields(
    recorded: &ImportCompanyTuple,
    current: &ImportCompanyTuple,
) -> Vec<CompanyField> {
    let ImportCompanyTuple {
        name,
        guid,
        company_number,
        books_from,
    } = recorded;
    [
        (CompanyField::Name, *name != current.name),
        (CompanyField::Guid, *guid != current.guid),
        (
            CompanyField::CompanyNumber,
            *company_number != current.company_number,
        ),
        (CompanyField::BooksFrom, *books_from != current.books_from),
    ]
    .into_iter()
    .filter_map(|(field, differs)| differs.then_some(field))
    .collect()
}

#[cfg(test)]
#[path = "agent_import_changed_company_tests.rs"]
mod tests;
