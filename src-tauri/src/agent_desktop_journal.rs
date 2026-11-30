//! Desktop Journal service: persisted-record admission and shared runtime operations.
use super::super::failure_code::{
    AgentSettingCode, DesktopJournalCode, ImportFileCode, ImportPostCode, ToolRequestCode,
};
use super::super::{
    default_data_dir, ensure_private_directory, DirectoryAdmissionError, EvidenceStore, Redaction,
    Settings,
};
use super::desktop_journal_review::{
    DesktopJournalCompany, DesktopJournalDetails, DesktopJournalEntry, DesktopJournalReview,
};
use super::post::{admit_saved_journal, admit_saved_journal_integrity, OnAccountMarks};
use super::*;
use crate::tally::{TallyConfig, TallyRuntime};
use bridge_tally_protocol::xml_read_profiles::ShownCompanyName;
use bridge_tally_transport::canonical_loopback_origin;
use std::env;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_SELECTED_JOURNAL_BYTES: usize = 5_000_000;

/// A command-scoped facade. Its cloned runtime retains the desktop application's
/// endpoint session and queue; it never constructs a second runtime.
pub(crate) struct DesktopJournalService {
    pub(super) server: Server,
}

impl DesktopJournalService {
    pub(crate) fn new(config: TallyConfig, runtime: TallyRuntime) -> Result<Self, String> {
        Ok(Self {
            server: Server::with_runtime(Settings::for_desktop_journal(config)?, runtime),
        })
    }

    /// Accepts only a byte-for-byte copy of a locally persisted Bridge build.
    /// No XML from the selected file is parsed or later sent to Tally.
    pub(super) fn review_selected_xml(
        &self,
        selected: &[u8],
    ) -> Result<DesktopJournalReview, String> {
        if selected.len() > MAX_SELECTED_JOURNAL_BYTES {
            return Err(DesktopJournalCode::SelectedFileTooLarge.as_str().into());
        }
        let selected_sha256 = sha256_hex(selected);
        let snapshot = self.snapshot_for_sha256(&selected_sha256)?.ok_or_else(|| {
            DesktopJournalCode::SelectedFileNotFound
                .as_str()
                .to_string()
        })?;
        if snapshot.batch.sha256 != selected_sha256 {
            return Err("import_batch_changed".into());
        }
        let review = self.review_snapshot(snapshot)?;
        let persisted = self
            .read_persisted_xml(&review.batch_id)
            .map_err(|code| code.as_str().to_string())?;
        if persisted != selected {
            return Err(DesktopJournalCode::SelectedFileNotExact.as_str().into());
        }
        Ok(review)
    }

    pub(super) async fn post(
        &self,
        batch_id: &str,
        sha256: &str,
        company_guid: &str,
    ) -> DesktopJournalOperation {
        let args = json!({"batch_id":batch_id,"company_guid":company_guid});
        match self
            .server
            .post_import_checked(&args, Some(sha256), super::post::PostScope::JournalOnly)
            .await
        {
            Ok(outcome) => DesktopJournalOperation::from_outcome(outcome),
            Err(failure) => {
                // This Err boundary precedes approval/dispatch. It does not
                // prove that unreadable history contains no earlier attempt.
                let message = "This request stopped before approval or posting. Choose the saved Journal file again after correcting the error.";
                let mut operation = DesktopJournalOperation::from_failure(failure, message);
                operation.result["result"]["dispatch"] =
                    json!({"state":"admission_refused","resent":false});
                operation
            }
        }
    }

    pub(super) async fn reconcile(
        &self,
        batch_id: &str,
        sha256: &str,
        company_guid: &str,
    ) -> DesktopJournalOperation {
        let args = json!({"batch_id":batch_id,"company_guid":company_guid});
        // This method checks the expected digest and durable dispatch intent in
        // the same server entrypoint. It cannot fall through to approval/POST.
        match self.server.reconcile_import(&args, sha256).await {
            Ok(outcome) => DesktopJournalOperation::from_outcome(outcome),
            Err(failure) => {
                let no_attempt_recorded = failure.code == ImportPostCode::NotDispatched.as_str();
                let message = if no_attempt_recorded {
                    "No posting attempt is recorded for this original Journal."
                } else if failure.code == super::post::DESKTOP_LEDGER_LINE_BREAK {
                    super::post::DESKTOP_LEDGER_LINE_BREAK_ACTION
                } else {
                    "ComplyEaze Bridge could not confirm this original Journal. Reconcile it again after the underlying condition changes."
                };
                let mut operation = DesktopJournalOperation::from_failure(failure, message);
                if no_attempt_recorded {
                    operation.result["result"]["attempt_recorded"] = Value::Bool(false);
                }
                operation
            }
        }
    }

    fn snapshot_for_sha256(&self, sha256: &str) -> Result<Option<ledger::BatchSnapshot>, String> {
        let _lock = self
            .server
            .lock_import_admission_shared()
            .map_err(|code| code.as_str().to_string())?;
        let batch_id = match self
            .server
            .import_journal_while_admitted()
            .map_err(|code| code.as_str().to_string())?
        {
            Some(reader) => ledger::find_batch_id_by_sha256(reader, sha256)
                .map_err(|code| code.as_str().to_string())?,
            None => None,
        };
        match batch_id {
            Some(batch_id) => self
                .server
                .import_snapshot_while_admitted(Some(&batch_id))
                .map_err(|code| code.as_str().to_string()),
            None => Ok(None),
        }
    }

    fn review_snapshot(
        &self,
        snapshot: ledger::BatchSnapshot,
    ) -> Result<DesktopJournalReview, String> {
        if snapshot.dispatched {
            let _ = admit_saved_journal_integrity(&snapshot.batch, &self.server.settings.endpoint)?;
            super::post::refuse_a_line_break_name_on_the_desktop(&snapshot.batch)?;
        } else {
            let _ = admit_saved_journal(&snapshot.batch, &self.server.settings.endpoint)?;
        }
        let voucher = snapshot
            .batch
            .vouchers
            .first()
            .ok_or_else(|| ImportPostCode::RequiresOneJournal.as_str().to_string())?;
        let marks = OnAccountMarks::of(&snapshot.batch);
        let ledgers = || voucher.entries.iter().map(|entry| entry.ledger.as_str());
        let on_account_note = Some(marks.legend(ledgers()))
            .filter(|note| !note.is_empty())
            .map(str::to_owned);
        let on_account: Vec<bool> = ledgers().map(|ledger| marks.marks(ledger)).collect();
        let company = snapshot
            .batch
            .company
            .ok_or_else(|| ImportPostCode::CompanyMissing.as_str().to_string())?;
        let (total_debit, total_credit) =
            totals(&snapshot.batch.vouchers).map_err(|code| code.as_str().to_string())?;
        let details = DesktopJournalDetails {
            date: voucher.date.as_str().to_owned(),
            reference: voucher.reference.clone(),
            narration: super::posted_narration(voucher).map(str::to_owned),
            entries: voucher
                .entries
                .iter()
                .zip(on_account)
                .map(|(entry, on_account)| DesktopJournalEntry {
                    ledger: entry.ledger.clone(),
                    side: match entry.side {
                        EntrySide::Dr => "Dr".into(),
                        EntrySide::Cr => "Cr".into(),
                    },
                    amount: entry.amount.as_str().to_owned(),
                    on_account,
                })
                .collect(),
            on_account_note,
            total_debit: total_debit.as_str().to_owned(),
            total_credit: total_credit.as_str().to_owned(),
        };
        Ok(DesktopJournalReview {
            batch_id: snapshot.batch.batch_id,
            sha256: snapshot.batch.sha256,
            company: DesktopJournalCompany {
                shown_name: ShownCompanyName::of(&company.name).into_text(),
                name: company.name,
                guid: company.guid,
                company_number: company.company_number,
                books_from: company.books_from.as_str().to_owned(),
            },
            built_at: snapshot.batch.built_at,
            dispatched: snapshot.dispatched,
            response_recorded: snapshot.response.is_some(),
            details,
        })
    }

    fn read_persisted_xml(&self, batch_id: &str) -> Result<Vec<u8>, ImportFileCode> {
        self.server.read_persisted_import_xml(batch_id)
    }
}

/// The ledgers an error refers to by field, named for the local desktop, which
/// shows the message alone: the masters list of a changed-masters post, or
/// the changed ledgers of a refused build. The MCP message names none.
fn named_ledgers(result: &Value) -> Option<String> {
    const SHOWN: usize = super::post::REFUSAL_LEDGERS_NAMED;
    let (listed, total) = match result["error"]["code"].as_str()? {
        "posted_under_changed_masters" => (&result["masters_after_post"]["ledgers"], None),
        "import_masters_changed_since_build" => (
            &result["error"]["ledgers_changed"],
            result["error"]["ledgers_changed_total"].as_u64(),
        ),
        _ => return None,
    };
    let plain = super::super::redact_value(listed.clone(), super::super::Redaction::None);
    let names = plain
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if names.is_empty() {
        return None;
    }
    let shown = names.iter().take(SHOWN).copied().collect::<Vec<_>>();
    let total = total.map_or(names.len(), |total| {
        usize::try_from(total).unwrap_or(usize::MAX)
    });
    let more = total.saturating_sub(shown.len());
    let mut list = shown.join(", ");
    if more > 0 {
        list.push_str(&format!(" and {more} more"));
    }
    Some(list)
}

pub(super) struct DesktopJournalOperation {
    pub(super) result: Value,
}

impl DesktopJournalOperation {
    pub(super) fn from_outcome(outcome: ToolOutcome) -> Self {
        // The desktop consumes action state and a bounded Tally response
        // witness. Keep proof, vouchers, duplicates, and read evidence out of
        // webview IPC; a response witness is needed when proof persistence
        // itself failed and the saved batch does not contain it.
        let result = &outcome.payload["result"];
        let error = &result["error"];
        let message =
            bounded_action_text(&error["message"], 4096).map(|message| {
                match named_ledgers(result) {
                    Some(names) => format!("{message} Ledgers: {names}."),
                    None => message.to_string(),
                }
            });
        let mut projected = json!({"result":{
            "dispatch": {
                "state": bounded_action_text(&result["dispatch"]["state"], 128),
                "resent": result["dispatch"]["resent"].as_bool(),
            },
            "attempt_recorded": result["attempt_recorded"].as_bool(),
            "error": (!error.is_null()).then(|| json!({
                "code": bounded_action_text(&error["code"], 256).unwrap_or("journal_action_error"),
                "message": message.as_deref().unwrap_or("ComplyEaze Bridge could not confirm the Journal. Reconcile the original batch without resending it."),
                "remediation": bounded_action_text(&error["remediation"], 4096),
            })),
        }});
        if let Some(dispatch_response) =
            super::super::agent_protocol::compact_dispatch_response(&result["dispatch_response"])
        {
            projected["result"]["dispatch_response"] = dispatch_response;
        }
        Self { result: projected }
    }

    fn from_failure(failure: ToolFailure, message: &'static str) -> Self {
        let code = if failure.code.len() <= 256 {
            failure.code.as_str()
        } else {
            "journal_action_error"
        };
        Self {
            result: json!({"result":{"error":{"code":code,"message":message}}}),
        }
    }
}

fn bounded_action_text(value: &Value, max_bytes: usize) -> Option<&str> {
    value.as_str().filter(|text| text.len() <= max_bytes)
}

impl Settings {
    fn for_desktop_journal(endpoint: TallyConfig) -> Result<Self, String> {
        canonical_loopback_origin(&endpoint)
            .map_err(|_| ToolRequestCode::HostSettingInvalid.as_str().to_string())?;
        let data_dir = env::var_os("BRIDGE_AGENT_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(default_data_dir);
        if data_dir.to_str().is_none() {
            return Err(AgentSettingCode::DataDirEncodingInvalid.as_str().into());
        }
        ensure_private_directory(&data_dir).map_err(|error| match error {
            DirectoryAdmissionError::Unavailable => {
                AgentSettingCode::DataDirUnavailable.as_str().to_string()
            }
            #[cfg(unix)]
            DirectoryAdmissionError::Permissions => AgentSettingCode::DataDirPermissionsFailed
                .as_str()
                .to_string(),
        })?;
        Ok(Self {
            endpoint,
            data_dir,
            max_rows: 500,
            max_bytes: MAX_SELECTED_JOURNAL_BYTES,
            redaction: Redaction::None,
            import_enabled: true,
            posting: crate::agent::Posting::On,
            master_writes_enabled: false,
            audit_enabled: false,
        })
    }
}

impl Server {
    pub(crate) fn with_runtime(settings: Settings, runtime: TallyRuntime) -> Self {
        let post_approvals = Arc::new(super::PostApprovals::new(&settings.data_dir));
        Self {
            settings,
            runtime,
            evidence: Arc::new(Mutex::new(EvidenceStore::default())),
            listings: Arc::new(Mutex::new(crate::agent::ListingSnapshots::default())),
            voucher_pages: Arc::new(Mutex::new(crate::agent::VoucherPages::default())),
            held_censuses: Arc::new(Mutex::new(crate::agent::HeldCensuses::default())),
            post_approvals,
            // The desktop app calls Bridge's operations directly and never dispatches an MCP
            // tool, so there is no MCP client to accept anything.
            terms: super::super::terms::TermsGate::NotRequired,
            build_notice_sent: std::sync::atomic::AtomicBool::new(false),
        }
    }
}
