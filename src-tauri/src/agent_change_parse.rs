//! Change parse for the local MCP adapter.
use super::failure_code::{AgentToolCode, CompanyCheckpointCode, FailureCode};
use super::*;

#[path = "agent_company_checkpoint.rs"]
mod company_checkpoint;
pub(super) use company_checkpoint::{
    company_voucher_high_water, company_voucher_mark, parse_all_company_marks,
    parse_company_high_water, parse_company_marks, parse_company_marks_as_answered,
    LoadedCompanyMarks,
};

/// Which of a company's two AlterID axes a checkpoint value was read from.
enum CheckpointAxis {
    Master,
    Voucher,
}

/// One axis's checkpoint, or the axis's own refusal: not observed when the value is absent,
/// invalid when it is not a whole number. `pre_import_mark` matches
/// `CompanyCheckpointCode::VoucherCheckpointNotObserved` to separate an empty book from a
/// response it could not read; the guard test `voucher_axis_absence_matches_its_named_code`
/// pins this function to that variant.
fn observed_checkpoint(value: Option<&String>, axis: CheckpointAxis) -> Result<u64, FailureCode> {
    let (not_observed, invalid): (FailureCode, FailureCode) = match axis {
        CheckpointAxis::Master => (
            CompanyCheckpointCode::MasterCheckpointNotObserved.into(),
            CompanyCheckpointCode::MasterCheckpointInvalid.into(),
        ),
        CheckpointAxis::Voucher => (
            CompanyCheckpointCode::VoucherCheckpointNotObserved.into(),
            AgentToolCode::VoucherCheckpointInvalid.into(),
        ),
    };
    value
        .ok_or(not_observed)?
        .trim()
        .parse::<u64>()
        .map_err(|_| invalid)
}
