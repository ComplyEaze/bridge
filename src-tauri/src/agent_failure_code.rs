//! Failure codes as typed values (#1942). A code a tool failure carries can reach the egress
//! receipt, so it is declared here, in a closed enum per module, and a [`FailureCode`] is made only
//! from one of them: no string a failure site writes can become one. A site not yet converted still
//! builds its code from a string (`From<String>` for `ToolFailure`); `failure_code_sites_tests`
//! counts those per file, and the count may only fall unless the scan is widened.

use crate::tally::approved_import::{
    DialogRefusal, MastersDialogRefusal, PostDialogRefusal, ReviewDialogRefusal,
    StockItemDialogRefusal,
};
use crate::tally::stock_item_create::{
    CreateRenderRefusal, DraftRefusal, ItemNameNotAbsent, NotGoodsSibling, SiblingRefusal,
    StockItemCatalogueError,
};

/// A failure code made from a declared variant. Its constructor is private to this module, so
/// every value is one of the strings the enums below declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FailureCode(&'static str);

impl FailureCode {
    pub(crate) fn as_str(self) -> &'static str {
        self.0
    }
}

/// Why a call's arguments were refused: an argument whose value is not one the tool
/// takes, or a declared code. It holds a name written in the source or a [`FailureCode`], never a
/// string made while the server runs, so no value a caller sent can be in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArgumentRefusal {
    /// `argument_invalid:<name>`, with the argument's name in the tool's schema.
    Invalid(&'static str),
    Code(FailureCode),
}

impl ArgumentRefusal {
    pub(crate) fn code(self) -> String {
        match self {
            Self::Invalid(name) => format!("argument_invalid:{name}"),
            Self::Code(code) => code.as_str().to_string(),
        }
    }
}

impl From<FailureCode> for ArgumentRefusal {
    fn from(code: FailureCode) -> Self {
        Self::Code(code)
    }
}

impl From<ArgumentRefusal> for super::ToolFailure {
    fn from(refusal: ArgumentRefusal) -> Self {
        match refusal {
            ArgumentRefusal::Invalid(_) => refusal.code().into(),
            ArgumentRefusal::Code(code) => code.into(),
        }
    }
}

/// Declares a closed set of failure codes, each variant with its exact string, and the only ways
/// from it to a [`FailureCode`] and to a tool failure.
macro_rules! failure_codes {
    (
        $(#[$meta:meta])*
        pub(crate) enum $name:ident {
            $($(#[$variant_meta:meta])* $variant:ident = $code:literal,)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name {
            $($(#[$variant_meta])* $variant,)+
        }

        impl $name {
            /// Every variant, for the test that pins each one's string.
            #[cfg(test)]
            pub(crate) const ALL: &'static [$name] = &[$($name::$variant,)+];

            pub(crate) const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $code,)+
                }
            }
        }

        impl From<$name> for FailureCode {
            fn from(code: $name) -> Self {
                FailureCode(code.as_str())
            }
        }

        impl From<$name> for super::ToolFailure {
            fn from(code: $name) -> Self {
                FailureCode::from(code).into()
            }
        }
    };
}

failure_codes! {
    /// The refusals of `gst_uncertain_vouchers` itself.
    pub(crate) enum GstUncertainCode {
        /// The count read found more vouchers in the window than the tool reads.
        WindowTooLarge = "gst_uncertain_window_too_large",
        /// The wide read returned fewer vouchers than the count read found.
        WideReadShort = "gst_uncertain_wide_read_short",
        /// More vouchers to list than this server's row limit.
        RowsOverLimit = "gst_uncertain_rows_over_limit",
    }
}

failure_codes! {
    /// The differences an invoice's read-back names for a stock item Tally holds under one of its
    /// ledger entries (#1379).
    pub(crate) enum InvoiceItemLineCode {
        /// An entry holds a stock item, and the build sent no item line.
        NotSent = "invoice_line_item_not_sent",
        /// An entry holds more than one stock item.
        Several = "invoice_line_items_several",
        /// The item's side or amount is not its entry's, or it carries a rate or a quantity.
        Differs = "invoice_line_item_differs",
        /// The item does not hold exactly one batch allocation, naming a godown and a batch, for
        /// its amount.
        Batch = "invoice_line_item_batch",
    }
}

failure_codes! {
    /// The differences an invoice's read-back names for the company registration Tally filed it
    /// under (#2464).
    pub(crate) enum InvoiceRegistrationCode {
        /// The registration's name or its GSTIN did not come back, or came back empty.
        Missing = "invoice_registration_missing",
        /// The GSTIN is not a valid GSTIN of the company's state the build recorded.
        Differs = "invoice_registration_differs",
    }
}

failure_codes! {
    /// The differences of the number's month reads sent again after a clean read-back (#2162). Each
    /// is a read-back difference, so `posted_verified` is never given; `InAnotherType` is followed
    /// in the difference by the names of the Sales types that hold the number.
    pub(crate) enum InvoiceNumberAfterPostCode {
        /// A month read after the post failed.
        ReadFailed = "invoice_number_read_failed",
        /// The posted type, or a returned row's type, could not be read.
        TypeUnread = "invoice_number_type_unread",
        /// A Sales voucher of another type holds the number.
        InAnotherType = "invoice_number_in_another_type",
        /// No Sales-class voucher holds the number, though the read-back found the invoice.
        ReadMissedInvoice = "invoice_number_read_missed_invoice",
        /// More than one Sales voucher of the posted type holds the number.
        NotUnique = "invoice_number_not_unique",
    }
}

failure_codes! {
    /// The refusals of a read for a listed company, before any request names it.
    pub(crate) enum CompanyReadCode {
        /// The company's name, as Tally reported it, is one a request cannot carry (#2433).
        NameInvalid = "company_name_invalid",
    }
}

failure_codes! {
    /// The refusal of a `vouchers` read that took a held census (#2399).
    pub(crate) enum CensusReuseCode {
        /// The read used a census counted by an earlier call, and a part it read
        /// was not the vouchers that census described. The census is dropped; the
        /// next call counts afresh. `cause` says how the part differed.
        Mismatch = "census_reused_mismatch",
    }
}

failure_codes! {
    /// The refusals of a `vouchers` search's criteria.
    pub(crate) enum SearchCode {
        /// A search criterion is blank.
        CriterionEmpty = "search_criterion_empty",
        /// A search criterion is longer than a search term may be.
        CriterionTooLong = "search_criterion_too_long",
        /// A narration phrase, or the suspense-tag filter, where narrations are withheld from the
        /// assistant.
        NarrationRedacted = "search_narration_redacted",
        /// A narration phrase whose search key is shorter than the shortest a search accepts.
        NarrationTooShort = "search_narration_too_short",
        /// `suspense_tagged` is given as anything but `true`.
        SuspenseTaggedInvalid = "search_suspense_tagged_invalid",
        /// `suspense_tagged` is given without a `ledger`, or with a blank one.
        SuspenseTaggedNeedsLedger = "search_suspense_tagged_needs_ledger",
        /// The `amount` criterion is not a plain unsigned decimal above zero, or does not read as
        /// one exactly.
        AmountInvalid = "search_amount_invalid",
    }
}

failure_codes! {
    /// Codes that several read tools write for the same failure, declared once.
    pub(crate) enum ReadCode {
        /// The window's `from` is after its `to`.
        InvalidDateRange = "invalid_date_range",
        /// An answer lacks a part its read's shape requires.
        ReadProtocolInvalid = "agent_read_protocol_invalid",
        /// An amount is not an exact decimal, or a sum of amounts overflows.
        VoucherAmountInvalid = "voucher_amount_invalid",
        /// A voucher names a ledger the masters read did not list, or the read lists one twice.
        LedgerSnapshotDrifted = "ledger_snapshot_drifted",
        /// Tally answered with a voucher outside the window the request asked for.
        WindowNotHonoured = "window_not_honoured",
        /// The host's current date is not a date.
        CurrentDateInvalid = "current_date_invalid",
        /// No `as_of` was given and the host's current date, which stands in for it, is not a date.
        InvalidAsOf = "invalid_as_of",
        /// The verified company's identity lacks a part the read needs.
        CompanyIdentityIncomplete = "company_identity_incomplete",
        /// A date is not a date.
        InvalidDate = "invalid_date",
        /// A voucher's entries do not sum to zero.
        VoucherEntriesUnbalanced = "voucher_entries_unbalanced",
    }
}

failure_codes! {
    /// Codes about a saved proposals file, or the vouchers a tool is given, that several tools
    /// write for the same failure.
    pub(crate) enum ProposalsCode {
        /// The proposals file does not read as the shape it was written in.
        FileInvalid = "proposals_file_invalid",
        /// No `proposals_id` was given.
        IdRequired = "proposals_id_required",
        /// No `vouchers` were given.
        VouchersRequired = "vouchers_required",
    }
}

failure_codes! {
    /// The refusals of `ledger_movement` itself.
    pub(crate) enum MovementCode {
        /// The vouchers changed between the reads the movement is built from.
        VoucherSnapshotDrifted = "voucher_snapshot_drifted",
        /// The ledger's opening balance was not observed, so the answer is partial.
        OpeningBalanceNotObserved = "opening_balance_not_observed",
        /// The ledger's movement read failed.
        ReadFailed = "ledger_movement_read_failed",
    }
}

failure_codes! {
    /// The refusals `ledger_movement` adds for a book with several Currency masters, read from its
    /// first day (#683). Its date range and drift refusals are [`ReadCode`]'s `InvalidDateRange`
    /// and `LedgerSnapshotDrifted`, the same strings.
    pub(crate) enum MovementCurrencyCode {
        /// The currency-scoped Trial Balance and the movement's catalogue name different ledgers.
        ScopeUnmatched = "ledger_currency_scope_unmatched",
        /// A composite opening or window entry is on a ledger the Trial Balance reads as plain.
        ScopeInconclusive = "ledger_currency_scope_inconclusive",
        /// The ledger asked for is set aside, so no figure is given for it.
        SetAside = "ledger_currency_set_aside",
    }
}

failure_codes! {
    /// The refusals of `voucher_presence` itself.
    pub(crate) enum PresenceCode {
        /// The ledger catalogue the check needs was not read whole.
        LedgerCatalogueIncomplete = "ledger_catalogue_incomplete",
        /// The numbering the check was given differs from the book's.
        NumberingMethodDiffers = "presence_numbering_method_differs_from_book",
        /// No `numbering` was given.
        NumberingRequired = "numbering_required",
        /// A voucher to check lacks a part of its import identity.
        ImportIdentityIncomplete = "presence_import_identity_incomplete",
    }
}

failure_codes! {
    /// The refusals of `statement_tie_out` itself.
    pub(crate) enum TieOutCode {
        /// A sum or difference of the tie-out's amounts is out of range.
        ArithmeticOutOfRange = "tie_out_arithmetic_out_of_range",
        /// The ledger's opening balance is not an exact decimal.
        LedgerOpeningInvalid = "ledger_opening_invalid",
        /// The ledger's opening balance is missing.
        LedgerOpeningMissing = "ledger_opening_missing",
        /// The ledger catalogue names the ledger more than once.
        LedgerNameDuplicated = "ledger_name_duplicated_in_catalogue",
    }
}

failure_codes! {
    /// The refusals of `gst_status` itself.
    pub(crate) enum GstStatusCode {
        /// `voucher_type_name` is not a name the request can carry.
        TypeNameInvalid = "gst_status_type_name_invalid",
        /// The window is longer than the tool reads.
        WindowTooLong = "gst_status_window_too_long",
        /// The book's voucher mark is above the bound the selection formula is read under.
        BookTooLarge = "gst_status_book_too_large",
        /// A voucher in the answer has no date that parses.
        ReadVoucherUnidentified = "gst_status_read_voucher_unidentified",
        /// Tally answered with a voucher of another type.
        TypeNotHonoured = "gst_status_type_not_honoured",
        /// At least one voucher's flags were unread, so the answer is partial.
        VoucherUnread = "gst_status_voucher_unread",
    }
}

failure_codes! {
    /// The refusal of `gst_by_counter_ledger` itself.
    pub(crate) enum GstByLedgerCode {
        /// The window is partial or withholds a voucher, so it has no totals.
        WindowPartial = "gst_by_ledger_window_partial",
    }
}

failure_codes! {
    /// The refusal of the register tools themselves.
    pub(crate) enum RegisterCode {
        /// The masters read carried no master mark to pin the read under.
        MasterMarkUnavailable = "register_master_mark_unavailable",
    }
}

failure_codes! {
    /// The refusals of `outstandings` itself.
    pub(crate) enum OutstandingsCode {
        /// `ageing_basis` is not one the tool reads.
        InvalidAgeingBasis = "invalid_ageing_basis",
        /// `direction` is not one the tool reads.
        InvalidDirection = "invalid_direction",
        /// A bill's amount is not an exact decimal.
        AmountInvalid = "outstandings_amount_invalid",
    }
}

failure_codes! {
    /// The typed refusals of the proposed stock-item Create flow (#1381).
    pub(crate) enum StockItemCreateCode {
        ReadUnreadable = "stock_item_read_unreadable",
        NoItems = "stock_item_no_items",
        NoNameEntry = "stock_item_name_entry_missing",
        NameIndexInvalid = "stock_item_name_index_invalid",
        GuidNotLowercase = "stock_item_guid_not_lowercase",
        NameUnchecked = "stock_item_name_unchecked",
        NameTaken = "master_name_taken",
        SiblingNotFound = "stock_item_sibling_not_found",
        SiblingAmbiguous = "stock_item_sibling_ambiguous",
        SiblingOnlyByFold = "stock_item_sibling_only_by_fold",
        SiblingIncomplete = "stock_item_sibling_incomplete",
        SiblingNotGoods = "stock_item_sibling_not_goods",
        SiblingNotTaxable = "stock_item_sibling_not_taxable",
        SiblingGstNotApplicable = "stock_item_sibling_gst_not_applicable",
        CatalogueChanged = "stock_item_catalogue_changed",
        GroupsUnreadable = "stock_item_groups_unreadable",
        ParentNotInBook = "stock_item_parent_not_in_book",
        UnitsUnreadable = "stock_item_units_unreadable",
        UnitNotInBook = "stock_item_unit_not_in_book",
        ShapeNotMeasured = "stock_item_shape_not_measured",
        TextNotPlain = "stock_item_text_not_plain",
        TextNeedsEscaping = "stock_item_text_needs_escaping",
        ReviewLayoutText = "import_review_layout_text",
        ReviewFormatText = "import_review_format_text",
        ReviewTooLarge = "master_review_too_large",
    }
}

pub(crate) fn stock_item_catalogue_refusal_code(
    error: &StockItemCatalogueError,
) -> StockItemCreateCode {
    match error {
        StockItemCatalogueError::Unreadable(_) => StockItemCreateCode::ReadUnreadable,
        StockItemCatalogueError::NoItems => StockItemCreateCode::NoItems,
        StockItemCatalogueError::NoNameEntry { .. } => StockItemCreateCode::NoNameEntry,
        StockItemCatalogueError::Index(_) => StockItemCreateCode::NameIndexInvalid,
        StockItemCatalogueError::GuidNotLowercase { .. } => StockItemCreateCode::GuidNotLowercase,
    }
}

pub(crate) fn item_name_refusal_code(error: &ItemNameNotAbsent) -> StockItemCreateCode {
    match error {
        ItemNameNotAbsent::Taken(_) => StockItemCreateCode::NameTaken,
        ItemNameNotAbsent::Unchecked(_) => StockItemCreateCode::NameUnchecked,
    }
}

pub(crate) fn sibling_refusal_code(error: &SiblingRefusal) -> StockItemCreateCode {
    match error {
        SiblingRefusal::NotFound => StockItemCreateCode::SiblingNotFound,
        SiblingRefusal::Ambiguous { .. } => StockItemCreateCode::SiblingAmbiguous,
        SiblingRefusal::OnlyByFold { .. } => StockItemCreateCode::SiblingOnlyByFold,
        SiblingRefusal::Incomplete(_) => StockItemCreateCode::SiblingIncomplete,
        SiblingRefusal::Unchecked(_) => StockItemCreateCode::NameUnchecked,
    }
}

pub(crate) fn not_goods_refusal_code(error: &NotGoodsSibling) -> StockItemCreateCode {
    match error {
        NotGoodsSibling::NotGoods => StockItemCreateCode::SiblingNotGoods,
        NotGoodsSibling::NotTaxable { .. } => StockItemCreateCode::SiblingNotTaxable,
        NotGoodsSibling::GstNotApplicable => StockItemCreateCode::SiblingGstNotApplicable,
    }
}

pub(crate) fn draft_refusal_code(error: &DraftRefusal) -> StockItemCreateCode {
    match error {
        DraftRefusal::OtherCatalogue => StockItemCreateCode::CatalogueChanged,
        DraftRefusal::GroupsUnreadable(_) => StockItemCreateCode::GroupsUnreadable,
        DraftRefusal::ParentNotInBook => StockItemCreateCode::ParentNotInBook,
        DraftRefusal::UnitsUnreadable(_) => StockItemCreateCode::UnitsUnreadable,
        DraftRefusal::UnitNotInBook => StockItemCreateCode::UnitNotInBook,
        DraftRefusal::GstEntriesNotMeasured { .. }
        | DraftRefusal::GstSourceNotMeasured
        | DraftRefusal::ItcNotMeasured
        | DraftRefusal::StateNotAny
        | DraftRefusal::DutyHeadNotMeasured { .. }
        | DraftRefusal::ValuationNotMeasured { .. }
        | DraftRefusal::RateNotMeasured { .. }
        | DraftRefusal::HsnEntriesNotMeasured { .. }
        | DraftRefusal::HsnNotMeasured => StockItemCreateCode::ShapeNotMeasured,
    }
}

pub(crate) fn create_render_refusal_code(error: &CreateRenderRefusal) -> StockItemCreateCode {
    match error {
        CreateRenderRefusal::TextNotPlain { .. } => StockItemCreateCode::TextNotPlain,
        CreateRenderRefusal::TextNeedsEscaping { .. } => StockItemCreateCode::TextNeedsEscaping,
    }
}

failure_codes! {
    /// The differences an invoice's e-invoice read gives that name no element (#2162 item 9).
    pub(crate) enum EInvoiceReadbackCode {
        /// The read was not answered, or its request could not be built.
        ReadFailed = "e_invoice_readback_failed",
        /// The answer did not parse as a vouchers read.
        Unreadable = "e_invoice_readback_unreadable",
        /// No voucher of the invoice's date carries the GUID its read-back returned.
        NotFound = "e_invoice_not_found",
        /// More than one voucher carries that GUID.
        NotUnique = "e_invoice_not_unique",
    }
}

failure_codes! {
    /// The build's own refusals of an invoice, where `post_import`'s code would not say the cause.
    pub(crate) enum InvoiceBuildCode {
        /// The approval text is over the window's limit, and the same invoice without its
        /// e-invoice details fits (#2574).
        ReviewTooLargeWithEInvoice = "invoice_review_too_large_with_e_invoice",
    }
}

failure_codes! {
    /// The refusals the ledger and stock item tools share about the book a batch is for.
    pub(crate) enum MasterPostCode {
        /// The batch's stored company is not the company verified now: refused by a post before
        /// anything is sent (#1381) and by either batch's read-back.
        CompanyIdentityMismatch = "company_identity_mismatch",
        /// The Tally that answered is in Education mode, in which no master write has been
        /// measured: refused by a preview, and by a post before anything is sent. A post that has
        /// no approval yet is refused before the person is asked. The post queue's own check
        /// refuses with the same text from `ApprovedImportAdmissionError`.
        LicensedModeRequired = "master_writes_need_licensed_mode",
    }
}

#[cfg(feature = "lab-writes")]
failure_codes! {
    /// The refusals of `lab_import_masters` that name what they refused, each before any write.
    pub(crate) enum LabMastersCode {
        /// A ledger carries opening bill allocations (bridge#1500).
        OpeningBillsUnsupported = "lab_opening_bills_unsupported",
        /// A group's parent is the root, or absent (bridge#974).
        RootParentUnmeasured = "lab_root_parent_unmeasured",
        /// A requested name shares one of master's name-index keys with a target master whose name
        /// has another canonical key (#2499).
        NameSharesKey = "lab_master_name_shares_a_key",
    }
}

#[cfg(feature = "lab-writes")]
failure_codes! {
    /// The refusals of the lab tools' shared machinery (`agent_lab.rs`): the always-on lab guards
    /// and a write batch's loaded-company check, the lab evidence store, the master read's period,
    /// and the read tools' own arguments.
    pub(crate) enum LabToolCode {
        /// `BRIDGE_LAB_WRITES` is neither `1` nor `true`.
        WritesDisabled = "lab_writes_disabled",
        /// `BRIDGE_LAB_TARGET_GUID` is not set, or is not Unicode.
        TargetGuidRequired = "lab_target_guid_required",
        /// `BRIDGE_LAB_TARGET_GUID` is not a native company GUID.
        TargetGuidInvalid = "lab_target_guid_invalid",
        /// A `BRIDGE_LAB_DENY_GUIDS` entry is not a native company GUID, or the list holds the
        /// target.
        DenyGuidsInvalid = "lab_deny_guids_invalid",
        /// The Tally endpoint is not on port 9001.
        PortNot9001 = "lab_port_not_9001",
        /// With no deny list, a write batch did not find the target to be the only company loaded:
        /// another company, a company without a GUID, or none at all.
        DenyGuidsRequired = "lab_deny_guids_required",
        /// A write batch found a denied company loaded.
        SourceCompanyLoaded = "lab_source_company_loaded",
        /// A write batch did not find the target loaded.
        TargetNotLoaded = "lab_target_not_loaded",
        /// An audit read to be kept is not of the lab's target company.
        AuditReadNotTarget = "lab_audit_read_not_target",
        /// The voucher key probe was asked to read a company that is not the lab's target.
        ProbeCompanyNotTarget = "lab_probe_company_not_target",
        /// The lab evidence folder, or a folder under it, could not be prepared.
        DirUnavailable = "lab_dir_unavailable",
        /// The lab evidence folder, or a folder under it, is not private to this user (Unix).
        #[cfg_attr(not(unix), allow(dead_code))]
        DirPermissionsFailed = "lab_dir_permissions_failed",
        /// A lab evidence file could not be written, a kept read's part name could leave its
        /// folder, or its folder could not be made for a reason other than its existing.
        EvidenceWriteFailed = "lab_evidence_write_failed",
        /// A kept audit read's folder already exists.
        AuditReadExists = "lab_audit_read_exists",
        /// The endpoint's date-boundary profile changed between the reads before and after a
        /// master read.
        MasterPeriodBoundaryChanged = "lab_master_period_boundary_changed",
        /// The endpoint could not be probed, or the probe did not observe its opening date
        /// boundary.
        MasterPeriodUnobserved = "lab_master_period_unobserved",
        /// The company's books-from date is not a date.
        MasterPeriodInvalid = "lab_master_period_invalid",
        /// The books-from date is not a master read period the boundary admits.
        MasterPeriodUnsupported = "lab_master_period_unsupported",
        /// The purchase identity read's window spans more than 31 days.
        IdentityWindowTooWide = "lab_identity_window_too_wide",
        /// The voucher key probe's term is neither `guid` nor `remote_id`.
        ProbeTermInvalid = "lab_probe_term_invalid",
        /// The voucher key probe's key is not a lowercase UUID, optionally followed by eight hex
        /// digits.
        ProbeKeyInvalid = "lab_probe_key_invalid",
    }
}

failure_codes! {
    /// The refusals of an import review acknowledgement and the records it reads and writes.
    pub(crate) enum ImportAckCode {
        /// No doubt of the requested kind is observed.
        NoObservedDoubt = "ack_no_observed_doubt",
        /// A doubt's own record is unavailable, so it cannot be reviewed.
        DoubtRecordUnavailable = "ack_doubt_record_unavailable",
        /// More than one observed doubt needs the caller to name one.
        DoubtAmbiguous = "ack_doubt_ambiguous",
        /// The check whose doubt would be reviewed is still pending.
        CheckPending = "ack_check_pending",
        /// The masters doubt record cannot be read.
        MastersRecordUnreadable = "ack_masters_record_unreadable",
        /// The batch-step doubt record cannot be read.
        StepRecordUnreadable = "ack_step_record_unreadable",
        /// The import response was not clean.
        ResponseNotClean = "ack_response_not_clean",
        /// The review's voucher read-back did not match what it must bind.
        ReadbackNotMatched = "ack_readback_not_matched",
        /// The review text exceeds a native dialog cap.
        ReviewTooLarge = "ack_review_too_large",
        /// The review text's layout is invalid.
        ReviewLayoutText = "ack_review_layout_text",
        /// The review text's format is invalid.
        ReviewFormatText = "ack_review_format_text",
        /// The recorded review covers another doubt.
        RecordedReviewStale = "ack_recorded_review_stale",
        /// A review is already recorded.
        AlreadyRecorded = "ack_already_recorded",
        /// An import file could not be written: the acknowledgement record, a proof or
        /// another of the import's own records.
        ImportFileWriteFailed = "import_file_write_failed",
        /// The import journal has no such batch.
        ImportBatchNotFound = "import_batch_not_found",
        /// The batch belongs to another company than the one the caller names.
        BatchCompanyMismatch = "import_batch_company_mismatch",
        /// The batch was not dispatched or has no vouchers.
        BatchNotPosted = "ack_batch_not_posted",
        /// The requested doubt name is invalid.
        DoubtInvalid = "ack_doubt_invalid",
        /// The observed review state changed while the dialog was open.
        ChangedWhileReviewing = "ack_changed_while_reviewing",
        /// An import record or proof, the acknowledgement record among them, could not be
        /// serialized.
        ProofSerializationFailed = "proof_serialization_failed",
    }
}

failure_codes! {
    /// The refusals of a person's release of an invoice stop.
    pub(crate) enum StopAckCode {
        /// Nothing of the batch was sent, or it holds no invoice, so it stops nothing (also the
        /// fallback should a count of one fail to build).
        BatchNotSent = "ack_stop_batch_not_sent",
        /// The batch or its stop changed while the dialog was open, so it is not the stop the
        /// person was shown.
        ChangedWhileReviewing = "ack_stop_changed_while_reviewing",
        /// The release record was written, yet the batch still stops its company.
        NotRecorded = "ack_stop_not_recorded",
        /// The batch does not stop its company now.
        NotHeld = "ack_stop_not_held",
    }
}

failure_codes! {
    /// The refusals of the one held post approval: a post dialog that is open, or a person's
    /// answer to one, kept for the call that redeems it.
    pub(crate) enum ImportApprovalCode {
        /// The approval ran out of time before a call redeemed it.
        Expired = "import_approval_expired",
        /// Another call is redeeming this batch's approval now.
        InUse = "import_approval_in_use",
        /// No approval for this batch is held: it was revoked, or another batch's is held.
        Revoked = "import_approval_revoked",
        /// What is to be posted is no longer what the person approved.
        BindingChanged = "import_approval_binding_changed",
        /// The one place for a post approval or its dialog is already taken.
        Busy = "post_approval_busy",
    }
}

failure_codes! {
    /// The post dialog's own refusals. Its other two are codes the voucher read and the post
    /// declare: `voucher_date_invalid` and `import_review_too_large`.
    pub(crate) enum PostDialogCode {
        /// The person declined, or closed the box.
        Declined = "import_approval_declined",
        /// No dialog could be asked, or it ended without an answer.
        Unavailable = "import_approval_unavailable",
        /// The dialog did not answer in time.
        TimedOut = "import_approval_timed_out",
    }
}

failure_codes! {
    /// The review dialog's own refusals. Its other one is the review's `ack_review_too_large`.
    pub(crate) enum ReviewDialogCode {
        /// The person declined, or closed the box.
        Declined = "ack_review_declined",
        /// No dialog could be asked, or it ended without an answer.
        Unavailable = "ack_review_unavailable",
        /// The dialog did not answer in time.
        TimedOut = "ack_review_timed_out",
    }
}

failure_codes! {
    /// The refusals the ledger dialog and the stock-item dialog share, and the ledger dialog's for
    /// a request it could not build. Their other one is `master_review_too_large`.
    pub(crate) enum MasterDialogCode {
        /// The person declined, or closed the box.
        Declined = "master_approval_declined",
        /// No dialog could be asked, or it ended without an answer.
        Unavailable = "master_approval_unavailable",
        /// The dialog did not answer in time.
        TimedOut = "master_approval_timed_out",
        /// The create request could not be built, so no dialog was asked.
        RequestInvalid = "master_request_invalid",
    }
}

// The code each dialog refusal is reported as. The dialogs are below this layer, so they name a
// refusal and nothing else; its text is held here alone. `tests/approval_seam_gate.rs` pins these
// matches with the dialogs that make the refusals.
impl From<PostDialogRefusal> for FailureCode {
    fn from(refusal: PostDialogRefusal) -> Self {
        match refusal {
            PostDialogRefusal::Declined => PostDialogCode::Declined.into(),
            PostDialogRefusal::Unavailable => PostDialogCode::Unavailable.into(),
            PostDialogRefusal::TimedOut => PostDialogCode::TimedOut.into(),
            PostDialogRefusal::TooLarge => ImportPostCode::ReviewTooLarge.into(),
            PostDialogRefusal::DateInvalid => VoucherReadCode::DateInvalid.into(),
        }
    }
}

impl From<ReviewDialogRefusal> for FailureCode {
    fn from(refusal: ReviewDialogRefusal) -> Self {
        match refusal {
            ReviewDialogRefusal::Declined => ReviewDialogCode::Declined.into(),
            ReviewDialogRefusal::Unavailable => ReviewDialogCode::Unavailable.into(),
            ReviewDialogRefusal::TimedOut => ReviewDialogCode::TimedOut.into(),
            ReviewDialogRefusal::TooLarge => ImportAckCode::ReviewTooLarge.into(),
        }
    }
}

impl From<MastersDialogRefusal> for FailureCode {
    fn from(refusal: MastersDialogRefusal) -> Self {
        match refusal {
            MastersDialogRefusal::Declined => MasterDialogCode::Declined.into(),
            MastersDialogRefusal::Unavailable => MasterDialogCode::Unavailable.into(),
            MastersDialogRefusal::TimedOut => MasterDialogCode::TimedOut.into(),
            MastersDialogRefusal::TooLarge => StockItemCreateCode::ReviewTooLarge.into(),
            MastersDialogRefusal::RequestInvalid => MasterDialogCode::RequestInvalid.into(),
        }
    }
}

impl From<StockItemDialogRefusal> for FailureCode {
    fn from(refusal: StockItemDialogRefusal) -> Self {
        match refusal {
            StockItemDialogRefusal::Declined => MasterDialogCode::Declined.into(),
            StockItemDialogRefusal::Unavailable => MasterDialogCode::Unavailable.into(),
            StockItemDialogRefusal::TimedOut => MasterDialogCode::TimedOut.into(),
            StockItemDialogRefusal::TooLarge => StockItemCreateCode::ReviewTooLarge.into(),
        }
    }
}

impl From<DialogRefusal> for FailureCode {
    fn from(refusal: DialogRefusal) -> Self {
        match refusal {
            DialogRefusal::Post(refusal) => refusal.into(),
            DialogRefusal::Masters(refusal) => refusal.into(),
            DialogRefusal::StockItem(refusal) => refusal.into(),
        }
    }
}

impl From<DialogRefusal> for super::ToolFailure {
    fn from(refusal: DialogRefusal) -> Self {
        FailureCode::from(refusal).into()
    }
}

impl From<PostDialogRefusal> for super::ToolFailure {
    fn from(refusal: PostDialogRefusal) -> Self {
        FailureCode::from(refusal).into()
    }
}

impl From<ReviewDialogRefusal> for super::ToolFailure {
    fn from(refusal: ReviewDialogRefusal) -> Self {
        FailureCode::from(refusal).into()
    }
}

failure_codes! {
    /// The refusals of the ledger-create master tool and its read-back (`agent_master_tools.rs`,
    /// `agent_master_verify.rs`): an item the caller sent that is not an admitted ledger, items that
    /// are not one batch, and a stored batch that is missing, no longer parses, or has no recorded
    /// intent. The name codes also refuse the names given to the stock item tool
    /// (`agent_master_stock_tools.rs`).
    pub(crate) enum MasterLedgerCode {
        /// The item's `kind` is not `party`, `suspense` or `gst_duty`.
        KindNotAdmitted = "master_kind_not_admitted",
        /// The item carries a field its kind does not take.
        FieldNotForKind = "ledger_field_not_for_kind",
        /// A party item's `side` is neither `sundry_debtors` nor `sundry_creditors`.
        PartySideInvalid = "party_side_invalid",
        /// A party item has no `side`.
        PartySideRequired = "party_side_required",
        /// A GST duty item has no `duty_head`.
        GstDutyHeadRequired = "gst_duty_head_required",
        /// A GST duty item's `duty_head` is not one Bridge admits.
        GstDutyHeadNotAdmitted = "gst_duty_head_not_admitted",
        /// The name is empty.
        NameEmpty = "master_name_empty",
        /// The name has a character outside ASCII.
        NameNotAscii = "master_name_not_ascii",
        /// The name has a control character.
        NameControlCharacter = "master_name_control_character",
        /// The name starts or ends with a space.
        NameSurroundingWhitespace = "master_name_surrounding_whitespace",
        /// The name has two spaces together.
        NameRepeatedSpaces = "master_name_repeated_spaces",
        /// The name is longer than Bridge admits.
        NameTooLong = "master_name_too_long",
        /// A party item's `gstin` does not have the shape of a GSTIN.
        GstinShapeInvalid = "gstin_shape_invalid",
        /// A party item's `gstin` fails its check character.
        GstinCheckCharacterInvalid = "gstin_check_character_invalid",
        /// The items of one call belong under more than one parent group.
        BatchMixedParents = "master_batch_mixed_parents",
        /// Two items of one call have names Tally may take as one master.
        BatchNamesMayBeOneMaster = "master_batch_names_may_be_one_master",
        /// The call has neither `ledger` nor `ledgers`.
        LedgerRequired = "ledger_required",
        /// A stored batch's ledgers no longer parse as an admitted batch.
        BatchInvalid = "master_batch_invalid",
        /// A stored batch holds more ledgers than one request may carry.
        BatchTooLarge = "master_batch_too_large",
        /// No stored batch has this identifier.
        BatchNotFound = "master_batch_not_found",
        /// A stored batch has no recorded intent to verify against.
        IntentMissing = "master_intent_missing",
    }
}

failure_codes! {
    /// The refusals of the locked append-only egress log (`agent_egress.rs`) and of the other local
    /// records written and read the same way.
    pub(crate) enum EgressCode {
        /// The record is too long to be read back from the log's bounded tail.
        RecordTooLarge = "egress_record_too_large",
        /// A step of writing the record failed: building it, opening the log or setting its
        /// permissions, locking, reading the end of, writing, syncing or unlocking it, or the line was
        /// not one JSON object. A failed unlock after the append leaves the line written.
        RecordWriteFailed = "egress_record_write_failed",
        /// A failed write could not be taken back, so the log may end in part of it.
        RecordRollbackFailed = "egress_record_rollback_failed",
        /// The log could not be opened, locked, read or unlocked.
        LogUnreadable = "egress_log_unreadable",
        /// The log holds a part-written line that its torn-record markers do not vouch for exactly.
        LogIncomplete = "egress_log_incomplete",
    }
}

failure_codes! {
    /// The refusals of an import's invoice checks in `agent_import_invoice.rs` that look only at
    /// the vouchers, before Tally is asked about them: the caller's payload, or for the invoice
    /// date, a saved batch's line.
    pub(crate) enum InvoiceInputCode {
        /// The caller's payload carries what Tally returned for an invoice, which only the build
        /// records.
        ObservedNotInput = "invoice_observed_not_input",
        /// An amendment names an invoice voucher; an invoice is never amended.
        AmendmentNotSupported = "invoice_amendment_not_supported",
        /// A voucher that is not an invoice carries invoice detail.
        DetailOnNonInvoice = "invoice_detail_on_non_invoice",
        /// An invoice voucher has no invoice detail.
        DetailRequired = "invoice_detail_required",
        /// The invoice's voucher type name is empty, too long, padded, holds a control character,
        /// or would read back as other text.
        VoucherTypeNameInvalid = "invoice_voucher_type_name_invalid",
        /// The invoice's place of supply is not a state name Bridge knows.
        PlaceOfSupplyUnknown = "invoice_place_of_supply_unknown",
        /// The invoice has no voucher number.
        NumberRequired = "invoice_number_required",
        /// The invoice's voucher number is empty, longer than 16 characters, or holds a character
        /// other than an ASCII letter, a digit, `/` or `-`.
        NumberInvalid = "invoice_number_invalid",
        /// A Sales invoice or a note carries a supplier reference. A note names the invoice it
        /// adjusts in its own field instead.
        ReferenceNotForSales = "invoice_reference_not_for_sales",
        /// A Sales invoice names an original invoice, which only a Credit Note or Debit Note has.
        OriginalNotForSales = "invoice_original_not_for_sales",
        /// A Credit Note or Debit Note does not name the Sales invoice it adjusts.
        NoteOriginalInvoiceRequired = "note_original_invoice_required",
        /// A note's original invoice is dated after the note.
        NoteOriginalInvoiceAfterNote = "note_original_invoice_after_note",
        /// A note's original invoice is dated in another financial year than the note.
        NoteOriginalInvoiceOtherYear = "note_original_invoice_other_year",
        /// A Credit Note or Debit Note carries e-invoice details, which were never measured on a
        /// note.
        NoteEInvoiceNotSupported = "note_e_invoice_not_supported",
        /// A Sales invoice or a note carries a supplier's bill date, which only a Purchase has.
        SupplierBillDateNotForSales = "invoice_supplier_bill_date_not_for_sales",
        /// A Purchase does not carry the supplier's bill number in `reference`.
        PurchaseBillRequired = "purchase_supplier_bill_required",
        /// A Purchase's supplier bill number holds nothing but separators and spaces.
        PurchaseBillInvalid = "purchase_supplier_bill_invalid",
        /// A Purchase does not carry the supplier's bill date.
        PurchaseBillDateRequired = "purchase_supplier_bill_date_required",
        /// A Purchase's supplier bill is dated after the Purchase.
        PurchaseBillAfterVoucher = "purchase_supplier_bill_after_voucher",
        /// A Purchase's supplier bill is dated in another financial year than the Purchase.
        PurchaseBillOtherYear = "purchase_supplier_bill_other_year",
        /// A Purchase names an original invoice, which only a Credit Note or Debit Note has.
        PurchaseOriginalInvoiceNotSupported = "purchase_original_invoice_not_supported",
        /// A Purchase carries e-invoice details, which Bridge does not write on a Purchase.
        PurchaseEInvoiceNotSupported = "purchase_e_invoice_not_supported",
        /// The round-off ledger is not a plain name, or no entry of the invoice uses it.
        RoundOffLedgerInvalid = "invoice_round_off_ledger_invalid",
        /// Two entries of the invoice name the same ledger.
        LedgerRepeated = "invoice_ledger_repeated",
        /// Leaving out the round-off ledger, the invoice does not have exactly one debit and at
        /// least three credits.
        EntryShapeInvalid = "invoice_entry_shape_invalid",
        /// The invoice has more entries than its approval window can show.
        TooManyEntries = "invoice_too_many_entries",
        /// The invoice's date does not give the financial year its number is checked in.
        DateInvalid = "invoice_date_invalid",
    }
}

failure_codes! {
    /// The refusals of a voucher read, in its parse (`agent_voucher_parse.rs` and
    /// `agent_voucher_scalars.rs`), the voucher summary and the import's read-back: a voucher,
    /// bill allocation or Delivery Note element Tally sent that the read cannot admit. One of them
    /// is also the cause a voucher is withheld with.
    pub(crate) enum VoucherReadCode {
        /// A Delivery Note entry holds an element that is not one of its measured fields, a field
        /// twice, or an element inside a field.
        DeliveryNoteInvalid = "voucher_delivery_note_invalid",
        /// A bill allocation with a bill type has no amount, or no name unless it is On Account; or
        /// a named allocation has no bill type.
        BillAllocationFieldMissing = "bill_allocation_field_missing",
        /// A bill allocation's amount is neither a decimal nor a composite the read withholds.
        BillAllocationAmountInvalid = "bill_allocation_amount_invalid",
        /// An On Account bill allocation carries a bill name.
        BillReferenceForbidden = "bill_reference_forbidden",
        /// A bill allocation's bill date is present and is not a date.
        BillAllocationDateInvalid = "bill_allocation_date_invalid",
        /// A voucher's GUID is absent or does not belong to the company read.
        CompanyIdentityInvalid = "voucher_company_identity_invalid",
        /// A voucher's date is not a date, or, in the summary, is shorter than six characters or
        /// holds a character that is not a digit.
        DateInvalid = "voucher_date_invalid",
        /// A voucher's effective date is present and is not a date.
        EffectiveDateInvalid = "voucher_effective_date_invalid",
        /// A voucher's post-dated flag is present and is neither Yes nor No.
        PostDatedInvalid = "voucher_post_dated_invalid",
        /// A voucher's reference date is present and is not a date.
        ReferenceDateInvalid = "voucher_reference_date_invalid",
        /// A voucher's invoice flag is present and is neither Yes nor No.
        IsInvoiceInvalid = "voucher_is_invoice_invalid",
        /// A voucher's cancelled or optional flag is absent or is neither Yes nor No, or an entry's
        /// or a movement's deemed-positive flag is neither; or, in the read-back, a voucher's
        /// cancelled and optional flags were not both observed.
        AccountingStateNotObserved = "voucher_accounting_state_not_observed",
        /// A voucher's e-invoice acknowledgement date, read when e-invoice details are asked, is
        /// present and is not a date.
        IrnAckDateInvalid = "voucher_irn_ack_date_invalid",
        /// A voucher's date of the party's own note, read when GST details are asked, is present
        /// and is not a date.
        PartyNoteDateInvalid = "voucher_party_note_date_invalid",
        /// A voucher's bill of lading date, read when dispatch details are asked, is present and
        /// is not a date.
        LadingDateInvalid = "voucher_lading_date_invalid",
        /// A Delivery Note entry's date, read when GST details are asked, is present and is not a
        /// date.
        DeliveryNoteDateInvalid = "voucher_delivery_note_date_invalid",
        /// A voucher read for its change identity has no date or no voucher type name, or a blank
        /// one.
        ChangeRowCoreFieldInvalid = "change_row_core_field_invalid",
        /// A voucher's master ID is present and is blank, holds a character that is not a digit, or
        /// is too large to read.
        MasterIdInvalid = "voucher_master_id_invalid",
        /// A voucher's amount is a foreign-currency composite the read did not resolve against the
        /// company's currency: the cause a withheld voucher carries, and the refusal of a presence
        /// check that meets one.
        ForeignCurrencyAmountUnparsed = "foreign_currency_amount_unparsed",
        /// A voucher's GUID is blank or repeats, or its master ID repeats, in one collection
        /// (`agent_voucher_scalars.rs`).
        SourceIdentityInvalid = "voucher_source_identity_invalid",
        /// A voucher's alter ID is present and is blank, holds a character that is not a digit, or
        /// is too large to read (`agent_voucher_scalars.rs`).
        AlterIdInvalid = "voucher_alter_id_invalid",
    }
}

failure_codes! {
    /// The refusals a request to any tool can end in, whatever the tool: the person cancelled it,
    /// or the configured Tally endpoint is not a loopback origin.
    pub(crate) enum ToolRequestCode {
        /// The person cancelled the request before it finished.
        RequestCancelled = "request_cancelled",
        /// The configured Tally endpoint is not a loopback origin, so nothing is sent to it.
        HostSettingInvalid = "host_setting_invalid",
    }
}

failure_codes! {
    /// The refusals of a native voucher post and its admission (`agent_import_post.rs`): a batch
    /// this post cannot take, a book that changed since the batch was approved, a journal record
    /// that cannot be trusted, or a review text that cannot be shown whole.
    pub(crate) enum ImportPostCode {
        /// The desktop's journal-only post was given a batch it does not take: no voucher, more
        /// than one, one that is not a Journal, or no batch identity scheme.
        RequiresOneJournal = "import_post_requires_one_journal",
        /// The agent's post was given a batch it does not take: no voucher, several where only one
        /// is admitted, a voucher type it does not post, or no batch identity scheme.
        RequiresOneVoucher = "import_post_requires_one_voucher",
        /// The batch holds more vouchers than one post, or the journal, admits.
        BatchTooLarge = "import_post_batch_too_large",
        /// The batch names no company.
        CompanyMissing = "import_post_company_missing",
        /// The batch was approved for another Tally endpoint than the one configured now.
        EndpointMismatch = "import_post_endpoint_mismatch",
        /// The batch's recorded remote ids do not match its vouchers one for one.
        RemoteIdsMismatch = "import_post_remote_ids_mismatch",
        /// A voucher carries its own number, which a native journal post does not set.
        NumberedJournalUnsupported = "import_post_numbered_journal_unsupported",
        /// The batch amends vouchers already in the book, which only a file import can do.
        AmendmentRequiresFileImport = "import_post_amendment_requires_file_import",
        /// The journal records an admission that its own checks would not have made.
        AdmissionInconsistent = "import_post_admission_inconsistent",
        /// The batch was never sent to Tally, so there is no post to read back.
        NotDispatched = "import_not_dispatched",
        /// A remote id for this post is one the journal already records, or minting kept
        /// repeating an id already taken in the batch.
        RemoteIdReused = "import_remote_id_reused",
        /// Another batch of this company already sent, or was found to have posted, a row of this
        /// batch.
        TxnAlreadyPosted = "import_txn_already_posted",
        /// A voucher of this batch is already in the book.
        PreexistingIdentity = "import_preexisting_identity",
        /// A ledger the batch names no longer matches the book exactly.
        MastersChanged = "import_masters_changed",
        /// A ledger's bill-wise setting changed since the batch was approved.
        BillWiseChanged = "import_bill_wise_changed",
        /// A ledger's cash or bank classification changed since the batch was approved.
        BankClassificationChanged = "import_bank_classification_changed",
        /// A ledger the batch treats as cash is not under Cash-in-Hand in the book.
        CashLedgerNotCashInHand = "cash_ledger_not_cash_in_hand",
        /// A ledger name the batch requests now folds equal to two or more live ledgers, so
        /// Tally's import lookup could take one for the other. Only a pair that differs by a
        /// trailing line break goes on, and only on the agent's post.
        LedgerHasFoldedTwin = "ledger_has_folded_twin",
        /// An invoice the post cannot review as observed: no invoice detail or none observed, no
        /// voucher number, no party entry, or a party the batch marks On Account; or a detail that
        /// does not fit its class (a note naming no original invoice, a Sales invoice naming one),
        /// or a note whose customer was observed bill-wise.
        InvoiceNotObserved = "import_invoice_not_observed",
        /// The review text, or a narration in it, is longer or has more or longer lines than one
        /// review shows.
        ReviewTooLarge = "import_review_too_large",
        /// A voucher's amounts overflow when they are added up, for its balance check or its review
        /// text.
        VoucherAmountOverflow = "voucher_amount_overflow",
        /// The batch's verification window is one the pre-flight bound (§11c) would read in parts,
        /// but the pre-post check inside the dispatch lease sends it as one request. Refused before
        /// approval; the batch can be posted over a narrower window.
        WindowNotBounded = "import_post_window_not_bounded",
        /// The saved batch is not the one chosen or recorded: its digest, its file or what it
        /// renders no longer matches.
        BatchChanged = "import_batch_changed",
        /// The batch was saved before the build recorded its On Account approvals: rebuilt, not
        /// posted.
        BatchPredatesBillWiseRecord = "import_batch_predates_bill_wise_record",
        /// The desktop was given a saved Journal naming a ledger whose name ends in a line break.
        DesktopLedgerLineBreak = "import_desktop_ledger_line_break",
        /// A review text would show a ledger the batch approves On Account without its mark or
        /// the legend.
        ReviewOnAccountUnmarked = "import_review_on_account_unmarked",
    }
}

failure_codes! {
    /// The refusals of the agent's own settings and data directory, read when the server starts
    /// or a tool first needs them (`agent.rs`).
    pub(crate) enum AgentSettingCode {
        /// The redaction setting is not Unicode, or not one of the values it admits.
        RedactionSettingInvalid = "redaction_setting_invalid",
        /// The Tally port setting is not Unicode, or not a port number from 1 to 65535.
        PortSettingInvalid = "port_setting_invalid",
        /// A boolean setting is not one of the spellings it admits, or not Unicode.
        BooleanSettingInvalid = "boolean_setting_invalid",
        /// The configured Tally endpoint is not a loopback origin.
        EndpointInvalid = "endpoint_invalid",
        /// The agent's data directory path is not valid Unicode.
        DataDirEncodingInvalid = "agent_data_dir_encoding_invalid",
        /// The agent's data directory cannot be made or read, is not a directory, or is a link or
        /// another reparse point.
        DataDirUnavailable = "agent_data_dir_unavailable",
        /// The agent's data directory is not owned by this user, or its mode is not 0700 (Unix).
        #[cfg_attr(not(unix), allow(dead_code))]
        DataDirPermissionsFailed = "agent_data_dir_permissions_failed",
        /// A retired setting is still present, so the post it governed is refused.
        SettingRetired = "setting_retired",
    }
}

failure_codes! {
    /// The refusals of the agent's tool dispatch and its shared argument and window checks
    /// (`agent.rs`): a tool that is off, unknown or unsupported, an argument out of range, or a
    /// window that starts too early or whose empty read cannot be trusted.
    pub(crate) enum AgentToolCode {
        /// The posting setting is off, so the post and its review acknowledgement are refused.
        ImportPostingDisabled = "import_posting_disabled",
        /// The master-writes setting is off, so the ledger-create tools are refused.
        MasterWritesDisabled = "master_writes_disabled",
        /// The audit setting is off, so the audit test run is refused.
        AuditToolDisabled = "audit_tool_disabled",
        /// Neither the import setting nor the posting setting is on, so the import tools are refused.
        ImportUnverifiedOnLiveTally = "import_unverified_on_live_tally",
        /// No tool has the requested name.
        ToolNotFound = "tool_not_found",
        /// The evidence store's lock is poisoned, so its records cannot be read.
        EvidenceStoreUnavailable = "evidence_store_unavailable",
        /// No protocol version is supported, so none can be negotiated.
        UnsupportedProtocolVersion = "unsupported_protocol_version",
        /// A count argument is not a whole number, too large, or zero where it must be positive.
        PaginationInvalid = "pagination_invalid",
        /// The window starts before the company's books begin.
        WindowPrecedesBooksFrom = "window_precedes_books_from",
        /// A read found nothing in the window, but the census or the widened read's rows put a
        /// voucher on its days.
        WindowContradicted = "window_contradicted",
        /// The company's voucher checkpoint is not a whole number, or, in a case the callers
        /// rule out, no checkpoint is held to corroborate an empty window.
        VoucherCheckpointInvalid = "voucher_checkpoint_invalid",
    }
}

failure_codes! {
    /// The refusals of an import payload's own checks (`agent_import.rs`), each made from the
    /// vouchers the caller sent and the company's dates, before a file is written or a post sent.
    pub(crate) enum ImportPayloadCode {
        /// The tool arguments do not parse as an import payload.
        SchemaInvalid = "voucher_schema_invalid",
        /// A voucher's type is not one of the qualified voucher types.
        VoucherTypeUnqualified = "import_voucher_type_unqualified",
        /// The batch mixes an invoice with another voucher, or a bank-shaped voucher with one that
        /// is not.
        ShapesMixed = "voucher_type_shapes_mixed",
        /// The batch holds more than one invoice.
        InvoiceOnePerBatch = "invoice_one_per_batch",
        /// The company GUID is blank, or the batch holds no voucher or more than a batch admits;
        /// the build also gives it should its vouchers give no date window.
        CountInvalid = "voucher_count_invalid",
        /// A voucher's `bridge_txn_id` is not a valid id, or repeats one earlier in the batch.
        TxnIdInvalidOrDuplicate = "bridge_txn_id_invalid_or_duplicate",
        /// A voucher has fewer than two entries.
        EntriesTooFew = "voucher_entries_too_few",
        /// A voucher's narration or reference holds Bridge's reserved import marker.
        NarrationReservedMarker = "narration_reserved_marker",
        /// A narration, reference or voucher number is empty, too long or holds a control
        /// character; a voucher number would read back as other text; or, checked before a build
        /// or a post, a narration would read back as other text or holds a character that draws
        /// nothing.
        TextInvalid = "voucher_text_invalid",
        /// A voucher number is longer than 32 characters, holds `$`, or has white space at either
        /// end.
        NumberInvalid = "voucher_number_invalid",
        /// An entry's ledger is blank, too long, holds a control character other than one trailing
        /// line break, or would read back as other text; or its amount is not admitted.
        EntryInvalid = "voucher_entry_invalid",
        /// The batch names more distinct ledgers than a batch admits.
        UniqueLedgerLimitExceeded = "voucher_unique_ledger_limit_exceeded",
        /// A voucher's debit total does not equal its credit total.
        NotBalanced = "voucher_not_balanced",
        /// A Payment, Receipt or Contra has no debit entry or no credit entry.
        EntryPairRequired = "voucher_entry_pair_required",
        /// A Payment, Receipt or Contra names one ledger on both sides.
        EntryLedgerRepeated = "voucher_entry_ledger_repeated",
        /// A Payment, Receipt or Contra carries a voucher number.
        NumberUnqualifiedForType = "voucher_number_unqualified_for_type",
        /// A Payment, Receipt or Contra carries a reference.
        ReferenceUnqualifiedForType = "voucher_reference_unqualified_for_type",
        /// A voucher's date is before the company's books-from date or after today.
        DateOutsideCompanyExtent = "voucher_date_outside_company_extent",
        /// A voucher's date is not one the observed licence mode's date boundaries accept.
        EducationDateUnsupported = "education_voucher_date_unsupported",
    }
}

failure_codes! {
    /// The refusals of `build_import_xml` (`agent_import.rs`) beyond the payload's own checks: a
    /// book or mode that moved between its reads, a statement or amendment it cannot take, and an
    /// invoice that `post_import` would refuse.
    pub(crate) enum ImportBuildCode {
        /// The batch holds an invoice, and its company is stopped by an earlier invoice's post, as
        /// read before the invoice's own reads or again under the admission lock.
        InvoiceCompanyStopped = "invoice_company_stopped",
        /// The ledger catalogue read again before the file is written differs from the first read.
        CatalogueChanged = "import_catalogue_changed",
        /// The group tree read again before the file is written differs from the first read.
        GroupsChanged = "import_groups_changed",
        /// The product and licence mode observed after the build's reads is not the one observed
        /// before them.
        ModeChangedDuringBuild = "import_mode_changed_during_build",
        /// A statement build that only records skipped rows was given On Account approvals.
        SkipOnlyTakesNoApprovals = "skip_only_statement_takes_no_approvals",
        /// A statement build that only records skipped rows names a batch to amend.
        SkipOnlyCannotAmend = "skip_only_statement_cannot_amend",
        /// The batch to amend is not named by a valid batch id.
        AmendBatchIdInvalid = "import_amend_batch_id_invalid",
        /// The import journal holds no batch with the id the amendment names.
        AmendBatchNotFound = "import_amend_batch_not_found",
        /// The `on_account_approvals` argument is not a list of approvals, each with a hex
        /// digest.
        OnAccountApprovalInvalid = "on_account_approval_invalid",
        /// `post_import` would refuse the saved invoice's approval text for its layout.
        InvoiceReviewLayoutText = "invoice_review_layout_text",
        /// `post_import` would refuse the saved invoice's approval text for its format.
        InvoiceReviewFormatText = "invoice_review_format_text",
        /// `post_import` would refuse the saved invoice's approval text as too large.
        InvoiceReviewTooLarge = "invoice_review_too_large",
        /// `post_import` would refuse the saved Purchase's approval text as too large
        /// (#628): its reference is the supplier's bill number, which is not shortened.
        PurchaseReviewTooLarge = "purchase_review_too_large",
        /// The company's voucher mark could not be observed: the company read has no GUID, the
        /// mark read did not parse for a reason other than a book with no voucher, or the build's
        /// mark gave no master value. A verification's read of the mark refuses the same way.
        MarkUnobserved = "pre_import_mark_unobserved",
        /// The mark read found a company that has never held a voucher, so the build has no mark.
        EmptyBookFirstImport = "empty_book_first_import",
    }
}

failure_codes! {
    /// The refusals of the import tools' masters (`agent_import.rs`): `validate_masters`' request
    /// and report, and the ledger catalogue and group tree reads a build, a post and a
    /// verification make.
    pub(crate) enum ImportMastersCode {
        /// `validate_masters` was given no `ledgers` list, an empty one, or one holding a value
        /// that is not a string.
        LedgersRequired = "ledgers_required",
        /// The masters report gave fewer rows than the ledger names it was asked about.
        ReportIncomplete = "master_report_incomplete",
        /// The ledger catalogue's request could not be admitted, or its answer could not be used.
        LedgerExportInvalid = "ledger_export_invalid",
        /// The group tree's answer did not parse.
        GroupExportInvalid = "group_export_invalid",
    }
}

failure_codes! {
    /// The refusals of `verify_import` (`agent_import.rs`): a read-back it cannot attribute, a
    /// page it cannot serve from the persisted proof, a journal that moved while it read, and the
    /// verified baseline it keeps beside the proof.
    pub(crate) enum ImportVerifyCode {
        /// A voucher read back has an empty or repeated GUID, a repeated master id, or neither.
        IdentityInvalid = "import_verification_identity_invalid",
        /// A voucher read back carries more than one import marker, or two carry the same
        /// transaction id.
        TagAmbiguous = "import_verification_tag_ambiguous",
        /// A voucher read back carries an import marker whose transaction id is not valid.
        TagInvalid = "import_verification_tag_invalid",
        /// A page after the first was asked for without `proof_sha256`.
        PageRequiresProof = "verification_page_requires_proof",
        /// The persisted proof names another batch, or, for a later page, another company.
        ProofBatchMismatch = "verification_proof_batch_mismatch",
        /// The persisted proof is not the one the page's `proof_sha256` names: a newer
        /// verification replaced it.
        ProofChanged = "verification_proof_changed",
        /// The parts of a page that are never cut exceed the response byte limit.
        TooLargeToReport = "verification_too_large_to_report",
        /// The product and licence mode observed after the verification's reads is not the one
        /// observed before them.
        ModeChangedDuringRead = "verification_mode_changed_during_read",
        /// The batch's journal record moved since this verification read it, a rollback recorded
        /// since covers the batch, or its post-span verdict is already recorded.
        ConflictRetry = "import_verification_conflict_retry",
        /// The post-span verdict appended to the journal did not read back as the one written; a
        /// verification's report also names it when recording that verdict failed.
        BindingNotRecorded = "binding_not_recorded",
        /// The persisted proof could not be opened or read.
        ProofMissing = "verification_proof_missing",
        /// The persisted proof exceeds the size bound.
        ProofTooLarge = "verification_proof_too_large",
        /// The persisted proof does not hash to the digest its recorded name carries.
        ProofAltered = "verification_proof_altered",
        /// The persisted proof does not parse as JSON.
        ProofUnreadable = "verification_proof_unreadable",
        /// The batch's verified baseline files could not be read.
        BaselineUnreadable = "verified_baseline_unreadable",
        /// The verified baseline's addition could not be serialized.
        BaselineSerializationFailed = "verified_baseline_serialization_failed",
        /// The verified baseline's addition could not be written.
        BaselinePublishFailed = "verified_baseline_publish_failed",
    }
}

failure_codes! {
    /// The refusals of the import's own local files (`agent_import.rs`): the imports directory,
    /// the persisted XML, the admission lock, a post's check record and the journal's append.
    pub(crate) enum ImportFileCode {
        /// The XML file persisted for a batch could not be opened, its size read, or its bytes
        /// read.
        PersistedFileUnavailable = "import_persisted_file_unavailable",
        /// The XML file persisted for a batch exceeds the size bound.
        PersistedFileTooLarge = "import_persisted_file_too_large",
        /// The private imports directory could not be prepared.
        ImportsDirUnavailable = "imports_dir_unavailable",
        /// The imports directory, or an import file, could not be made private to the user.
        #[cfg_attr(not(unix), allow(dead_code))]
        FilePermissionsFailed = "import_file_permissions_failed",
        /// The import admission lock file could not be opened for a shared lock, or the endpoint's
        /// dispatch lease could not be taken (`endpoint_coordination`'s `Unavailable`).
        AdmissionLockUnavailable = "import_admission_lock_unavailable",
        /// Another holder has the endpoint's dispatch lease (`endpoint_coordination`'s `Busy`).
        AdmissionBusy = "import_admission_busy",
        /// The imports directory for a post's pending check record could not be prepared, or the
        /// record could not be written.
        PostMastersRecordUnavailable = "post_masters_record_unavailable",
        /// A failed journal append could not be cut back and synced.
        JournalRollbackFailed = "import_ledger_rollback_failed",
        /// A journal append failed; only a test seam gives this code now.
        #[cfg_attr(not(test), allow(dead_code))]
        JournalWriteFailed = "import_ledger_write_failed",
        /// The batch id is not one Bridge makes (`bridge-` and a UUID): it names no file or record.
        BatchIdentifierInvalid = "import_batch_identifier_invalid",
    }
}

failure_codes! {
    /// The refusals of `ledger_masters` itself (`agent_ledgers.rs`): an argument that needs
    /// fields=compliance, a pair of arguments not captured together, and a listing that cannot be
    /// read or filtered as asked.
    pub(crate) enum LedgerMastersCode {
        /// `as_of` was given without fields=compliance.
        AsOfRequiresCompliance = "ledger_masters_as_of_requires_compliance",
        /// `include_gst_details` was asked without fields=compliance.
        GstDetailsRequiresCompliance = "ledger_masters_gst_details_requires_compliance",
        /// `include_mailing_details` was asked without fields=compliance.
        MailingDetailsRequiresCompliance = "ledger_masters_mailing_details_requires_compliance",
        /// `include_mailing_details` and `include_gst_details` were asked together, a request not
        /// captured live.
        MailingDetailsWithGstDetailsNotCaptured =
            "ledger_masters_mailing_details_with_gst_details_not_captured",
        /// A group filter was asked of a listing that holds no group index.
        SnapshotGroupsMissing = "listing_snapshot_groups_missing",
        /// The ledger listing read was asked for a listing kind that is not a ledger listing.
        KindNotALedgerListing = "listing_kind_not_a_ledger_listing",
    }
}

failure_codes! {
    /// The refusals of the held listings that later pages are served from (`agent_ledgers.rs` and
    /// `agent_vouchers.rs`).
    pub(crate) enum ListingSnapshotCode {
        /// A later page that named its snapshot cannot be served from it: the book moved since the
        /// first page, or the snapshot is no longer held (its cause says which).
        Changed = "listing_snapshot_changed",
        /// The lock of the held listings or of the held voucher windows is poisoned, so a held
        /// listing cannot be read, held or dropped.
        StoreUnavailable = "listing_snapshot_store_unavailable",
    }
}

failure_codes! {
    /// `vouchers` refusals of an argument that needs the ledger entries a stock-line read does not
    /// return (#2016), one for each argument.
    pub(crate) enum StockLinesExcludesCode {
        Ledger = "voucher_stock_lines_excludes_ledger",
        Amount = "voucher_stock_lines_excludes_amount",
        SuspenseTagged = "voucher_stock_lines_excludes_suspense_tagged",
        SummariseBy = "voucher_stock_lines_excludes_summarise_by",
        BankAllocations = "voucher_stock_lines_excludes_bank_allocations",
        GoodsLines = "voucher_stock_lines_excludes_goods_lines",
        IncludeGstDetails = "voucher_stock_lines_excludes_include_gst_details",
        IncludeEInvoice = "voucher_stock_lines_excludes_include_e_invoice",
    }
}

failure_codes! {
    /// The refusals of `vouchers` itself (`agent_vouchers.rs`), and the reason its window is
    /// partial when it withholds a voucher.
    pub(crate) enum VoucherListingCode {
        /// A cost-centre summary met an entry whose allocations could not be read.
        SummaryCostCentreUnreadable = "summary_cost_centre_unreadable",
        /// A group summary met a ledger whose group chain could not be walked or that the ledger
        /// list does not hold.
        SummaryGroupUnresolved = "summary_group_unresolved",
        /// `voucher_type_guid` is not a GUID of this company.
        TypeGuidForeign = "voucher_type_guid_foreign",
        /// A group summary was asked of a book whose master mark is above the ledger-list bound.
        SummaryGroupBookTooLarge = "summary_group_book_too_large",
        /// The ledgers' group placements read after the window differ from those read before it.
        GroupSnapshotDrifted = "group_snapshot_drifted",
        /// A `voucher_type` name that selected nothing is carried by no voucher type in the book.
        UnknownVoucherType = "unknown_voucher_type",
        /// Not a refusal: the window withholds a voucher, so it is partial.
        VouchersWithheld = "vouchers_withheld",
        /// The book's voucher types read did not parse.
        TypeExportInvalid = "voucher_type_export_invalid",
    }
}

failure_codes! {
    /// The refusals of an amendment's lineage and proposal, before any voucher is read
    /// (`agent_import_amend.rs`).
    pub(crate) enum ImportAmendCode {
        /// No build of the lineage is its unamended original, or a build carries another identity.
        LineageInvalid = "import_amend_lineage_invalid",
        /// A build of the lineage was not made under the batch identity scheme.
        IdentitySchemeUnsupported = "import_amend_identity_scheme_unsupported",
        /// A build of the lineage was made for another Tally endpoint.
        EndpointMismatch = "import_amend_endpoint_mismatch",
        /// A build of the lineage was posted natively.
        NativelyPosted = "import_amend_natively_posted",
        /// A proposed transaction is in no build of the lineage.
        TxnNotInBatch = "import_amend_txn_not_in_batch",
        /// A proposed voucher's type differs from a recorded version's.
        VoucherTypeChanged = "import_amend_voucher_type_changed",
        /// A proposed voucher's number differs from a recorded version's.
        VoucherNumberChanged = "import_amend_voucher_number_changed",
        /// A proposed voucher's reference differs from a recorded version's.
        VoucherReferenceChanged = "import_amend_voucher_reference_changed",
    }
}

failure_codes! {
    /// The refusals of an import's verification read (`agent_import_verification.rs`), and the
    /// difference its read-back names for an invoice of a type the build does not qualify.
    pub(crate) enum ImportVerificationCode {
        /// The verification answer did not parse, and its envelope is not one the read admits.
        ProtocolInvalid = "import_verification_protocol_invalid",
        /// The verification answer did not parse within an admitted envelope, a row's core field,
        /// date, effective or reference date or accounting state was not admitted, or a row did not
        /// deserialise.
        ExportInvalid = "import_verification_export_invalid",
        /// A verification row's amount, or an amount the import's checks put in canonical form, is
        /// not a decimal.
        AmountInvalid = "import_verification_amount_invalid",
        /// A verification row's master ID was not admitted.
        MasterIdInvalid = "import_verification_master_id_invalid",
        /// An invoice of a type this build does not qualify is marked not confirmed, not read back.
        InvoiceTypeUnqualified = "invoice_type_unqualified",
    }
}

failure_codes! {
    /// The refusals of a `vouchers` type filter (`agent_voucher_type_class.rs`): a row whose type
    /// or class cannot be read as one state of the book, a selector that cannot be read one way,
    /// or a name that does not pick out exactly the types it names.
    pub(crate) enum VoucherTypeClassCode {
        /// A row carries some of the class elements but not all, or lacks its type's GUID, name,
        /// or reserved name.
        ClassMissing = "voucher_type_class_missing",
        /// A row's type GUID is empty or is not a master of the company read.
        Unresolved = "voucher_type_unresolved",
        /// A class element is neither `Yes` nor `No`, or a row's class is not a measured class.
        ClassInvalid = "voucher_type_class_invalid",
        /// A row answers `Yes` to more than one class, or its class disagrees with its type's
        /// reserved name.
        ClassContradictory = "voucher_type_class_contradictory",
        /// The `voucher_class` argument is not a measured class.
        ClassUnsupported = "voucher_class_unsupported",
        /// The `voucher_type` argument is empty.
        TypeInvalid = "voucher_type_invalid",
        /// More than one of `voucher_class`, `voucher_type_guid` and `voucher_type` was given.
        SelectorsConflict = "voucher_type_selectors_conflict",
        /// One type GUID came back with two names, reserved names or classes in one window.
        SnapshotInconsistent = "voucher_type_snapshot_inconsistent",
        /// A type name is also a class or reserved name, and the types named it are not exactly
        /// the types of that class or reserving that name.
        Ambiguous = "voucher_type_ambiguous",
    }
}

failure_codes! {
    /// Some refusals of a summary over a `vouchers` window (`agent_voucher_summary.rs`): an
    /// argument or a row it cannot summarise. The composed group and cost-centre codes are
    /// not here.
    pub(crate) enum VoucherSummaryCode {
        /// The `summarise_by` argument is not one of the groupings the summary admits.
        SummariseByInvalid = "summarise_by_invalid",
        /// An entry's cost-centre allocations under one category do not add up to its amount.
        CostCentreAllocationMismatch = "summary_cost_centre_allocation_mismatch",
        /// A row summarised by voucher type carries no voucher type.
        VoucherTypeMissing = "voucher_type_missing",
    }
}

failure_codes! {
    /// The refusals of the desktop's review of a selected Journal file
    /// (`agent_desktop_journal.rs`, `agent_desktop_journal_review.rs`): a file that cannot be
    /// read, is too large, or is not an exact copy of a batch this installation saved, and a file
    /// picker that failed.
    pub(crate) enum DesktopJournalCode {
        /// The selected file is larger than the review reads.
        SelectedFileTooLarge = "import_selected_file_too_large",
        /// No saved batch has the selected file's digest.
        SelectedFileNotFound = "import_selected_file_not_found",
        /// The selected file's bytes are not the saved batch's persisted file.
        SelectedFileNotExact = "import_selected_file_not_exact",
        /// The selected file could not be opened, its size read, or its bytes read.
        SelectedFileUnavailable = "import_selected_file_unavailable",
        /// The native file picker's task failed.
        FilePickerFailed = "file_picker_failed",
    }
}

failure_codes! {
    /// The refusals of the import's publication of a built file and of a verification's proof pair
    /// (`agent_import_persistence.rs`).
    pub(crate) enum ImportPublicationCode {
        /// The build's publication folder could not be made, a build whose journal append failed
        /// could not be undone, or a leftover build folder or marker still blocks the next
        /// admission.
        BuildRecoveryRequired = "import_publication_recovery_required",
        /// The proof's publication folder could not be made, could not be cleared after a step
        /// inside it failed, or a leftover proof folder or marker still blocks the next admission.
        ProofRecoveryRequired = "proof_publication_recovery_required",
        /// The proof's journal append failed and could not be cut back.
        ProofRollbackFailed = "proof_publication_rollback_failed",
        /// A file already holds the proof's name, and its bytes are not the proof's or could not be
        /// read.
        ProofFailed = "proof_publication_failed",
    }
}

failure_codes! {
    /// The refusal of an invoice's post whose masters moved since its build
    /// (`agent_import_invoice.rs`).
    pub(crate) enum InvoiceMastersCode {
        /// What the re-read observed of the invoice's masters differs from what the build recorded,
        /// or one of the two observed nothing.
        Changed = "import_invoice_masters_changed",
    }
}

failure_codes! {
    /// The differences an invoice's read-back names that are not one field of the voucher
    /// (`agent_import_invoice.rs`).
    pub(crate) enum InvoiceReadbackCode {
        /// The voucher carries no invoice detail with an observation of its masters, or, for the
        /// read-back's comparison, one naming no sales ledger.
        NotObserved = "invoice_not_observed",
        /// A leg read back has an amount or a side that could not be read.
        LegsUnreadable = "legs_unreadable",
        /// A sales line read back does not name both an HSN/SAC and the kind of master it came
        /// from.
        LineHsnUnresolved = "invoice_line_hsn_unresolved",
    }
}

failure_codes! {
    /// Why an answer to one of an invoice's reads could not be used
    /// (`agent_import_invoice_wire.rs`, `agent_import_invoice_hsn.rs`).
    pub(crate) enum InvoiceReadCode {
        /// The answer is not the XML its reader takes: it does not parse or close, has another shape,
        /// or lacks a value its reader needs or holds one it does not know.
        Malformed = "invoice_read_malformed",
        /// A field that is read once stands more than once in one row.
        FieldRepeated = "invoice_read_field_repeated",
        /// The answer states its status more than once, where the reader counts it; the readers of
        /// the ledger rates, the groups and the company do not count it.
        StatusRepeated = "invoice_read_status_repeated",
        /// The answer does not state success, or states its status twice in the one header that the
        /// readers of the ledger rates, the groups and the company look at.
        StatusNotSuccess = "invoice_read_status_not_success",
        /// The answer carries no collection.
        CollectionAbsent = "invoice_read_collection_absent",
        /// A voucher type row has no name.
        VoucherTypeRowUnnamed = "invoice_voucher_type_row_unnamed",
        /// A voucher type row has no GUID.
        VoucherTypeRowWithoutGuid = "invoice_voucher_type_row_without_guid",
        /// A voucher type's numbering series could not be read.
        VoucherTypeSeriesUnreadable = "invoice_voucher_type_series_unreadable",
        /// A voucher row does not say whether it belongs to the invoice's class.
        NumberClassUnread = "invoice_number_class_unread",
        /// A voucher row of a number read has no GUID.
        NumberRowGuidMissing = "invoice_number_row_guid_missing",
        /// Two voucher rows carry one GUID.
        NumberRowGuidRepeated = "invoice_number_row_guid_repeated",
        /// A leg read back names no ledger.
        LegUnnamed = "invoice_readback_leg_unnamed",
        /// A leg read back has no amount.
        LegWithoutAmount = "invoice_readback_leg_without_amount",
        /// The ledger rates listing holds no ledger.
        LedgerRatesListingEmpty = "invoice_ledger_rates_listing_empty",
        /// A row of the ledger rates listing does not carry the checked company's GUID.
        LedgerRatesCompanyMismatch = "invoice_ledger_rates_company_mismatch",
        /// A row of the ledger rates listing has no name.
        LedgerRatesRowUnnamed = "invoice_ledger_rates_row_unnamed",
        /// A rate of a ledger the invoice names has no duty head element; an empty one is read.
        LedgerRatesHeadUnnamed = "invoice_ledger_rates_head_unnamed",
        /// Two rows of the ledger rates listing carry the name of one ledger the invoice names.
        LedgerRatesNameRepeated = "invoice_ledger_rates_name_repeated",
        /// The groups' HSN/SAC listing holds no group.
        GroupHsnListingEmpty = "invoice_group_hsn_listing_empty",
        /// A row of the groups' HSN/SAC listing does not carry the checked company's GUID.
        GroupHsnCompanyMismatch = "invoice_group_hsn_company_mismatch",
        /// A row of the groups' HSN/SAC listing has no name.
        GroupHsnRowUnnamed = "invoice_group_hsn_row_unnamed",
        /// Two rows of the groups' HSN/SAC listing carry one name.
        GroupHsnNameRepeated = "invoice_group_hsn_name_repeated",
        /// The company answer holds no company, or more than one.
        CompanyObjectAbsent = "invoice_company_object_absent",
        /// The company answer does not carry the checked company's GUID.
        CompanyObjectMismatch = "invoice_company_object_mismatch",
        /// The company's tax unit answer holds no unit, not even the default one.
        CompanyRegistrationUnread = "invoice_company_registration_unread",
        /// A tax unit row has no GUID.
        TaxUnitWithoutGuid = "invoice_tax_unit_without_guid",
    }
}

failure_codes! {
    /// Why an invoice's judge could not go on, apart from an answer it could not use
    /// (`agent_import_invoice.rs`).
    pub(crate) enum InvoiceJudgeCode {
        /// The judge's own plan does not hold: the answers in hand are not the ones it asks for, a
        /// read it needs cannot be made, its reads ended with no evidence, or the voucher has no
        /// invoice class or no months to read, which it was built to have.
        PlanInconsistent = "invoice_read_plan_inconsistent",
        /// The number control cannot be used: the journal's record of it could not be read or its
        /// lock not taken, there is none to read, its date lies in no financial year, or its number
        /// is not one Bridge takes.
        NumberControlUnreadable = "invoice_number_control_unreadable",
        /// The journal's record of a stopped invoice could not be read, or its lock not taken.
        StopUnreadable = "invoice_stop_unreadable",
        /// A request the judge planned is not an admitted read (`tally::agent_read_request`).
        DispatchForbidden = "agent_write_dispatch_forbidden",
    }
}

failure_codes! {
    /// Why an invoice or a note is refused, and the codes a purchase shares with them
    /// (`agent_import_invoice.rs` and its scope and HSN parts).
    pub(crate) enum InvoiceRefusalCode {
        /// The book's voucher mark is over the most the invoice reads take; the detail is the mark.
        BookTooManyVouchers = "invoice_book_too_many_vouchers",
        /// Tally gave no voucher mark, so the size of the book is not known.
        BookSizeUnknown = "invoice_book_size_unknown",
        /// The rate listing returned no GST row for a sales ledger, or did not return the ledger.
        SalesLedgerRateUnknown = "invoice_sales_ledger_rate_unknown",
        /// A sales ledger has more than one GST row.
        SalesLedgerRateHistoryUnmeasured = "invoice_sales_ledger_rate_history_unmeasured",
        /// A sales ledger's GST row has no valid date on or before the invoice's.
        SalesLedgerRateNotInForce = "invoice_sales_ledger_rate_not_in_force",
        /// A sales ledger's GST row holds elements, or cess heads, in a shape the lab did not read.
        SalesLedgerRateShapeUnmeasured = "invoice_sales_ledger_rate_shape_unmeasured",
        /// A sales ledger's taxability is not "Taxable".
        SalesLedgerNotTaxable = "invoice_sales_ledger_not_taxable",
        /// A sales ledger's rate does not come from the ledger itself ("Specify Details Here").
        SalesLedgerRateNotLedgerSpecified = "invoice_sales_ledger_rate_not_ledger_specified",
        /// A sales ledger's rates are not one block for all states.
        SalesLedgerRateStateWiseUnmeasured = "invoice_sales_ledger_rate_state_wise_unmeasured",
        /// A CGST, state tax or IGST head is repeated, missing, not valued on value or unreadable,
        /// or a head is none Bridge knows.
        SalesLedgerRateHeadsUnreadable = "invoice_sales_ledger_rate_heads_unreadable",
        /// A sales ledger's CGST and state tax rates differ.
        SalesLedgerRateHeadsUnequal = "invoice_sales_ledger_rate_heads_unequal",
        /// A sales ledger's IGST rate is not twice its state tax rate.
        SalesLedgerRateIgstNotTwiceState = "invoice_sales_ledger_rate_igst_not_twice_state",
        /// A sales ledger's IGST rate is not a GST slab.
        SalesLedgerRateNotASlab = "invoice_sales_ledger_rate_not_a_slab",
        /// A sales ledger's rate is a slab the lab did not measure.
        SalesLedgerRateNotMeasured = "invoice_sales_ledger_rate_not_measured",
        /// A sales ledger has a cess head with a rate or a valuation other than the measured one.
        CessRateNotSupported = "invoice_cess_rate_not_supported",
        /// The invoice's sales ledgers do not all give one rate.
        SalesLedgersRatesDiffer = "invoice_sales_ledgers_rates_differ",
        /// No HSN or SAC stands on a sales ledger or its groups, and the company holds only the
        /// empty placeholder.
        SalesLedgerHsnUnresolved = "invoice_sales_ledger_hsn_unresolved",
        /// The HSN or SAC cannot be settled: a row, source, date, group chain, length or company
        /// setting is unreadable, missing or not a measured one.
        SalesLedgerHsnSourceNotMeasured = "invoice_sales_ledger_hsn_source_not_measured",
        /// A tax ledger's own rate is not the one the sales ledgers give.
        TaxLedgerRateMismatch = "invoice_tax_ledger_rate_mismatch",
        /// A tax ledger's rounding method or limit is not the measured one, or was not returned.
        TaxLedgerRoundingUnsupported = "invoice_tax_ledger_rounding_unsupported",
        /// A tax ledger's GST rows carry a rate, or a shape the lab did not read.
        TaxLedgerGstRateUnmeasured = "invoice_tax_ledger_gst_rate_unmeasured",
        /// A tax ledger's duty head is none of CGST, state tax, IGST and cess.
        TaxLedgerHeadUnknown = "invoice_tax_ledger_head_unknown",
        /// The rate listing did not return a tax ledger.
        TaxLedgerRateUnknown = "invoice_tax_ledger_rate_unknown",
        /// A tax entered is not the tax worked out; the detail names the head and both figures.
        TaxHeadNotExpected = "invoice_tax_head_not_expected",
        /// A line's tax is not a whole paisa, at a rate whose rounding the lab did not measure.
        TaxRoundingUnmeasured = "invoice_tax_rounding_unmeasured",
        /// An amount cannot be read as paise, or a sum of amounts does not fit.
        AmountInvalid = "invoice_amount_invalid",
        /// A sales invoice's customer leg is a credit.
        PartyMustBeDebit = "invoice_party_must_be_debit",
        /// A sales invoice's sales leg is a debit.
        SalesMustBeCredit = "invoice_sales_must_be_credit",
        /// A sales invoice's tax leg is a debit.
        TaxMustBeCredit = "invoice_tax_must_be_credit",
        /// A credit note's customer leg is a debit.
        NotePartyMustBeCredit = "note_party_must_be_credit",
        /// A credit note's sales leg is a credit.
        NoteSalesMustBeDebit = "note_sales_must_be_debit",
        /// A credit note's tax leg is a credit.
        NoteTaxMustBeDebit = "note_tax_must_be_debit",
        /// A debit note's customer leg is a credit.
        NotePartyMustBeDebit = "note_party_must_be_debit",
        /// A debit note's sales leg is a debit.
        NoteSalesMustBeCredit = "note_sales_must_be_credit",
        /// A debit note's tax leg is a debit.
        NoteTaxMustBeCredit = "note_tax_must_be_credit",
        /// A ledger the invoice names is missing from what was read, or stands there more than
        /// once.
        LedgerNotObserved = "invoice_ledger_not_observed",
        /// A ledger's groups could not be followed to the top, or none stands above it.
        LedgerGroupUnresolved = "invoice_ledger_group_unresolved",
        /// A ledger stands under none of the groups an invoice's legs have.
        LedgerRoleUnknown = "invoice_ledger_role_unknown",
        /// More than one leg is a party's.
        MoreThanOneParty = "invoice_more_than_one_party",
        /// No leg is a party's, or no leg but the round-off is on the party's side.
        PartyMissing = "invoice_party_missing",
        /// No leg is a sales ledger's.
        NeedsASalesLedger = "invoice_needs_a_sales_ledger",
        /// There is no CGST leg, or more than one.
        NeedsExactlyOneCgstLedger = "invoice_needs_exactly_one_cgst_ledger",
        /// There is no state tax leg, or more than one.
        NeedsExactlyOneStateTaxLedger = "invoice_needs_exactly_one_state_tax_ledger",
        /// The invoice has more sales lines than Bridge takes.
        TooManySalesLines = "invoice_too_many_sales_lines",
        /// A leg is an IGST ledger's.
        IgstNotSupported = "invoice_igst_not_supported",
        /// A leg is a cess ledger's.
        CessNotSupported = "invoice_cess_not_supported",
        /// The place of supply is not the company's own state.
        PlaceOfSupplyNotCompanyState = "invoice_place_of_supply_not_company_state",
        /// The round-off ledger stands under neither Indirect Expenses nor Indirect Incomes.
        RoundOffLedgerGroup = "invoice_round_off_ledger_group",
        /// The rate listing did not return the round-off ledger.
        RoundOffLedgerGstUnknown = "invoice_round_off_ledger_gst_unknown",
        /// The round-off ledger has no GST row.
        RoundOffLedgerGstRowAbsent = "invoice_round_off_ledger_gst_row_absent",
        /// The round-off ledger has a GST row that is not empty, or several rows.
        RoundOffLedgerGstRow = "invoice_round_off_ledger_gst_row",
        /// The round-off ledger's own rate, rounding limit or method is not the measured one.
        RoundOffLedgerTaxFields = "invoice_round_off_ledger_tax_fields",
        /// The round-off is one rupee or more.
        RoundOffTooLarge = "invoice_round_off_too_large",
        /// The party's amount is not the sum of the other legs.
        PartyAmountDoesNotClose = "invoice_party_amount_does_not_close",
        /// The party has a GSTIN in force, and its reported GST registration type is not Regular.
        PartyNotRegular = "invoice_party_not_regular",
        /// The sources of the party's GSTIN disagree, or do not settle it.
        PartyGstinUnsettled = "invoice_party_gstin_unsettled",
        /// Tally did not report the party's GST registration.
        PartyRegistrationNotReported = "invoice_party_registration_not_reported",
        /// No entry of the party's GST registration is in force on the invoice's date.
        PartyRegistrationNotInForce = "invoice_party_registration_not_in_force",
        /// Tally did not report the party's GST registration type.
        PartyRegistrationTypeNotReported = "invoice_party_registration_type_not_reported",
        /// The party's GSTIN is not a valid one.
        PartyGstinInvalid = "invoice_party_gstin_invalid",
        /// The party's entry in force names no GSTIN, and its reported type is not an unregistered
        /// one.
        PartyGstinMissing = "invoice_party_gstin_missing",
        /// The party's GSTIN is the company's own.
        PartyGstinIsCompanyOwn = "invoice_party_gstin_is_company_own",
        /// The party's GSTIN is of another state than the place of supply.
        PlaceOfSupplyNotPartyState = "invoice_place_of_supply_not_party_state",
        /// Whether the party's ledger keeps bill-wise details is not known.
        PartyBillWiseUnknown = "invoice_party_bill_wise_unknown",
        /// The party's bill-wise setting is not one this invoice can be posted with.
        PartyBillWiseNotSupported = "invoice_party_bill_wise_not_supported",
        /// GST is off in the company.
        CompanyGstOff = "invoice_company_gst_off",
        /// Tally did not state whether GST is on in the company.
        CompanyGstUnstated = "invoice_company_gst_unstated",
        /// The invoice's number is already used in the year's vouchers.
        NumberAlreadyUsed = "invoice_number_already_used",
        /// The invoice's number is already used by a voucher that has an IRN.
        NumberAlreadyUsedWithIrn = "invoice_number_already_used_with_irn",
        /// The invoice verified as posted that the number control looks for is not in the answer.
        NumberControlMissing = "invoice_number_control_missing",
        /// An invoice of this class (a sale, a credit note, a debit note or a purchase) stands as
        /// sent, none of the class is verified as posted, and the book is not known to be empty.
        NumberControlUnavailable = "invoice_number_control_unavailable",
        /// A ledger's GUID holds a character the read's filter cannot name.
        LedgerGuidUnnameable = "invoice_ledger_guid_unnameable",
        /// A ledger has no parent, or one the ledger catalogue could not carry.
        LedgerParentUnnameable = "invoice_ledger_parent_unnameable",
        /// The read of the invoice's ledgers cannot be planned; the detail is the planner's reason.
        LedgerScopeUnplannable = "invoice_ledger_scope_unplannable",
        /// The rate answer's rows are not the ledgers the read asked for.
        LedgerRatesRowsDiffer = "invoice_ledger_rates_rows_differ",
        /// The compliance listing's rows are not the ledgers the read asked for.
        LedgerListingRowsDiffer = "invoice_ledger_listing_rows_differ",
        /// The invoice a note names as its original is not in the book.
        NoteOriginalInvoiceNotInBook = "note_original_invoice_not_in_book",
        /// The invoice a note names as its original is cancelled.
        NoteOriginalInvoiceCancelled = "note_original_invoice_cancelled",
        /// A note's customer has a GSTIN in force.
        NoteRegisteredCustomerNotSupported = "note_registered_customer_not_supported",
    }
}

failure_codes! {
    /// Why a purchase is refused, where the reason or its next step is not a sale's
    /// (`agent_import_invoice.rs`): `PURCHASE_CODES` there pairs each `InvoiceRefusalCode` a purchase
    /// words differently with its code here.
    pub(crate) enum PurchaseRefusalCode {
        /// A purchase's supplier leg is a debit.
        PartyMustBeCredit = "purchase_party_must_be_credit",
        /// A purchase's purchase leg is a credit.
        LineMustBeDebit = "purchase_line_must_be_debit",
        /// A purchase's input tax leg is a credit.
        TaxMustBeDebit = "purchase_tax_must_be_debit",
        /// The supplier's GSTIN is of another state.
        SupplierOtherState = "purchase_supplier_other_state",
        /// The supplier is not registered for GST.
        SupplierUnregistered = "purchase_supplier_unregistered",
        /// The supplier's bill is already booked; the detail names the voucher that holds it.
        SupplierBillAlreadyBooked = "purchase_supplier_bill_already_booked",
        /// The supplier's bill may already be booked; the detail names the voucher that may hold
        /// it.
        SupplierBillPossiblyBooked = "purchase_supplier_bill_possibly_booked",
        /// A month's supplier bills could not be checked; the detail gives the month and the
        /// reason.
        SupplierBillsNotChecked = "purchase_supplier_bills_not_checked",
        /// `InvoiceRefusalCode::PartyMissing`, for a purchase.
        SupplierMissing = "purchase_supplier_missing",
        /// `InvoiceRefusalCode::NeedsASalesLedger`, for a purchase.
        NeedsAPurchaseLedger = "purchase_needs_a_purchase_ledger",
        /// `InvoiceRefusalCode::TooManySalesLines`, for a purchase.
        TooManyPurchaseLines = "purchase_too_many_purchase_lines",
        /// `InvoiceRefusalCode::PartyNotRegular`, for a purchase.
        SupplierNotRegular = "purchase_supplier_not_regular",
        /// `InvoiceRefusalCode::PartyBillWiseNotSupported`, for a purchase.
        SupplierBillWiseNotSupported = "purchase_supplier_bill_wise_not_supported",
        /// `InvoiceRefusalCode::PartyBillWiseUnknown`, for a purchase.
        SupplierBillWiseUnknown = "purchase_supplier_bill_wise_unknown",
        /// `InvoiceRefusalCode::PartyGstinIsCompanyOwn`, for a purchase.
        SupplierGstinIsCompanyOwn = "purchase_supplier_gstin_is_company_own",
        /// `InvoiceRefusalCode::PartyRegistrationNotInForce`, for a purchase.
        SupplierRegistrationNotInForce = "purchase_supplier_registration_not_in_force",
        /// `InvoiceRefusalCode::PartyRegistrationTypeNotReported`, for a purchase.
        SupplierRegistrationTypeNotReported = "purchase_supplier_registration_type_not_reported",
        /// `InvoiceRefusalCode::CompanyGstOff`, for a purchase.
        CompanyGstOff = "purchase_company_gst_off",
        /// `InvoiceRefusalCode::NumberAlreadyUsed`, for a purchase.
        NumberAlreadyUsed = "purchase_number_already_used",
        /// `InvoiceRefusalCode::NumberAlreadyUsedWithIrn`, for a purchase.
        NumberAlreadyUsedWithIrn = "purchase_number_already_used_with_irn",
        /// `InvoiceRefusalCode::NumberControlMissing`, for a purchase.
        NumberControlMissing = "purchase_number_control_missing",
        /// `InvoiceRefusalCode::SalesLedgerRateUnknown`, for a purchase.
        LedgerRateUnknown = "purchase_ledger_rate_unknown",
        /// `InvoiceRefusalCode::SalesLedgerRateHistoryUnmeasured`, for a purchase.
        LedgerRateHistoryUnmeasured = "purchase_ledger_rate_history_unmeasured",
        /// `InvoiceRefusalCode::SalesLedgerRateNotInForce`, for a purchase.
        LedgerRateNotInForce = "purchase_ledger_rate_not_in_force",
        /// `InvoiceRefusalCode::SalesLedgerRateShapeUnmeasured`, for a purchase.
        LedgerRateShapeUnmeasured = "purchase_ledger_rate_shape_unmeasured",
        /// `InvoiceRefusalCode::SalesLedgerNotTaxable`, for a purchase.
        LedgerNotTaxable = "purchase_ledger_not_taxable",
        /// `InvoiceRefusalCode::SalesLedgerRateNotLedgerSpecified`, for a purchase.
        LedgerRateNotLedgerSpecified = "purchase_ledger_rate_not_ledger_specified",
        /// `InvoiceRefusalCode::SalesLedgerRateStateWiseUnmeasured`, for a purchase.
        LedgerRateStateWiseUnmeasured = "purchase_ledger_rate_state_wise_unmeasured",
        /// `InvoiceRefusalCode::SalesLedgerRateHeadsUnreadable`, for a purchase.
        LedgerRateHeadsUnreadable = "purchase_ledger_rate_heads_unreadable",
        /// `InvoiceRefusalCode::SalesLedgerRateHeadsUnequal`, for a purchase.
        LedgerRateHeadsUnequal = "purchase_ledger_rate_heads_unequal",
        /// `InvoiceRefusalCode::SalesLedgerRateIgstNotTwiceState`, for a purchase.
        LedgerRateIgstNotTwiceState = "purchase_ledger_rate_igst_not_twice_state",
        /// `InvoiceRefusalCode::SalesLedgerRateNotASlab`, for a purchase.
        LedgerRateNotASlab = "purchase_ledger_rate_not_a_slab",
        /// `InvoiceRefusalCode::SalesLedgerRateNotMeasured`, for a purchase.
        LedgerRateNotMeasured = "purchase_ledger_rate_not_measured",
        /// `InvoiceRefusalCode::SalesLedgersRatesDiffer`, for a purchase.
        LedgersRatesDiffer = "purchase_ledgers_rates_differ",
        /// `InvoiceRefusalCode::SalesLedgerHsnUnresolved`, for a purchase.
        LedgerHsnUnresolved = "purchase_ledger_hsn_unresolved",
        /// `InvoiceRefusalCode::SalesLedgerHsnSourceNotMeasured`, for a purchase.
        LedgerHsnSourceNotMeasured = "purchase_ledger_hsn_source_not_measured",
    }
}

failure_codes! {
    /// Why the invoice's voucher type cannot be used (`agent_import_invoice_wire.rs`).
    pub(crate) enum InvoiceVoucherTypeCode {
        /// The company has no voucher type of that name.
        NotFound = "invoice_voucher_type_not_found",
        /// More than one voucher type has that name.
        NameAmbiguous = "invoice_voucher_type_name_ambiguous",
        /// The type's parents lead back to one already met.
        ChainCycles = "invoice_voucher_type_chain_cycles",
        /// A parent of the type is not among the company's voucher types.
        ParentMissing = "invoice_voucher_type_parent_missing",
        /// More than one voucher type has the parent's name.
        ParentAmbiguous = "invoice_voucher_type_parent_ambiguous",
        /// The type is not of the invoice's class.
        WrongClass = "invoice_voucher_type_wrong_class",
        /// The type's GUID is not one Bridge can use.
        GuidUnusable = "invoice_voucher_type_guid_unusable",
        /// The type's manual series is not set to prevent duplicate numbers.
        DuplicatesAllowed = "invoice_voucher_type_duplicates_allowed",
        /// The type has no numbering series.
        SeriesMissing = "invoice_voucher_type_series_missing",
        /// The type's series does not number manually.
        NumberingNotManual = "invoice_voucher_type_numbering_not_manual",
        /// The type has more than one numbering series.
        SeveralSeries = "invoice_voucher_type_several_series",
    }
}

failure_codes! {
    /// Why the company's own GST registration does not settle an invoice
    /// (`agent_import_invoice_wire.rs`).
    pub(crate) enum InvoiceCompanyRegistrationCode {
        /// A tax unit's GUID is not the company's.
        Unbound = "invoice_company_registration_unbound",
        /// A tax unit's GST details disagree, repeat a date, hold a GSTIN that is not valid, or
        /// record an earlier GSTIN.
        Inconsistent = "invoice_company_registration_inconsistent",
        /// A dated row lacks its date, state, type or active flag, or holds an invalid one.
        Incomplete = "invoice_company_registration_incomplete",
        /// The company has no GST registration.
        Absent = "invoice_company_registration_absent",
        /// The company's GST registration is not active.
        Inactive = "invoice_company_registration_inactive",
        /// The company's GST registration starts after the invoice's date.
        NotYetInForce = "invoice_company_registration_not_yet_in_force",
        /// More than one GST registration of the company is in force.
        Ambiguous = "invoice_company_registration_ambiguous",
        /// The company's GST registration type is not Regular.
        NotRegular = "invoice_company_registration_not_regular",
    }
}

failure_codes! {
    /// The refusal of a ledger name that reads as a masked one (`agent_ledger_candidates.rs`).
    pub(crate) enum LedgerNameCode {
        /// The name is not a ledger's exact spelling, and carries the mask mark or, under masking,
        /// reads like another ledger's masked form.
        Masked = "ledger_name_masked",
    }
}

failure_codes! {
    /// The company tools' own codes (`agent_company.rs`): the reason `status` gives when the
    /// loaded-company list is not established, and the refusals of the company a read names.
    pub(crate) enum CompanyCode {
        /// Not a tool failure: `status` gives it as its `refusal_reason` and evidence reason when
        /// the loaded-company list was not established and the probe gave no reason of its own.
        ListNotEstablished = "company_list_not_established",
        /// The company GUID is blank.
        GuidRequired = "company_guid_required",
        /// No listed company carries the GUID, or none matches the identity read for it.
        IdentityNotFound = "company_identity_not_found",
        /// More than one listed company carries the GUID, or matches the identity read for it.
        IdentityAmbiguous = "company_identity_ambiguous",
        /// A company GUID, requested or listed, is not a native company GUID.
        GuidInvalid = "company_guid_invalid",
    }
}

failure_codes! {
    /// The refusals of a company's change-mark read (`agent_company_checkpoint.rs`).
    pub(crate) enum CompanyCheckpointCode {
        /// More than one row carries the requested company's GUID.
        HighWaterIdentityAmbiguous = "company_high_water_identity_ambiguous",
        /// No row carries the requested company's GUID.
        HighWaterIdentityAbsent = "company_high_water_identity_absent",
        /// A loaded company's row has no name.
        MarksNameAbsent = "company_marks_name_absent",
        /// A loaded company's row has no GUID.
        MarksGuidAbsent = "company_marks_guid_absent",
        /// The company's row has no master AlterID (`ALTMSTID`).
        MasterCheckpointNotObserved = "master_checkpoint_not_observed",
        /// The company's master AlterID (`ALTMSTID`) is not a whole number.
        MasterCheckpointInvalid = "master_checkpoint_invalid",
        /// The company's row has no voucher AlterID (`ALTVCHID`): with the master axis observed,
        /// a company that has never held a voucher.
        VoucherCheckpointNotObserved = "voucher_checkpoint_not_observed",
    }
}

failure_codes! {
    /// The errors of the MCP session itself (`agent_protocol.rs`): a request refused before any
    /// tool runs, or a standard stream that cannot be read or written.
    pub(crate) enum ProtocolCode {
        /// `initialize` was sent again after it had succeeded.
        AlreadyInitialized = "already_initialized",
        /// `initialize` names no protocol version.
        InitializeProtocolVersionRequired = "initialize_protocol_version_required",
        /// A request other than `ping` came before `initialize`.
        InitializeRequired = "initialize_required",
        /// `tools/call` names no tool.
        ToolNameRequired = "tool_name_required",
        /// The server has no method of the requested name.
        MethodNotFound = "method_not_found",
        /// Standard input could not be read.
        StdioReadFailed = "stdio_read_failed",
        /// A response could not be written to standard output.
        StdioWriteFailed = "stdio_write_failed",
        /// Standard output could not be flushed after a response.
        StdioFlushFailed = "stdio_flush_failed",
        /// The client closed standard input while a post was running.
        StdioClientDisconnected = "stdio_client_disconnected",
        /// Too many requests were already waiting behind the call in flight.
        StdioPendingRequestsExceeded = "stdio_pending_requests_exceeded",
        /// A request frame is over its size limit.
        RequestTooLarge = "request_too_large",
        /// A request's id is too long to be repeated in a refusal under the response limit.
        RequestIdTooLarge = "request_id_too_large",
    }
}

failure_codes! {
    /// The refusal of a response over its size limit (`agent_responses.rs`).
    pub(crate) enum AgentResponseCode {
        /// The response is over its size limit and could not be trimmed to fit.
        TooLarge = "agent_response_too_large",
    }
}

#[cfg(feature = "lab-writes")]
failure_codes! {
    /// The refusals of the lab writer tools (`agent_lab_import.rs`) beyond their masters checks.
    pub(crate) enum LabImportCode {
        /// The `book_path` file could not be read.
        BookPathUnreadable = "book_path_unreadable",
        /// The `book_path` file is not JSON.
        BookPathInvalidJson = "book_path_invalid_json",
        /// The lab's target company is not the company GUID requested.
        TargetCompanyMismatch = "lab_target_company_mismatch",
        /// A requested master is the root group, has a blank name, or is in the target company
        /// with a difference from the book that no Alter reconciles.
        MasterAlreadyExists = "lab_master_already_exists",
        /// Tally's answer to a lab import did not parse as an import outcome.
        ResponseInvalid = "lab_import_response_invalid",
        /// An inventory line has no stock item.
        InventoryStockItemRequired = "lab_inventory_stock_item_required",
        /// An inventory line has no amount.
        InventoryAmountRequired = "lab_inventory_amount_required",
        /// An invoice has no party.
        InvoicePartyRequired = "lab_invoice_party_required",
        /// Some, but not all, of a batch's vouchers were found already in the target company.
        BatchPartiallyVerifiedUncertain = "lab_batch_partially_verified_uncertain",
    }
}

failure_codes! {
    /// The refusals of an `outstandings` party detail before its bill report is read: a request
    /// whose party, detail and reference do not go together, or a party name the `open_bills`
    /// detail does not send (`agent_party_bills.rs`).
    pub(crate) enum OutstandingsDetailCode {
        /// The party's ledger name is not one the detail sends; the cause says why.
        PartyNameNotAdmitted = "party_name_not_admitted",
        /// A detail was asked for without a party.
        DetailRequiresParty = "detail_requires_party",
        /// A bill reference was given without the `bill_trail` detail.
        ReferenceRequiresBillTrail = "reference_requires_bill_trail",
    }
}

failure_codes! {
    /// The refusals of a stock read's `as_of` before any request: a date that is not the last day
    /// of a month. Only `stock_by_godown`'s and `stock_by_batch`'s refusals are declared here so
    /// far.
    pub(crate) enum StockAsOfCode {
        /// `stock_by_godown`'s `as_of` is not the last day of a month.
        GodownNotMeasured = "stock_by_godown_as_of_not_measured",
        /// `stock_by_batch`'s `as_of` is not the last day of a month.
        BatchNotMeasured = "stock_by_batch_as_of_not_measured",
    }
}

failure_codes! {
    /// Two refusals of an `outstandings` party detail (`agent_outstandings.rs`,
    /// `agent_bill_trail.rs`). The detail's other refusals are not declared here.
    pub(crate) enum PartyDetailReadCode {
        /// The company has no books-from date, so the detail's voucher window has no start.
        TrailBooksFromMissing = "trail_books_from_missing",
        /// The party detail needs a complete bills read, and that read is partial or has ledgers
        /// set aside. The read's own partial reason is kept beside it.
        RequiresCompleteRead = "detail_requires_a_complete_read",
    }
}

failure_codes! {
    /// The reasons a `company_features` or `gst_uncertain_vouchers` answer gives when it is
    /// partial (`agent_company_features.rs`, `agent_gst_uncertain.rs`). Neither is a refusal.
    pub(crate) enum PartialReasonCode {
        /// A partial-evidence reason, not a refusal: Tally did not report a company setting.
        CompanyFeaturesSettingNotReported = "company_features_setting_not_reported",
        /// A partial-evidence reason, not a refusal: at least one voucher of the window is unread
        /// (its flags, or a listed voucher's party or amount, were not read).
        GstUncertainVoucherUnread = "gst_uncertain_voucher_unread",
    }
}

failure_codes! {
    /// The refusals of the bank-statement parse and proposals-loading tools.
    /// `build_import_xml` also refuses a malformed `withdraw_skips` with `ArgumentSchemaInvalid`.
    pub(crate) enum BankStatementCode {
        /// The blocking statement parse task failed.
        TaskFailed = "statement_task_failed",
        /// A bank whose statements print control totals was not given both.
        ControlTotalsRequired = "statement_control_totals_required",
        /// The statement window's `from` is after its `to`.
        ReversedDateWindow = "statement_reversed_date_window",
        /// The password file could not be read.
        PasswordFileUnreadable = "statement_password_file_unreadable",
        /// The password file is not private to the user.
        PasswordFilePermissions = "statement_password_file_permissions",
        /// The password file exceeds the size bound.
        PasswordFileTooLarge = "statement_password_file_too_large",
        /// The password file is not UTF-8.
        PasswordFileNotUtf8 = "statement_password_file_not_utf8",
        /// The statement file could not be read.
        FileUnreadable = "statement_file_unreadable",
        /// The statement file exceeds the reader's size bound.
        FileTooLarge = "statement_file_too_large",
        /// The test-only PDF engine setting is not an absolute path.
        #[cfg_attr(not(test), allow(dead_code))]
        PdfEngineSettingInvalid = "statement_pdf_engine_setting_invalid",
        /// The PDF engine's location could not be established.
        PdfEngineUnavailable = "statement_pdf_engine_unavailable",
        /// The private proposals directory could not be prepared.
        ProposalsDirectoryUnavailable = "statement_proposals_directory_unavailable",
        /// The proposals document could not be serialized.
        ProposalsSerializationFailed = "statement_proposals_serialization_failed",
        /// The private proposals file could not be written.
        ProposalsWriteFailed = "statement_proposals_write_failed",
        /// No proposals SHA-256 was given.
        ProposalsSha256Required = "proposals_sha256_required",
        /// No proposals file with the requested id exists.
        ProposalsNotFound = "proposals_not_found",
        /// The proposals file could not be read.
        ProposalsFileUnreadable = "proposals_file_unreadable",
        /// The proposals file exceeds the size bound.
        ProposalsFileTooLarge = "proposals_file_too_large",
        /// The proposals file's hash differs from the digest the parse returned.
        ProposalsChanged = "proposals_changed",
        /// The tool arguments are not an object, or a build's `withdraw_skips` is not a list of
        /// distinct statement row ids no longer than a build can hold.
        ArgumentSchemaInvalid = "argument_schema_invalid",
        /// Both a proposals id and inline vouchers were given.
        ProposalsIdWithVouchers = "proposals_id_with_vouchers",
        /// A cash line still needs an answer.
        CashQuestionsOpen = "cash_questions_open",
        /// The legacy proposals file lacks facts needed for its transfers.
        ProposalsLegacy = "proposals_legacy",
        /// Control figures were supplied although this file is their source.
        ControlFiguresWithThisFile = "statement_control_figures_with_this_file",
        /// The selected control source requires opening and closing figures.
        ControlFiguresRequired = "statement_control_figures_required",
    }
}

failure_codes! {
    /// The refusals of the import journal's readers and writers.
    pub(crate) enum ImportLedgerCode {
        /// A journal record or its place in the journal is invalid.
        Invalid = "import_ledger_invalid",
        /// A batch line's ledger binding is one no build writes.
        BindingMismatch = "import_ledger_binding_mismatch",
        /// One persisted request digest names more than one batch.
        BatchDigestAmbiguous = "import_batch_digest_ambiguous",
        /// The journal's bytes could not be read.
        Unavailable = "import_ledger_unavailable",
        /// A batch has more than one dispatch intent.
        DuplicateDispatch = "import_ledger_duplicate_dispatch",
        /// A journal record could not be serialized.
        SerializationFailed = "import_ledger_serialization_failed",
        /// A journal record exceeds the byte bound.
        RecordTooLarge = "import_ledger_record_too_large",
    }
}

failure_codes! {
    /// The refusals of the masters journal's readers and writers (`agent_master_ledger.rs`).
    pub(crate) enum MasterJournalCode {
        /// The journal could not be opened, read, locked or written.
        Unavailable = "master_ledger_unavailable",
        /// A journal record exceeds the byte bound.
        RecordTooLarge = "master_ledger_record_too_large",
        /// A journal record could not be serialized.
        SerializationFailed = "master_ledger_serialization_failed",
        /// An append failed and the journal could not be cut back to its length.
        RollbackFailed = "master_ledger_rollback_failed",
        /// A second dispatch intent for a batch that already has one.
        DuplicateDispatch = "master_ledger_duplicate_dispatch",
        /// An intent was given to the plain append; it goes through the intent append.
        UseAppendIntent = "master_ledger_use_append_intent",
        /// An intent for ledgers an earlier dispatched batch also names, while that batch's
        /// outcome is open.
        OpenDispatchOverlaps = "master_ledger_open_dispatch_overlaps",
        /// The journal file was created and its directory entry could not be made durable.
        DirectorySyncFailed = "master_ledger_directory_sync_failed",
        /// A journal record or its place in the journal is invalid.
        Invalid = "master_ledger_invalid",
    }
}

#[cfg(test)]
#[path = "agent_failure_code_tests.rs"]
mod tests;
