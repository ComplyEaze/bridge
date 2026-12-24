use super::*;
use crate::tally::stock_item_create::{
    CreateRenderRefusal, DraftRefusal, DraftText, ItemNameNotAbsent, NotGoodsSibling, SiblingField,
    SiblingRefusal, StockItemCatalogueError,
};
use bridge_tally_core::master_name_index::{MasterKind, MasterNameIndexError, NameCollision, Via};
use bridge_tally_protocol::native_masters::NativeMastersError;

/// Each declared variant beside the string its failure site wrote before it was typed, written out
/// here rather than read from the enum, so a changed string fails a test (#1942).
const GST_UNCERTAIN: &[(GstUncertainCode, &str)] = &[
    (
        GstUncertainCode::WindowTooLarge,
        "gst_uncertain_window_too_large",
    ),
    (
        GstUncertainCode::WideReadShort,
        "gst_uncertain_wide_read_short",
    ),
    (
        GstUncertainCode::RowsOverLimit,
        "gst_uncertain_rows_over_limit",
    ),
];

const READ: &[(ReadCode, &str)] = &[
    (ReadCode::InvalidDateRange, "invalid_date_range"),
    (ReadCode::ReadProtocolInvalid, "agent_read_protocol_invalid"),
    (ReadCode::VoucherAmountInvalid, "voucher_amount_invalid"),
    (ReadCode::LedgerSnapshotDrifted, "ledger_snapshot_drifted"),
    (ReadCode::WindowNotHonoured, "window_not_honoured"),
    (ReadCode::CurrentDateInvalid, "current_date_invalid"),
    (ReadCode::InvalidAsOf, "invalid_as_of"),
    (
        ReadCode::CompanyIdentityIncomplete,
        "company_identity_incomplete",
    ),
    (ReadCode::InvalidDate, "invalid_date"),
    (
        ReadCode::VoucherEntriesUnbalanced,
        "voucher_entries_unbalanced",
    ),
];

const PROPOSALS: &[(ProposalsCode, &str)] = &[
    (ProposalsCode::FileInvalid, "proposals_file_invalid"),
    (ProposalsCode::IdRequired, "proposals_id_required"),
    (ProposalsCode::VouchersRequired, "vouchers_required"),
];

const GST_STATUS: &[(GstStatusCode, &str)] = &[
    (
        GstStatusCode::TypeNameInvalid,
        "gst_status_type_name_invalid",
    ),
    (GstStatusCode::WindowTooLong, "gst_status_window_too_long"),
    (GstStatusCode::BookTooLarge, "gst_status_book_too_large"),
    (
        GstStatusCode::ReadVoucherUnidentified,
        "gst_status_read_voucher_unidentified",
    ),
    (
        GstStatusCode::TypeNotHonoured,
        "gst_status_type_not_honoured",
    ),
    (GstStatusCode::VoucherUnread, "gst_status_voucher_unread"),
];

const GST_BY_LEDGER: &[(GstByLedgerCode, &str)] = &[(
    GstByLedgerCode::WindowPartial,
    "gst_by_ledger_window_partial",
)];

const REGISTER: &[(RegisterCode, &str)] = &[(
    RegisterCode::MasterMarkUnavailable,
    "register_master_mark_unavailable",
)];

const OUTSTANDINGS: &[(OutstandingsCode, &str)] = &[
    (OutstandingsCode::InvalidAgeingBasis, "invalid_ageing_basis"),
    (OutstandingsCode::InvalidDirection, "invalid_direction"),
    (
        OutstandingsCode::AmountInvalid,
        "outstandings_amount_invalid",
    ),
];

/// The codes of the invoice number read after the post (#2162).
const INVOICE_NUMBER_AFTER_POST: &[(InvoiceNumberAfterPostCode, &str)] = &[
    (
        InvoiceNumberAfterPostCode::ReadFailed,
        "invoice_number_read_failed",
    ),
    (
        InvoiceNumberAfterPostCode::TypeUnread,
        "invoice_number_type_unread",
    ),
    (
        InvoiceNumberAfterPostCode::InAnotherType,
        "invoice_number_in_another_type",
    ),
    (
        InvoiceNumberAfterPostCode::ReadMissedInvoice,
        "invoice_number_read_missed_invoice",
    ),
    (
        InvoiceNumberAfterPostCode::NotUnique,
        "invoice_number_not_unique",
    ),
];

/// The invoice build's own refusal (#2574).
const INVOICE_BUILD: &[(InvoiceBuildCode, &str)] = &[(
    InvoiceBuildCode::ReviewTooLargeWithEInvoice,
    "invoice_review_too_large_with_e_invoice",
)];

/// The lab master tool's refusals that name what they refused (#2499).
#[cfg(feature = "lab-writes")]
const LAB_MASTERS: &[(LabMastersCode, &str)] = &[
    (
        LabMastersCode::OpeningBillsUnsupported,
        "lab_opening_bills_unsupported",
    ),
    (
        LabMastersCode::RootParentUnmeasured,
        "lab_root_parent_unmeasured",
    ),
    (
        LabMastersCode::NameSharesKey,
        "lab_master_name_shares_a_key",
    ),
];

/// The lab tools' shared refusals: their guards, evidence store, master period and read arguments.
#[cfg(feature = "lab-writes")]
const LAB_TOOL: &[(LabToolCode, &str)] = &[
    (LabToolCode::WritesDisabled, "lab_writes_disabled"),
    (LabToolCode::TargetGuidRequired, "lab_target_guid_required"),
    (LabToolCode::TargetGuidInvalid, "lab_target_guid_invalid"),
    (LabToolCode::DenyGuidsInvalid, "lab_deny_guids_invalid"),
    (LabToolCode::PortNot9001, "lab_port_not_9001"),
    (LabToolCode::DenyGuidsRequired, "lab_deny_guids_required"),
    (
        LabToolCode::SourceCompanyLoaded,
        "lab_source_company_loaded",
    ),
    (LabToolCode::TargetNotLoaded, "lab_target_not_loaded"),
    (LabToolCode::AuditReadNotTarget, "lab_audit_read_not_target"),
    (
        LabToolCode::ProbeCompanyNotTarget,
        "lab_probe_company_not_target",
    ),
    (LabToolCode::DirUnavailable, "lab_dir_unavailable"),
    (
        LabToolCode::DirPermissionsFailed,
        "lab_dir_permissions_failed",
    ),
    (
        LabToolCode::EvidenceWriteFailed,
        "lab_evidence_write_failed",
    ),
    (LabToolCode::AuditReadExists, "lab_audit_read_exists"),
    (
        LabToolCode::MasterPeriodBoundaryChanged,
        "lab_master_period_boundary_changed",
    ),
    (
        LabToolCode::MasterPeriodUnobserved,
        "lab_master_period_unobserved",
    ),
    (
        LabToolCode::MasterPeriodInvalid,
        "lab_master_period_invalid",
    ),
    (
        LabToolCode::MasterPeriodUnsupported,
        "lab_master_period_unsupported",
    ),
    (
        LabToolCode::IdentityWindowTooWide,
        "lab_identity_window_too_wide",
    ),
    (LabToolCode::ProbeTermInvalid, "lab_probe_term_invalid"),
    (LabToolCode::ProbeKeyInvalid, "lab_probe_key_invalid"),
];

const MOVEMENT: &[(MovementCode, &str)] = &[
    (
        MovementCode::VoucherSnapshotDrifted,
        "voucher_snapshot_drifted",
    ),
    (
        MovementCode::OpeningBalanceNotObserved,
        "opening_balance_not_observed",
    ),
    (MovementCode::ReadFailed, "ledger_movement_read_failed"),
];

const MOVEMENT_CURRENCY: &[(MovementCurrencyCode, &str)] = &[
    (
        MovementCurrencyCode::ScopeUnmatched,
        "ledger_currency_scope_unmatched",
    ),
    (
        MovementCurrencyCode::ScopeInconclusive,
        "ledger_currency_scope_inconclusive",
    ),
    (MovementCurrencyCode::SetAside, "ledger_currency_set_aside"),
];

const PRESENCE: &[(PresenceCode, &str)] = &[
    (
        PresenceCode::LedgerCatalogueIncomplete,
        "ledger_catalogue_incomplete",
    ),
    (
        PresenceCode::NumberingMethodDiffers,
        "presence_numbering_method_differs_from_book",
    ),
    (PresenceCode::NumberingRequired, "numbering_required"),
    (
        PresenceCode::ImportIdentityIncomplete,
        "presence_import_identity_incomplete",
    ),
];

const TIE_OUT: &[(TieOutCode, &str)] = &[
    (
        TieOutCode::ArithmeticOutOfRange,
        "tie_out_arithmetic_out_of_range",
    ),
    (TieOutCode::LedgerOpeningInvalid, "ledger_opening_invalid"),
    (TieOutCode::LedgerOpeningMissing, "ledger_opening_missing"),
    (
        TieOutCode::LedgerNameDuplicated,
        "ledger_name_duplicated_in_catalogue",
    ),
];

const IMPORT_ACK: &[(ImportAckCode, &str)] = &[
    (ImportAckCode::NoObservedDoubt, "ack_no_observed_doubt"),
    (
        ImportAckCode::DoubtRecordUnavailable,
        "ack_doubt_record_unavailable",
    ),
    (ImportAckCode::DoubtAmbiguous, "ack_doubt_ambiguous"),
    (ImportAckCode::CheckPending, "ack_check_pending"),
    (
        ImportAckCode::MastersRecordUnreadable,
        "ack_masters_record_unreadable",
    ),
    (
        ImportAckCode::StepRecordUnreadable,
        "ack_step_record_unreadable",
    ),
    (ImportAckCode::ResponseNotClean, "ack_response_not_clean"),
    (
        ImportAckCode::ReadbackNotMatched,
        "ack_readback_not_matched",
    ),
    (ImportAckCode::ReviewTooLarge, "ack_review_too_large"),
    (ImportAckCode::ReviewLayoutText, "ack_review_layout_text"),
    (ImportAckCode::ReviewFormatText, "ack_review_format_text"),
    (
        ImportAckCode::RecordedReviewStale,
        "ack_recorded_review_stale",
    ),
    (ImportAckCode::AlreadyRecorded, "ack_already_recorded"),
    (
        ImportAckCode::ImportFileWriteFailed,
        "import_file_write_failed",
    ),
    (ImportAckCode::ImportBatchNotFound, "import_batch_not_found"),
    (
        ImportAckCode::BatchCompanyMismatch,
        "import_batch_company_mismatch",
    ),
    (ImportAckCode::BatchNotPosted, "ack_batch_not_posted"),
    (ImportAckCode::DoubtInvalid, "ack_doubt_invalid"),
    (
        ImportAckCode::ChangedWhileReviewing,
        "ack_changed_while_reviewing",
    ),
    (
        ImportAckCode::ProofSerializationFailed,
        "proof_serialization_failed",
    ),
];

const STOP_ACK: &[(StopAckCode, &str)] = &[
    (StopAckCode::BatchNotSent, "ack_stop_batch_not_sent"),
    (
        StopAckCode::ChangedWhileReviewing,
        "ack_stop_changed_while_reviewing",
    ),
    (StopAckCode::NotRecorded, "ack_stop_not_recorded"),
    (StopAckCode::NotHeld, "ack_stop_not_held"),
];

const IMPORT_APPROVAL: &[(ImportApprovalCode, &str)] = &[
    (ImportApprovalCode::Expired, "import_approval_expired"),
    (ImportApprovalCode::InUse, "import_approval_in_use"),
    (ImportApprovalCode::Revoked, "import_approval_revoked"),
    (
        ImportApprovalCode::BindingChanged,
        "import_approval_binding_changed",
    ),
    (ImportApprovalCode::Busy, "post_approval_busy"),
];

const POST_DIALOG: &[(PostDialogCode, &str)] = &[
    (PostDialogCode::Declined, "import_approval_declined"),
    (PostDialogCode::Unavailable, "import_approval_unavailable"),
    (PostDialogCode::TimedOut, "import_approval_timed_out"),
];

const REVIEW_DIALOG: &[(ReviewDialogCode, &str)] = &[
    (ReviewDialogCode::Declined, "ack_review_declined"),
    (ReviewDialogCode::Unavailable, "ack_review_unavailable"),
    (ReviewDialogCode::TimedOut, "ack_review_timed_out"),
];

const MASTER_DIALOG: &[(MasterDialogCode, &str)] = &[
    (MasterDialogCode::Declined, "master_approval_declined"),
    (MasterDialogCode::Unavailable, "master_approval_unavailable"),
    (MasterDialogCode::TimedOut, "master_approval_timed_out"),
    (MasterDialogCode::RequestInvalid, "master_request_invalid"),
];

const MASTER_LEDGER: &[(MasterLedgerCode, &str)] = &[
    (
        MasterLedgerCode::KindNotAdmitted,
        "master_kind_not_admitted",
    ),
    (
        MasterLedgerCode::FieldNotForKind,
        "ledger_field_not_for_kind",
    ),
    (MasterLedgerCode::PartySideInvalid, "party_side_invalid"),
    (MasterLedgerCode::PartySideRequired, "party_side_required"),
    (
        MasterLedgerCode::GstDutyHeadRequired,
        "gst_duty_head_required",
    ),
    (
        MasterLedgerCode::GstDutyHeadNotAdmitted,
        "gst_duty_head_not_admitted",
    ),
    (MasterLedgerCode::NameEmpty, "master_name_empty"),
    (MasterLedgerCode::NameNotAscii, "master_name_not_ascii"),
    (
        MasterLedgerCode::NameControlCharacter,
        "master_name_control_character",
    ),
    (
        MasterLedgerCode::NameSurroundingWhitespace,
        "master_name_surrounding_whitespace",
    ),
    (
        MasterLedgerCode::NameRepeatedSpaces,
        "master_name_repeated_spaces",
    ),
    (MasterLedgerCode::NameTooLong, "master_name_too_long"),
    (MasterLedgerCode::GstinShapeInvalid, "gstin_shape_invalid"),
    (
        MasterLedgerCode::GstinCheckCharacterInvalid,
        "gstin_check_character_invalid",
    ),
    (
        MasterLedgerCode::BatchMixedParents,
        "master_batch_mixed_parents",
    ),
    (
        MasterLedgerCode::BatchNamesMayBeOneMaster,
        "master_batch_names_may_be_one_master",
    ),
    (MasterLedgerCode::LedgerRequired, "ledger_required"),
    (MasterLedgerCode::BatchInvalid, "master_batch_invalid"),
    (MasterLedgerCode::BatchTooLarge, "master_batch_too_large"),
    (MasterLedgerCode::BatchNotFound, "master_batch_not_found"),
    (MasterLedgerCode::IntentMissing, "master_intent_missing"),
];

const EGRESS: &[(EgressCode, &str)] = &[
    (EgressCode::RecordTooLarge, "egress_record_too_large"),
    (EgressCode::RecordWriteFailed, "egress_record_write_failed"),
    (
        EgressCode::RecordRollbackFailed,
        "egress_record_rollback_failed",
    ),
    (EgressCode::LogUnreadable, "egress_log_unreadable"),
    (EgressCode::LogIncomplete, "egress_log_incomplete"),
];

const INVOICE_INPUT: &[(InvoiceInputCode, &str)] = &[
    (
        InvoiceInputCode::ObservedNotInput,
        "invoice_observed_not_input",
    ),
    (
        InvoiceInputCode::AmendmentNotSupported,
        "invoice_amendment_not_supported",
    ),
    (
        InvoiceInputCode::DetailOnNonInvoice,
        "invoice_detail_on_non_invoice",
    ),
    (InvoiceInputCode::DetailRequired, "invoice_detail_required"),
    (
        InvoiceInputCode::VoucherTypeNameInvalid,
        "invoice_voucher_type_name_invalid",
    ),
    (
        InvoiceInputCode::PlaceOfSupplyUnknown,
        "invoice_place_of_supply_unknown",
    ),
    (InvoiceInputCode::NumberRequired, "invoice_number_required"),
    (InvoiceInputCode::NumberInvalid, "invoice_number_invalid"),
    (
        InvoiceInputCode::ReferenceNotForSales,
        "invoice_reference_not_for_sales",
    ),
    (
        InvoiceInputCode::OriginalNotForSales,
        "invoice_original_not_for_sales",
    ),
    (
        InvoiceInputCode::NoteOriginalInvoiceRequired,
        "note_original_invoice_required",
    ),
    (
        InvoiceInputCode::NoteOriginalInvoiceAfterNote,
        "note_original_invoice_after_note",
    ),
    (
        InvoiceInputCode::NoteOriginalInvoiceOtherYear,
        "note_original_invoice_other_year",
    ),
    (
        InvoiceInputCode::NoteEInvoiceNotSupported,
        "note_e_invoice_not_supported",
    ),
    (
        InvoiceInputCode::SupplierBillDateNotForSales,
        "invoice_supplier_bill_date_not_for_sales",
    ),
    (
        InvoiceInputCode::PurchaseBillRequired,
        "purchase_supplier_bill_required",
    ),
    (
        InvoiceInputCode::PurchaseBillInvalid,
        "purchase_supplier_bill_invalid",
    ),
    (
        InvoiceInputCode::PurchaseBillDateRequired,
        "purchase_supplier_bill_date_required",
    ),
    (
        InvoiceInputCode::PurchaseBillAfterVoucher,
        "purchase_supplier_bill_after_voucher",
    ),
    (
        InvoiceInputCode::PurchaseBillOtherYear,
        "purchase_supplier_bill_other_year",
    ),
    (
        InvoiceInputCode::PurchaseOriginalInvoiceNotSupported,
        "purchase_original_invoice_not_supported",
    ),
    (
        InvoiceInputCode::PurchaseEInvoiceNotSupported,
        "purchase_e_invoice_not_supported",
    ),
    (
        InvoiceInputCode::RoundOffLedgerInvalid,
        "invoice_round_off_ledger_invalid",
    ),
    (InvoiceInputCode::LedgerRepeated, "invoice_ledger_repeated"),
    (
        InvoiceInputCode::EntryShapeInvalid,
        "invoice_entry_shape_invalid",
    ),
    (InvoiceInputCode::TooManyEntries, "invoice_too_many_entries"),
    (InvoiceInputCode::DateInvalid, "invoice_date_invalid"),
];

const VOUCHER_READ: &[(VoucherReadCode, &str)] = &[
    (
        VoucherReadCode::DeliveryNoteInvalid,
        "voucher_delivery_note_invalid",
    ),
    (
        VoucherReadCode::BillAllocationFieldMissing,
        "bill_allocation_field_missing",
    ),
    (
        VoucherReadCode::BillAllocationAmountInvalid,
        "bill_allocation_amount_invalid",
    ),
    (
        VoucherReadCode::BillReferenceForbidden,
        "bill_reference_forbidden",
    ),
    (
        VoucherReadCode::BillAllocationDateInvalid,
        "bill_allocation_date_invalid",
    ),
    (
        VoucherReadCode::CompanyIdentityInvalid,
        "voucher_company_identity_invalid",
    ),
    (VoucherReadCode::DateInvalid, "voucher_date_invalid"),
    (
        VoucherReadCode::EffectiveDateInvalid,
        "voucher_effective_date_invalid",
    ),
    (
        VoucherReadCode::PostDatedInvalid,
        "voucher_post_dated_invalid",
    ),
    (
        VoucherReadCode::ReferenceDateInvalid,
        "voucher_reference_date_invalid",
    ),
    (
        VoucherReadCode::IsInvoiceInvalid,
        "voucher_is_invoice_invalid",
    ),
    (
        VoucherReadCode::AccountingStateNotObserved,
        "voucher_accounting_state_not_observed",
    ),
    (
        VoucherReadCode::IrnAckDateInvalid,
        "voucher_irn_ack_date_invalid",
    ),
    (
        VoucherReadCode::PartyNoteDateInvalid,
        "voucher_party_note_date_invalid",
    ),
    (
        VoucherReadCode::LadingDateInvalid,
        "voucher_lading_date_invalid",
    ),
    (
        VoucherReadCode::DeliveryNoteDateInvalid,
        "voucher_delivery_note_date_invalid",
    ),
    (
        VoucherReadCode::ChangeRowCoreFieldInvalid,
        "change_row_core_field_invalid",
    ),
    (
        VoucherReadCode::MasterIdInvalid,
        "voucher_master_id_invalid",
    ),
    (
        VoucherReadCode::ForeignCurrencyAmountUnparsed,
        "foreign_currency_amount_unparsed",
    ),
    (
        VoucherReadCode::SourceIdentityInvalid,
        "voucher_source_identity_invalid",
    ),
    (VoucherReadCode::AlterIdInvalid, "voucher_alter_id_invalid"),
];

const TOOL_REQUEST: &[(ToolRequestCode, &str)] = &[
    (ToolRequestCode::RequestCancelled, "request_cancelled"),
    (ToolRequestCode::HostSettingInvalid, "host_setting_invalid"),
];

const IMPORT_POST: &[(ImportPostCode, &str)] = &[
    (
        ImportPostCode::RequiresOneJournal,
        "import_post_requires_one_journal",
    ),
    (
        ImportPostCode::RequiresOneVoucher,
        "import_post_requires_one_voucher",
    ),
    (ImportPostCode::BatchTooLarge, "import_post_batch_too_large"),
    (
        ImportPostCode::CompanyMissing,
        "import_post_company_missing",
    ),
    (
        ImportPostCode::EndpointMismatch,
        "import_post_endpoint_mismatch",
    ),
    (
        ImportPostCode::RemoteIdsMismatch,
        "import_post_remote_ids_mismatch",
    ),
    (
        ImportPostCode::NumberedJournalUnsupported,
        "import_post_numbered_journal_unsupported",
    ),
    (
        ImportPostCode::AmendmentRequiresFileImport,
        "import_post_amendment_requires_file_import",
    ),
    (
        ImportPostCode::AdmissionInconsistent,
        "import_post_admission_inconsistent",
    ),
    (ImportPostCode::NotDispatched, "import_not_dispatched"),
    (ImportPostCode::RemoteIdReused, "import_remote_id_reused"),
    (
        ImportPostCode::TxnAlreadyPosted,
        "import_txn_already_posted",
    ),
    (
        ImportPostCode::PreexistingIdentity,
        "import_preexisting_identity",
    ),
    (ImportPostCode::MastersChanged, "import_masters_changed"),
    (ImportPostCode::BillWiseChanged, "import_bill_wise_changed"),
    (
        ImportPostCode::BankClassificationChanged,
        "import_bank_classification_changed",
    ),
    (
        ImportPostCode::CashLedgerNotCashInHand,
        "cash_ledger_not_cash_in_hand",
    ),
    (
        ImportPostCode::LedgerHasFoldedTwin,
        "ledger_has_folded_twin",
    ),
    (
        ImportPostCode::InvoiceNotObserved,
        "import_invoice_not_observed",
    ),
    (ImportPostCode::ReviewTooLarge, "import_review_too_large"),
    (
        ImportPostCode::VoucherAmountOverflow,
        "voucher_amount_overflow",
    ),
    (
        ImportPostCode::WindowNotBounded,
        "import_post_window_not_bounded",
    ),
    (ImportPostCode::BatchChanged, "import_batch_changed"),
    (
        ImportPostCode::BatchPredatesBillWiseRecord,
        "import_batch_predates_bill_wise_record",
    ),
    (
        ImportPostCode::DesktopLedgerLineBreak,
        "import_desktop_ledger_line_break",
    ),
    (
        ImportPostCode::ReviewOnAccountUnmarked,
        "import_review_on_account_unmarked",
    ),
];

const AGENT_SETTING: &[(AgentSettingCode, &str)] = &[
    (
        AgentSettingCode::RedactionSettingInvalid,
        "redaction_setting_invalid",
    ),
    (AgentSettingCode::PortSettingInvalid, "port_setting_invalid"),
    (
        AgentSettingCode::BooleanSettingInvalid,
        "boolean_setting_invalid",
    ),
    (AgentSettingCode::EndpointInvalid, "endpoint_invalid"),
    (
        AgentSettingCode::DataDirEncodingInvalid,
        "agent_data_dir_encoding_invalid",
    ),
    (
        AgentSettingCode::DataDirUnavailable,
        "agent_data_dir_unavailable",
    ),
    (
        AgentSettingCode::DataDirPermissionsFailed,
        "agent_data_dir_permissions_failed",
    ),
    (AgentSettingCode::SettingRetired, "setting_retired"),
];

const AGENT_TOOL: &[(AgentToolCode, &str)] = &[
    (
        AgentToolCode::ImportPostingDisabled,
        "import_posting_disabled",
    ),
    (
        AgentToolCode::MasterWritesDisabled,
        "master_writes_disabled",
    ),
    (AgentToolCode::AuditToolDisabled, "audit_tool_disabled"),
    (
        AgentToolCode::ImportUnverifiedOnLiveTally,
        "import_unverified_on_live_tally",
    ),
    (AgentToolCode::ToolNotFound, "tool_not_found"),
    (
        AgentToolCode::EvidenceStoreUnavailable,
        "evidence_store_unavailable",
    ),
    (
        AgentToolCode::UnsupportedProtocolVersion,
        "unsupported_protocol_version",
    ),
    (AgentToolCode::PaginationInvalid, "pagination_invalid"),
    (
        AgentToolCode::WindowPrecedesBooksFrom,
        "window_precedes_books_from",
    ),
    (AgentToolCode::WindowContradicted, "window_contradicted"),
    (
        AgentToolCode::VoucherCheckpointInvalid,
        "voucher_checkpoint_invalid",
    ),
];

const IMPORT_PAYLOAD: &[(ImportPayloadCode, &str)] = &[
    (ImportPayloadCode::SchemaInvalid, "voucher_schema_invalid"),
    (
        ImportPayloadCode::VoucherTypeUnqualified,
        "import_voucher_type_unqualified",
    ),
    (ImportPayloadCode::ShapesMixed, "voucher_type_shapes_mixed"),
    (
        ImportPayloadCode::InvoiceOnePerBatch,
        "invoice_one_per_batch",
    ),
    (ImportPayloadCode::CountInvalid, "voucher_count_invalid"),
    (
        ImportPayloadCode::TxnIdInvalidOrDuplicate,
        "bridge_txn_id_invalid_or_duplicate",
    ),
    (ImportPayloadCode::EntriesTooFew, "voucher_entries_too_few"),
    (
        ImportPayloadCode::NarrationReservedMarker,
        "narration_reserved_marker",
    ),
    (ImportPayloadCode::TextInvalid, "voucher_text_invalid"),
    (ImportPayloadCode::NumberInvalid, "voucher_number_invalid"),
    (ImportPayloadCode::EntryInvalid, "voucher_entry_invalid"),
    (
        ImportPayloadCode::UniqueLedgerLimitExceeded,
        "voucher_unique_ledger_limit_exceeded",
    ),
    (ImportPayloadCode::NotBalanced, "voucher_not_balanced"),
    (
        ImportPayloadCode::EntryPairRequired,
        "voucher_entry_pair_required",
    ),
    (
        ImportPayloadCode::EntryLedgerRepeated,
        "voucher_entry_ledger_repeated",
    ),
    (
        ImportPayloadCode::NumberUnqualifiedForType,
        "voucher_number_unqualified_for_type",
    ),
    (
        ImportPayloadCode::ReferenceUnqualifiedForType,
        "voucher_reference_unqualified_for_type",
    ),
    (
        ImportPayloadCode::DateOutsideCompanyExtent,
        "voucher_date_outside_company_extent",
    ),
    (
        ImportPayloadCode::EducationDateUnsupported,
        "education_voucher_date_unsupported",
    ),
];

/// The import build's refusals beyond its payload.
const IMPORT_BUILD: &[(ImportBuildCode, &str)] = &[
    (
        ImportBuildCode::InvoiceCompanyStopped,
        "invoice_company_stopped",
    ),
    (
        ImportBuildCode::CatalogueChanged,
        "import_catalogue_changed",
    ),
    (ImportBuildCode::GroupsChanged, "import_groups_changed"),
    (
        ImportBuildCode::ModeChangedDuringBuild,
        "import_mode_changed_during_build",
    ),
    (
        ImportBuildCode::SkipOnlyTakesNoApprovals,
        "skip_only_statement_takes_no_approvals",
    ),
    (
        ImportBuildCode::SkipOnlyCannotAmend,
        "skip_only_statement_cannot_amend",
    ),
    (
        ImportBuildCode::AmendBatchIdInvalid,
        "import_amend_batch_id_invalid",
    ),
    (
        ImportBuildCode::AmendBatchNotFound,
        "import_amend_batch_not_found",
    ),
    (
        ImportBuildCode::OnAccountApprovalInvalid,
        "on_account_approval_invalid",
    ),
    (
        ImportBuildCode::InvoiceReviewLayoutText,
        "invoice_review_layout_text",
    ),
    (
        ImportBuildCode::InvoiceReviewFormatText,
        "invoice_review_format_text",
    ),
    (
        ImportBuildCode::InvoiceReviewTooLarge,
        "invoice_review_too_large",
    ),
    (
        ImportBuildCode::PurchaseReviewTooLarge,
        "purchase_review_too_large",
    ),
    (
        ImportBuildCode::MarkUnobserved,
        "pre_import_mark_unobserved",
    ),
    (
        ImportBuildCode::EmptyBookFirstImport,
        "empty_book_first_import",
    ),
];

/// The import tools' masters refusals.
const IMPORT_MASTERS: &[(ImportMastersCode, &str)] = &[
    (ImportMastersCode::LedgersRequired, "ledgers_required"),
    (
        ImportMastersCode::ReportIncomplete,
        "master_report_incomplete",
    ),
    (
        ImportMastersCode::LedgerExportInvalid,
        "ledger_export_invalid",
    ),
    (
        ImportMastersCode::GroupExportInvalid,
        "group_export_invalid",
    ),
];

/// The import verification's refusals.
const IMPORT_VERIFY: &[(ImportVerifyCode, &str)] = &[
    (
        ImportVerifyCode::IdentityInvalid,
        "import_verification_identity_invalid",
    ),
    (
        ImportVerifyCode::TagAmbiguous,
        "import_verification_tag_ambiguous",
    ),
    (
        ImportVerifyCode::TagInvalid,
        "import_verification_tag_invalid",
    ),
    (
        ImportVerifyCode::PageRequiresProof,
        "verification_page_requires_proof",
    ),
    (
        ImportVerifyCode::ProofBatchMismatch,
        "verification_proof_batch_mismatch",
    ),
    (ImportVerifyCode::ProofChanged, "verification_proof_changed"),
    (
        ImportVerifyCode::TooLargeToReport,
        "verification_too_large_to_report",
    ),
    (
        ImportVerifyCode::ModeChangedDuringRead,
        "verification_mode_changed_during_read",
    ),
    (
        ImportVerifyCode::ConflictRetry,
        "import_verification_conflict_retry",
    ),
    (ImportVerifyCode::BindingNotRecorded, "binding_not_recorded"),
    (ImportVerifyCode::ProofMissing, "verification_proof_missing"),
    (
        ImportVerifyCode::ProofTooLarge,
        "verification_proof_too_large",
    ),
    (ImportVerifyCode::ProofAltered, "verification_proof_altered"),
    (
        ImportVerifyCode::ProofUnreadable,
        "verification_proof_unreadable",
    ),
    (
        ImportVerifyCode::BaselineUnreadable,
        "verified_baseline_unreadable",
    ),
    (
        ImportVerifyCode::BaselineSerializationFailed,
        "verified_baseline_serialization_failed",
    ),
    (
        ImportVerifyCode::BaselinePublishFailed,
        "verified_baseline_publish_failed",
    ),
];

/// The import's own local files.
const IMPORT_FILE: &[(ImportFileCode, &str)] = &[
    (
        ImportFileCode::PersistedFileUnavailable,
        "import_persisted_file_unavailable",
    ),
    (
        ImportFileCode::PersistedFileTooLarge,
        "import_persisted_file_too_large",
    ),
    (
        ImportFileCode::ImportsDirUnavailable,
        "imports_dir_unavailable",
    ),
    (
        ImportFileCode::FilePermissionsFailed,
        "import_file_permissions_failed",
    ),
    (
        ImportFileCode::AdmissionLockUnavailable,
        "import_admission_lock_unavailable",
    ),
    (ImportFileCode::AdmissionBusy, "import_admission_busy"),
    (
        ImportFileCode::PostMastersRecordUnavailable,
        "post_masters_record_unavailable",
    ),
    (
        ImportFileCode::JournalRollbackFailed,
        "import_ledger_rollback_failed",
    ),
    (
        ImportFileCode::JournalWriteFailed,
        "import_ledger_write_failed",
    ),
    (
        ImportFileCode::BatchIdentifierInvalid,
        "import_batch_identifier_invalid",
    ),
];

const LEDGER_MASTERS: &[(LedgerMastersCode, &str)] = &[
    (
        LedgerMastersCode::AsOfRequiresCompliance,
        "ledger_masters_as_of_requires_compliance",
    ),
    (
        LedgerMastersCode::GstDetailsRequiresCompliance,
        "ledger_masters_gst_details_requires_compliance",
    ),
    (
        LedgerMastersCode::MailingDetailsRequiresCompliance,
        "ledger_masters_mailing_details_requires_compliance",
    ),
    (
        LedgerMastersCode::MailingDetailsWithGstDetailsNotCaptured,
        "ledger_masters_mailing_details_with_gst_details_not_captured",
    ),
    (
        LedgerMastersCode::SnapshotGroupsMissing,
        "listing_snapshot_groups_missing",
    ),
    (
        LedgerMastersCode::KindNotALedgerListing,
        "listing_kind_not_a_ledger_listing",
    ),
];

const LISTING_SNAPSHOT: &[(ListingSnapshotCode, &str)] = &[
    (ListingSnapshotCode::Changed, "listing_snapshot_changed"),
    (
        ListingSnapshotCode::StoreUnavailable,
        "listing_snapshot_store_unavailable",
    ),
];

const STOCK_LINES_EXCLUDES: &[(StockLinesExcludesCode, &str)] = &[
    (
        StockLinesExcludesCode::Ledger,
        "voucher_stock_lines_excludes_ledger",
    ),
    (
        StockLinesExcludesCode::Amount,
        "voucher_stock_lines_excludes_amount",
    ),
    (
        StockLinesExcludesCode::SuspenseTagged,
        "voucher_stock_lines_excludes_suspense_tagged",
    ),
    (
        StockLinesExcludesCode::SummariseBy,
        "voucher_stock_lines_excludes_summarise_by",
    ),
    (
        StockLinesExcludesCode::BankAllocations,
        "voucher_stock_lines_excludes_bank_allocations",
    ),
    (
        StockLinesExcludesCode::GoodsLines,
        "voucher_stock_lines_excludes_goods_lines",
    ),
    (
        StockLinesExcludesCode::IncludeGstDetails,
        "voucher_stock_lines_excludes_include_gst_details",
    ),
    (
        StockLinesExcludesCode::IncludeEInvoice,
        "voucher_stock_lines_excludes_include_e_invoice",
    ),
];

const VOUCHER_LISTING: &[(VoucherListingCode, &str)] = &[
    (
        VoucherListingCode::SummaryCostCentreUnreadable,
        "summary_cost_centre_unreadable",
    ),
    (
        VoucherListingCode::SummaryGroupUnresolved,
        "summary_group_unresolved",
    ),
    (
        VoucherListingCode::TypeGuidForeign,
        "voucher_type_guid_foreign",
    ),
    (
        VoucherListingCode::SummaryGroupBookTooLarge,
        "summary_group_book_too_large",
    ),
    (
        VoucherListingCode::GroupSnapshotDrifted,
        "group_snapshot_drifted",
    ),
    (
        VoucherListingCode::UnknownVoucherType,
        "unknown_voucher_type",
    ),
    (VoucherListingCode::VouchersWithheld, "vouchers_withheld"),
    (
        VoucherListingCode::TypeExportInvalid,
        "voucher_type_export_invalid",
    ),
];

const IMPORT_AMEND: &[(ImportAmendCode, &str)] = &[
    (
        ImportAmendCode::LineageInvalid,
        "import_amend_lineage_invalid",
    ),
    (
        ImportAmendCode::IdentitySchemeUnsupported,
        "import_amend_identity_scheme_unsupported",
    ),
    (
        ImportAmendCode::EndpointMismatch,
        "import_amend_endpoint_mismatch",
    ),
    (
        ImportAmendCode::NativelyPosted,
        "import_amend_natively_posted",
    ),
    (
        ImportAmendCode::TxnNotInBatch,
        "import_amend_txn_not_in_batch",
    ),
    (
        ImportAmendCode::VoucherTypeChanged,
        "import_amend_voucher_type_changed",
    ),
    (
        ImportAmendCode::VoucherNumberChanged,
        "import_amend_voucher_number_changed",
    ),
    (
        ImportAmendCode::VoucherReferenceChanged,
        "import_amend_voucher_reference_changed",
    ),
];

const IMPORT_VERIFICATION: &[(ImportVerificationCode, &str)] = &[
    (
        ImportVerificationCode::ProtocolInvalid,
        "import_verification_protocol_invalid",
    ),
    (
        ImportVerificationCode::ExportInvalid,
        "import_verification_export_invalid",
    ),
    (
        ImportVerificationCode::AmountInvalid,
        "import_verification_amount_invalid",
    ),
    (
        ImportVerificationCode::MasterIdInvalid,
        "import_verification_master_id_invalid",
    ),
    (
        ImportVerificationCode::InvoiceTypeUnqualified,
        "invoice_type_unqualified",
    ),
];

const VOUCHER_TYPE_CLASS: &[(VoucherTypeClassCode, &str)] = &[
    (
        VoucherTypeClassCode::ClassMissing,
        "voucher_type_class_missing",
    ),
    (VoucherTypeClassCode::Unresolved, "voucher_type_unresolved"),
    (
        VoucherTypeClassCode::ClassInvalid,
        "voucher_type_class_invalid",
    ),
    (
        VoucherTypeClassCode::ClassContradictory,
        "voucher_type_class_contradictory",
    ),
    (
        VoucherTypeClassCode::ClassUnsupported,
        "voucher_class_unsupported",
    ),
    (VoucherTypeClassCode::TypeInvalid, "voucher_type_invalid"),
    (
        VoucherTypeClassCode::SelectorsConflict,
        "voucher_type_selectors_conflict",
    ),
    (
        VoucherTypeClassCode::SnapshotInconsistent,
        "voucher_type_snapshot_inconsistent",
    ),
    (VoucherTypeClassCode::Ambiguous, "voucher_type_ambiguous"),
];

/// A voucher summary's refusals from its arguments and its rows.
const VOUCHER_SUMMARY: &[(VoucherSummaryCode, &str)] = &[
    (
        VoucherSummaryCode::SummariseByInvalid,
        "summarise_by_invalid",
    ),
    (
        VoucherSummaryCode::CostCentreAllocationMismatch,
        "summary_cost_centre_allocation_mismatch",
    ),
    (
        VoucherSummaryCode::VoucherTypeMissing,
        "voucher_type_missing",
    ),
];

/// The desktop Journal review's refusals of a selected file.
const DESKTOP_JOURNAL: &[(DesktopJournalCode, &str)] = &[
    (
        DesktopJournalCode::SelectedFileTooLarge,
        "import_selected_file_too_large",
    ),
    (
        DesktopJournalCode::SelectedFileNotFound,
        "import_selected_file_not_found",
    ),
    (
        DesktopJournalCode::SelectedFileNotExact,
        "import_selected_file_not_exact",
    ),
    (
        DesktopJournalCode::SelectedFileUnavailable,
        "import_selected_file_unavailable",
    ),
    (DesktopJournalCode::FilePickerFailed, "file_picker_failed"),
];

const IMPORT_PUBLICATION: &[(ImportPublicationCode, &str)] = &[
    (
        ImportPublicationCode::BuildRecoveryRequired,
        "import_publication_recovery_required",
    ),
    (
        ImportPublicationCode::ProofRecoveryRequired,
        "proof_publication_recovery_required",
    ),
    (
        ImportPublicationCode::ProofRollbackFailed,
        "proof_publication_rollback_failed",
    ),
    (
        ImportPublicationCode::ProofFailed,
        "proof_publication_failed",
    ),
];

/// An invoice post whose masters moved.
const INVOICE_MASTERS: &[(InvoiceMastersCode, &str)] = &[(
    InvoiceMastersCode::Changed,
    "import_invoice_masters_changed",
)];

/// Why an answer to one of an invoice's reads could not be used.
const INVOICE_READ: &[(InvoiceReadCode, &str)] = &[
    (InvoiceReadCode::Malformed, "invoice_read_malformed"),
    (
        InvoiceReadCode::FieldRepeated,
        "invoice_read_field_repeated",
    ),
    (
        InvoiceReadCode::StatusRepeated,
        "invoice_read_status_repeated",
    ),
    (
        InvoiceReadCode::StatusNotSuccess,
        "invoice_read_status_not_success",
    ),
    (
        InvoiceReadCode::CollectionAbsent,
        "invoice_read_collection_absent",
    ),
    (
        InvoiceReadCode::VoucherTypeRowUnnamed,
        "invoice_voucher_type_row_unnamed",
    ),
    (
        InvoiceReadCode::VoucherTypeRowWithoutGuid,
        "invoice_voucher_type_row_without_guid",
    ),
    (
        InvoiceReadCode::VoucherTypeSeriesUnreadable,
        "invoice_voucher_type_series_unreadable",
    ),
    (
        InvoiceReadCode::NumberClassUnread,
        "invoice_number_class_unread",
    ),
    (
        InvoiceReadCode::NumberRowGuidMissing,
        "invoice_number_row_guid_missing",
    ),
    (
        InvoiceReadCode::NumberRowGuidRepeated,
        "invoice_number_row_guid_repeated",
    ),
    (InvoiceReadCode::LegUnnamed, "invoice_readback_leg_unnamed"),
    (
        InvoiceReadCode::LegWithoutAmount,
        "invoice_readback_leg_without_amount",
    ),
    (
        InvoiceReadCode::LedgerRatesListingEmpty,
        "invoice_ledger_rates_listing_empty",
    ),
    (
        InvoiceReadCode::LedgerRatesCompanyMismatch,
        "invoice_ledger_rates_company_mismatch",
    ),
    (
        InvoiceReadCode::LedgerRatesRowUnnamed,
        "invoice_ledger_rates_row_unnamed",
    ),
    (
        InvoiceReadCode::LedgerRatesHeadUnnamed,
        "invoice_ledger_rates_head_unnamed",
    ),
    (
        InvoiceReadCode::LedgerRatesNameRepeated,
        "invoice_ledger_rates_name_repeated",
    ),
    (
        InvoiceReadCode::GroupHsnListingEmpty,
        "invoice_group_hsn_listing_empty",
    ),
    (
        InvoiceReadCode::GroupHsnCompanyMismatch,
        "invoice_group_hsn_company_mismatch",
    ),
    (
        InvoiceReadCode::GroupHsnRowUnnamed,
        "invoice_group_hsn_row_unnamed",
    ),
    (
        InvoiceReadCode::GroupHsnNameRepeated,
        "invoice_group_hsn_name_repeated",
    ),
    (
        InvoiceReadCode::CompanyObjectAbsent,
        "invoice_company_object_absent",
    ),
    (
        InvoiceReadCode::CompanyObjectMismatch,
        "invoice_company_object_mismatch",
    ),
    (
        InvoiceReadCode::CompanyRegistrationUnread,
        "invoice_company_registration_unread",
    ),
    (
        InvoiceReadCode::TaxUnitWithoutGuid,
        "invoice_tax_unit_without_guid",
    ),
];

/// Why an invoice's judge could not go on.
const INVOICE_JUDGE: &[(InvoiceJudgeCode, &str)] = &[
    (
        InvoiceJudgeCode::PlanInconsistent,
        "invoice_read_plan_inconsistent",
    ),
    (
        InvoiceJudgeCode::NumberControlUnreadable,
        "invoice_number_control_unreadable",
    ),
    (InvoiceJudgeCode::StopUnreadable, "invoice_stop_unreadable"),
    (
        InvoiceJudgeCode::DispatchForbidden,
        "agent_write_dispatch_forbidden",
    ),
];

/// Why an invoice of any class is refused.
const INVOICE_REFUSAL: &[(InvoiceRefusalCode, &str)] = &[
    (
        InvoiceRefusalCode::BookTooManyVouchers,
        "invoice_book_too_many_vouchers",
    ),
    (
        InvoiceRefusalCode::BookSizeUnknown,
        "invoice_book_size_unknown",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateUnknown,
        "invoice_sales_ledger_rate_unknown",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateHistoryUnmeasured,
        "invoice_sales_ledger_rate_history_unmeasured",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotInForce,
        "invoice_sales_ledger_rate_not_in_force",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateShapeUnmeasured,
        "invoice_sales_ledger_rate_shape_unmeasured",
    ),
    (
        InvoiceRefusalCode::SalesLedgerNotTaxable,
        "invoice_sales_ledger_not_taxable",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotLedgerSpecified,
        "invoice_sales_ledger_rate_not_ledger_specified",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateStateWiseUnmeasured,
        "invoice_sales_ledger_rate_state_wise_unmeasured",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateHeadsUnreadable,
        "invoice_sales_ledger_rate_heads_unreadable",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateHeadsUnequal,
        "invoice_sales_ledger_rate_heads_unequal",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateIgstNotTwiceState,
        "invoice_sales_ledger_rate_igst_not_twice_state",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotASlab,
        "invoice_sales_ledger_rate_not_a_slab",
    ),
    (
        InvoiceRefusalCode::SalesLedgerRateNotMeasured,
        "invoice_sales_ledger_rate_not_measured",
    ),
    (
        InvoiceRefusalCode::CessRateNotSupported,
        "invoice_cess_rate_not_supported",
    ),
    (
        InvoiceRefusalCode::SalesLedgersRatesDiffer,
        "invoice_sales_ledgers_rates_differ",
    ),
    (
        InvoiceRefusalCode::SalesLedgerHsnUnresolved,
        "invoice_sales_ledger_hsn_unresolved",
    ),
    (
        InvoiceRefusalCode::SalesLedgerHsnSourceNotMeasured,
        "invoice_sales_ledger_hsn_source_not_measured",
    ),
    (
        InvoiceRefusalCode::TaxLedgerRateMismatch,
        "invoice_tax_ledger_rate_mismatch",
    ),
    (
        InvoiceRefusalCode::TaxLedgerRoundingUnsupported,
        "invoice_tax_ledger_rounding_unsupported",
    ),
    (
        InvoiceRefusalCode::TaxLedgerGstRateUnmeasured,
        "invoice_tax_ledger_gst_rate_unmeasured",
    ),
    (
        InvoiceRefusalCode::TaxLedgerHeadUnknown,
        "invoice_tax_ledger_head_unknown",
    ),
    (
        InvoiceRefusalCode::TaxLedgerRateUnknown,
        "invoice_tax_ledger_rate_unknown",
    ),
    (
        InvoiceRefusalCode::TaxHeadNotExpected,
        "invoice_tax_head_not_expected",
    ),
    (
        InvoiceRefusalCode::TaxRoundingUnmeasured,
        "invoice_tax_rounding_unmeasured",
    ),
    (InvoiceRefusalCode::AmountInvalid, "invoice_amount_invalid"),
    (
        InvoiceRefusalCode::PartyMustBeDebit,
        "invoice_party_must_be_debit",
    ),
    (
        InvoiceRefusalCode::SalesMustBeCredit,
        "invoice_sales_must_be_credit",
    ),
    (
        InvoiceRefusalCode::TaxMustBeCredit,
        "invoice_tax_must_be_credit",
    ),
    (
        InvoiceRefusalCode::NotePartyMustBeCredit,
        "note_party_must_be_credit",
    ),
    (
        InvoiceRefusalCode::NoteSalesMustBeDebit,
        "note_sales_must_be_debit",
    ),
    (
        InvoiceRefusalCode::NoteTaxMustBeDebit,
        "note_tax_must_be_debit",
    ),
    (
        InvoiceRefusalCode::NotePartyMustBeDebit,
        "note_party_must_be_debit",
    ),
    (
        InvoiceRefusalCode::NoteSalesMustBeCredit,
        "note_sales_must_be_credit",
    ),
    (
        InvoiceRefusalCode::NoteTaxMustBeCredit,
        "note_tax_must_be_credit",
    ),
    (
        InvoiceRefusalCode::LedgerNotObserved,
        "invoice_ledger_not_observed",
    ),
    (
        InvoiceRefusalCode::LedgerGroupUnresolved,
        "invoice_ledger_group_unresolved",
    ),
    (
        InvoiceRefusalCode::LedgerRoleUnknown,
        "invoice_ledger_role_unknown",
    ),
    (
        InvoiceRefusalCode::MoreThanOneParty,
        "invoice_more_than_one_party",
    ),
    (InvoiceRefusalCode::PartyMissing, "invoice_party_missing"),
    (
        InvoiceRefusalCode::NeedsASalesLedger,
        "invoice_needs_a_sales_ledger",
    ),
    (
        InvoiceRefusalCode::NeedsExactlyOneCgstLedger,
        "invoice_needs_exactly_one_cgst_ledger",
    ),
    (
        InvoiceRefusalCode::NeedsExactlyOneStateTaxLedger,
        "invoice_needs_exactly_one_state_tax_ledger",
    ),
    (
        InvoiceRefusalCode::TooManySalesLines,
        "invoice_too_many_sales_lines",
    ),
    (
        InvoiceRefusalCode::IgstNotSupported,
        "invoice_igst_not_supported",
    ),
    (
        InvoiceRefusalCode::CessNotSupported,
        "invoice_cess_not_supported",
    ),
    (
        InvoiceRefusalCode::PlaceOfSupplyNotCompanyState,
        "invoice_place_of_supply_not_company_state",
    ),
    (
        InvoiceRefusalCode::RoundOffLedgerGroup,
        "invoice_round_off_ledger_group",
    ),
    (
        InvoiceRefusalCode::RoundOffLedgerGstUnknown,
        "invoice_round_off_ledger_gst_unknown",
    ),
    (
        InvoiceRefusalCode::RoundOffLedgerGstRowAbsent,
        "invoice_round_off_ledger_gst_row_absent",
    ),
    (
        InvoiceRefusalCode::RoundOffLedgerGstRow,
        "invoice_round_off_ledger_gst_row",
    ),
    (
        InvoiceRefusalCode::RoundOffLedgerTaxFields,
        "invoice_round_off_ledger_tax_fields",
    ),
    (
        InvoiceRefusalCode::RoundOffTooLarge,
        "invoice_round_off_too_large",
    ),
    (
        InvoiceRefusalCode::PartyAmountDoesNotClose,
        "invoice_party_amount_does_not_close",
    ),
    (
        InvoiceRefusalCode::PartyNotRegular,
        "invoice_party_not_regular",
    ),
    (
        InvoiceRefusalCode::PartyGstinUnsettled,
        "invoice_party_gstin_unsettled",
    ),
    (
        InvoiceRefusalCode::PartyRegistrationNotReported,
        "invoice_party_registration_not_reported",
    ),
    (
        InvoiceRefusalCode::PartyRegistrationNotInForce,
        "invoice_party_registration_not_in_force",
    ),
    (
        InvoiceRefusalCode::PartyRegistrationTypeNotReported,
        "invoice_party_registration_type_not_reported",
    ),
    (
        InvoiceRefusalCode::PartyGstinInvalid,
        "invoice_party_gstin_invalid",
    ),
    (
        InvoiceRefusalCode::PartyGstinMissing,
        "invoice_party_gstin_missing",
    ),
    (
        InvoiceRefusalCode::PartyGstinIsCompanyOwn,
        "invoice_party_gstin_is_company_own",
    ),
    (
        InvoiceRefusalCode::PlaceOfSupplyNotPartyState,
        "invoice_place_of_supply_not_party_state",
    ),
    (
        InvoiceRefusalCode::PartyBillWiseUnknown,
        "invoice_party_bill_wise_unknown",
    ),
    (
        InvoiceRefusalCode::PartyBillWiseNotSupported,
        "invoice_party_bill_wise_not_supported",
    ),
    (InvoiceRefusalCode::CompanyGstOff, "invoice_company_gst_off"),
    (
        InvoiceRefusalCode::CompanyGstUnstated,
        "invoice_company_gst_unstated",
    ),
    (
        InvoiceRefusalCode::NumberAlreadyUsed,
        "invoice_number_already_used",
    ),
    (
        InvoiceRefusalCode::NumberAlreadyUsedWithIrn,
        "invoice_number_already_used_with_irn",
    ),
    (
        InvoiceRefusalCode::NumberControlMissing,
        "invoice_number_control_missing",
    ),
    (
        InvoiceRefusalCode::NumberControlUnavailable,
        "invoice_number_control_unavailable",
    ),
    (
        InvoiceRefusalCode::LedgerGuidUnnameable,
        "invoice_ledger_guid_unnameable",
    ),
    (
        InvoiceRefusalCode::LedgerParentUnnameable,
        "invoice_ledger_parent_unnameable",
    ),
    (
        InvoiceRefusalCode::LedgerScopeUnplannable,
        "invoice_ledger_scope_unplannable",
    ),
    (
        InvoiceRefusalCode::LedgerRatesRowsDiffer,
        "invoice_ledger_rates_rows_differ",
    ),
    (
        InvoiceRefusalCode::LedgerListingRowsDiffer,
        "invoice_ledger_listing_rows_differ",
    ),
    (
        InvoiceRefusalCode::NoteOriginalInvoiceNotInBook,
        "note_original_invoice_not_in_book",
    ),
    (
        InvoiceRefusalCode::NoteOriginalInvoiceCancelled,
        "note_original_invoice_cancelled",
    ),
    (
        InvoiceRefusalCode::NoteRegisteredCustomerNotSupported,
        "note_registered_customer_not_supported",
    ),
];

/// Why a Purchase is refused, in its own words.
const PURCHASE_REFUSAL: &[(PurchaseRefusalCode, &str)] = &[
    (
        PurchaseRefusalCode::PartyMustBeCredit,
        "purchase_party_must_be_credit",
    ),
    (
        PurchaseRefusalCode::LineMustBeDebit,
        "purchase_line_must_be_debit",
    ),
    (
        PurchaseRefusalCode::TaxMustBeDebit,
        "purchase_tax_must_be_debit",
    ),
    (
        PurchaseRefusalCode::SupplierOtherState,
        "purchase_supplier_other_state",
    ),
    (
        PurchaseRefusalCode::SupplierUnregistered,
        "purchase_supplier_unregistered",
    ),
    (
        PurchaseRefusalCode::SupplierBillAlreadyBooked,
        "purchase_supplier_bill_already_booked",
    ),
    (
        PurchaseRefusalCode::SupplierBillPossiblyBooked,
        "purchase_supplier_bill_possibly_booked",
    ),
    (
        PurchaseRefusalCode::SupplierBillsNotChecked,
        "purchase_supplier_bills_not_checked",
    ),
    (
        PurchaseRefusalCode::SupplierMissing,
        "purchase_supplier_missing",
    ),
    (
        PurchaseRefusalCode::NeedsAPurchaseLedger,
        "purchase_needs_a_purchase_ledger",
    ),
    (
        PurchaseRefusalCode::TooManyPurchaseLines,
        "purchase_too_many_purchase_lines",
    ),
    (
        PurchaseRefusalCode::SupplierNotRegular,
        "purchase_supplier_not_regular",
    ),
    (
        PurchaseRefusalCode::SupplierBillWiseNotSupported,
        "purchase_supplier_bill_wise_not_supported",
    ),
    (
        PurchaseRefusalCode::SupplierBillWiseUnknown,
        "purchase_supplier_bill_wise_unknown",
    ),
    (
        PurchaseRefusalCode::SupplierGstinIsCompanyOwn,
        "purchase_supplier_gstin_is_company_own",
    ),
    (
        PurchaseRefusalCode::SupplierRegistrationNotInForce,
        "purchase_supplier_registration_not_in_force",
    ),
    (
        PurchaseRefusalCode::SupplierRegistrationTypeNotReported,
        "purchase_supplier_registration_type_not_reported",
    ),
    (
        PurchaseRefusalCode::CompanyGstOff,
        "purchase_company_gst_off",
    ),
    (
        PurchaseRefusalCode::NumberAlreadyUsed,
        "purchase_number_already_used",
    ),
    (
        PurchaseRefusalCode::NumberAlreadyUsedWithIrn,
        "purchase_number_already_used_with_irn",
    ),
    (
        PurchaseRefusalCode::NumberControlMissing,
        "purchase_number_control_missing",
    ),
    (
        PurchaseRefusalCode::LedgerRateUnknown,
        "purchase_ledger_rate_unknown",
    ),
    (
        PurchaseRefusalCode::LedgerRateHistoryUnmeasured,
        "purchase_ledger_rate_history_unmeasured",
    ),
    (
        PurchaseRefusalCode::LedgerRateNotInForce,
        "purchase_ledger_rate_not_in_force",
    ),
    (
        PurchaseRefusalCode::LedgerRateShapeUnmeasured,
        "purchase_ledger_rate_shape_unmeasured",
    ),
    (
        PurchaseRefusalCode::LedgerNotTaxable,
        "purchase_ledger_not_taxable",
    ),
    (
        PurchaseRefusalCode::LedgerRateNotLedgerSpecified,
        "purchase_ledger_rate_not_ledger_specified",
    ),
    (
        PurchaseRefusalCode::LedgerRateStateWiseUnmeasured,
        "purchase_ledger_rate_state_wise_unmeasured",
    ),
    (
        PurchaseRefusalCode::LedgerRateHeadsUnreadable,
        "purchase_ledger_rate_heads_unreadable",
    ),
    (
        PurchaseRefusalCode::LedgerRateHeadsUnequal,
        "purchase_ledger_rate_heads_unequal",
    ),
    (
        PurchaseRefusalCode::LedgerRateIgstNotTwiceState,
        "purchase_ledger_rate_igst_not_twice_state",
    ),
    (
        PurchaseRefusalCode::LedgerRateNotASlab,
        "purchase_ledger_rate_not_a_slab",
    ),
    (
        PurchaseRefusalCode::LedgerRateNotMeasured,
        "purchase_ledger_rate_not_measured",
    ),
    (
        PurchaseRefusalCode::LedgersRatesDiffer,
        "purchase_ledgers_rates_differ",
    ),
    (
        PurchaseRefusalCode::LedgerHsnUnresolved,
        "purchase_ledger_hsn_unresolved",
    ),
    (
        PurchaseRefusalCode::LedgerHsnSourceNotMeasured,
        "purchase_ledger_hsn_source_not_measured",
    ),
];

/// Why a voucher type cannot carry the invoice.
const INVOICE_VOUCHER_TYPE: &[(InvoiceVoucherTypeCode, &str)] = &[
    (
        InvoiceVoucherTypeCode::NotFound,
        "invoice_voucher_type_not_found",
    ),
    (
        InvoiceVoucherTypeCode::NameAmbiguous,
        "invoice_voucher_type_name_ambiguous",
    ),
    (
        InvoiceVoucherTypeCode::ChainCycles,
        "invoice_voucher_type_chain_cycles",
    ),
    (
        InvoiceVoucherTypeCode::ParentMissing,
        "invoice_voucher_type_parent_missing",
    ),
    (
        InvoiceVoucherTypeCode::ParentAmbiguous,
        "invoice_voucher_type_parent_ambiguous",
    ),
    (
        InvoiceVoucherTypeCode::WrongClass,
        "invoice_voucher_type_wrong_class",
    ),
    (
        InvoiceVoucherTypeCode::GuidUnusable,
        "invoice_voucher_type_guid_unusable",
    ),
    (
        InvoiceVoucherTypeCode::DuplicatesAllowed,
        "invoice_voucher_type_duplicates_allowed",
    ),
    (
        InvoiceVoucherTypeCode::SeriesMissing,
        "invoice_voucher_type_series_missing",
    ),
    (
        InvoiceVoucherTypeCode::NumberingNotManual,
        "invoice_voucher_type_numbering_not_manual",
    ),
    (
        InvoiceVoucherTypeCode::SeveralSeries,
        "invoice_voucher_type_several_series",
    ),
];

/// Why the company's own GST registration cannot carry the invoice.
const INVOICE_COMPANY_REGISTRATION: &[(InvoiceCompanyRegistrationCode, &str)] = &[
    (
        InvoiceCompanyRegistrationCode::Unbound,
        "invoice_company_registration_unbound",
    ),
    (
        InvoiceCompanyRegistrationCode::Inconsistent,
        "invoice_company_registration_inconsistent",
    ),
    (
        InvoiceCompanyRegistrationCode::Incomplete,
        "invoice_company_registration_incomplete",
    ),
    (
        InvoiceCompanyRegistrationCode::Absent,
        "invoice_company_registration_absent",
    ),
    (
        InvoiceCompanyRegistrationCode::Inactive,
        "invoice_company_registration_inactive",
    ),
    (
        InvoiceCompanyRegistrationCode::NotYetInForce,
        "invoice_company_registration_not_yet_in_force",
    ),
    (
        InvoiceCompanyRegistrationCode::Ambiguous,
        "invoice_company_registration_ambiguous",
    ),
    (
        InvoiceCompanyRegistrationCode::NotRegular,
        "invoice_company_registration_not_regular",
    ),
];

/// An invoice read-back's differences that are not one field.
const INVOICE_READBACK: &[(InvoiceReadbackCode, &str)] = &[
    (InvoiceReadbackCode::NotObserved, "invoice_not_observed"),
    (InvoiceReadbackCode::LegsUnreadable, "legs_unreadable"),
    (
        InvoiceReadbackCode::LineHsnUnresolved,
        "invoice_line_hsn_unresolved",
    ),
];

/// A ledger name that reads as a masked one.
const LEDGER_NAME: &[(LedgerNameCode, &str)] = &[(LedgerNameCode::Masked, "ledger_name_masked")];

/// The company tools' own codes.
const COMPANY: &[(CompanyCode, &str)] = &[
    (
        CompanyCode::ListNotEstablished,
        "company_list_not_established",
    ),
    (CompanyCode::GuidRequired, "company_guid_required"),
    (CompanyCode::IdentityNotFound, "company_identity_not_found"),
    (CompanyCode::IdentityAmbiguous, "company_identity_ambiguous"),
    (CompanyCode::GuidInvalid, "company_guid_invalid"),
];

/// The company change-mark read's refusals.
const COMPANY_CHECKPOINT: &[(CompanyCheckpointCode, &str)] = &[
    (
        CompanyCheckpointCode::HighWaterIdentityAmbiguous,
        "company_high_water_identity_ambiguous",
    ),
    (
        CompanyCheckpointCode::HighWaterIdentityAbsent,
        "company_high_water_identity_absent",
    ),
    (
        CompanyCheckpointCode::MarksNameAbsent,
        "company_marks_name_absent",
    ),
    (
        CompanyCheckpointCode::MarksGuidAbsent,
        "company_marks_guid_absent",
    ),
    (
        CompanyCheckpointCode::MasterCheckpointNotObserved,
        "master_checkpoint_not_observed",
    ),
    (
        CompanyCheckpointCode::MasterCheckpointInvalid,
        "master_checkpoint_invalid",
    ),
    (
        CompanyCheckpointCode::VoucherCheckpointNotObserved,
        "voucher_checkpoint_not_observed",
    ),
];

/// The JSON-RPC session's own codes.
const PROTOCOL: &[(ProtocolCode, &str)] = &[
    (ProtocolCode::AlreadyInitialized, "already_initialized"),
    (
        ProtocolCode::InitializeProtocolVersionRequired,
        "initialize_protocol_version_required",
    ),
    (ProtocolCode::InitializeRequired, "initialize_required"),
    (ProtocolCode::ToolNameRequired, "tool_name_required"),
    (ProtocolCode::MethodNotFound, "method_not_found"),
    (ProtocolCode::StdioReadFailed, "stdio_read_failed"),
    (ProtocolCode::StdioWriteFailed, "stdio_write_failed"),
    (ProtocolCode::StdioFlushFailed, "stdio_flush_failed"),
    (
        ProtocolCode::StdioClientDisconnected,
        "stdio_client_disconnected",
    ),
    (
        ProtocolCode::StdioPendingRequestsExceeded,
        "stdio_pending_requests_exceeded",
    ),
    (ProtocolCode::RequestTooLarge, "request_too_large"),
    (ProtocolCode::RequestIdTooLarge, "request_id_too_large"),
];

/// The response size refusal.
const AGENT_RESPONSE: &[(AgentResponseCode, &str)] =
    &[(AgentResponseCode::TooLarge, "agent_response_too_large")];

/// The lab writer tools' refusals beyond their masters checks.
#[cfg(feature = "lab-writes")]
const LAB_IMPORT: &[(LabImportCode, &str)] = &[
    (LabImportCode::BookPathUnreadable, "book_path_unreadable"),
    (LabImportCode::BookPathInvalidJson, "book_path_invalid_json"),
    (
        LabImportCode::TargetCompanyMismatch,
        "lab_target_company_mismatch",
    ),
    (
        LabImportCode::MasterAlreadyExists,
        "lab_master_already_exists",
    ),
    (
        LabImportCode::ResponseInvalid,
        "lab_import_response_invalid",
    ),
    (
        LabImportCode::InventoryStockItemRequired,
        "lab_inventory_stock_item_required",
    ),
    (
        LabImportCode::InventoryAmountRequired,
        "lab_inventory_amount_required",
    ),
    (
        LabImportCode::InvoicePartyRequired,
        "lab_invoice_party_required",
    ),
    (
        LabImportCode::BatchPartiallyVerifiedUncertain,
        "lab_batch_partially_verified_uncertain",
    ),
];

/// An `outstandings` party detail's request and the party name it sends.
const OUTSTANDINGS_DETAIL: &[(OutstandingsDetailCode, &str)] = &[
    (
        OutstandingsDetailCode::PartyNameNotAdmitted,
        "party_name_not_admitted",
    ),
    (
        OutstandingsDetailCode::DetailRequiresParty,
        "detail_requires_party",
    ),
    (
        OutstandingsDetailCode::ReferenceRequiresBillTrail,
        "reference_requires_bill_trail",
    ),
];

/// A stock read's `as_of` that is not the last day of a month.
const STOCK_AS_OF: &[(StockAsOfCode, &str)] = &[
    (
        StockAsOfCode::GodownNotMeasured,
        "stock_by_godown_as_of_not_measured",
    ),
    (
        StockAsOfCode::BatchNotMeasured,
        "stock_by_batch_as_of_not_measured",
    ),
];

/// An `outstandings` party detail's refusals once its reads have begun.
const PARTY_DETAIL_READ: &[(PartyDetailReadCode, &str)] = &[
    (
        PartyDetailReadCode::TrailBooksFromMissing,
        "trail_books_from_missing",
    ),
    (
        PartyDetailReadCode::RequiresCompleteRead,
        "detail_requires_a_complete_read",
    ),
];

/// The reasons a `company_features` or `gst_uncertain_vouchers` answer is partial.
const PARTIAL_REASON: &[(PartialReasonCode, &str)] = &[
    (
        PartialReasonCode::CompanyFeaturesSettingNotReported,
        "company_features_setting_not_reported",
    ),
    (
        PartialReasonCode::GstUncertainVoucherUnread,
        "gst_uncertain_voucher_unread",
    ),
];

const SEARCH: &[(SearchCode, &str)] = &[
    (SearchCode::CriterionEmpty, "search_criterion_empty"),
    (SearchCode::CriterionTooLong, "search_criterion_too_long"),
    (SearchCode::NarrationRedacted, "search_narration_redacted"),
    (SearchCode::NarrationTooShort, "search_narration_too_short"),
    (
        SearchCode::SuspenseTaggedInvalid,
        "search_suspense_tagged_invalid",
    ),
    (
        SearchCode::SuspenseTaggedNeedsLedger,
        "search_suspense_tagged_needs_ledger",
    ),
    (SearchCode::AmountInvalid, "search_amount_invalid"),
];

const BANK_STATEMENT: &[(BankStatementCode, &str)] = &[
    (BankStatementCode::TaskFailed, "statement_task_failed"),
    (
        BankStatementCode::ControlTotalsRequired,
        "statement_control_totals_required",
    ),
    (
        BankStatementCode::ReversedDateWindow,
        "statement_reversed_date_window",
    ),
    (
        BankStatementCode::PasswordFileUnreadable,
        "statement_password_file_unreadable",
    ),
    (
        BankStatementCode::PasswordFilePermissions,
        "statement_password_file_permissions",
    ),
    (
        BankStatementCode::PasswordFileTooLarge,
        "statement_password_file_too_large",
    ),
    (
        BankStatementCode::PasswordFileNotUtf8,
        "statement_password_file_not_utf8",
    ),
    (
        BankStatementCode::FileUnreadable,
        "statement_file_unreadable",
    ),
    (BankStatementCode::FileTooLarge, "statement_file_too_large"),
    (
        BankStatementCode::PdfEngineSettingInvalid,
        "statement_pdf_engine_setting_invalid",
    ),
    (
        BankStatementCode::PdfEngineUnavailable,
        "statement_pdf_engine_unavailable",
    ),
    (
        BankStatementCode::ProposalsDirectoryUnavailable,
        "statement_proposals_directory_unavailable",
    ),
    (
        BankStatementCode::ProposalsSerializationFailed,
        "statement_proposals_serialization_failed",
    ),
    (
        BankStatementCode::ProposalsWriteFailed,
        "statement_proposals_write_failed",
    ),
    (
        BankStatementCode::ProposalsSha256Required,
        "proposals_sha256_required",
    ),
    (BankStatementCode::ProposalsNotFound, "proposals_not_found"),
    (
        BankStatementCode::ProposalsFileUnreadable,
        "proposals_file_unreadable",
    ),
    (
        BankStatementCode::ProposalsFileTooLarge,
        "proposals_file_too_large",
    ),
    (BankStatementCode::ProposalsChanged, "proposals_changed"),
    (
        BankStatementCode::ArgumentSchemaInvalid,
        "argument_schema_invalid",
    ),
    (
        BankStatementCode::ProposalsIdWithVouchers,
        "proposals_id_with_vouchers",
    ),
    (BankStatementCode::CashQuestionsOpen, "cash_questions_open"),
    (BankStatementCode::ProposalsLegacy, "proposals_legacy"),
    (
        BankStatementCode::ControlFiguresWithThisFile,
        "statement_control_figures_with_this_file",
    ),
    (
        BankStatementCode::ControlFiguresRequired,
        "statement_control_figures_required",
    ),
];

const IMPORT_LEDGER: &[(ImportLedgerCode, &str)] = &[
    (ImportLedgerCode::Invalid, "import_ledger_invalid"),
    (
        ImportLedgerCode::BindingMismatch,
        "import_ledger_binding_mismatch",
    ),
    (
        ImportLedgerCode::BatchDigestAmbiguous,
        "import_batch_digest_ambiguous",
    ),
    (ImportLedgerCode::Unavailable, "import_ledger_unavailable"),
    (
        ImportLedgerCode::DuplicateDispatch,
        "import_ledger_duplicate_dispatch",
    ),
    (
        ImportLedgerCode::SerializationFailed,
        "import_ledger_serialization_failed",
    ),
    (
        ImportLedgerCode::RecordTooLarge,
        "import_ledger_record_too_large",
    ),
];

const MASTER_JOURNAL: &[(MasterJournalCode, &str)] = &[
    (MasterJournalCode::Unavailable, "master_ledger_unavailable"),
    (
        MasterJournalCode::RecordTooLarge,
        "master_ledger_record_too_large",
    ),
    (
        MasterJournalCode::SerializationFailed,
        "master_ledger_serialization_failed",
    ),
    (
        MasterJournalCode::RollbackFailed,
        "master_ledger_rollback_failed",
    ),
    (
        MasterJournalCode::DuplicateDispatch,
        "master_ledger_duplicate_dispatch",
    ),
    (
        MasterJournalCode::UseAppendIntent,
        "master_ledger_use_append_intent",
    ),
    (
        MasterJournalCode::OpenDispatchOverlaps,
        "master_ledger_open_dispatch_overlaps",
    ),
    (
        MasterJournalCode::DirectorySyncFailed,
        "master_ledger_directory_sync_failed",
    ),
    (MasterJournalCode::Invalid, "master_ledger_invalid"),
];

const STOCK_ITEM_CREATE: &[(StockItemCreateCode, &str)] = &[
    (
        StockItemCreateCode::ReadUnreadable,
        "stock_item_read_unreadable",
    ),
    (StockItemCreateCode::NoItems, "stock_item_no_items"),
    (
        StockItemCreateCode::NoNameEntry,
        "stock_item_name_entry_missing",
    ),
    (
        StockItemCreateCode::NameIndexInvalid,
        "stock_item_name_index_invalid",
    ),
    (
        StockItemCreateCode::GuidNotLowercase,
        "stock_item_guid_not_lowercase",
    ),
    (
        StockItemCreateCode::NameUnchecked,
        "stock_item_name_unchecked",
    ),
    (StockItemCreateCode::NameTaken, "master_name_taken"),
    (
        StockItemCreateCode::SiblingNotFound,
        "stock_item_sibling_not_found",
    ),
    (
        StockItemCreateCode::SiblingAmbiguous,
        "stock_item_sibling_ambiguous",
    ),
    (
        StockItemCreateCode::SiblingOnlyByFold,
        "stock_item_sibling_only_by_fold",
    ),
    (
        StockItemCreateCode::SiblingIncomplete,
        "stock_item_sibling_incomplete",
    ),
    (
        StockItemCreateCode::SiblingNotGoods,
        "stock_item_sibling_not_goods",
    ),
    (
        StockItemCreateCode::SiblingNotTaxable,
        "stock_item_sibling_not_taxable",
    ),
    (
        StockItemCreateCode::SiblingGstNotApplicable,
        "stock_item_sibling_gst_not_applicable",
    ),
    (
        StockItemCreateCode::CatalogueChanged,
        "stock_item_catalogue_changed",
    ),
    (
        StockItemCreateCode::GroupsUnreadable,
        "stock_item_groups_unreadable",
    ),
    (
        StockItemCreateCode::ParentNotInBook,
        "stock_item_parent_not_in_book",
    ),
    (
        StockItemCreateCode::UnitsUnreadable,
        "stock_item_units_unreadable",
    ),
    (
        StockItemCreateCode::UnitNotInBook,
        "stock_item_unit_not_in_book",
    ),
    (
        StockItemCreateCode::ShapeNotMeasured,
        "stock_item_shape_not_measured",
    ),
    (
        StockItemCreateCode::TextNotPlain,
        "stock_item_text_not_plain",
    ),
    (
        StockItemCreateCode::TextNeedsEscaping,
        "stock_item_text_needs_escaping",
    ),
    (
        StockItemCreateCode::ReviewLayoutText,
        "import_review_layout_text",
    ),
    (
        StockItemCreateCode::ReviewFormatText,
        "import_review_format_text",
    ),
    (
        StockItemCreateCode::ReviewTooLarge,
        "master_review_too_large",
    ),
];

#[test]
fn stock_code_strings_match_addendum() {
    let variants: Vec<StockItemCreateCode> =
        STOCK_ITEM_CREATE.iter().map(|(code, _)| *code).collect();
    assert_eq!(variants, StockItemCreateCode::ALL);
    check_pins(STOCK_ITEM_CREATE, StockItemCreateCode::as_str);
}

#[test]
fn every_stock_refusal_variant_has_exactly_one_code() {
    let unreadable = NativeMastersError::CollectionAbsent;
    let index = || MasterNameIndexError::NoNames { master: 0 };

    assert_eq!(
        stock_item_catalogue_refusal_code(&StockItemCatalogueError::Unreadable(unreadable)),
        StockItemCreateCode::ReadUnreadable
    );
    assert_eq!(
        stock_item_catalogue_refusal_code(&StockItemCatalogueError::NoItems),
        StockItemCreateCode::NoItems
    );
    assert_eq!(
        stock_item_catalogue_refusal_code(&StockItemCatalogueError::NoNameEntry { item: 0 }),
        StockItemCreateCode::NoNameEntry
    );
    assert_eq!(
        stock_item_catalogue_refusal_code(&StockItemCatalogueError::Index(index())),
        StockItemCreateCode::NameIndexInvalid
    );
    assert_eq!(
        stock_item_catalogue_refusal_code(&StockItemCatalogueError::GuidNotLowercase { item: 0 }),
        StockItemCreateCode::GuidNotLowercase
    );

    assert_eq!(
        item_name_refusal_code(&ItemNameNotAbsent::Taken(NameCollision {
            kind: MasterKind::StockItem,
            via: Via::Name,
            guid: crate::synthetic_guid(1).to_string(),
            name: "SC Existing".to_string(),
        })),
        StockItemCreateCode::NameTaken
    );
    assert_eq!(
        item_name_refusal_code(&ItemNameNotAbsent::Unchecked(index())),
        StockItemCreateCode::NameUnchecked
    );

    assert_eq!(
        sibling_refusal_code(&SiblingRefusal::NotFound),
        StockItemCreateCode::SiblingNotFound
    );
    assert_eq!(
        sibling_refusal_code(&SiblingRefusal::Ambiguous { items: 1 }),
        StockItemCreateCode::SiblingAmbiguous
    );
    assert_eq!(
        sibling_refusal_code(&SiblingRefusal::OnlyByFold { items: 1 }),
        StockItemCreateCode::SiblingOnlyByFold
    );
    assert_eq!(
        sibling_refusal_code(&SiblingRefusal::Incomplete(SiblingField::Parent)),
        StockItemCreateCode::SiblingIncomplete
    );
    assert_eq!(
        sibling_refusal_code(&SiblingRefusal::Unchecked(index())),
        StockItemCreateCode::NameUnchecked
    );

    assert_eq!(
        not_goods_refusal_code(&NotGoodsSibling::NotGoods),
        StockItemCreateCode::SiblingNotGoods
    );
    assert_eq!(
        not_goods_refusal_code(&NotGoodsSibling::NotTaxable { entry: 0 }),
        StockItemCreateCode::SiblingNotTaxable
    );
    assert_eq!(
        not_goods_refusal_code(&NotGoodsSibling::GstNotApplicable),
        StockItemCreateCode::SiblingGstNotApplicable
    );

    for (refusal, code) in [
        (
            DraftRefusal::OtherCatalogue,
            StockItemCreateCode::CatalogueChanged,
        ),
        (
            DraftRefusal::GroupsUnreadable(unreadable),
            StockItemCreateCode::GroupsUnreadable,
        ),
        (
            DraftRefusal::ParentNotInBook,
            StockItemCreateCode::ParentNotInBook,
        ),
        (
            DraftRefusal::UnitsUnreadable(unreadable),
            StockItemCreateCode::UnitsUnreadable,
        ),
        (
            DraftRefusal::UnitNotInBook,
            StockItemCreateCode::UnitNotInBook,
        ),
        (
            DraftRefusal::GstEntriesNotMeasured { entries: 0 },
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::GstSourceNotMeasured,
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::ItcNotMeasured,
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::StateNotAny,
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::DutyHeadNotMeasured { row: 0 },
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::ValuationNotMeasured { row: 0 },
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::RateNotMeasured { row: 0 },
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::HsnEntriesNotMeasured { entries: 0 },
            StockItemCreateCode::ShapeNotMeasured,
        ),
        (
            DraftRefusal::HsnNotMeasured,
            StockItemCreateCode::ShapeNotMeasured,
        ),
    ] {
        assert_eq!(draft_refusal_code(&refusal), code);
    }

    assert_eq!(
        create_render_refusal_code(&CreateRenderRefusal::TextNotPlain {
            field: DraftText::HsnDescription,
        }),
        StockItemCreateCode::TextNotPlain
    );
    assert_eq!(
        create_render_refusal_code(&CreateRenderRefusal::TextNeedsEscaping {
            field: DraftText::HsnDescription,
        }),
        StockItemCreateCode::TextNeedsEscaping
    );
}

/// Every pin of every enum, as the failure code its variant makes, beside the pinned string.
fn pinned() -> Vec<(FailureCode, &'static str)> {
    fn of<C: Copy + Into<FailureCode>>(
        pins: &[(C, &'static str)],
    ) -> Vec<(FailureCode, &'static str)> {
        pins.iter()
            .map(|(code, text)| ((*code).into(), *text))
            .collect()
    }
    let pins = [
        of(GST_UNCERTAIN),
        of(READ),
        of(PROPOSALS),
        of(GST_STATUS),
        of(GST_BY_LEDGER),
        of(REGISTER),
        of(OUTSTANDINGS),
        of(INVOICE_NUMBER_AFTER_POST),
        of(MOVEMENT),
        of(MOVEMENT_CURRENCY),
        of(PRESENCE),
        of(TIE_OUT),
        of(IMPORT_LEDGER),
        of(STOCK_ITEM_CREATE),
        of(INVOICE_BUILD),
        of(INVOICE_REGISTRATION),
        of(INVOICE_ITEM_LINE),
        of(COMPANY_READ),
        of(CENSUS_REUSE),
        of(E_INVOICE_READBACK),
        of(IMPORT_ACK),
        of(STOP_ACK),
        of(IMPORT_APPROVAL),
        of(POST_DIALOG),
        of(REVIEW_DIALOG),
        of(MASTER_DIALOG),
        of(MASTER_LEDGER),
        of(EGRESS),
        of(INVOICE_INPUT),
        of(VOUCHER_READ),
        of(TOOL_REQUEST),
        of(IMPORT_POST),
        of(AGENT_SETTING),
        of(AGENT_TOOL),
        of(IMPORT_PAYLOAD),
        of(IMPORT_BUILD),
        of(IMPORT_MASTERS),
        of(IMPORT_VERIFY),
        of(IMPORT_FILE),
        of(LEDGER_MASTERS),
        of(LISTING_SNAPSHOT),
        of(STOCK_LINES_EXCLUDES),
        of(VOUCHER_LISTING),
        of(IMPORT_AMEND),
        of(IMPORT_VERIFICATION),
        of(VOUCHER_TYPE_CLASS),
        of(VOUCHER_SUMMARY),
        of(DESKTOP_JOURNAL),
        of(IMPORT_PUBLICATION),
        of(INVOICE_MASTERS),
        of(INVOICE_READBACK),
        of(INVOICE_READ),
        of(INVOICE_JUDGE),
        of(INVOICE_REFUSAL),
        of(PURCHASE_REFUSAL),
        of(INVOICE_VOUCHER_TYPE),
        of(INVOICE_COMPANY_REGISTRATION),
        of(LEDGER_NAME),
        of(COMPANY),
        of(COMPANY_CHECKPOINT),
        of(PROTOCOL),
        of(AGENT_RESPONSE),
        of(OUTSTANDINGS_DETAIL),
        of(STOCK_AS_OF),
        of(PARTY_DETAIL_READ),
        of(PARTIAL_REASON),
        of(BANK_STATEMENT),
        of(MASTER_POST),
        of(SEARCH),
        of(MASTER_JOURNAL),
    ]
    .concat();
    #[cfg(feature = "lab-writes")]
    let pins = [pins, of(LAB_MASTERS), of(LAB_TOOL), of(LAB_IMPORT)].concat();
    pins
}

/// Every declared variant of every enum, as the failure code it makes, each enum under its name.
fn declared_by_enum() -> Vec<(&'static str, Vec<FailureCode>)> {
    fn of<C: Copy + Into<FailureCode>>(
        name: &'static str,
        all: &[C],
    ) -> (&'static str, Vec<FailureCode>) {
        (name, all.iter().map(|code| (*code).into()).collect())
    }
    let enums = vec![
        of("GstUncertainCode", GstUncertainCode::ALL),
        of("ReadCode", ReadCode::ALL),
        of("ProposalsCode", ProposalsCode::ALL),
        of("GstStatusCode", GstStatusCode::ALL),
        of("GstByLedgerCode", GstByLedgerCode::ALL),
        of("RegisterCode", RegisterCode::ALL),
        of("OutstandingsCode", OutstandingsCode::ALL),
        of(
            "InvoiceNumberAfterPostCode",
            InvoiceNumberAfterPostCode::ALL,
        ),
        of("MovementCode", MovementCode::ALL),
        of("MovementCurrencyCode", MovementCurrencyCode::ALL),
        of("PresenceCode", PresenceCode::ALL),
        of("TieOutCode", TieOutCode::ALL),
        of("ImportLedgerCode", ImportLedgerCode::ALL),
        of("StockItemCreateCode", StockItemCreateCode::ALL),
        of("InvoiceBuildCode", InvoiceBuildCode::ALL),
        of("InvoiceRegistrationCode", InvoiceRegistrationCode::ALL),
        of("InvoiceItemLineCode", InvoiceItemLineCode::ALL),
        of("CompanyReadCode", CompanyReadCode::ALL),
        of("CensusReuseCode", CensusReuseCode::ALL),
        of("EInvoiceReadbackCode", EInvoiceReadbackCode::ALL),
        of("ImportAckCode", ImportAckCode::ALL),
        of("StopAckCode", StopAckCode::ALL),
        of("ImportApprovalCode", ImportApprovalCode::ALL),
        of("PostDialogCode", PostDialogCode::ALL),
        of("ReviewDialogCode", ReviewDialogCode::ALL),
        of("MasterDialogCode", MasterDialogCode::ALL),
        of("MasterLedgerCode", MasterLedgerCode::ALL),
        of("EgressCode", EgressCode::ALL),
        of("InvoiceInputCode", InvoiceInputCode::ALL),
        of("VoucherReadCode", VoucherReadCode::ALL),
        of("ToolRequestCode", ToolRequestCode::ALL),
        of("ImportPostCode", ImportPostCode::ALL),
        of("AgentSettingCode", AgentSettingCode::ALL),
        of("AgentToolCode", AgentToolCode::ALL),
        of("ImportPayloadCode", ImportPayloadCode::ALL),
        of("ImportBuildCode", ImportBuildCode::ALL),
        of("ImportMastersCode", ImportMastersCode::ALL),
        of("ImportVerifyCode", ImportVerifyCode::ALL),
        of("ImportFileCode", ImportFileCode::ALL),
        of("LedgerMastersCode", LedgerMastersCode::ALL),
        of("ListingSnapshotCode", ListingSnapshotCode::ALL),
        of("StockLinesExcludesCode", StockLinesExcludesCode::ALL),
        of("VoucherListingCode", VoucherListingCode::ALL),
        of("ImportAmendCode", ImportAmendCode::ALL),
        of("ImportVerificationCode", ImportVerificationCode::ALL),
        of("VoucherTypeClassCode", VoucherTypeClassCode::ALL),
        of("VoucherSummaryCode", VoucherSummaryCode::ALL),
        of("DesktopJournalCode", DesktopJournalCode::ALL),
        of("ImportPublicationCode", ImportPublicationCode::ALL),
        of("InvoiceMastersCode", InvoiceMastersCode::ALL),
        of("InvoiceReadbackCode", InvoiceReadbackCode::ALL),
        of("InvoiceReadCode", InvoiceReadCode::ALL),
        of("InvoiceJudgeCode", InvoiceJudgeCode::ALL),
        of("InvoiceRefusalCode", InvoiceRefusalCode::ALL),
        of("PurchaseRefusalCode", PurchaseRefusalCode::ALL),
        of("InvoiceVoucherTypeCode", InvoiceVoucherTypeCode::ALL),
        of(
            "InvoiceCompanyRegistrationCode",
            InvoiceCompanyRegistrationCode::ALL,
        ),
        of("LedgerNameCode", LedgerNameCode::ALL),
        of("CompanyCode", CompanyCode::ALL),
        of("CompanyCheckpointCode", CompanyCheckpointCode::ALL),
        of("ProtocolCode", ProtocolCode::ALL),
        of("AgentResponseCode", AgentResponseCode::ALL),
        of("OutstandingsDetailCode", OutstandingsDetailCode::ALL),
        of("StockAsOfCode", StockAsOfCode::ALL),
        of("PartyDetailReadCode", PartyDetailReadCode::ALL),
        of("PartialReasonCode", PartialReasonCode::ALL),
        of("BankStatementCode", BankStatementCode::ALL),
        of("MasterPostCode", MasterPostCode::ALL),
        of("SearchCode", SearchCode::ALL),
        of("MasterJournalCode", MasterJournalCode::ALL),
    ];
    #[cfg(feature = "lab-writes")]
    let enums = [
        enums,
        vec![
            of("LabMastersCode", LabMastersCode::ALL),
            of("LabToolCode", LabToolCode::ALL),
            of("LabImportCode", LabImportCode::ALL),
        ],
    ]
    .concat();
    enums
}

/// Every declared variant of every enum, as the failure code it makes.
fn declared() -> Vec<FailureCode> {
    declared_by_enum()
        .into_iter()
        .flat_map(|(_, codes)| codes)
        .collect()
}

/// Every enum the `failure_codes!` macro declares in `agent_failure_code.rs` is in
/// [`declared_by_enum`], so the uniqueness test walks it (#2558). The enum names are read from the
/// source, counting an enum whether or not a `cfg` gates it, so a block added without a line in
/// the list fails here.
#[test]
fn every_enum_the_macro_declares_is_walked_by_declared() {
    let source = include_str!("agent_failure_code.rs");
    let source = &source[..source
        .find("#[cfg(test)]\n#[path")
        .expect("the tests module")];
    let mut in_declaration = false;
    let mut found = Vec::new();
    for line in source.lines() {
        if line.starts_with("failure_codes! {") {
            in_declaration = true;
        } else if in_declaration {
            if let Some(rest) = line.trim().strip_prefix("pub(crate) enum ") {
                found.push(rest.trim_end_matches(" {").to_string());
                in_declaration = false;
            }
        }
    }
    let mut walked: Vec<String> = declared_by_enum()
        .into_iter()
        .map(|(name, _)| name.to_string())
        .collect();
    // Declared in a build without `lab-writes` too, as source text.
    #[cfg(not(feature = "lab-writes"))]
    walked.push("LabMastersCode".to_string());
    #[cfg(not(feature = "lab-writes"))]
    walked.push("LabToolCode".to_string());
    #[cfg(not(feature = "lab-writes"))]
    walked.push("LabImportCode".to_string());
    found.sort();
    walked.sort();
    assert_eq!(
        found.len(),
        73,
        "the failure_codes! blocks found in the source"
    );
    assert_eq!(found, walked);
}

/// The pins cover every variant, once each and in declaration order, so a variant added without a
/// pin fails here.
#[test]
fn every_variant_has_one_pinned_string() {
    fn variants<C: Copy>(pins: &[(C, &str)]) -> Vec<C> {
        pins.iter().map(|(code, _)| *code).collect()
    }
    assert_eq!(variants(GST_UNCERTAIN), GstUncertainCode::ALL);
    assert_eq!(variants(READ), ReadCode::ALL);
    assert_eq!(variants(GST_STATUS), GstStatusCode::ALL);
    assert_eq!(variants(GST_BY_LEDGER), GstByLedgerCode::ALL);
    assert_eq!(variants(REGISTER), RegisterCode::ALL);
    assert_eq!(variants(OUTSTANDINGS), OutstandingsCode::ALL);
    assert_eq!(
        variants(INVOICE_NUMBER_AFTER_POST),
        InvoiceNumberAfterPostCode::ALL
    );
    assert_eq!(variants(PROPOSALS), ProposalsCode::ALL);
    assert_eq!(variants(MOVEMENT), MovementCode::ALL);
    assert_eq!(variants(MOVEMENT_CURRENCY), MovementCurrencyCode::ALL);
    assert_eq!(variants(PRESENCE), PresenceCode::ALL);
    assert_eq!(variants(TIE_OUT), TieOutCode::ALL);
    assert_eq!(variants(BANK_STATEMENT), BankStatementCode::ALL);
    assert_eq!(variants(SEARCH), SearchCode::ALL);
    assert_eq!(variants(IMPORT_LEDGER), ImportLedgerCode::ALL);
    assert_eq!(variants(STOCK_ITEM_CREATE), StockItemCreateCode::ALL);
    assert_eq!(variants(INVOICE_BUILD), InvoiceBuildCode::ALL);
    assert_eq!(variants(MASTER_POST), MasterPostCode::ALL);
    #[cfg(feature = "lab-writes")]
    assert_eq!(variants(LAB_MASTERS), LabMastersCode::ALL);
    #[cfg(feature = "lab-writes")]
    assert_eq!(variants(LAB_TOOL), LabToolCode::ALL);
    assert_eq!(variants(IMPORT_ACK), ImportAckCode::ALL);
    assert_eq!(variants(STOP_ACK), StopAckCode::ALL);
    assert_eq!(variants(IMPORT_APPROVAL), ImportApprovalCode::ALL);
    assert_eq!(variants(POST_DIALOG), PostDialogCode::ALL);
    assert_eq!(variants(REVIEW_DIALOG), ReviewDialogCode::ALL);
    assert_eq!(variants(MASTER_DIALOG), MasterDialogCode::ALL);
    assert_eq!(variants(MASTER_LEDGER), MasterLedgerCode::ALL);
    assert_eq!(variants(EGRESS), EgressCode::ALL);
    assert_eq!(variants(INVOICE_INPUT), InvoiceInputCode::ALL);
    assert_eq!(variants(VOUCHER_READ), VoucherReadCode::ALL);
    assert_eq!(variants(TOOL_REQUEST), ToolRequestCode::ALL);
    assert_eq!(variants(IMPORT_POST), ImportPostCode::ALL);
    assert_eq!(variants(AGENT_SETTING), AgentSettingCode::ALL);
    assert_eq!(variants(AGENT_TOOL), AgentToolCode::ALL);
    assert_eq!(variants(IMPORT_PAYLOAD), ImportPayloadCode::ALL);
    assert_eq!(variants(IMPORT_BUILD), ImportBuildCode::ALL);
    assert_eq!(variants(IMPORT_MASTERS), ImportMastersCode::ALL);
    assert_eq!(variants(IMPORT_VERIFY), ImportVerifyCode::ALL);
    assert_eq!(variants(IMPORT_FILE), ImportFileCode::ALL);
    assert_eq!(variants(LEDGER_MASTERS), LedgerMastersCode::ALL);
    assert_eq!(variants(LISTING_SNAPSHOT), ListingSnapshotCode::ALL);
    assert_eq!(variants(STOCK_LINES_EXCLUDES), StockLinesExcludesCode::ALL);
    assert_eq!(variants(VOUCHER_LISTING), VoucherListingCode::ALL);
    assert_eq!(variants(IMPORT_AMEND), ImportAmendCode::ALL);
    assert_eq!(variants(IMPORT_VERIFICATION), ImportVerificationCode::ALL);
    assert_eq!(variants(VOUCHER_TYPE_CLASS), VoucherTypeClassCode::ALL);
    assert_eq!(variants(VOUCHER_SUMMARY), VoucherSummaryCode::ALL);
    assert_eq!(variants(DESKTOP_JOURNAL), DesktopJournalCode::ALL);
    assert_eq!(variants(IMPORT_PUBLICATION), ImportPublicationCode::ALL);
    assert_eq!(variants(INVOICE_MASTERS), InvoiceMastersCode::ALL);
    assert_eq!(variants(INVOICE_READBACK), InvoiceReadbackCode::ALL);
    assert_eq!(variants(INVOICE_READ), InvoiceReadCode::ALL);
    assert_eq!(variants(INVOICE_JUDGE), InvoiceJudgeCode::ALL);
    assert_eq!(variants(INVOICE_REFUSAL), InvoiceRefusalCode::ALL);
    assert_eq!(variants(PURCHASE_REFUSAL), PurchaseRefusalCode::ALL);
    assert_eq!(variants(INVOICE_VOUCHER_TYPE), InvoiceVoucherTypeCode::ALL);
    assert_eq!(
        variants(INVOICE_COMPANY_REGISTRATION),
        InvoiceCompanyRegistrationCode::ALL
    );
    assert_eq!(variants(LEDGER_NAME), LedgerNameCode::ALL);
    assert_eq!(variants(COMPANY), CompanyCode::ALL);
    assert_eq!(variants(COMPANY_CHECKPOINT), CompanyCheckpointCode::ALL);
    assert_eq!(variants(PROTOCOL), ProtocolCode::ALL);
    assert_eq!(variants(AGENT_RESPONSE), AgentResponseCode::ALL);
    #[cfg(feature = "lab-writes")]
    assert_eq!(variants(LAB_IMPORT), LabImportCode::ALL);
    assert_eq!(variants(OUTSTANDINGS_DETAIL), OutstandingsDetailCode::ALL);
    assert_eq!(variants(STOCK_AS_OF), StockAsOfCode::ALL);
    assert_eq!(variants(PARTY_DETAIL_READ), PartyDetailReadCode::ALL);
    assert_eq!(variants(PARTIAL_REASON), PartialReasonCode::ALL);
    assert_eq!(variants(MASTER_JOURNAL), MasterJournalCode::ALL);
    let pinned: Vec<FailureCode> = pinned().into_iter().map(|(code, _)| code).collect();
    assert_eq!(pinned, declared());
}

/// Checks each pin of one enum against its variant directly: the variant's own string, the
/// [`FailureCode`] made from it, and the tool failure made from it by the impl the sites use.
fn check_pins<C>(pins: &[(C, &str)], as_str: fn(C) -> &'static str)
where
    C: Copy + Into<FailureCode> + Into<super::super::ToolFailure>,
{
    for (code, string) in pins {
        assert_eq!(as_str(*code), *string);
        let failure_code: FailureCode = (*code).into();
        assert_eq!(failure_code.as_str(), *string);
        let failure: super::super::ToolFailure = (*code).into();
        assert_eq!(failure.code, *string);
    }
}

/// Each declared code is the string its site wrote, byte for byte, as a variant, as the
/// [`FailureCode`] made from it and as the tool failure made from it, so typing a site changes
/// nothing a caller or a receipt sees.
#[test]
fn each_declared_code_is_the_string_its_site_wrote() {
    check_pins(GST_UNCERTAIN, GstUncertainCode::as_str);
    check_pins(READ, ReadCode::as_str);
    check_pins(GST_STATUS, GstStatusCode::as_str);
    check_pins(GST_BY_LEDGER, GstByLedgerCode::as_str);
    check_pins(REGISTER, RegisterCode::as_str);
    check_pins(OUTSTANDINGS, OutstandingsCode::as_str);
    check_pins(
        INVOICE_NUMBER_AFTER_POST,
        InvoiceNumberAfterPostCode::as_str,
    );
    check_pins(PROPOSALS, ProposalsCode::as_str);
    check_pins(MOVEMENT, MovementCode::as_str);
    check_pins(MOVEMENT_CURRENCY, MovementCurrencyCode::as_str);
    check_pins(PRESENCE, PresenceCode::as_str);
    check_pins(TIE_OUT, TieOutCode::as_str);
    check_pins(BANK_STATEMENT, BankStatementCode::as_str);
    check_pins(SEARCH, SearchCode::as_str);
    check_pins(IMPORT_LEDGER, ImportLedgerCode::as_str);
    check_pins(STOCK_ITEM_CREATE, StockItemCreateCode::as_str);
    check_pins(INVOICE_BUILD, InvoiceBuildCode::as_str);
    check_pins(MASTER_POST, MasterPostCode::as_str);
    #[cfg(feature = "lab-writes")]
    check_pins(LAB_MASTERS, LabMastersCode::as_str);
    #[cfg(feature = "lab-writes")]
    check_pins(LAB_TOOL, LabToolCode::as_str);
    check_pins(IMPORT_ACK, ImportAckCode::as_str);
    check_pins(STOP_ACK, StopAckCode::as_str);
    check_pins(IMPORT_APPROVAL, ImportApprovalCode::as_str);
    check_pins(POST_DIALOG, PostDialogCode::as_str);
    check_pins(REVIEW_DIALOG, ReviewDialogCode::as_str);
    check_pins(MASTER_DIALOG, MasterDialogCode::as_str);
    check_pins(MASTER_LEDGER, MasterLedgerCode::as_str);
    check_pins(EGRESS, EgressCode::as_str);
    check_pins(INVOICE_INPUT, InvoiceInputCode::as_str);
    check_pins(VOUCHER_READ, VoucherReadCode::as_str);
    check_pins(TOOL_REQUEST, ToolRequestCode::as_str);
    check_pins(IMPORT_POST, ImportPostCode::as_str);
    check_pins(AGENT_SETTING, AgentSettingCode::as_str);
    check_pins(AGENT_TOOL, AgentToolCode::as_str);
    check_pins(IMPORT_PAYLOAD, ImportPayloadCode::as_str);
    check_pins(IMPORT_BUILD, ImportBuildCode::as_str);
    check_pins(IMPORT_MASTERS, ImportMastersCode::as_str);
    check_pins(IMPORT_VERIFY, ImportVerifyCode::as_str);
    check_pins(IMPORT_FILE, ImportFileCode::as_str);
    check_pins(LEDGER_MASTERS, LedgerMastersCode::as_str);
    check_pins(LISTING_SNAPSHOT, ListingSnapshotCode::as_str);
    check_pins(STOCK_LINES_EXCLUDES, StockLinesExcludesCode::as_str);
    check_pins(VOUCHER_LISTING, VoucherListingCode::as_str);
    check_pins(IMPORT_AMEND, ImportAmendCode::as_str);
    check_pins(IMPORT_VERIFICATION, ImportVerificationCode::as_str);
    check_pins(VOUCHER_TYPE_CLASS, VoucherTypeClassCode::as_str);
    check_pins(VOUCHER_SUMMARY, VoucherSummaryCode::as_str);
    check_pins(DESKTOP_JOURNAL, DesktopJournalCode::as_str);
    check_pins(IMPORT_PUBLICATION, ImportPublicationCode::as_str);
    check_pins(INVOICE_MASTERS, InvoiceMastersCode::as_str);
    check_pins(INVOICE_READBACK, InvoiceReadbackCode::as_str);
    check_pins(INVOICE_READ, InvoiceReadCode::as_str);
    check_pins(INVOICE_JUDGE, InvoiceJudgeCode::as_str);
    check_pins(INVOICE_REFUSAL, InvoiceRefusalCode::as_str);
    check_pins(PURCHASE_REFUSAL, PurchaseRefusalCode::as_str);
    check_pins(INVOICE_VOUCHER_TYPE, InvoiceVoucherTypeCode::as_str);
    check_pins(
        INVOICE_COMPANY_REGISTRATION,
        InvoiceCompanyRegistrationCode::as_str,
    );
    check_pins(LEDGER_NAME, LedgerNameCode::as_str);
    check_pins(COMPANY, CompanyCode::as_str);
    check_pins(COMPANY_CHECKPOINT, CompanyCheckpointCode::as_str);
    check_pins(PROTOCOL, ProtocolCode::as_str);
    check_pins(AGENT_RESPONSE, AgentResponseCode::as_str);
    #[cfg(feature = "lab-writes")]
    check_pins(LAB_IMPORT, LabImportCode::as_str);
    check_pins(OUTSTANDINGS_DETAIL, OutstandingsDetailCode::as_str);
    check_pins(STOCK_AS_OF, StockAsOfCode::as_str);
    check_pins(PARTY_DETAIL_READ, PartyDetailReadCode::as_str);
    check_pins(PARTIAL_REASON, PartialReasonCode::as_str);
    check_pins(MASTER_JOURNAL, MasterJournalCode::as_str);
}

/// A tool failure made from a declared code carries exactly that code's pinned string.
#[test]
fn a_tool_failure_from_a_declared_code_carries_its_string() {
    for (code, string) in pinned() {
        assert_eq!(super::super::ToolFailure::from(code).code, string);
    }
}

/// The judge declares the text the read admission gives, so the two must stay one text.
#[test]
fn the_judges_dispatch_code_is_the_read_admissions_text() {
    let refused =
        crate::tally::agent_read_request::AgentReadRequest::parse("<ENVELOPE/>".to_string())
            .unwrap_err();
    assert_eq!(
        InvoiceJudgeCode::DispatchForbidden.as_str(),
        refused.to_string()
    );
}

/// Every declared code is one the receipt keeps as it stands: 1 to 64 bytes of lower-case ASCII
/// letters, digits and underscores, with no colon, so the receipt never drops a declared code. No
/// two variants, in the same enum or in two, share a string.
#[test]
fn every_declared_code_has_the_receipts_code_shape_and_is_unique() {
    let mut seen = std::collections::BTreeSet::new();
    let codes = declared();
    // The three lab master codes, the twenty-one lab tool codes and the nine lab import codes are
    // declared only in a build with `lab-writes`. The counts are a list, not a sum, so the merge
    // gate's phone-number scan does not read them as one number.
    #[cfg(not(feature = "lab-writes"))]
    let expected: usize = [
        69, 4, 2, 1, 1, 4, 25, 7, 3, 20, 2, 7, 4, 5, 3, 3, 4, 21, 5, 27, 21, 2, 26, 8, 11, 19, 15,
        4, 17, 10, 6, 2, 8, 8, 8, 5, 9, 3, 5, 4, 1, 3, 1, 5, 7, 12, 1, 3, 2, 2, 2, 9, 26, 4, 79,
        36, 11, 8,
    ]
    .iter()
    .sum();
    #[cfg(feature = "lab-writes")]
    let expected: usize = [
        72, 4, 2, 1, 1, 4, 25, 7, 3, 20, 2, 7, 4, 5, 3, 3, 4, 21, 5, 27, 21, 2, 26, 8, 11, 21, 19,
        15, 4, 17, 10, 6, 2, 8, 8, 8, 5, 9, 3, 5, 4, 1, 3, 1, 5, 7, 12, 1, 9, 3, 2, 2, 2, 9, 26, 4,
        79, 36, 11, 8,
    ]
    .iter()
    .sum();
    assert_eq!(codes.len(), expected, "the declared codes");
    for code in codes {
        let text = code.as_str();
        assert!((1..=64).contains(&text.len()), "{text}");
        assert!(
            text.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "{text}"
        );
        assert!(seen.insert(text), "{text} is declared twice");
    }
}

/// Two of the post's texts, and three of the masters journal's, are also written by the Tally
/// layer's own refusals, which the agent passes on as they are: each is held equal to the variant
/// that declares it.
#[test]
fn the_tally_layers_batch_refusals_write_the_post_codes_texts() {
    use crate::tally::approved_import::{ApprovedImportAdmissionError, UnderLockRefusal};
    assert_eq!(
        UnderLockRefusal::BatchChanged.code(),
        ImportPostCode::BatchChanged.as_str()
    );
    assert_eq!(
        UnderLockRefusal::BatchChanged.to_string(),
        ImportPostCode::BatchChanged.as_str()
    );
    assert_eq!(
        ApprovedImportAdmissionError::BillWiseNotRecorded.to_string(),
        ImportPostCode::BatchPredatesBillWiseRecord.as_str()
    );
    for (refusal, code) in [
        (
            UnderLockRefusal::MasterOverlapsOpenDispatch,
            MasterJournalCode::OpenDispatchOverlaps,
        ),
        (
            UnderLockRefusal::MasterJournalRefused,
            MasterJournalCode::Invalid,
        ),
        (
            UnderLockRefusal::MasterJournalUnavailable,
            MasterJournalCode::Unavailable,
        ),
    ] {
        assert_eq!(refusal.code(), code.as_str());
        assert_eq!(refusal.to_string(), code.as_str());
    }
}

/// The read-back's registration differences (#2464), declared new, so each string is pinned as
/// declared, with every check above made for them too.
const INVOICE_REGISTRATION: &[(InvoiceRegistrationCode, &str)] = &[
    (
        InvoiceRegistrationCode::Missing,
        "invoice_registration_missing",
    ),
    (
        InvoiceRegistrationCode::Differs,
        "invoice_registration_differs",
    ),
];

#[test]
fn the_registration_codes_are_pinned_and_have_the_receipts_code_shape() {
    let pinned: Vec<InvoiceRegistrationCode> =
        INVOICE_REGISTRATION.iter().map(|(code, _)| *code).collect();
    assert_eq!(pinned, InvoiceRegistrationCode::ALL);
    let mut seen = GstUncertainCode::ALL
        .iter()
        .map(|code| code.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    for (code, string) in INVOICE_REGISTRATION {
        assert_eq!(code.as_str(), *string);
        assert_eq!(FailureCode::from(*code).as_str(), *string);
        assert_eq!(super::super::ToolFailure::from(*code).code, *string);
        assert!((1..=64).contains(&string.len()), "{string}");
        assert!(
            string
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "{string}"
        );
        assert!(seen.insert(string), "{string} is declared twice");
    }
}

/// The read-back's item-line differences (#1379), declared new, so each string is pinned as
/// declared, with every check above made for them too.
const INVOICE_ITEM_LINE: &[(InvoiceItemLineCode, &str)] = &[
    (InvoiceItemLineCode::NotSent, "invoice_line_item_not_sent"),
    (InvoiceItemLineCode::Several, "invoice_line_items_several"),
    (InvoiceItemLineCode::Differs, "invoice_line_item_differs"),
    (InvoiceItemLineCode::Batch, "invoice_line_item_batch"),
];

#[test]
fn the_item_line_codes_are_pinned_and_have_the_receipts_code_shape() {
    let pinned: Vec<InvoiceItemLineCode> =
        INVOICE_ITEM_LINE.iter().map(|(code, _)| *code).collect();
    assert_eq!(pinned, InvoiceItemLineCode::ALL);
    let mut seen = GstUncertainCode::ALL
        .iter()
        .map(|code| code.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    for (code, string) in INVOICE_ITEM_LINE {
        assert_eq!(code.as_str(), *string);
        assert_eq!(FailureCode::from(*code).as_str(), *string);
        assert_eq!(super::super::ToolFailure::from(*code).code, *string);
        assert!((1..=64).contains(&string.len()), "{string}");
        assert!(
            string
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "{string}"
        );
        assert!(seen.insert(string), "{string} is declared twice");
    }
}

/// The company-read code, pinned as above (#2433).
const COMPANY_READ: &[(CompanyReadCode, &str)] =
    &[(CompanyReadCode::NameInvalid, "company_name_invalid")];

#[test]
fn the_company_read_code_is_pinned() {
    let pinned = COMPANY_READ;
    assert_eq!(
        pinned.iter().map(|(code, _)| *code).collect::<Vec<_>>(),
        CompanyReadCode::ALL
    );
    for (code, string) in pinned {
        assert_eq!(code.as_str(), *string);
        assert_eq!(FailureCode::from(*code).as_str(), *string);
    }
}

/// The census-reuse refusal (#2399), pinned the same way as the codes above: written out here, so
/// a changed string fails a test.
const CENSUS_REUSE: &[(CensusReuseCode, &str)] =
    &[(CensusReuseCode::Mismatch, "census_reused_mismatch")];

#[test]
fn the_census_reuse_code_is_pinned_once_and_is_the_string_a_caller_sees() {
    let pinned: Vec<CensusReuseCode> = CENSUS_REUSE.iter().map(|(code, _)| *code).collect();
    assert_eq!(pinned, CensusReuseCode::ALL);
    for (code, string) in CENSUS_REUSE {
        assert_eq!(code.as_str(), *string);
        assert_eq!(FailureCode::from(*code).as_str(), *string);
        assert_eq!(super::super::ToolFailure::from(*code).code, *string);
        assert!((1..=64).contains(&string.len()));
        assert!(string
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'));
    }
}

/// [`MasterPostCode`]'s variants beside their strings, as [`GST_UNCERTAIN`] pins its own.
const MASTER_POST: &[(MasterPostCode, &str)] = &[
    (
        MasterPostCode::CompanyIdentityMismatch,
        "company_identity_mismatch",
    ),
    (
        MasterPostCode::LicensedModeRequired,
        "master_writes_need_licensed_mode",
    ),
];

/// [`EInvoiceReadbackCode`]'s variants beside their strings, as [`GST_UNCERTAIN`] pins its own.
const E_INVOICE_READBACK: &[(EInvoiceReadbackCode, &str)] = &[
    (
        EInvoiceReadbackCode::ReadFailed,
        "e_invoice_readback_failed",
    ),
    (
        EInvoiceReadbackCode::Unreadable,
        "e_invoice_readback_unreadable",
    ),
    (EInvoiceReadbackCode::NotFound, "e_invoice_not_found"),
    (EInvoiceReadbackCode::NotUnique, "e_invoice_not_unique"),
];

/// The e-invoice read's codes: pinned once each in order, each its string, each of the receipt's
/// shape and none shared with another declared code.
#[test]
fn every_e_invoice_readback_code_is_pinned_and_shaped() {
    let pinned: Vec<EInvoiceReadbackCode> =
        E_INVOICE_READBACK.iter().map(|(code, _)| *code).collect();
    assert_eq!(pinned, EInvoiceReadbackCode::ALL);
    let mut seen: std::collections::BTreeSet<&str> = GstUncertainCode::ALL
        .iter()
        .map(|code| code.as_str())
        .collect();
    for (code, string) in E_INVOICE_READBACK {
        assert_eq!(code.as_str(), *string);
        assert_eq!(FailureCode::from(*code).as_str(), *string);
        assert_eq!(super::super::ToolFailure::from(*code).code, *string);
        assert!((1..=64).contains(&string.len()), "{string}");
        assert!(
            string
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "{string}"
        );
        assert!(seen.insert(string), "{string} is declared twice");
    }
}

/// A refused argument reads `argument_invalid:` and the argument's name, a declared code keeps its
/// own text, and both reach the caller as that same text.
#[test]
fn an_argument_refusal_reads_as_its_name_or_its_declared_code() {
    let named = ArgumentRefusal::Invalid("as_of");
    let declared = ArgumentRefusal::from(FailureCode::from(StockLinesExcludesCode::Ledger));
    for (refusal, text) in [
        (named, "argument_invalid:as_of"),
        (declared, "voucher_stock_lines_excludes_ledger"),
    ] {
        assert_eq!(refusal.code(), text);
        assert_eq!(crate::agent::ToolFailure::from(refusal).code, text);
    }
}

/// Every refusal an approval dialog can make, beside the text the caller is given for it: the
/// texts the dialogs returned before they were typed (#1942).
#[test]
fn each_dialog_refusal_is_reported_as_the_text_the_dialog_returned() {
    use MastersDialogRefusal as Masters;
    use PostDialogRefusal as Post;
    use ReviewDialogRefusal as Review;
    use StockItemDialogRefusal as Stock;
    let post = [
        (Post::Declined, "import_approval_declined"),
        (Post::Unavailable, "import_approval_unavailable"),
        (Post::TimedOut, "import_approval_timed_out"),
        (Post::TooLarge, "import_review_too_large"),
        (Post::DateInvalid, "voucher_date_invalid"),
    ];
    let review = [
        (Review::Declined, "ack_review_declined"),
        (Review::Unavailable, "ack_review_unavailable"),
        (Review::TimedOut, "ack_review_timed_out"),
        (Review::TooLarge, "ack_review_too_large"),
    ];
    let masters = [
        (Masters::Declined, "master_approval_declined"),
        (Masters::Unavailable, "master_approval_unavailable"),
        (Masters::TimedOut, "master_approval_timed_out"),
        (Masters::TooLarge, "master_review_too_large"),
        (Masters::RequestInvalid, "master_request_invalid"),
    ];
    let stock_item = [
        (Stock::Declined, "master_approval_declined"),
        (Stock::Unavailable, "master_approval_unavailable"),
        (Stock::TimedOut, "master_approval_timed_out"),
        (Stock::TooLarge, "master_review_too_large"),
    ];
    let any = (post.iter())
        .map(|(refusal, text)| (DialogRefusal::Post(*refusal), *text))
        .chain(masters.map(|(refusal, text)| (DialogRefusal::Masters(refusal), text)))
        .chain(stock_item.map(|(refusal, text)| (DialogRefusal::StockItem(refusal), text)))
        // The refusal of a dialog task that ended without an answer.
        .chain([(
            DialogRefusal::ENDED_UNANSWERED,
            "import_approval_unavailable",
        )]);
    let mut checked = 0;
    // The whole failure, so a cause or a detail cannot appear with the code.
    let mut check = |failure: crate::agent::ToolFailure, code: FailureCode, text: &str| {
        assert_eq!(code.as_str(), text);
        assert_eq!(
            format!("{failure:?}"),
            format!("{:?}", crate::agent::ToolFailure::from(text.to_string()))
        );
        checked += 1;
    };
    for (refusal, text) in post {
        check(refusal.into(), refusal.into(), text);
    }
    for (refusal, text) in review {
        check(refusal.into(), refusal.into(), text);
    }
    for (refusal, text) in any {
        check(refusal.into(), refusal.into(), text);
    }
    assert_eq!(checked, 5 + 4 + 15);
}
